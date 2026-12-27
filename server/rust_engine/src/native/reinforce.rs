//! On-policy self-play with terminal outcomes, paired returns or search.
//! The signed trace sums each player's own log-probability gradients, not
//! the derivative through the opponent's choice or through the game rules.
use super::artifact::{self, Digest, ZERO};
use super::replay::Start;
use crate::position::{Move, NativePosition, Stage};
use crate::rounds::SetupProfile;
use crate::{features, random::Random, Player, Position};
use std::path::Path;

mod dense;
pub use dense::{SearchStudent, StudentMetrics, ValueTower};

const MAGIC: &[u8; 8] = b"TMPOL001";
const ADVANTAGE: &[u8; 8] = b"TMPOL002";
const LOCAL: &[u8; 8] = b"TMPOL003";
const INVENTORY: &[u8; 8] = b"TMPOL004";
const FACTION: &[u8; 8] = b"TMPOL005";
const PLAY: &[u8; 8] = b"TMPLAY01";
const TAPE: &[u8; 8] = b"TMPGT001";
const PLAN_TAPE: &[u8; 8] = b"TMPGT003";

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
const WITH_INVENTORY: usize = WITH_LOCAL + 26 * 17 * WALLET;
const FACTIONS: usize = crate::setup::Faction::ALL.len();

// Pack the single-argument and binary tags in Move::bytes tightly. This
// leaves room for a faction term per move class without dropping wallet bins.
const CLASS_STARTS: [usize; 27] = {
    let mut starts = [0; 27];
    let mut tag = 0;
    while tag < 26 {
        let width = match tag {
            0 | 2 | 5 | 17 | 18 => 1,
            4 | 10 | 23 | 24 => 2,
            _ => 17,
        };
        starts[tag + 1] = starts[tag] + width;
        tag += 1;
    }
    assert!(WITH_LOCAL + starts[26] * (WALLET + FACTIONS) <= WITH_INVENTORY);
    starts
};

fn faction_offset(tag: usize, arg: usize) -> usize {
    let class = CLASS_STARTS[tag] + arg;
    assert!(class < CLASS_STARTS[tag + 1]);
    WITH_LOCAL + class * (WALLET + FACTIONS)
}
type Row = Vec<usize>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recipe {
    Linear,
    Baseline,
    Local,
    Inventory,
    Faction,
    Dense,
    Entropy,
    SlowDense,
    Board,
    Guided,
    Paired,
    Spatial,
    Ranked,
    Ppo,
    Links,
    Competitive,
    Tempered,
    Barrier,
    Episodic,
    Margin,
}

impl Recipe {
    pub fn is_paired(self) -> bool {
        self.group_size() > 1
    }

    fn group_size(self) -> u32 {
        match self {
            Self::Paired
            | Self::Spatial
            | Self::Ppo
            | Self::Links
            | Self::Competitive
            | Self::Tempered
            | Self::Barrier
            | Self::Episodic
            | Self::Margin => 2,
            Self::Ranked => 4,
            _ => 1,
        }
    }

    fn recognize(bytes: &[u8]) -> Result<Self, String> {
        [
            Self::Linear,
            Self::Baseline,
            Self::Local,
            Self::Inventory,
            Self::Faction,
            Self::Dense,
            Self::Entropy,
            Self::SlowDense,
            Self::Board,
            Self::Guided,
            Self::Paired,
            Self::Spatial,
            Self::Ranked,
            Self::Ppo,
            Self::Links,
            Self::Competitive,
            Self::Tempered,
            Self::Barrier,
            Self::Episodic,
            Self::Margin,
        ]
        .into_iter()
        .find(|r| bytes.starts_with(r.format().0))
        .ok_or_else(|| "unknown actor schema".into())
    }

