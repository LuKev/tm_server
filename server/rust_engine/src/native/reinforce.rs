//! On-policy self-play. A linear softmax actor learns only from terminal W/D/L.
//! The signed trace sums each player's own log-probability gradients, not
//! the derivative through the opponent's choice or through the game rules.
use super::artifact::{self, Digest, ZERO};
use super::replay::Start;
use crate::position::{Move, NativePosition, Stage};
use crate::{random::Random, Player, Position};
use std::path::Path;

pub(super) const MAGIC: &[u8; 8] = b"TMPOL001";
const TAPE: &[u8; 8] = b"TMPGT001";

// Categorical fields from the canonical move record crossed with its tag.
// Context fields share statistics across the arguments of the same action.
// All categories start with exactly the same weight.
const STRIDE: usize = 1 + 17 + 32 + 4 + 32 + 7 + 9 + 7 + 153;
const SIZE: usize = 26 * STRIDE;
type Row = [usize; 9];

fn row(p: &NativePosition, a: Move) -> Row {
    let b = a.bytes();
    let tag = usize::from(b[1]);
    let base = tag * STRIDE;
    let (round, home) = match p.stage() {
        Stage::Setup(s) => (0, s.factions()[p.decision_owner().index()].home()),
        Stage::Play(g) => (g.rounds().round() as usize, g.home(p.decision_owner())),
    };
    let tile = p.schedule().tiles()[round.saturating_sub(1)] as usize;
    let amount = if matches!(tag, 2 | 3) {
        u32::from_le_bytes(b[5..9].try_into().unwrap()).min(31) as usize
    } else {
        0
    };
    let cell = if matches!(tag, 2 | 3) {
        0
    } else {
        let q = i16::from_le_bytes([b[5], b[6]]) + 4;
        let r = i16::from_le_bytes([b[7], b[8]]);
        (17 * r + q) as usize
    };
    [
        base,
        base + 1 + usize::from(b[2].min(16)),
        base + 18 + usize::from(b[3]),
        base + 50 + usize::from(b[4]),
        base + 54 + amount,
        base + 86 + round,
        base + 93 + tile,
        base + 102 + usize::from(home),
        base + 109 + cell,
    ]
}

pub(super) struct Policy {
    weights: Vec<f64>,
    first: Vec<f64>,
    second: Vec<f64>,
    updates: u32,
    seed: u64,
    games: u32,
    rate: f64,
    runtime: Digest,
}

impl Policy {
    fn initial(seed: u64, games: u32, rate: f64, runtime: Digest) -> Result<Self, String> {
        if !(1..=1024).contains(&games) || !rate.is_finite() || rate <= 0.0 {
            return Err("invalid episode count or learning rate".into());
        }
        Ok(Self {
            weights: vec![0.; SIZE],
            first: vec![0.; SIZE],
            second: vec![0.; SIZE],
            updates: 0,
            seed,
            games,
            rate,
            runtime,
        })
    }

    fn logit(&self, x: &Row) -> f64 {
        x.iter().map(|&i| self.weights[i]).sum()
    }

    pub(super) fn logits(&self, p: &NativePosition, actions: &[Move]) -> Vec<f32> {
        actions
            .iter()
            .map(|&a| self.logit(&row(p, a)) as f32)
            .collect()
    }

    fn probabilities(&self, rows: &[Row]) -> Vec<f64> {
        let mut probs: Vec<_> = rows.iter().map(|x| self.logit(x)).collect();
        let peak = probs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        for x in &mut probs {
            *x = (*x - peak).exp();
        }
        let sum = probs.iter().sum::<f64>();
        for x in &mut probs {
            *x /= sum;
        }
        probs
    }

    fn episode(
        &self,
        seed: u64,
        grad: &mut [f64],
        tape: &mut Vec<u8>,
        stats: &mut Stats,
    ) -> Result<(), String> {
        let start = Start::sample(seed);
        let mut pos = start.position()?;
        let mut rng = Random(start.seed);
        let mut trace = vec![0.; SIZE];
        for ply in 0..=1024 {
            if let Some(result) = pos.outcome(Player::First) {
                let z = result as i8;
                if pos.outcome(Player::Second).map(|x| x as i8) != Some(-z) {
                    return Err("noncomplementary terminal result".into());
                }
                for (d, x) in grad.iter_mut().zip(trace) {
                    *d += f64::from(z) * x;
                }
                tape.extend(u16::MAX.to_le_bytes());
                tape.extend(pos.key());
                tape.push((z + 1) as u8);
                stats.games += 1;
                stats.draws += u64::from(z == 0);
                stats.decisions += ply;
                return Ok(());
            }
            let mut actions = pos.legal_actions();
            if actions.is_empty() || actions.len() > usize::from(u16::MAX) {
                return Err("invalid policy action count".into());
            }
            actions.sort_unstable_by_key(|m| m.bytes());
            let rows: Vec<_> = actions.iter().map(|&a| row(&pos, a)).collect();
            let probs = self.probabilities(&rows);
            let mut draw = rng.unit();
            let choice = probs
                .iter()
                .position(|&p| {
                    draw -= p;
                    draw < 0.
                })
                .unwrap_or(probs.len() - 1);
            if !(probs[choice] > 0. && probs[choice].is_finite()) {
                return Err("invalid policy sample".into());
            }
            score_gradient(&mut trace, &rows, &probs, choice, pos.decision_owner());
            tape.extend((choice as u16).to_le_bytes());
            pos.apply(&actions[choice])?;
        }
        Err("self-play exceeded natural completion limit".into())
    }

