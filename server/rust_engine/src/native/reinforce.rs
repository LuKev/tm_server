//! On-policy self-play. A linear softmax actor learns only from terminal W/D/L.
//! The signed trace sums each player's own log-probability gradients, not
//! the derivative through the opponent's choice or through the game rules.
use super::artifact::{self, Digest, ZERO};
use super::replay::Start;
use crate::position::{Move, NativePosition, Stage};
use crate::{features, random::Random, Player, Position};
use std::path::Path;

const MAGIC: &[u8; 8] = b"TMPOL001";
const ADVANTAGE: &[u8; 8] = b"TMPOL002";
const LOCAL: &[u8; 8] = b"TMPOL003";
const INVENTORY: &[u8; 8] = b"TMPOL004";
const PLAY: &[u8; 8] = b"TMPLAY01";
const TAPE: &[u8; 8] = b"TMPGT001";

// Categorical fields from the canonical move record crossed with its tag.
// Context fields share statistics across the arguments of the same action.
// All categories start with exactly the same weight.
const STRIDE: usize = 1 + 17 + 32 + 4 + 32 + 7 + 9 + 7 + features::CELLS;
const SIZE: usize = 26 * STRIDE;
const VALUE: usize = 80 + 5 + 4;
const WITH_VALUE: usize = SIZE + VALUE * 8;
const CONTEXT: usize = 17 * (7 + 9);
const CELL_KINDS: usize = 8 + 2 * 5;
const TARGETS: usize = CONTEXT + 2 * 2 * CELL_KINDS;
const LOCAL_STRIDE: usize = TARGETS + 2 * 7;
const WITH_LOCAL: usize = WITH_VALUE + 26 * LOCAL_STRIDE;
const BINS: usize = 8;
const WALLET: usize = 6 * BINS;
type Row = Vec<usize>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recipe {
    Linear,
    Baseline,
    Local,
    Inventory,
}

impl Recipe {
    fn recognize(bytes: &[u8]) -> Result<Self, String> {
        [Self::Linear, Self::Baseline, Self::Local, Self::Inventory]
            .into_iter()
            .find(|r| bytes.starts_with(r.format().0))
            .ok_or_else(|| "unknown actor schema".into())
    }

    fn format(self) -> (&'static [u8; 8], usize) {
        match self {
            Self::Linear => (MAGIC, SIZE),
            Self::Baseline => (ADVANTAGE, WITH_VALUE),
            Self::Local => (LOCAL, WITH_LOCAL),
            Self::Inventory => (INVENTORY, WITH_LOCAL + 26 * 17 * WALLET),
        }
    }
}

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

fn row(p: &NativePosition, a: Move, recipe: Recipe) -> Row {
    let b = a.bytes();
    let tag = usize::from(b[1]);
    let base = tag * STRIDE;
    let (round, home) = match p.stage() {
        Stage::Setup(s) => (0, s.factions()[p.decision_owner().index()].home()),
        Stage::Play(g) => (g.rounds().round() as usize, g.home(p.decision_owner())),
    };
    let tile = p.schedule().tiles()[round.saturating_sub(1)] as usize;
    let targets = features::hexes(a);
    // The move record carries a quantity instead of a coordinate for burn
    // and convert. Non-spatial actions have zero-padded coordinates.
    let (amount, cell) = if matches!(tag, 2 | 3) {
        (
            u32::from_le_bytes(b[5..9].try_into().unwrap()).min(31) as usize,
            0,
        )
    } else {
        (
            0,
            features::index(targets[0].unwrap_or(crate::board::Hex(0, 0))).expect("base map cell"),
        )
    };
    let arg = usize::from(b[2].min(16));
    let mut indices = vec![
        base,
        base + 1 + arg,
        base + 18 + usize::from(b[3]),
        base + 50 + usize::from(b[4]),
        base + 54 + amount,
        base + 86 + round,
        base + 93 + tile,
        base + 102 + usize::from(home),
        base + 109 + cell,
    ];
    if matches!(recipe, Recipe::Local | Recipe::Inventory) {
        let offset = WITH_VALUE + tag * LOCAL_STRIDE;
        indices.push(offset + 17 * round + arg);
        indices.push(offset + 17 * (7 + tile) + arg);
        let observer = p.decision_owner();
        for (slot, h) in targets.into_iter().enumerate() {
            let Some(h) = h else { continue };
            // Share weights across the six directions. Both target slots
            // observe raw terrain, buildings and relative ownership.
            for (j, cell) in std::iter::once(h).chain(h.neighbors()).enumerate() {
                let base = offset + CONTEXT + (slot * 2 + usize::from(j != 0)) * CELL_KINDS;
                let (terrain, building) = match p.stage() {
                    Stage::Setup(s) => (
                        s.terrain().get(&cell),
                        s.buildings().get(&cell).map(|&o| (o, 0)),
                    ),
                    Stage::Play(g) => (
                        g.terrain().get(&cell),
                        g.structure(cell).map(|(o, k)| (o, k as usize)),
                    ),
                };
                if let Some(&t) = terrain {
                    indices.push(base + usize::from(t));
                }
                if let Some((o, k)) = building {
                    indices.push(base + 8 + 5 * usize::from(o != observer) + k);
                }
            }
            indices.push(offset + TARGETS + slot * 7 + usize::from(b[13 + slot]));
        }
    }
    // Interact each move class with the acting player's raw resource counts.
    // All six fields use the same one-hot bins: 0, 1, ..., 6, 7 or more.
    if recipe == Recipe::Inventory {
        if let Stage::Play(g) = p.stage() {
            let r = g.wallet(p.decision_owner()).resources;
            let power = r.power;
            let counts = [
                r.coins,
                r.workers,
                r.priests,
                power.one,
                power.two,
                power.three,
            ];
            let offset = WITH_LOCAL + (tag * 17 + arg) * WALLET;
            for (j, n) in counts.into_iter().enumerate() {
                indices.push(offset + j * BINS + (n as usize).min(BINS - 1));
            }
        }
    }
    indices
}

