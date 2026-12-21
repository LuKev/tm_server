use super::artifact::{Checkpoint, Digest, ZERO};
use super::replay::Start;
use super::run::{config, games, Run};
use super::Model;
use crate::position::{Move, Stage};
use crate::random::Random;
use crate::rounds::SetupProfile;
use crate::search::{search_batch, Config};
use crate::{self_play, Outcome, Player, Position};
use std::path::Path;

#[derive(Clone, Copy, Debug)]
pub struct Opening {
    pub faction: crate::setup::Faction,
    pub early_temples: u8,
    pub stronghold_round: Option<u8>,
    pub early_stronghold_legal: bool,
    pub temple_over_stronghold: bool,
    pub towns: u8,
    pub town_tiles: [u8; crate::game::TownTile::PLAYABLE.len()],
    pub river_towns: u8,
    pub river_town_available: bool,
}

impl Opening {
    fn new(faction: crate::setup::Faction) -> Self {
        Self {
            faction,
            early_temples: 0,
            stronghold_round: None,
            early_stronghold_legal: false,
            temple_over_stronghold: false,
            towns: 0,
            town_tiles: [0; crate::game::TownTile::PLAYABLE.len()],
            river_towns: 0,
            river_town_available: false,
        }
    }

    // Use verified moves, not remaining board stock (a Temple may later
    // become a Sanctuary). No hypothetical conversions or extra turns.
    fn record(&mut self, step: &self_play::Step<crate::position::NativePosition>) {
        use crate::{
            economy::Building,
            game::{Action, ConstructionAction::Upgrade, RewardAction::Town},
        };
        let Stage::Play(game) = step.position.stage() else {
            return;
        };
        let round = game.rounds().round();
        let chosen = step.actions[step.chosen];
        self.river_town_available |= step.actions.iter().any(
            |a| matches!(a, Move::Play(Action::Reward(Town { at, .. })) if game.terrain()[at] == 7),
        );
        if let Move::Play(Action::Reward(Town { at, tile })) = chosen {
            self.towns += 1;
            self.town_tiles[tile as usize] += 1;
            self.river_towns += u8::from(game.terrain()[&at] == 7);
        }
        if matches!(
            chosen,
            Move::Play(Action::Construction(Upgrade {
                building: Building::Stronghold,
                ..
            }))
        ) {
            self.stronghold_round = Some(round);
        }
        if round > 2 {
            return;
        }
        self.early_stronghold_legal |= step.actions.iter().any(|a| {
            matches!(
                a,
                Move::Play(Action::Construction(Upgrade {
                    building: Building::Stronghold,
                    ..
                }))
            )
        });
        if let Move::Play(Action::Construction(Upgrade {
            at,
            building: Building::Temple,
        })) = chosen
        {
            self.early_temples += 1;
            self.temple_over_stronghold |=
                step.actions
                    .contains(&Move::Play(Action::Construction(Upgrade {
                        at,
                        building: Building::Stronghold,
                    })));
        }
    }
}

#[derive(Debug)]
pub struct ArenaResult {
    pub profile: SetupProfile,
    /// Shared bonus card draw for both games in each pair.
    pub bonus_cards: Vec<[u8; 5]>,
    /// Candidate outcomes in first and second seat, per setup. Natural games only.
    pub pairs: Vec<[Outcome; 2]>,
    pub points: Vec<[[i64; 2]; 2]>,
    /// Per pair, indexed by candidate seat, then absolute player seat.
    pub openings: Vec<[[Opening; 2]; 2]>,
    pub decisions: u64,
    pub visits: [u64; 2],
    pub rollout_steps: [u64; 2],
    pub candidate: [u8; 32],
    pub baseline: [u8; 32],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArenaMode {
    Search,
    ZeroValue,
    Policy,
    Actor,
    ActorZero,
    Rollout(u16),
    Uniform,
}

pub struct ArenaAgent<'a> {
    pub checkpoint: Option<&'a Path>,
    pub mode: ArenaMode,
    pub simulations: u32,
}

enum AgentWeights {
    Network(Checkpoint),
    Actor(super::reinforce::Policy),
    Uniform,
}

