use super::artifact::{Checkpoint, Digest, ZERO};
use super::replay::Start;
use super::run::{config, games, Run};
use super::Model;
use crate::position::{Move, Stage};
use crate::random::Random;
use crate::search::{search_batch, Config};
use crate::{self_play, Outcome, Player, Position};
use std::path::Path;

#[derive(Debug)]
pub struct ArenaResult {
    /// Candidate outcomes in first and second seat, per setup. Natural games only.
    pub pairs: Vec<[Outcome; 2]>,
    pub points: Vec<[[i64; 2]; 2]>,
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
    if !(1..=4096).contains(&pairs)
        || (930_000_001..=930_000_256).contains(&seed)
        || !(1..=10_000).contains(&max_plies)
    {
        return Err("invalid native arena budget".into());
    }
    let [ca, ba] = &agents;
    let (candidate, a, cc) = load_agent(ca)?;
    let (baseline, b, bc) = load_agent(ba)?;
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
        pairs: Vec::new(),
        points: Vec::new(),
        decisions: 0,
        visits: [0; 2],
        rollout_steps: [0; 2],
        candidate: a,
        baseline: b,
    };
    let steps = [std::cell::Cell::new(0), std::cell::Cell::new(0)];
    let mut rng = Random(seed ^ 0xf3cc_8242_cd93_41cc);
    for _ in 0..pairs {
        let starts = [Start::sample(rng.next_u64())];
        let games = games(&starts)?;
        let mut outcomes = [Outcome::Draw; 2];
        let mut points = [[0; 2]; 2];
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
                results.visits[usize::from(step.owner != seat)] +=
                    u64::from(configs[step.owner.index()].simulations);
            }
        }
        results.pairs.push(outcomes);
        results.points.push(points);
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
