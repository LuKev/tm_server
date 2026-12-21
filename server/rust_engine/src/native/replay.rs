use super::artifact::{framed, open_frame, sha256, Digest, Reader};
use crate::{
    position::{Move, NativePosition},
    random::Random,
    rounds::{Schedule, ScoringTile, SetupDraw, SetupProfile},
    self_play::Trajectory,
    setup::Faction,
    Outcome, Player, Position,
};

const MAGIC: &[u8; 8] = b"TMREPLAY";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Start {
    pub factions: [Faction; 2],
    pub draw: SetupDraw,
    pub seed: u64,
}

impl Start {
    pub fn sample(seed: u64) -> Self {
        Self::sample_for(seed, SetupProfile::Base)
    }

    pub fn sample_for(seed: u64, profile: SetupProfile) -> Self {
        let mut rng = Random(seed);
        let a = Faction::ALL[rng.index(Faction::ALL.len())];
        let admissible: Vec<_> = Faction::ALL
            .into_iter()
            .filter(|f| f.home() != a.home())
            .collect();
        let b = admissible[rng.index(admissible.len())];
        Self {
            factions: [a, b],
            draw: SetupDraw::sample_for(rng.next_u64(), profile),
            seed: rng.next_u64(),
        }
    }

    pub fn position(self) -> Result<NativePosition, String> {
        Ok(NativePosition::new(self.factions, self.draw)?)
    }

    fn write(self, out: &mut Vec<u8>) {
        out.extend(self.factions.map(|f| f as u8));
        out.extend(self.draw.scoring.tiles().map(|t| t as u8));
        out.extend(self.draw.cards);
        out.extend(self.seed.to_le_bytes());
    }

    fn read(r: &mut Reader<'_>) -> Result<Self, String> {
        let ids = r.take::<2>()?;
        let faction = |id| {
            Faction::ALL
                .into_iter()
                .find(|&f| f as u8 == id)
                .ok_or("unrecognized faction in replay start")
        };
        let factions = [faction(ids[0])?, faction(ids[1])?];
        let tiles = r
            .take::<6>()?
            .into_iter()
            .map(|id| {
                ScoringTile::ALL
                    .into_iter()
                    .find(|&t| t as u8 == id)
                    .ok_or("unrecognized scoring tile")
            })
            .collect::<Result<Vec<_>, _>>()?;
        let draw = SetupDraw {
            profile: SetupProfile::Base,
            scoring: Schedule::new(tiles.try_into().unwrap())?,
            cards: r.take()?,
        };
        Ok(Self {
            factions,
            draw,
            seed: r.long()?,
        })
    }
}

pub(super) struct Sample {
    pub position: NativePosition,
    pub actions: Vec<Move>,
    pub visits: Vec<u32>,
    pub outcome: Outcome,
}

fn legal_digest(moves: &[Move]) -> Digest {
    sha256(&moves.iter().flat_map(|a| a.bytes()).collect::<Vec<_>>())
}

pub(super) fn pack(
    cycle: u32,
    actor: Digest,
    sims: u32,
    starts: &[Start],
    trajectories: &[Trajectory<NativePosition>],
) -> Result<Vec<u8>, String> {
    if starts.len() != trajectories.len() || starts.is_empty() {
        return Err("wrong replay game count".into());
    }
    if starts.iter().any(|s| s.draw.profile != SetupProfile::Base) {
        return Err("TMREPLAY only supports base setups".into());
    }
    let mut out = Vec::new();
    out.extend(cycle.to_le_bytes());
    out.extend(actor);
    out.extend(sims.to_le_bytes());
    out.extend((starts.len() as u32).to_le_bytes());
    for (&start, game) in starts.iter().zip(trajectories) {
        game.verify(&start.position()?, sims)?;
        if game.seed != start.seed {
            return Err("actor seed mismatch".into());
        }
        start.write(&mut out);
        out.extend((game.steps.len() as u32).to_le_bytes());
        out.push((game.first_outcome as i8 + 1) as u8);
        out.extend(game.terminal.key());
        for step in &game.steps {
            out.extend(step.position.key());
            out.extend(step.next_key);
            out.push(step.owner as u8);
            out.extend(legal_digest(&step.actions));
            out.extend(step.actions[step.chosen].bytes());
            let count = step.visits.iter().filter(|&&v| v != 0).count() as u32;
            out.extend(count.to_le_bytes());
            for (&a, &n) in step.actions.iter().zip(&step.visits) {
                if n > 0 {
                    out.extend(a.bytes());
                    out.extend(n.to_le_bytes());
                }
            }
        }
    }
    Ok(framed(MAGIC, out))
}