fn load_agent(agent: &ArenaAgent<'_>) -> Result<(AgentWeights, Digest, Config), String> {
    let budget = agent.simulations;
    use ArenaMode::*;
    let valid = match agent.mode {
        Uniform | Policy => budget == 0,
        Rollout(width) => budget == 0 && width > 0,
        Search | ZeroValue => (1..=4096).contains(&budget),
        Actor | ActorZero => budget <= 4096,
    };
    if !valid {
        return Err(format!(
            "invalid simulation budget {budget} for {:?}",
            agent.mode
        ));
    }
    let (weights, id) = match (agent.mode, agent.checkpoint) {
        (Uniform, None) => (AgentWeights::Uniform, ZERO),
        (Uniform, Some(_)) => {
            return Err("uniform mode requires '-' instead of a checkpoint".into())
        }
        (_, None) => return Err("missing agent checkpoint".into()),
        (Actor | ActorZero | Rollout(_), Some(path)) => {
            let (actor, id) = super::reinforce::Policy::load(path)?;
            (AgentWeights::Actor(actor), id)
        }
        (Search | ZeroValue | Policy, Some(path)) => {
            let (net, id) = Checkpoint::load(path)?;
            (AgentWeights::Network(net), id)
        }
    };
    Ok((weights, id, config(budget, false)))
}

pub fn arena(
    agents: [ArenaAgent<'_>; 2],
    seed: u64,
    pairs: u32,
    max_plies: u32,
    stop: &dyn Fn() -> bool,
) -> Result<ArenaResult, String> {
    arena_with_profile(agents, seed, pairs, max_plies, None, stop)
}

pub fn arena_with_profile(
    agents: [ArenaAgent<'_>; 2],
    seed: u64,
    pairs: u32,
    max_plies: u32,
    profile: Option<SetupProfile>,
    stop: &dyn Fn() -> bool,
) -> Result<ArenaResult, String> {
    if !(1..=4096).contains(&pairs)
        || (930_000_001..=930_000_256).contains(&seed)
        || !(1..=10_000).contains(&max_plies)
    {
        return Err("invalid native arena budget".into());
    }
    let [ca, ba] = &agents;
    let (candidate, a, cc) = load_agent(ca)?;
    let (baseline, b, bc) = load_agent(ba)?;
    let profile = profile.unwrap_or_else(|| {
        if [&candidate, &baseline].iter().any(|agent| {
            matches!(agent, AgentWeights::Actor(actor) if actor.profile() == SetupProfile::Competitive)
        }) {
            SetupProfile::Competitive
        } else {
            SetupProfile::Base
        }
    });
    fn model<'a>(
        cp: &'a AgentWeights,
        mode: ArenaMode,
        count: &'a std::cell::Cell<u64>,
        stop: &'a dyn Fn() -> bool,
    ) -> Model<'a> {
        match cp {
            AgentWeights::Network(cp) => Model::Network(&cp.net, mode == ArenaMode::ZeroValue),
            AgentWeights::Actor(actor) => match mode {
                ArenaMode::Rollout(width) => Model::Rollout(actor, width, count, stop),
                _ => Model::Actor(actor, mode == ArenaMode::ActorZero),
            },
            AgentWeights::Uniform => Model::Uniform,
        }
    }
    let mut results = ArenaResult {
        profile,
        bonus_cards: Vec::new(),
        pairs: Vec::new(),
        points: Vec::new(),
        openings: Vec::new(),
        decisions: 0,
        visits: [0; 2],
        rollout_steps: [0; 2],
        candidate: a,
        baseline: b,
    };
    let steps = [std::cell::Cell::new(0), std::cell::Cell::new(0)];
    let mut rng = Random(seed ^ 0xf3cc_8242_cd93_41cc);
    for _ in 0..pairs {
        let starts = [Start::sample_for(rng.next_u64(), profile)];
        results.bonus_cards.push(starts[0].draw.cards);
        let games = games(&starts)?;
        let mut outcomes = [Outcome::Draw; 2];
        let mut points = [[0; 2]; 2];
        let mut openings = [starts[0].factions.map(Opening::new); 2];
        for seat in [Player::First, Player::Second] {
            let mut agents = [
                (cc, model(&candidate, ca.mode, &steps[0], stop)),
                (bc, model(&baseline, ba.mode, &steps[1], stop)),
            ];
            if seat == Player::Second {
                agents.swap(0, 1);
            }
            let configs = agents.map(|(config, _)| config);
            let mut out = self_play::play_by_owner(
                &games,
                configs,
                0.0,
                max_plies as usize,
                self_play::Evaluators::ByOwner(agents.map(|(_, model)| model)),
                stop,
            )?;
            let game = out.pop().expect("one game");
            game.verify_by_owner(&games[0].start, configs.map(|c| c.simulations))?;
            outcomes[seat.index()] = game
                .terminal
                .outcome(seat)
                .ok_or("arena game did not finish naturally")?;
            results.decisions += game.steps.len() as u64;
            let Stage::Play(game_state) = game.terminal.stage() else {
                return Err("arena terminal did not leave setup".into());
            };
            let scores = game_state.scores().ok_or("missing final VP")?;
            points[seat.index()] = [
                scores[seat.index()].total_vp,
                scores[seat.other().index()].total_vp,
            ];
            for step in game.steps {
                openings[seat.index()][step.owner.index()].record(&step);
                results.visits[usize::from(step.owner != seat)] +=
                    u64::from(configs[step.owner.index()].simulations);
            }
            for p in Player::ALL {
                let o = openings[seat.index()][p.index()];
                let mut towns = 0;
                let mut rivers = 0;
                let mut tiles = [0; crate::game::TownTile::PLAYABLE.len()];
                for (at, &(owner, tile)) in game_state.town_tiles() {
                    if owner == p {
                        towns += 1;
                        tiles[tile as usize] += 1;
                        rivers += u8::from(game_state.terrain()[at] == 7);
                    }
                }
                if (o.towns, o.river_towns) != (towns, rivers)
                    || o.town_tiles != tiles
                    || (rivers > 0 && !o.river_town_available)
                {
                    return Err("arena town actions disagree with final board".into());
                }
            }
        }
        results.pairs.push(outcomes);
        results.points.push(points);
        results.openings.push(openings);
    }
    results.rollout_steps = steps.map(|x| x.get());
    Ok(results)
}