    fn update(&mut self, tape: &mut Vec<u8>, stats: &mut Stats) -> Result<(), String> {
        let mut grad = vec![0.; SIZE];
        let mut rng =
            Random(self.seed ^ u64::from(self.updates).wrapping_mul(0xb169_d475_d91a_295f));
        for _ in 0..self.games {
            self.episode(rng.next_u64(), &mut grad, tape, stats)?;
        }
        self.updates += 1;
        // Adam ascent, with one update per batch of complete games.
        let t = f64::from(self.updates);
        let m_corr = 1. - 0.9f64.powf(t);
        let v_corr = 1. - 0.999f64.powf(t);
        for (i, g) in grad.into_iter().enumerate() {
            let g = g / (2. * f64::from(self.games));
            self.first[i] = 0.9 * self.first[i] + 0.1 * g;
            self.second[i] = 0.999 * self.second[i] + 0.001 * g * g;
            self.weights[i] +=
                self.rate * (self.first[i] / m_corr) / ((self.second[i] / v_corr).sqrt() + 1e-8);
            if !self.weights[i].is_finite() {
                return Err("nonfinite actor update".into());
            }
        }
        Ok(())
    }

    fn bytes(&self, parent: Digest, tape: Digest) -> Vec<u8> {
        let mut out = self.runtime.to_vec();
        out.extend(parent);
        out.extend(tape);
        out.extend(self.seed.to_le_bytes());
        out.extend(self.games.to_le_bytes());
        out.extend(self.rate.to_le_bytes());
        out.extend(self.updates.to_le_bytes());
        for x in self.weights.iter().chain(&self.first).chain(&self.second) {
            out.extend(x.to_le_bytes());
        }
        artifact::framed(MAGIC, out)
    }

    pub(super) fn load(path: &Path) -> Result<(Self, Digest), String> {
        let bytes = artifact::read(path)?;
        let (mut r, id) = artifact::open_frame(MAGIC, &bytes)?;
        let runtime = r.take()?;
        let _links = r.take::<64>()?;
        let mut model = Self::initial(r.long()?, r.word()?, f64::from_bits(r.long()?), runtime)?;
        model.updates = r.word()?;
        for x in model
            .weights
            .iter_mut()
            .chain(&mut model.first)
            .chain(&mut model.second)
        {
            *x = f64::from_bits(r.long()?);
            if !x.is_finite() {
                return Err("nonfinite policy checkpoint".into());
            }
        }
        r.done()?;
        if model.second.iter().any(|x| *x < 0.) {
            return Err("negative second moment".into());
        }
        Ok((model, id))
    }
}

fn score_gradient(trace: &mut [f64], rows: &[Row], probs: &[f64], choice: usize, owner: Player) {
    let sign = if owner == Player::First { 1. } else { -1. };
    for (j, (x, p)) in rows.iter().zip(probs).enumerate() {
        let d = sign * (f64::from(j == choice) - p);
        for &i in x {
            trace[i] += d;
        }
    }
}

#[derive(Default, Debug)]
pub struct Stats {
    pub games: u64,
    pub decisions: u64,
    pub draws: u64,
    pub updates: u32,
}

/// Each segment can be regenerated bit for bit from its parent. The compact
/// tape records chosen indices in sorted legal lists and terminal keys/WDL.
pub fn segment(
    out: &Path,
    parent: Option<&Path>,
    seed: u64,
    games: u32,
    rate: f64,
    updates: u32,
    verify: bool,
) -> Result<Stats, String> {
    let runtime = super::runtime_id()?;
    let (mut model, actor) = if let Some(path) = parent {
        let (p, id) = Policy::load(path)?;
        if (p.seed, p.games, p.rate, p.runtime) != (seed, games, rate, runtime) {
            return Err("incompatible parent actor, batch, learning rate or runtime".into());
        }
        (p, id)
    } else {
        (Policy::initial(seed, games, rate, runtime)?, ZERO)
    };
    if updates == 0
        || updates > 1024
        || updates.checked_mul(games).is_none_or(|n| n > 131072)
        || model.updates.checked_add(updates).is_none()
    {
        return Err("invalid segment size".into());
    }
    let mut tape = actor.to_vec();
    let mut stats = Stats::default();
    for _ in 0..updates {
        model.update(&mut tape, &mut stats)?;
    }
    stats.updates = model.updates;
    let data = artifact::framed(TAPE, tape);
    let weights = model.bytes(actor, artifact::sha256(&data));
    let log = out.with_added_extension("tape");
    if !verify {
        artifact::publish(&log, &data)?;
        artifact::publish(out, &weights)?;
    }
    if artifact::read(out)? != weights || artifact::read(&log)? != data {
        return Err("policy weights or episode record differs from deterministic self-play".into());
    }
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_log_policy_gradient_matches_central_difference() {
        let mut p = Policy::initial(0, 2, 0.01, ZERO).unwrap();
        let rows = [
            [0, 1, 2, 3, 4, 5, 6, 7, 8],
            [0, 1, 12, 13, 14, 15, 16, 17, 18],
        ];
        p.weights[2] = 1.25;
        let probs = p.probabilities(&rows);
        for owner in Player::ALL {
            let mut grad = vec![0.; SIZE];
            score_gradient(&mut grad, &rows, &probs, 0, owner);
            for (i, &d) in grad.iter().enumerate().take(20) {
                p.weights[i] += 1e-5;
                let high = p.probabilities(&rows)[0].ln();
                p.weights[i] -= 2e-5;
                let low = p.probabilities(&rows)[0].ln();
                p.weights[i] += 1e-5;
                let sign = if owner == Player::First { 1. } else { -1. };
                assert!((d - sign * (high - low) / 2e-5).abs() < 1e-8);
            }
        }
    }
}