/// A trained base-profile actor. Load once and reuse across decisions.
pub struct Policy {
    recipe: Recipe,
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
    /// Noise-free move selection from the real decision owner's perspective.
    /// With zero simulations this returns the greedy policy (seeded ties).
    /// A naturally completed position has no next move.
    pub fn choose(
        &self,
        position: &NativePosition,
        simulations: u32,
        seed: u64,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Move>, String> {
        if simulations > 4096 {
            return Err("search budget exceeds native limit".into());
        }
        let mut actor = super::Model::Actor(self, false);
        let result = crate::search::search_batch(
            std::slice::from_ref(position),
            super::run::config(simulations, false),
            &[seed],
            &mut actor,
            cancelled,
        )?
        .pop()
        .expect("single search root");
        Ok(result
            .visit_policy(0.)?
            .iter()
            .position(|&p| p > 0.)
            .map(|i| result.choices[i].action))
    }

    fn initial(
        seed: u64,
        games: u32,
        rate: f64,
        runtime: Digest,
        recipe: Recipe,
    ) -> Result<Self, String> {
        if !(1..=1024).contains(&games) || !rate.is_finite() || rate <= 0.0 {
            return Err("invalid episode count or learning rate".into());
        }
        let n = recipe.format().1;
        Ok(Self {
            recipe,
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
        if self.recipe == Recipe::Linear {
            return Ok(0.);
        }
        Ok(State::encode(p)?.predict(&self.weights) as f32)
    }

    pub(super) fn logits(&self, p: &NativePosition, actions: &[Move]) -> Vec<f32> {
        actions
            .iter()
            .map(|&a| self.logit(&row(p, a, self.recipe)) as f32)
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
            let rows: Vec<_> = actions.iter().map(|&a| row(&pos, a, self.recipe)).collect();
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
            if self.recipe != Recipe::Linear {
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
        artifact::framed(self.recipe.format().0, out)
    }

    /// Check schema and integrity before returning the actor and its frame ID.
    /// Training provenance is a separate check: reproduce each segment.
    pub fn load(path: &Path) -> Result<(Self, [u8; 32]), String> {
        let bytes = artifact::read(path)?;
        if bytes.starts_with(PLAY) {
            let (mut r, id) = artifact::open_frame(PLAY, &bytes)?;
            let recipe = Recipe::recognize(&r.take::<8>()?)?;
            let _sources = r.take::<64>()?;
            let temperature = f64::from_bits(r.long()?);
            if !temperature.is_finite() || temperature <= 0. {
                return Err("invalid play temperature".into());
            }
            let mut actor = Self::initial(0, 1, 1., ZERO, recipe)?;
            for x in &mut actor.weights {
                *x = f64::from_bits(r.long()?);
                if !x.is_finite() {
                    return Err("nonfinite play weight".into());
                }
            }
            r.done()?;
            return Ok((actor, id));
        }
        let recipe = Recipe::recognize(&bytes)?;
        let (mut r, id) = artifact::open_frame(recipe.format().0, &bytes)?;
        let runtime = r.take()?;
        let _links = r.take::<64>()?;
        let mut model = Self::initial(
            r.long()?,
            r.word()?,
            f64::from_bits(r.long()?),
            runtime,
            recipe,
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

/// Export weights only. For linear actors the mean weights give exactly
/// the mean logits and mean pre-tanh value, with no extra inference work.
pub fn export(
    out: &Path,
    source: &Path,
    other: Option<&Path>,
    temperature: f64,
) -> Result<Digest, String> {
    if !temperature.is_finite() || temperature <= 0. {
        return Err("invalid play temperature".into());
    }
    let (mut a, first) = Policy::load(source)?;
    let mut second = ZERO;
    if let Some(other) = other {
        let (b, id) = Policy::load(other)?;
        if a.recipe != b.recipe {
            return Err("cannot combine different policy schemas".into());
        }
        second = id;
        for (x, y) in a.weights.iter_mut().zip(b.weights) {
            *x = *x * 0.5 + y * 0.5;
        }
    }
    let mut data = a.recipe.format().0.to_vec();
    data.extend(first);
    data.extend(second);
    data.extend(temperature.to_le_bytes());
    for (i, mut x) in a.weights.into_iter().enumerate() {
        if !(SIZE..WITH_VALUE).contains(&i) {
            x /= temperature;
        }
        if !x.is_finite() || !(x as f32).is_finite() {
            return Err("nonfinite exported weight".into());
        }
        data.extend(x.to_le_bytes());
    }
    artifact::publish(out, &artifact::framed(PLAY, data))?;
    Ok(Policy::load(out)?.1)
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
    pub recipe: Recipe,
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
        recipe,
    } = config;
    let runtime = super::runtime_id()?;
    let (mut model, actor) = if let Some(path) = parent {
        let (p, id) = Policy::load(path)?;
        if p.runtime == ZERO {
            return Err("play-only weights cannot resume training".into());
        }
        if (p.seed, p.games, p.rate, p.runtime, p.recipe) != (seed, games, rate, runtime, recipe) {
            return Err("incompatible parent actor, batch, learning rate or runtime".into());
        }
        (p, id)
    } else {
        (Policy::initial(seed, games, rate, runtime, recipe)?, ZERO)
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
    fn rollout_trials_are_legal_owner_relative_and_interruptible() {
        let p = Policy::initial(77, 1, 0.01, ZERO, Recipe::Linear).unwrap();
        let mut pos = Start::sample(153).position().unwrap();
        let calls = std::cell::Cell::new(0);
        assert!(p
            .choose_rollout(&pos, 2, &|| {
                calls.set(calls.get() + 1);
                calls.get() >= 3
            })
            .is_err());
        // On uniform logits, the continuation is the first canonical move.
        // Compare each trial with an independent first-seat score and sign.
        let mut seen = [false; 2];
        let mut rng = Random(964);
        while pos.outcome(Player::First).is_none() {
            let mut legal = pos.legal_actions();
            legal.sort_by_key(|a| a.bytes());
            if legal.len() > 1 {
                let who = pos.decision_owner();
                seen[who.index()] = true;
                let trial = |a: Move| {
                    let mut next = pos.clone();
                    next.apply(&a).unwrap();
                    for _ in 0..1024 {
                        if let Some(z) = next.outcome(Player::First) {
                            return if who == Player::First {
                                z as i8
                            } else {
                                -(z as i8)
                            };
                        }
                        let first = next
                            .legal_actions()
                            .into_iter()
                            .min_by_key(|a| a.bytes())
                            .unwrap();
                        next.apply(&first).unwrap();
                    }
                    panic!("reference did not finish");
                };
                let index = usize::from(trial(legal[1]) > trial(legal[0]));
                let (choice, cost) = p.choose_rollout(&pos, 2, &|| false).unwrap();
                assert_eq!(choice, Some(legal[index]));
                assert!(cost > 0);
            }
            pos.apply(&legal[rng.index(legal.len())]).unwrap();
        }
        assert_eq!(seen, [true; 2]);
        assert_eq!(p.choose_rollout(&pos, 2, &|| false).unwrap(), (None, 0));
    }

    #[test]
    fn exported_mean_and_temperature_leave_the_value_scale_unchanged() {
        let dir = std::env::temp_dir().join(format!("native-export-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let a = dir.join("a");
        let b = dir.join("b");
        let play = dir.join("play");
        for (path, seed) in [(&a, 43), (&b, 91)] {
            let mut policy = Policy::initial(seed, 4, 0.01, [1; 32], Recipe::Inventory).unwrap();
            policy.update(&mut vec![], &mut Stats::default()).unwrap();
            artifact::publish(path, &policy.bytes(ZERO, ZERO)).unwrap();
        }
        assert!(export(&play, &a, Some(&b), 0.).is_err());
        let id = export(&play, &a, Some(&b), 2.).unwrap();
        let (avg, loaded_id) = Policy::load(&play).unwrap();
        let x = Policy::load(&a).unwrap().0;
        let y = Policy::load(&b).unwrap().0;
        assert_eq!(loaded_id, id);
        for (i, w) in avg.weights.iter().enumerate() {
            let mean = (x.weights[i] + y.weights[i]) / 2.;
            if (SIZE..WITH_VALUE).contains(&i) {
                assert_eq!(*w, mean);
            } else {
                assert_eq!(*w, mean / 2.);
            }
        }
        for file in [a, b, play] {
            std::fs::remove_file(file).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn saved_actor_plays_only_legal_moves_through_natural_completion() {
        let dir = std::env::temp_dir().join(format!("native-choose-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("actor");
        segment(
            &path,
            None,
            Training {
                seed: 1212,
                games: 8,
                rate: 0.01,
                updates: 2,
                recipe: Recipe::Local,
            },
            false,
        )
        .unwrap();
        let (actor, _) = Policy::load(&path).unwrap();
        let play = dir.join("portable");
        export(&play, &path, None, 1.).unwrap();
        let (portable, _) = Policy::load(&play).unwrap();
        assert_eq!(actor.weights, portable.weights);
        export(&play, &path, None, 1.).unwrap();
        assert!(export(&play, &path, None, 2.).is_err());
        assert!(segment(
            &dir.join("invalid"),
            Some(&play),
            Training {
                seed: 1212,
                games: 8,
                rate: 0.01,
                updates: 1,
                recipe: Recipe::Local
            },
            false,
        )
        .unwrap_err()
        .contains("play-only"));
        std::fs::remove_file(play).unwrap();
        let mut pos = Start::sample(781).position().unwrap();
        assert!(actor.choose(&pos, 1, 1, &|| true).is_err());
        assert!(actor.choose(&pos, 4097, 1, &|| false).is_err());
        let mut steps = 0;
        while let Some(action) = actor.choose(&pos, steps % 3, 55, &|| false).unwrap() {
            assert!(pos.legal_actions().contains(&action));
            assert_eq!(
                portable.choose(&pos, steps % 3, 55, &|| false).unwrap(),
                Some(action)
            );
            pos.apply(&action).unwrap();
            steps += 1;
            assert!(steps <= 1024);
        }
        assert!(pos.outcome(Player::First).is_some());
        std::fs::remove_file(path.with_added_extension("tape")).unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn inventory_extends_local_rows_for_the_actual_decision_owner() {
        let mut pos = Start::sample(42).position().unwrap();
        let mut observed = [false; 2];
        let mut rng = Random(7);
        while pos.outcome(Player::First).is_none() {
            let actions = pos.legal_actions();
            for &a in &actions {
                let local = row(&pos, a, Recipe::Local);
                let full = row(&pos, a, Recipe::Inventory);
                assert!(full.starts_with(&local));
                let extra = &full[local.len()..];
                match pos.stage() {
                    Stage::Setup(_) => assert!(extra.is_empty()),
                    Stage::Play(g) => {
                        let player = pos.decision_owner();
                        observed[player.index()] = true;
                        assert_eq!(extra.len(), 6);
                        assert!(extra
                            .iter()
                            .all(|&i| (WITH_LOCAL..Recipe::Inventory.format().1).contains(&i)));
                        let coins = g.wallet(player).resources.coins;
                        assert_eq!((extra[0] - WITH_LOCAL) % WALLET, coins.min(7) as usize);
                    }
                }
            }
            pos.apply(&actions[rng.index(actions.len())]).unwrap();
        }
        assert_eq!(observed, [true; 2]);
    }

    #[test]
    fn online_trace_matches_explicit_owner_returns() {
        let mut p = Policy::initial(1, 8, 0.01, ZERO, Recipe::Inventory).unwrap();
        p.update(&mut vec![], &mut Stats::default()).unwrap();
        let mut actual = vec![0.; p.weights.len()];
        let mut history = vec![];
        p.episode(42, &mut actual, &mut history, &mut Stats::default())
            .unwrap();
        let mut pos = Start::sample(42).position().unwrap();
        let mut expected = vec![0.; p.weights.len()];
        let first = f64::from(*history.last().unwrap()) - 1.;
        for bytes in history.chunks_exact(2) {
            let action = u16::from_le_bytes(bytes.try_into().unwrap());
            if action == u16::MAX {
                break;
            }
            let mut actions = pos.legal_actions();
            actions.sort_by_key(|a| a.bytes());
            let rows: Vec<_> = actions.iter().map(|&a| row(&pos, a, p.recipe)).collect();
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
        let mut p = Policy::initial(0, 2, 0.01, ZERO, Recipe::Linear).unwrap();
        let rows = [
            vec![0, 1, 2, 3, 4, 5, 6, 7, 8],
            vec![0, 1, 12, 13, 14, 15, 16, 17, 18],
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