pub struct Probe {
    pub decision: Player,
    pub key: [u8; 16],
    pub policy: Move,
    pub normal: Move,
    pub zero_value: Move,
    pub prediction: f32,
    pub exact: crate::exact::Report<Move>,
}

/// Diagnostic-only: the probed position is reached by independently verified
/// native self-play. Nothing from the oracle can be written to training APIs.
pub fn probe(
    root: &Path,
    cycle: u32,
    index: usize,
    simulations: u32,
    limits: crate::exact::Limits,
) -> Result<Probe, String> {
    if cycle == 0 || !(1..=4096).contains(&simulations) {
        return Err("invalid diagnostic cycle or simulations".into());
    }
    let run = Run::open_reader(root)?;
    let (last, chain) = run.load_chain()?;
    if cycle > last.cycle {
        return Err("probe requires a committed replay and checkpoint".into());
    }
    let r = run.load_replay(cycle, chain[cycle as usize - 1])?;
    let sample = r
        .samples
        .get(index)
        .ok_or("diagnostic position index outside replay")?;
    let (cp, _) = Checkpoint::load(&run.weights(cycle))?;
    let root = &sample.position;
    let search = |s, zero| {
        let mut model = Model::Network(&cp.net, zero);
        let mut result = search_batch(
            std::slice::from_ref(root),
            config(s, false),
            &[],
            &mut model,
            &|| false,
        )?;
        let r = result.pop().expect("single root");
        let choice = r
            .visit_policy(0.0)?
            .iter()
            .position(|p| *p > 0.0)
            .ok_or("no legal diagnostic choice")?;
        Ok::<_, String>((r.choices[choice].action, r.root_value))
    };
    let (policy, prediction) = search(0, false)?;
    Ok(Probe {
        decision: root.decision_owner(),
        key: root.key(),
        policy,
        normal: search(simulations, false)?.0,
        zero_value: search(simulations, true)?.0,
        prediction,
        exact: crate::exact::solve(root, limits, &|| false)?,
    })
}