    fn format(self) -> (&'static [u8; 8], usize) {
        match self {
            Self::Linear => (MAGIC, SIZE),
            Self::Baseline => (ADVANTAGE, WITH_VALUE),
            Self::Local => (LOCAL, WITH_LOCAL),
            Self::Inventory => (INVENTORY, WITH_INVENTORY),
            Self::Faction => (FACTION, WITH_INVENTORY),
            Self::Dense => (b"TMPOL006", dense::SIZE),
            Self::Entropy => (b"TMPOL007", dense::SIZE),
            Self::SlowDense => (b"TMPOL008", dense::SIZE),
            Self::Board => (b"TMPOL009", dense::BOARD_SIZE),
            Self::Guided => (b"TMPOL010", dense::BOARD_SIZE),
            Self::Paired => (b"TMPOL011", dense::BOARD_SIZE),
            Self::Spatial => (b"TMPOL012", dense::SPATIAL_SIZE),
            Self::Ranked => (b"TMPOL013", dense::BOARD_SIZE),
            Self::Ppo => (b"TMPOL014", dense::SPATIAL_SIZE),
            Self::Links => (b"TMPOL015", dense::LINK_SIZE),
            Self::Competitive => (b"TMPOL016", dense::SPATIAL_SIZE),
            Self::Tempered => (b"TMPOL017", dense::SPATIAL_SIZE),
            Self::Barrier => (b"TMPOL018", dense::SPATIAL_SIZE),
            Self::Episodic => (b"TMPOL019", dense::SPATIAL_SIZE),
            Self::Margin => (b"TMPOL020", dense::SPATIAL_SIZE),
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
    fn encode(p: &NativePosition) -> Self {
        let (bits, global) = features::encode_bits(p);
        Self::from_globals(p, &global, Self::building_counts(&bits))
    }

    fn building_counts(bits: &features::BoardBits) -> [f32; 10] {
        std::array::from_fn(|i| bits.count(9 + i) as f32)
    }

    fn from_globals(
        p: &NativePosition,
        global: &[f32; features::GLOBALS],
        counts: [f32; 10],
    ) -> Self {
        let mut f = [0.; VALUE];
        for (i, v) in f[..80].iter_mut().enumerate() {
            *v = f64::from(global[96 + i] - global[176 + i]);
        }
        for i in 0..5 {
            f[80 + i] = f64::from(counts[i] - counts[i + 5]);
        }
        for (v, &j) in f[85..].iter_mut().zip(&[0, 1, 11, 13]) {
            *v = f64::from(global[j]);
        }
        let round = match p.stage() {
            Stage::Setup(_) => 0,
            Stage::Play(g) => usize::from(g.rounds().round()),
        };
        Self { features: f, round }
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
    let mut indices = Vec::with_capacity(32);
    row_indices(
        p,
        p.decision_owner(),
        a.bytes(),
        features::hexes(a),
        recipe,
        None,
        |i| indices.push(i),
    );
    indices
}

fn row_indices(
    p: &NativePosition,
    observer: Player,
    b: [u8; 16],
    targets: [Option<crate::board::Hex>; 2],
    recipe: Recipe,
    planes: Option<&[u64; features::CELLS]>,
    mut push: impl FnMut(usize),
) {
    let tag = usize::from(b[1]);
    let base = tag * STRIDE;
    let (round, home) = match p.stage() {
        Stage::Setup(s) => (0, s.factions()[observer.index()].home()),
        Stage::Play(g) => (g.rounds().round() as usize, g.home(observer)),
    };
    let tile = p.schedule().tiles()[round.saturating_sub(1)] as usize;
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
    for i in [
        base,
        base + 1 + arg,
        base + 18 + usize::from(b[3]),
        base + 50 + usize::from(b[4]),
        base + 54 + amount,
        base + 86 + round,
        base + 93 + tile,
        base + 102 + usize::from(home),
        base + 109 + cell,
    ] {
        push(i);
    }
    if matches!(recipe, Recipe::Local | Recipe::Inventory | Recipe::Faction) {
        let offset = WITH_VALUE + tag * LOCAL_STRIDE;
        push(offset + 17 * round + arg);
        push(offset + 17 * (7 + tile) + arg);
        for (slot, h) in targets.into_iter().enumerate() {
            let Some(h) = h else { continue };
            // Share weights across the six directions. Both target slots
            // observe raw terrain, buildings and relative ownership.
            let base = |j: usize| offset + CONTEXT + (slot * 2 + usize::from(j != 0)) * CELL_KINDS;
            if let Some(bits) = planes {
                // Dense planes start with terrain, then observer-relative buildings.
                for (j, i) in features::neighborhood(h).into_iter().enumerate() {
                    let Some(&planes) = bits.get(i as usize) else {
                        continue;
                    };
                    let mut local = planes & ((1 << CELL_KINDS) - 1);
                    while local != 0 {
                        push(base(j) + local.trailing_zeros() as usize);
                        local &= local - 1;
                    }
                }
            } else {
                for (j, cell) in std::iter::once(h).chain(h.neighbors()).enumerate() {
                    let base = base(j);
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
                        push(base + usize::from(t));
                    }
                    if let Some((o, k)) = building {
                        push(base + 8 + 5 * usize::from(o != observer) + k);
                    }
                }
            }
            push(offset + TARGETS + slot * 7 + usize::from(b[13 + slot]));
        }
    }
    // Interact each move class with the acting player's raw resource counts.
    // All six fields use the same one-hot bins: 0, 1, ..., 6, 7 or more.
    if matches!(recipe, Recipe::Inventory | Recipe::Faction) {
        let offset = if recipe == Recipe::Faction {
            let faction = match p.stage() {
                Stage::Setup(s) => s.factions()[observer.index()],
                Stage::Play(g) => g.faction(observer),
            } as usize;
            assert!((1..=FACTIONS).contains(&faction));
            let start = faction_offset(tag, arg);
            push(start + WALLET + faction - 1);
            start
        } else {
            WITH_LOCAL + (tag * 17 + arg) * WALLET
        };
        if let Stage::Play(g) = p.stage() {
            let r = g.wallet(observer).resources;
            let power = r.power;
            let counts = [
                r.coins,
                r.workers,
                r.priests,
                power.one,
                power.two,
                power.three,
            ];
            for (j, n) in counts.into_iter().enumerate() {
                push(offset + j * BINS + (n as usize).min(BINS - 1));
            }
        }
    }
}

/// A trained actor. Load once and reuse across decisions.
pub struct Policy {
    dense: Option<dense::Network>,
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
    #[cfg(test)]
    pub(super) fn test_policy() -> Self {
        Self::initial(77, 1, 0.01, ZERO, Recipe::Linear).unwrap()
    }

    #[cfg(test)]
    pub(super) fn test_dense() -> Self {
        Self::initial(77, 8, 0.01, ZERO, Recipe::Margin).unwrap()
    }

    #[cfg(test)]
    pub(super) fn test_distinct() -> Self {
        let mut model = Self::test_dense();
        for (i, w) in model.weights[..WITH_VALUE].iter_mut().enumerate() {
            *w = (i % 17) as f64 * 0.01;
        }
        model
    }

    pub(super) fn profile(&self) -> SetupProfile {
        if matches!(
            self.recipe,
            Recipe::Competitive
                | Recipe::Tempered
                | Recipe::Barrier
                | Recipe::Episodic
                | Recipe::Margin
        ) {
            SetupProfile::Competitive
        } else {
            SetupProfile::Base
        }
    }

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
        if !games.is_multiple_of(recipe.group_size()) {
            return Err("self-play requires complete groups of games".into());
        }
        let n = recipe.format().1;
        let mut weights = vec![0.; n];
        let dense = matches!(
            recipe,
            Recipe::Dense
                | Recipe::Entropy
                | Recipe::SlowDense
                | Recipe::Board
                | Recipe::Guided
                | Recipe::Paired
                | Recipe::Spatial
                | Recipe::Ranked
                | Recipe::Ppo
                | Recipe::Links
                | Recipe::Competitive
                | Recipe::Tempered
                | Recipe::Barrier
                | Recipe::Episodic
                | Recipe::Margin
        )
        .then(|| dense::Network::initial(&mut weights, seed));
        Ok(Self {
            dense,
            recipe,
            weights,
            first: vec![0.; n],
            second: vec![0.; n],
            updates: 0,
            seed,
            games,
            rate,
            runtime,
        })
    }

    fn with_board(self, runtime: Digest) -> Result<Self, String> {
        if self.recipe != Recipe::Entropy || self.runtime == ZERO || self.updates == 0 {
            return Err(
                "board expansion requires a trained entropy checkpoint with optimizer state".into(),
            );
        }
        let mut model = Self::initial(self.seed, self.games, self.rate, runtime, Recipe::Board)?;
        model.updates = self.updates;
        model.weights[..dense::SIZE].copy_from_slice(&self.weights);
        model.first[..dense::SIZE].copy_from_slice(&self.first);
        model.second[..dense::SIZE].copy_from_slice(&self.second);
        model.sync()?;
        Ok(model)
    }

    fn logit(&self, x: &Row) -> f64 {
        x.iter().map(|&i| self.weights[i]).sum()
    }

    pub(super) fn evaluate(
        &self,
        p: &NativePosition,
        moves: &[Move],
        zero: bool,
    ) -> Result<crate::search::Evaluation, String> {
        if let Some(net) = &self.dense {
            return net.evaluate(self, p, moves, zero);
        }
        Ok(crate::search::Evaluation {
            logits: self.linear_logits(p, moves),
            value: if zero || self.recipe == Recipe::Linear {
                0.
            } else {
                State::encode(p).predict(&self.weights) as f32
            },
        })
    }

    fn linear_logits(&self, p: &NativePosition, actions: &[Move]) -> Vec<f32> {
        actions
            .iter()
            .map(|&a| self.logit(&row(p, a, self.recipe)) as f32)
            .collect()
    }

    fn probabilities(&self, rows: &[Row]) -> Vec<f64> {
        Self::softmax(rows.iter().map(|x| self.logit(x)).collect())
    }

    fn softmax(mut probs: Vec<f64>) -> Vec<f64> {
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
        if let Some(net) = &self.dense {
            return net.episode(self, seed, grad, tape, stats);
        }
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
                let state = State::encode(&pos);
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
        let mut rng =
            Random(self.seed ^ u64::from(self.updates).wrapping_mul(0xb169_d475_d91a_295f));
        let starts = self.games / self.recipe.group_size();
        if self.recipe == Recipe::Ppo {
            let seeds: Vec<_> = (0..starts).map(|_| rng.next_u64()).collect();
            return self.ppo_batch(&seeds, tape, stats);
        }
        let mut grad = vec![0.; self.weights.len()];
        if (self.recipe == Recipe::Faction || self.dense.is_some()) && starts >= 4 {
            // Fixed shards and reduction order: scheduling cannot change the
            // random starts, tape order or floating-point sums on reproduction.
            let seeds: Vec<_> = (0..starts).map(|_| rng.next_u64()).collect();
            let policy = &*self;
            std::thread::scope(|scope| -> Result<(), String> {
                let workers: Vec<_> = seeds
                    .chunks(seeds.len().div_ceil(4))
                    .map(|chunk| {
                        scope.spawn(move || {
                            let mut partial = vec![0.; policy.weights.len()];
                            let mut log = Vec::new();
                            let mut counts = Stats::default();
                            for &seed in chunk {
                                policy.episode(seed, &mut partial, &mut log, &mut counts)?;
                            }
                            Ok::<_, String>((partial, log, counts))
                        })
                    })
                    .collect();
                for worker in workers {
                    let (partial, log, counts) =
                        worker.join().map_err(|_| "self-play worker failed")??;
                    for (g, delta) in grad.iter_mut().zip(partial) {
                        *g += delta;
                    }
                    tape.extend(log);
                    stats.games += counts.games;
                    stats.draws += counts.draws;
                    stats.decisions += counts.decisions;
                    stats.searches += counts.searches;
                    stats.changes += counts.changes;
                    stats.margin_ties += counts.margin_ties;
                }
                Ok(())
            })?;
        } else {
            for _ in 0..starts {
                self.episode(rng.next_u64(), &mut grad, tape, stats)?;
            }
        }
        self.updates += 1;
        self.adam(grad, f64::from(self.updates))
    }

    fn adam(&mut self, grad: Vec<f64>, t: f64) -> Result<(), String> {
        self.adam_mean(grad, t, 2. * f64::from(self.games))
    }

    fn adam_mean(&mut self, grad: Vec<f64>, t: f64, divisor: f64) -> Result<(), String> {
        let m_corr = 1. - 0.9f64.powf(t);
        let v_corr = 1. - 0.999f64.powf(t);
        let dense_rate = self.rate
            * if self.recipe == Recipe::SlowDense {
                0.02
            } else {
                0.1
            };
        for (i, g) in grad.into_iter().enumerate() {
            let g = g / divisor;
            self.first[i] = 0.9 * self.first[i] + 0.1 * g;
            self.second[i] = 0.999 * self.second[i] + 0.001 * g * g;
            let rate = if i >= WITH_INVENTORY {
                dense_rate
            } else {
                self.rate
            };
            self.weights[i] +=
                rate * (self.first[i] / m_corr) / ((self.second[i] / v_corr).sqrt() + 1e-8);
            if !self.weights[i].is_finite() {
                return Err("nonfinite actor update".into());
            }
        }
        self.sync()
    }

    fn sync(&mut self) -> Result<(), String> {
        if let Some(net) = &mut self.dense {
            net.sync(&self.weights)?;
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

    /// Use the expected frame from a trusted manifest, not the file name.
    pub fn load_pinned(path: &Path, frame: &str) -> Result<Self, String> {
        let (policy, id) = Self::load(path)?;
        if id.map(|x| format!("{x:02x}")).join("") != frame {
            return Err("checkpoint mismatch".into());
        }
        Ok(policy)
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
            // Play exports have no training batch; use a valid placeholder
            // for paired recipes. The zero runtime still forbids resuming.
            let mut actor = Self::initial(0, recipe.group_size(), 1., ZERO, recipe)?;
            for x in &mut actor.weights {
                *x = f64::from_bits(r.long()?);
                if !x.is_finite() {
                    return Err("nonfinite play weight".into());
                }
            }
            r.done()?;
            actor.sync()?;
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
        model.sync()?;
        Ok((model, id))
    }
}

/// Add zero-initialized board inputs without taking an optimizer step.
/// The parent ID identifies the original training state. There is no game tape.
pub fn expand_board(out: &Path, source: &Path) -> Result<Digest, String> {
    let (old, parent) = Policy::load(source)?;
    let model = old.with_board(super::runtime_id()?)?;
    let data = model.bytes(parent, ZERO);
    artifact::publish(out, &data)?;
    if artifact::read(out)? != data {
        return Err("expanded checkpoint mismatch".into());
    }
    Ok(Policy::load(out)?.1)
}

/// Fork a board experiment or change the rate of an existing recipe.
/// Preserve the training position and Adam state.
/// This is an explicit lineage boundary, not a relaxed segment resume.
pub fn branch(out: &Path, source: &Path, recipe: Recipe, rate: f64) -> Result<Digest, String> {
    let (mut model, parent) = Policy::load(source)?;
    if model.runtime == ZERO || model.updates == 0 {
        return Err("branch requires a trained checkpoint with optimizer state".into());
    }
    if !matches!(
        recipe,
        Recipe::Board
            | Recipe::Guided
            | Recipe::Paired
            | Recipe::Spatial
            | Recipe::Ranked
            | Recipe::Ppo
            | Recipe::Links
            | Recipe::Competitive
            | Recipe::Tempered
            | Recipe::Barrier
            | Recipe::Episodic
            | Recipe::Margin
    ) || !rate.is_finite()
        || rate <= 0.
        || model.games % recipe.group_size() != 0
    {
        return Err("invalid branch recipe, rate or game count".into());
    }
    match (model.recipe, recipe) {
        (Recipe::Paired, Recipe::Spatial) | (Recipe::Spatial, Recipe::Links) => {
            let size = recipe.format().1;
            model.weights.resize(size, 0.);
            model.first.resize(size, 0.);
            model.second.resize(size, 0.);
        }
        (Recipe::Board, Recipe::Board | Recipe::Guided | Recipe::Paired) => {}
        (Recipe::Spatial, Recipe::Competitive) => {}
        (
            Recipe::Competitive,
            Recipe::Tempered | Recipe::Barrier | Recipe::Episodic | Recipe::Margin,
        )
        | (
            Recipe::Tempered | Recipe::Barrier | Recipe::Episodic | Recipe::Margin,
            Recipe::Competitive,
        ) => {}
        (Recipe::Paired, Recipe::Ranked) | (Recipe::Ranked, Recipe::Paired) => {}
        // Past this point both Adam bias corrections round to one, so
        // switching between one and two steps needs no new counter.
        (Recipe::Spatial, Recipe::Ppo) | (Recipe::Ppo, Recipe::Spatial)
            if 1. - 0.999f64.powf(f64::from(model.updates)) == 1. => {}
        (old, new) if old == new => {}
        _ => return Err("invalid training objective or spatial expansion source".into()),
    }
    model.recipe = recipe;
    model.rate = rate;
    model.runtime = super::runtime_id()?;
    let data = model.bytes(parent, ZERO);
    artifact::publish(out, &data)?;
    if artifact::read(out)? != data {
        return Err("branch differs from intended training state".into());
    }
    Ok(Policy::load(out)?.1)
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
    if a.dense.is_some() && other.is_some() {
        return Err("cannot average nonlinear actors".into());
    }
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
    // Training objectives differ, but these play weights use exactly the
    // existing board layout. Keep them usable by the frozen evaluator.
    let schema = match a.recipe {
        Recipe::Guided | Recipe::Paired | Recipe::Ranked => Recipe::Board,
        Recipe::Ppo => Recipe::Spatial,
        Recipe::Tempered | Recipe::Barrier | Recipe::Episodic | Recipe::Margin => {
            Recipe::Competitive
        }
        other => other,
    };
    let mut data = schema.format().0.to_vec();
    data.extend(first);
    data.extend(second);
    data.extend(temperature.to_le_bytes());
    for (i, mut x) in a.weights.into_iter().enumerate() {
        // Scale only the linear move score and one side of the learned
        // move dot product. Keep the shared trunk and value head intact.
        if (i < WITH_INVENTORY && !(SIZE..WITH_VALUE).contains(&i))
            || dense::MOVE_EMBEDDINGS.contains(&i)
            || i >= dense::BOARD_SIZE
        {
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
    pub searches: u64,
    pub changes: u64,
    pub margin_ties: u64,
    pub replayed: u64,
    pub clipped: u64,
    pub replay_kl: f64,
}

/// Each segment can be regenerated bit for bit from its parent. The compact
/// tape records indices in sorted native moves (v1) or exact payment plans (v3)
/// followed by terminal keys/WDL. Never replay plan indices as raw moves.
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
    let data = artifact::framed(
        if model.dense.is_some() {
            PLAN_TAPE
        } else {
            TAPE
        },
        tape,
    );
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
    fn spatial_fork_keeps_the_parent_policy_until_the_first_update() {
        check_expansion(Recipe::Paired, Recipe::Spatial);
        check_expansion(Recipe::Spatial, Recipe::Links);
    }

    fn check_expansion(source: Recipe, target: Recipe) {
        let dir = std::env::temp_dir().join(format!("native-spatial-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let src = dir.join("paired");
        let dest = dir.join("expanded");
        let mut actor = Policy::initial(34, 4, 0.0025, [1; 32], source).unwrap();
        actor.update(&mut vec![], &mut Stats::default()).unwrap();
        artifact::publish(&src, &actor.bytes(ZERO, ZERO)).unwrap();
        branch(&dest, &src, target, actor.rate).unwrap();
        let (mut expanded, _) = Policy::load(&dest).unwrap();
        assert_eq!(expanded.recipe, target);
        let play = dir.join("actor.play");
        export(&play, &dest, None, 1.).unwrap();
        let portable = Policy::load(&play).unwrap().0;
        assert_eq!(portable.weights, expanded.weights);
        assert!(branch(&dir.join("invalid"), &play, Recipe::Spatial, actor.rate).is_err());
        std::fs::remove_file(play).unwrap();
        assert_eq!(expanded.updates, actor.updates);
        for (x, y) in [
            (&actor.weights, &expanded.weights),
            (&actor.first, &expanded.first),
            (&actor.second, &expanded.second),
        ] {
            assert_eq!(&y[..x.len()], x);
            assert!(y[x.len()..].iter().all(|v| *v == 0.));
        }
        let mut p = Start::sample(11).position().unwrap();
        let mut rng = Random(42);
        for _ in 0..1024 {
            if p.outcome(Player::First).is_some() {
                break;
            }
            let moves = p.legal_actions();
            let a = actor.evaluate(&p, &moves, false).unwrap();
            let b = expanded.evaluate(&p, &moves, false).unwrap();
            assert_eq!(a.logits, b.logits);
            assert_eq!(a.value, b.value);
            p.apply(&moves[rng.index(moves.len())]).unwrap();
        }
        assert!(p.outcome(Player::First).is_some());
        let mut stats = Stats::default();
        expanded.update(&mut vec![], &mut stats).unwrap();
        assert_eq!(stats.games, 4);
        assert!(expanded.weights[source.format().1..]
            .iter()
            .any(|x| *x != 0.));
        assert!(branch(&dir.join("bad"), &dest, Recipe::Paired, actor.rate).is_err());
        std::fs::remove_file(src).unwrap();
        std::fs::remove_file(dest).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn board_temperature_scales_every_logit_but_not_leaf_values() {
        let dir = std::env::temp_dir().join(format!("native-prior-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let src = dir.join("board");
        let dest = dir.join("actor");
        let mut actor = Policy::initial(34, 4, 0.01, [1; 32], Recipe::Board).unwrap();
        actor.update(&mut vec![], &mut Stats::default()).unwrap();
        artifact::publish(&src, &actor.bytes(ZERO, ZERO)).unwrap();
        assert!(export(&dest, &src, Some(&src), 1.).is_err());
        export(&dest, &src, None, 2.).unwrap();
        let tempered = Policy::load(&dest).unwrap().0;
        let mut p = Start::sample(11).position().unwrap();
        let mut nonzero = false;
        for _ in 0..32 {
            let moves = p.legal_actions();
            let a = actor.evaluate(&p, &moves, false).unwrap();
            let b = tempered.evaluate(&p, &moves, false).unwrap();
            assert_eq!(a.value, b.value);
            assert_eq!(a.logits.len(), b.logits.len());
            for (x, y) in a.logits.iter().zip(b.logits) {
                nonzero |= *x != 0.;
                assert_eq!(*x, 2. * y);
            }
            p.apply(&moves[0]).unwrap();
        }
        assert!(nonzero);
        for file in [src, dest] {
            std::fs::remove_file(file).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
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
    fn same_terrain_factions_can_learn_opposite_upgrade_preferences() {
        use crate::{
            board::Hex,
            economy::Building,
            game::{Action, ConstructionAction},
            setup::Faction,
        };
        let mut p = Policy::initial(0, 4, 0.01, ZERO, Recipe::Faction).unwrap();
        assert_eq!(p.weights.len(), Recipe::Inventory.format().1);
        let actions = [Building::Temple, Building::Stronghold].map(|building| {
            Move::Play(Action::Construction(ConstructionAction::Upgrade {
                at: Hex(0, 0),
                building,
            }))
        });
        // Counterfactual feature probe, not a game: hold every field but
        // faction fixed. A gradient step for one must not tie the other.
        let positions = [Faction::Swarmlings, Faction::Mermaids]
            .map(|f| NativePosition::sample([f, Faction::Witches], 42).unwrap());
        let mut grad = vec![0.; p.weights.len()];
        for (choice, pos) in positions.iter().enumerate() {
            let rows = actions.map(|a| row(pos, a, p.recipe));
            score_gradient(&mut grad, &rows, &p.probabilities(&rows), choice, 1.);
        }
        p.weights = grad;
        for (choice, pos) in positions.iter().enumerate() {
            let logits = p.evaluate(pos, &actions, true).unwrap().logits;
            assert!(logits[choice] > logits[1 - choice]);
        }
    }

    #[test]
    fn faction_rows_keep_resource_bins_and_follow_the_owner() {
        for seed in 0..8 {
            let start = Start::sample(seed);
            let mut pos = start.position().unwrap();
            let mut rng = Random(seed);
            while pos.outcome(Player::First).is_none() {
                let owner = pos.decision_owner();
                let faction = start.factions[owner.index()] as usize;
                let actions = pos.legal_actions();
                for &a in &actions {
                    let old = row(&pos, a, Recipe::Inventory);
                    let new = row(&pos, a, Recipe::Faction);
                    let n = old.iter().take_while(|&&i| i < WITH_LOCAL).count();
                    assert_eq!(&new[..n], &old[..n]);
                    let b = a.bytes();
                    let base = faction_offset(b[1] as usize, b[2].min(16) as usize);
                    assert_eq!(new[n], base + WALLET + faction - 1);
                    assert!(old[n..]
                        .iter()
                        .map(|&i| (i - WITH_LOCAL) % WALLET)
                        .eq(new[n + 1..].iter().map(|&i| i - base)));
                }
                pos.apply(&actions[rng.index(actions.len())]).unwrap();
            }
        }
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
            let state = State::encode(&pos);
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
