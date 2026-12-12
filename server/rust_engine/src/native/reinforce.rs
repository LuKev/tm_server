//! On-policy self-play. A linear softmax actor learns only from terminal W/D/L.
//! The signed trace sums each player's own log-probability gradients, not
//! the derivative through the opponent's choice or through the game rules.
use super::artifact::{self, Digest, ZERO};
use super::replay::Start;
use crate::position::{Move, NativePosition, Stage};
use crate::{features, random::Random, Player, Position};
use std::path::Path;

pub(super) const MAGIC: &[u8; 8] = b"TMPOL001";
const ADVANTAGE: &[u8; 8] = b"TMPOL002";
const TAPE: &[u8; 8] = b"TMPGT001";

// Categorical fields from the canonical move record crossed with its tag.
// Context fields share statistics across the arguments of the same action.
// All categories start with exactly the same weight.
const STRIDE: usize = 1 + 17 + 32 + 4 + 32 + 7 + 9 + 7 + 153;
const SIZE: usize = 26 * STRIDE;
const VALUE: usize = 80 + 5 + 4;
const WITH_VALUE: usize = SIZE + VALUE * 8;
type Row = [usize; 9];

// A shared linear value function plus a round-specific residual. The two
// seat blocks have identical layouts in the native observer-relative inputs.
// Use differences so a label does not depend on the absolute seat number.
struct State {
    features: [f64; VALUE],
    round: usize,
}

impl State {
    fn encode(p: &NativePosition) -> Result<Self, String> {
        let x = features::encode(p, &[])?;
        let mut f = [0.; VALUE];
        for (i, v) in f[..80].iter_mut().enumerate() {
            *v = f64::from(x.global[96 + i] - x.global[176 + i]);
        }
        let count = |k: usize| {
            x.spatial[k * features::CELLS..][..features::CELLS]
                .iter()
                .sum::<f32>()
        };
        for i in 0..5 {
            f[80 + i] = f64::from(count(9 + i) - count(14 + i));
        }
        for (v, &j) in f[85..].iter_mut().zip(&[0, 1, 11, 13]) {
            *v = f64::from(x.global[j]);
        }
        let round = match p.stage() {
            Stage::Setup(_) => 0,
            Stage::Play(g) => usize::from(g.rounds().round()),
        };
        Ok(Self { features: f, round })
    }

    fn active(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        self.features
            .iter()
            .enumerate()
            .filter(|(_, v)| **v != 0.)
            .flat_map(|(i, &x)| [(SIZE + i, x), (SIZE + (self.round + 1) * VALUE + i, x)])
    }