pub(super) struct Unpacked {
    pub actor: Digest,
    pub id: Digest,
    pub starts: Vec<Start>,
    pub samples: Vec<Sample>,
    pub game_ends: Vec<usize>,
}

pub(super) fn unpack(
    bytes: &[u8],
    cycle: u32,
    sims: u32,
    game_count: u32,
    max_plies: u32,
) -> Result<Unpacked, String> {
    let (mut r, id) = open_frame(MAGIC, bytes)?;
    if r.word()? != cycle {
        return Err("replay cycle mismatch".into());
    }
    let actor: Digest = r.take()?;
    if r.word()? != sims || r.word()? != game_count {
        return Err("replay budget mismatch".into());
    }
    if game_count == 0 || sims == 0 {
        return Err("replay budgets must be positive".into());
    }
    let mut starts = Vec::new();
    let mut samples = Vec::new();
    let mut game_ends = Vec::new();
    for _ in 0..game_count {
        let start = Start::read(&mut r)?;
        starts.push(start);
        let steps = r.word()?;
        if steps == 0 || steps > max_plies {
            return Err("replay length exceeds run bounds".into());
        }
        let outcome = match r.byte()? {
            0 => Outcome::Loss,
            1 => Outcome::Draw,
            2 => Outcome::Win,
            _ => return Err("bad replay outcome".into()),
        };
        let terminal = r.take::<16>()?;
        let mut current = start.position()?;
        for _ in 0..steps {
            let key = r.take::<16>()?;
            let next = r.take::<16>()?;
            let owner = current.decision_owner();
            if current.outcome(Player::First).is_some()
                || current.key() != key
                || r.byte()? != owner as u8
            {
                return Err("replay decision state/owner mismatch".into());
            }
            let mut actions = current.legal_actions();
            actions.sort_by_key(|a| a.bytes());
            if r.take::<32>()? != legal_digest(&actions) {
                return Err("replay legal action set mismatch".into());
            }
            let chosen = r.take::<16>()?;
            let pick = actions
                .binary_search_by_key(&chosen, |a| a.bytes())
                .map_err(|_| "replay chose an illegal move")?;
            let n = r.word()? as usize;
            if n == 0 || n > (sims as usize).min(actions.len()) {
                return Err("invalid replay visit count".into());
            }
            let mut visits = vec![0; actions.len()];
            let mut last = None;
            for _ in 0..n {
                let key = r.take::<16>()?;
                let i = actions
                    .binary_search_by_key(&key, |a| a.bytes())
                    .map_err(|_| "visits assigned to an illegal move")?;
                let count = r.word()?;
                if count == 0 || last.is_some_and(|prev| i <= prev) {
                    return Err("noncanonical replay visits".into());
                }
                last = Some(i);
                visits[i] = count;
            }
            if visits[pick] == 0
                || visits.iter().map(|&n| u64::from(n)).sum::<u64>() != u64::from(sims)
            {
                return Err("replay visits do not match search budget or selected move".into());
            }
            let selected = actions[pick];
            let position = current.clone();
            current.apply(&selected)?;
            if current.key() != next {
                return Err("replay transition hash mismatch".into());
            }
            let outcome = if owner == Player::First {
                outcome
            } else {
                match outcome {
                    Outcome::Win => Outcome::Loss,
                    Outcome::Loss => Outcome::Win,
                    Outcome::Draw => Outcome::Draw,
                }
            };
            samples.push(Sample {
                position,
                actions,
                visits,
                outcome,
            });
        }
        if current.key() != terminal || current.outcome(Player::First) != Some(outcome) {
            return Err("replay terminal identity or WDL mismatch".into());
        }
        game_ends.push(samples.len());
    }
    r.done()?;
    Ok(Unpacked {
        actor,
        id,
        starts,
        samples,
        game_ends,
    })
}