    fn predict(&self, w: &[f64]) -> f64 {
        self.active().map(|(i, x)| w[i] * x).sum::<f64>().tanh()
    }
}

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
    fn initial(
        seed: u64,
        games: u32,
        rate: f64,
        runtime: Digest,
        advantage: bool,
    ) -> Result<Self, String> {
        if !(1..=1024).contains(&games) || !rate.is_finite() || rate <= 0.0 {
            return Err("invalid episode count or learning rate".into());
        }
        let n = if advantage { WITH_VALUE } else { SIZE };
        Ok(Self {
            weights: vec![0.; n],
            first: vec![0.; n],
            second: vec![0.; n],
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

    pub(super) fn value(&self, p: &NativePosition) -> Result<f32, String> {
        if self.weights.len() == SIZE {
            return Ok(0.);
        }
        Ok(State::encode(p)?.predict(&self.weights) as f32)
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
        let mut trace = vec![0.; self.weights.len()];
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
            let owner = pos.decision_owner();
            let sign = if owner == Player::First { 1. } else { -1. };
            score_gradient(&mut trace, &rows, &probs, choice, sign);
            if self.weights.len() == WITH_VALUE {
                let state = State::encode(&pos)?;
                let v = state.predict(&self.weights);
                // Defer only the terms multiplied by the first-seat result.
                // d log pi * (z_owner - v), plus the logistic win/loss
                // log likelihood derivative; draws target half a point.
                score_gradient(grad, &rows, &probs, choice, -v);
                for (i, x) in state.active() {
                    trace[i] += sign * x;
                    grad[i] -= v * x;
                }
            }
            tape.extend((choice as u16).to_le_bytes());
            pos.apply(&actions[choice])?;
        }
        Err("self-play exceeded natural completion limit".into())
    }

    fn update(&mut self, tape: &mut Vec<u8>, stats: &mut Stats) -> Result<(), String> {
        let mut grad = vec![0.; self.weights.len()];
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
        artifact::framed(
            if self.weights.len() == SIZE {
                MAGIC
            } else {
                ADVANTAGE
            },
            out,
        )
    }

    pub(super) fn load(path: &Path) -> Result<(Self, Digest), String> {
        let bytes = artifact::read(path)?;
        let advantage = bytes.starts_with(ADVANTAGE);
        let (mut r, id) = artifact::open_frame(if advantage { ADVANTAGE } else { MAGIC }, &bytes)?;
        let runtime = r.take()?;
        let _links = r.take::<64>()?;
        let mut model = Self::initial(
            r.long()?,
            r.word()?,
            f64::from_bits(r.long()?),
            runtime,
            advantage,
        )?;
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

fn score_gradient(trace: &mut [f64], rows: &[Row], probs: &[f64], choice: usize, sign: f64) {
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
pub struct Training {
    pub seed: u64,
    pub games: u32,
    pub rate: f64,
    pub updates: u32,
    pub advantage: bool,
}

pub fn segment(
    out: &Path,
    parent: Option<&Path>,
    config: Training,
    verify: bool,
) -> Result<Stats, String> {
    let Training {
        seed,
        games,
        rate,
        updates,
        advantage,
    } = config;
    let runtime = super::runtime_id()?;
    let (mut model, actor) = if let Some(path) = parent {
        let (p, id) = Policy::load(path)?;
        if (
            p.seed,
            p.games,
            p.rate,
            p.runtime,
            p.weights.len() == WITH_VALUE,
        ) != (seed, games, rate, runtime, advantage)
        {
            return Err("incompatible parent actor, batch, learning rate or runtime".into());
        }
        (p, id)
    } else {
        (
            Policy::initial(seed, games, rate, runtime, advantage)?,
            ZERO,
        )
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
    fn online_trace_matches_explicit_owner_returns() {
        let mut p = Policy::initial(1, 8, 0.01, ZERO, true).unwrap();
        p.update(&mut vec![], &mut Stats::default()).unwrap();
        let mut actual = vec![0.; WITH_VALUE];
        let mut history = vec![];
        p.episode(42, &mut actual, &mut history, &mut Stats::default())
            .unwrap();
        let mut pos = Start::sample(42).position().unwrap();
        let mut expected = vec![0.; WITH_VALUE];
        let first = f64::from(*history.last().unwrap()) - 1.;
        for bytes in history.chunks_exact(2) {
            let action = u16::from_le_bytes(bytes.try_into().unwrap());
            if action == u16::MAX {
                break;
            }
            let mut actions = pos.legal_actions();
            actions.sort_by_key(|a| a.bytes());
            let rows: Vec<_> = actions.iter().map(|&a| row(&pos, a)).collect();
            let probs = p.probabilities(&rows);
            let state = State::encode(&pos).unwrap();
            let target = if pos.decision_owner() == Player::First {
                first
            } else {
                -first
            };
            let advantage = target - state.predict(&p.weights);
            score_gradient(&mut expected, &rows, &probs, action as usize, advantage);
            for (i, x) in state.active() {
                expected[i] += advantage * x;
            }
            pos.apply(&actions[action as usize]).unwrap();
        }
        assert_eq!(pos.outcome(Player::First).unwrap() as i8 as f64, first);
        assert!(expected
            .iter()
            .zip(actual)
            .all(|(a, b)| (a - b).abs() < 1e-10));
    }

    #[test]
    fn signed_log_policy_gradient_matches_central_difference() {
        let mut p = Policy::initial(0, 2, 0.01, ZERO, false).unwrap();
        let rows = [
            [0, 1, 2, 3, 4, 5, 6, 7, 8],
            [0, 1, 12, 13, 14, 15, 16, 17, 18],
        ];
        p.weights[2] = 1.25;
        let probs = p.probabilities(&rows);
        for owner in Player::ALL {
            let mut grad = vec![0.; SIZE];
            let sign = if owner == Player::First { 1. } else { -1. };
            score_gradient(&mut grad, &rows, &probs, 0, sign);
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
