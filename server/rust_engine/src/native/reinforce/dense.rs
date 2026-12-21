//! A shared nonlinear residual on top of the faction policy and value.
//! One state pass per decision, not per legal action. At the end of a
//! game, backpropagate its actual result through all decisions at once.
use super::*;
use crate::native::payments;
use crate::search::Evaluation;
mod links;

#[cfg(any(target_os = "macos", all(target_os = "linux", feature = "openblas")))]
use crate::network::accelerate::gemm;

#[cfg(not(any(target_os = "macos", all(target_os = "linux", feature = "openblas"))))]
fn gemm(
    (a, at): (&[f32], bool),
    (b, bt): (&[f32], bool),
    [m, n, k]: [usize; 3],
    y: &mut [f32],
    beta: f32,
) {
    for r in 0..m {
        for c in 0..n {
            let v = &mut y[r * n + c];
            *v *= beta;
            for i in 0..k {
                *v += a[if at { i * m + r } else { r * k + i }]
                    * b[if bt { c * k + i } else { i * n + c }];
            }
        }
    }
}

// Constant, globals, ten observer-relative building counts, current tile.
const INPUT: usize = 1 + features::GLOBALS + 10 + 9;
const WIDTH: usize = 256;
const EMBED: usize = 64;
const HEAD: usize = EMBED + 1;
const SECOND: usize = INPUT * WIDTH;
const OUTPUT: usize = SECOND + WIDTH * WIDTH;
const TABLE: usize = OUTPUT + WIDTH * HEAD;
// Move class, secondary/flag fields, amount and first map location.
const CLASSES: usize = CLASS_STARTS[26];
const KEYS: usize = CLASSES + 32 + 4 + 32 + features::CELLS;
pub(super) const SIZE: usize = WITH_INVENTORY + TABLE + KEYS * EMBED;
const BOARD_START: usize = SIZE - WITH_INVENTORY;
pub(super) const MOVE_EMBEDDINGS: std::ops::Range<usize> = WITH_INVENTORY + TABLE..SIZE;
const BOARD_WIDTH: usize = WIDTH / 2;
pub(super) const BOARD_SIZE: usize = SIZE + (features::PLANES - 1) * features::CELLS * BOARD_WIDTH;
const CONTEXT_ROWS: usize = (features::PLANES - 1) * features::CELLS;
pub(super) const SPATIAL_SIZE: usize = BOARD_SIZE + 8 * CONTEXT_ROWS * EMBED;
pub(super) const LINK_SIZE: usize = SPATIAL_SIZE + links::ROWS * EMBED;
pub(super) struct Network(Vec<f32>);

fn move_class(b: &[u8; 16]) -> usize {
    CLASS_STARTS[usize::from(b[1])] + usize::from(b[2].min(16))
}

fn keys(a: Move) -> impl Iterator<Item = usize> {
    let b = a.bytes();
    let tag = usize::from(b[1]);
    let class = move_class(&b);
    let amount = matches!(tag, 2 | 3)
        .then(|| CLASSES + 36 + u32::from_le_bytes(b[5..9].try_into().unwrap()).min(31) as usize);
    let cell = features::hexes(a)[0]
        .and_then(features::index)
        .map(|i| CLASSES + 68 + i);
    [
        Some(class),
        Some(CLASSES + usize::from(b[3])),
        Some(CLASSES + 32 + usize::from(b[4])),
        amount,
        cell,
    ]
    .into_iter()
    .flatten()
}

#[derive(Default)]
struct Activations {
    inputs: Vec<f32>,
    first: Vec<f32>,
    second: Vec<f32>,
    heads: Vec<f32>,
    board: Vec<Board>,
}

// Plane zero is the fixed board mask. All other planes are binary, so
// a sum of the active rows is the exact sparse matrix product.
struct Board {
    offsets: Vec<usize>,
    scale: f32,
    planes: Option<Box<[u64; features::CELLS]>>,
    links: Option<Box<links::Links>>,
}

impl Board {
    fn encode(spatial: &[f32], local: bool) -> Self {
        let offsets: Vec<_> = spatial[features::CELLS..]
            .iter()
            .enumerate()
            .filter(|(_, x)| **x != 0.)
            .map(|(i, _)| i * BOARD_WIDTH)
            .collect();
        let scale = (offsets.len().max(1) as f32).sqrt().recip();
        let planes = local.then(|| {
            const { assert!(features::PLANES - 1 <= 64) };
            let mut bits = Box::new([0u64; features::CELLS]);
            for &offset in &offsets {
                let index = offset / BOARD_WIDTH;
                bits[index % features::CELLS] |= 1 << (index / features::CELLS);
            }
            bits
        });
        Self {
            offsets,
            scale,
            planes,
            links: None,
        }
    }

    fn add_to(&self, w: &[f32], y: &mut [f32]) {
        let mut projection = [0.; BOARD_WIDTH];
        for &i in &self.offsets {
            for (dst, x) in projection.iter_mut().zip(&w[i..i + BOARD_WIDTH]) {
                *dst += x;
            }
        }
        for (v, x) in y.iter_mut().zip(projection) {
            *v += self.scale * x;
        }
    }

    fn accumulate(&self, da: &[f32], grad: &mut [f64]) {
        let scaled: [f64; BOARD_WIDTH] = std::array::from_fn(|j| f64::from(self.scale * da[j]));
        for &i in &self.offsets {
            for (dst, x) in grad[i..i + BOARD_WIDTH].iter_mut().zip(&scaled) {
                *dst += x;
            }
        }
    }
}

// A separate embedding for the target, each axial direction around it,
// and the optional second target. Never renumber directions at map edges.
#[derive(Default)]
struct Neighborhood {
    offsets: Vec<usize>,
    scale: f32,
}

impl Neighborhood {
    fn gather(board: Option<&Board>, action: Move) -> Self {
        let Some(planes) = board.and_then(|b| b.planes.as_deref()) else {
            return Self::default();
        };
        let mut offsets = Vec::new();
        let mut push = |slot: usize, h| {
            let Some(cell) = features::index(h) else {
                return;
            };
            let mut bits = planes[cell];
            while bits != 0 {
                let plane = bits.trailing_zeros() as usize;
                let index = slot * CONTEXT_ROWS + plane * features::CELLS + cell;
                offsets.push(BOARD_SIZE + index * EMBED);
                bits &= bits - 1;
            }
        };
        let [first, second] = features::hexes(action);
        if let Some(h) = first {
            push(0, h);
            for (dir, neighbor) in h.neighbors().enumerate() {
                push(dir + 1, neighbor);
            }
        }
        if let Some(h) = second {
            push(7, h);
        }
        let scale = (offsets.len().max(1) as f32).sqrt().recip();
        // Keep the original normalization: zero-initialized link embeddings
        // must not change any logit when branching from a spatial actor.
        if let (Some(h), Some(links)) = (first, board.and_then(|b| b.links.as_deref())) {
            links.gather(h, planes, &mut offsets);
        }
        Self { offsets, scale }
    }
}

fn forward<'a>(
    x: &[f32],
    w: &[f32],
    buf: &'a mut Vec<f32>,
    n: usize,
    board: Option<(&Board, &[f32])>,
) -> &'a [f32] {
    let start = buf.len();
    buf.resize(start + n, 0.);
    let y = &mut buf[start..];
    gemm((x, false), (w, false), [1, n, x.len()], y, 0.);
    if let Some((features, weights)) = board {
        features.add_to(weights, y);
    }
    if n == WIDTH {
        for v in y {
            *v = v.tanh();
        }
    }
    &buf[start..]
}

fn backward(
    x: &[f32],
    w: &[f32],
    dy: &[f32],
    dw: &mut [f32],
    m: usize,
    propagate: bool,
) -> Vec<f32> {
    let k = x.len() / m;
    let n = dy.len() / m;
    gemm((x, true), (dy, false), [k, n, m], dw, 1.);
    if !propagate {
        return vec![];
    }
    let mut dx = vec![0.; x.len()];
    gemm((dy, false), (w, true), [m, k, n], &mut dx, 0.);
    for (d, &a) in dx.iter_mut().zip(x) {
        *d *= 1. - a * a;
    }
    dx
}

impl Network {
    pub(super) fn initial(weights: &mut [f64], seed: u64) -> Self {
        let w = &mut weights[WITH_INVENTORY..];
        let mut rng = Random(seed ^ 0x6465_6e73_652d_746d);
        // Zero output projection starts with uniform play and neutral value.
        for (range, scale) in [
            (0..SECOND, (6. / (INPUT + WIDTH) as f64).sqrt()),
            (SECOND..OUTPUT, (3. / WIDTH as f64).sqrt()),
            (TABLE..BOARD_START, (3. / EMBED as f64).sqrt()),
        ] {
            for x in &mut w[range] {
                *x = (2. * rng.unit() - 1.) * scale;
            }
        }
        Self(w.iter().map(|&v| v as f32).collect())
    }

    pub(super) fn sync(&mut self, weights: &[f64]) -> Result<(), String> {
        for (v, &x) in self.0.iter_mut().zip(&weights[WITH_INVENTORY..]) {
            *v = x as f32;
            if !v.is_finite() {
                return Err("nonfinite dense weight".into());
            }
        }
        Ok(())
    }

    fn state(&self, p: &NativePosition, buf: &mut Activations) -> Result<State, String> {
        let x = features::encode(p, &[])?;
        let counts = State::building_counts(&x);
        let state = State::from_features(p, &x, counts);
        let turn = buf.inputs.len() / INPUT;
        buf.inputs.push(1.);
        buf.inputs.extend(x.global);
        buf.inputs.extend(counts.map(|count| count / 4.));
        let tile = p.schedule().tiles()[state.round.saturating_sub(1)] as usize;
        buf.inputs.extend((0..9).map(|i| f32::from(i == tile)));
        if self.0.len() > BOARD_START {
            let mut board =
                Board::encode(&x.spatial, self.0.len() >= SPATIAL_SIZE - WITH_INVENTORY);
            if self.0.len() == LINK_SIZE - WITH_INVENTORY {
                board.links = Some(Box::new(links::Links::encode(p)));
            }
            buf.board.push(board);
        }
        self.activate(buf, turn);
        Ok(state)
    }

    fn activate(&self, buf: &mut Activations, turn: usize) {
        let board = buf.board.get(turn).map(|b| (b, &self.0[BOARD_START..]));
        let a = forward(
            &buf.inputs[turn * INPUT..(turn + 1) * INPUT],
            &self.0[..SECOND],
            &mut buf.first,
            WIDTH,
            board,
        );
        let b = forward(a, &self.0[SECOND..OUTPUT], &mut buf.second, WIDTH, None);
        forward(b, &self.0[OUTPUT..TABLE], &mut buf.heads, HEAD, None);
    }

    fn embedding(&self, a: Move, local: &Neighborhood) -> [f32; EMBED] {
        let mut e = [0.; EMBED];
        for k in keys(a) {
            let i = TABLE + k * EMBED;
            for (d, &x) in e.iter_mut().zip(&self.0[i..i + EMBED]) {
                *d += x;
            }
        }
        for &offset in &local.offsets {
            let i = offset - WITH_INVENTORY;
            for (d, &x) in e.iter_mut().zip(&self.0[i..i + EMBED]) {
                *d += local.scale * x;
            }
        }
        e
    }

    fn scores(&self, model: &Policy, rows: &[Row], moves: &[Move], buf: &Activations) -> Vec<f64> {
        let turn = buf.heads.len() / HEAD - 1;
        let head = &buf.heads[turn * HEAD..];
        rows.iter()
            .zip(moves)
            .map(|(r, &a)| {
                let e = self.embedding(a, &Neighborhood::gather(buf.board.get(turn), a));
                let dot = e.iter().zip(head).map(|(x, h)| x * h).sum::<f32>();
                model.logit(r) + f64::from(dot)
            })
            .collect()
    }

    pub(super) fn evaluate(
        &self,
        model: &Policy,
        p: &NativePosition,
        moves: &[Move],
        zero: bool,
    ) -> Result<Evaluation, String> {
        let mut buf = Activations::default();
        let state = self.state(p, &mut buf)?;
        let rows: Vec<_> = moves.iter().map(|&a| row(p, a, Recipe::Faction)).collect();
        let logits = self
            .scores(model, &rows, moves, &buf)
            .into_iter()
            .map(|x| x as f32)
            .collect();
        Ok(Evaluation {
            logits,
            value: if zero {
                0.
            } else {
                value(model, &state, &buf.heads) as f32
            },
        })
    }
}

fn value(p: &Policy, state: &State, head: &[f32]) -> f64 {
    (state.active().map(|(i, x)| p.weights[i] * x).sum::<f64>() + f64::from(head[EMBED])).tanh()
}

struct Decision {
    state: State,
    owner: Player,
    moves: Vec<Move>,
    rows: Vec<Row>,
    probs: Vec<f64>,
    chosen: usize,
    ratio: f64,
    visits: Option<Vec<f64>>,
}

const SEARCH_VISITS: u32 = 128;

fn teacher(
    p: &NativePosition,
    policy: &Policy,
    plans: &[payments::Plan],
    seed: u64,
) -> Result<Vec<f64>, String> {
    let root = policy.search_plans(p, SEARCH_VISITS, seed, &|| false)?;
    if !root.choices.iter().map(|c| &c.action).eq(plans.iter())
        || root.choices.iter().map(|c| c.visits).sum::<u32>() != SEARCH_VISITS
    {
        return Err("teacher action order or visit count differs".into());
    }
    Ok(root
        .choices
        .iter()
        .map(|c| f64::from(c.visits) / f64::from(SEARCH_VISITS))
        .collect())
}

struct Played {
    buf: Activations,
    history: Vec<Decision>,
    result: f64,
    margin: i64,
}

// Training only. Both seats get independent, persistent biases. Two
// Cauchy(0, 1/2) draws differ by one logit in median absolute magnitude.
struct GameBias([[f64; CLASSES]; 2]);

impl GameBias {
    fn sample(seed: u64) -> Self {
        let mut rng = Random(seed ^ 0x23ae_4417_fadc_929b);
        Self(std::array::from_fn(|_| {
            std::array::from_fn(|_| 0.5 * (std::f64::consts::PI * (rng.unit() - 0.5)).tan())
        }))
    }

    fn add(&self, owner: Player, moves: &[Move], logits: &mut [f64]) {
        for (a, logit) in moves.iter().zip(logits) {
            *logit += self.0[owner.index()][move_class(&a.bytes())];
        }
    }
}

impl Recipe {
    fn training_temperature(self) -> f64 {
        if self == Self::Tempered {
            1.5
        } else {
            1.
        }
    }

    fn training_probs(self, moves: &[Move], mut logits: Vec<f64>) -> Vec<f64> {
        for (logit, split) in logits.iter_mut().zip(payments::log_multiplicity(moves)) {
            *logit = *logit / self.training_temperature() - f64::from(split);
        }
        Policy::softmax(logits)
    }
}

impl Decision {
    fn derivative(&self, advantage: f64, recipe: Recipe, regularization: f64) -> Vec<f64> {
        if let Some(visits) = &self.visits {
            // The played action was sampled from the teacher, not the raw
            // policy. Distill the entire visit distribution at this root.
            visits
                .iter()
                .zip(&self.probs)
                .map(|(target, p)| target - p)
                .collect()
        } else if recipe == Recipe::Barrier {
            barrier_derivative(&self.probs, self.chosen, advantage, regularization)
        } else {
            policy_derivative(
                &self.probs,
                self.chosen,
                clipped_return(advantage, self.ratio),
                regularization,
            )
        }
    }
}

// Gradient of advantage * log pi(chosen) + weight * mean_legal(log pi).
// Direct logit derivative stays finite even when a probability rounds to zero.
fn barrier_derivative(probs: &[f64], choice: usize, advantage: f64, weight: f64) -> Vec<f64> {
    let uniform = 1. / probs.len() as f64;
    probs
        .iter()
        .enumerate()
        .map(|(i, &p)| advantage * (f64::from(i == choice) - p) + weight * (uniform - p))
        .collect()
}

// Derivative of min(r*A, clamp(r,0.8,1.2)*A) with respect to log pi(a).
// A corrective move back toward the sampled policy must not be clipped.
fn clipped_return(advantage: f64, ratio: f64) -> f64 {
    if (advantage > 0. && ratio > 1.2) || (advantage < 0. && ratio < 0.8) {
        0.
    } else {
        advantage * ratio
    }
}

fn policy_derivative(probs: &[f64], choice: usize, advantage: f64, entropy: f64) -> Vec<f64> {
    let mean_log = if entropy == 0. {
        0.
    } else {
        probs.iter().filter(|&&p| p > 0.).map(|p| p * p.ln()).sum()
    };
    probs
        .iter()
        .enumerate()
        .map(|(j, &p)| {
            let bonus = if entropy > 0. && p > 0. {
                entropy * p * (mean_log - p.ln())
            } else {
                0.
            };
            advantage * (f64::from(j == choice) - p) + bonus
        })
        .collect()
}

fn pair_return(recipe: Recipe, a: i64, b: i64) -> f64 {
    if recipe == Recipe::Margin {
        // Match the RMS of the sign returns on the 716800 parent samples:
        // sum of squared margin differences / number of non-ties.
        (a - b) as f64 / (1_391_001_f64 / 7_701.).sqrt()
    } else {
        f64::from(a.cmp(&b) as i8)
    }
}

// Average each game's signed comparison with every other game on its
// setup. Count ties once per unordered pair, including in the denominator.
fn ranked_returns(margins: [i64; 4]) -> ([f64; 4], u64) {
    let mut scores = [0i32; 4];
    let mut ties = 0;
    for i in 0..4 {
        for j in 0..i {
            let sign = margins[i].cmp(&margins[j]) as i32;
            scores[i] += sign;
            scores[j] -= sign;
            ties += u64::from(sign == 0);
        }
    }
    (scores.map(|x| f64::from(x) / 3.), ties)
}

impl Network {
    fn gradients(
        &self,
        policy: &Policy,
        buf: &Activations,
        history: &[Decision],
        result: f64,
        preference: Option<f64>,
        grad: &mut [f64],
    ) {
        let mut dh = vec![0.; buf.heads.len()];
        let mut dw = vec![0.; BOARD_START];
        let regularization = if policy.recipe.is_paired()
            || matches!(
                policy.recipe,
                Recipe::Entropy | Recipe::Board | Recipe::Guided
            ) {
            0.01
        } else {
            0.
        };
        for (turn, ((step, h), delta)) in history
            .iter()
            .zip(buf.heads.chunks_exact(HEAD))
            .zip(dh.chunks_exact_mut(HEAD))
            .enumerate()
        {
            let target = if step.owner == Player::First {
                result
            } else {
                -result
            };
            let advantage = target - value(policy, &step.state, h);
            for (i, x) in step.state.active() {
                grad[i] += advantage * x;
            }
            delta[EMBED] = advantage as f32;
            let actor_return =
                preference.map_or(
                    advantage,
                    |r| if step.owner == Player::First { r } else { -r },
                );
            let ds = step.derivative(actor_return, policy.recipe, regularization);
            for ((&a, r), d) in step.moves.iter().zip(&step.rows).zip(ds) {
                // Both the log probability and regularizer use the sampled softmax.
                let d = d / policy.recipe.training_temperature();
                if d == 0. {
                    continue;
                }
                for &i in r {
                    grad[i] += d;
                }
                let local = Neighborhood::gather(buf.board.get(turn), a);
                let e = self.embedding(a, &local);
                for &offset in &local.offsets {
                    for (dst, x) in grad[offset..offset + EMBED].iter_mut().zip(h) {
                        *dst += d * f64::from(local.scale * x);
                    }
                }
                for (v, x) in delta.iter_mut().zip(e) {
                    *v += d as f32 * x;
                }
                for k in keys(a) {
                    let i = TABLE + k * EMBED;
                    for (v, &x) in dw[i..i + EMBED].iter_mut().zip(h) {
                        *v += d as f32 * x;
                    }
                }
            }
        }
        let m = history.len();
        let db = backward(
            &buf.second,
            &self.0[OUTPUT..TABLE],
            &dh,
            &mut dw[OUTPUT..TABLE],
            m,
            true,
        );
        let da = backward(
            &buf.first,
            &self.0[SECOND..OUTPUT],
            &db,
            &mut dw[SECOND..OUTPUT],
            m,
            true,
        );
        for (board, delta) in buf.board.iter().zip(da.chunks_exact(WIDTH)) {
            board.accumulate(delta, &mut grad[SIZE..]);
        }
        backward(
            &buf.inputs,
            &self.0[..SECOND],
            &da,
            &mut dw[..SECOND],
            m,
            false,
        );
        for (g, d) in grad[WITH_INVENTORY..].iter_mut().zip(dw) {
            *g += f64::from(d);
        }
    }

    pub(super) fn episode(
        &self,
        policy: &Policy,
        seed: u64,
        grad: &mut [f64],
        tape: &mut Vec<u8>,
        stats: &mut Stats,
    ) -> Result<(), String> {
        let start = Start::sample_for(seed, policy.profile());
        let a = self.play(policy, start, tape, stats)?;
        if policy.recipe == Recipe::Ranked {
            let mut replay = |mask| {
                let mut other = start;
                other.seed ^= mask;
                self.play(policy, other, tape, stats)
            };
            let games = [
                a,
                replay(0xa776_f009_4124_1cd3)?,
                replay(0x1f83_d9ab_fb41_bd6b)?,
                replay(0x5be0_cd19_137e_2179)?,
            ];
            let (scores, ties) = ranked_returns(games.each_ref().map(|g| g.margin));
            stats.margin_ties += ties;
            for (g, score) in games.iter().zip(scores) {
                self.gradients(policy, &g.buf, &g.history, g.result, Some(score), grad);
            }
        } else if policy.recipe.is_paired() {
            for (g, score) in self.pair(policy, start, a, tape, stats)? {
                self.gradients(policy, &g.buf, &g.history, g.result, Some(score), grad);
            }
        } else {
            self.gradients(policy, &a.buf, &a.history, a.result, None, grad);
        }
        Ok(())
    }

    fn pair(
        &self,
        policy: &Policy,
        mut start: Start,
        a: Played,
        tape: &mut Vec<u8>,
        stats: &mut Stats,
    ) -> Result<[(Played, f64); 2], String> {
        // Same draw, independently sampled decisions. Compare only the
        // two official final VP margins, never an absolute faction target.
        start.seed ^= 0xa776_f009_4124_1cd3;
        let b = self.play(policy, start, tape, stats)?;
        let preference = pair_return(policy.recipe, a.margin, b.margin);
        stats.margin_ties += u64::from(preference == 0.);
        Ok([(a, preference), (b, -preference)])
    }

    fn play(
        &self,
        policy: &Policy,
        start: Start,
        tape: &mut Vec<u8>,
        stats: &mut Stats,
    ) -> Result<Played, String> {
        let mut pos = start.position()?;
        let mut rng = Random(start.seed);
        let mut search_rng = Random(start.seed ^ 0x98af_8b61_e9dc_0c3a);
        let bias = (policy.recipe == Recipe::Episodic).then(|| GameBias::sample(start.seed));
        let mut buf = Activations::default();
        let mut history = Vec::new();
        for ply in 0..=1024 {
            if let Some(result) = pos.outcome(Player::First) {
                let z = result as i8;
                if pos.outcome(Player::Second).map(|x| x as i8) != Some(-z) {
                    return Err("noncomplementary terminal result".into());
                }
                let Stage::Play(g) = pos.stage() else {
                    return Err("terminal during setup".into());
                };
                let scores = g.scores().ok_or("terminal without scores")?;
                let margin = scores[0].total_vp - scores[1].total_vp;
                if margin.signum() != i64::from(z) {
                    return Err("score margin disagrees with game result".into());
                }
                tape.extend(u16::MAX.to_le_bytes());
                tape.extend(pos.key());
                tape.push((z + 1) as u8);
                stats.games += 1;
                stats.draws += u64::from(z == 0);
                stats.decisions += ply;
                return Ok(Played {
                    buf,
                    history,
                    result: f64::from(z),
                    margin,
                });
            }
            let plans = payments::ordered(&pos);
            let moves: Vec<_> = plans.iter().map(|p| p.action).collect();
            if moves.is_empty() || moves.len() > usize::from(u16::MAX) {
                return Err("invalid policy action count".into());
            }
            let rows: Vec<_> = moves
                .iter()
                .map(|&a| row(&pos, a, Recipe::Faction))
                .collect();
            let state = self.state(&pos, &mut buf)?;
            let owner = pos.decision_owner();
            let mut logits = self.scores(policy, &rows, &moves, &buf);
            if let Some(bias) = &bias {
                bias.add(owner, &moves, &mut logits);
            }
            // The bias is independent of the weights. Store the conditional
            // softmax for the gradient, not the unperturbed evaluation policy.
            let probs = policy.recipe.training_probs(&moves, logits);
            let visits = if policy.recipe == Recipe::Guided
                && moves.len() > 1
                && search_rng.index(16) == 0
            {
                let improved = teacher(&pos, policy, &plans, search_rng.next_u64())?;
                let top = |p: &[f64]| {
                    p.iter()
                        .enumerate()
                        .max_by(|a, b| a.1.total_cmp(b.1))
                        .unwrap()
                        .0
                };
                stats.searches += 1;
                stats.changes += u64::from(top(&improved) != top(&probs));
                Some(improved)
            } else {
                None
            };
            let sampling = visits.as_ref().unwrap_or(&probs);
            let mut draw = rng.unit();
            let chosen = sampling
                .iter()
                .position(|&p| {
                    draw -= p;
                    draw < 0.
                })
                .unwrap_or(sampling.len() - 1);
            if !(sampling[chosen] > 0. && sampling[chosen].is_finite()) {
                return Err("invalid policy sample".into());
            }
            tape.extend((chosen as u16).to_le_bytes());
            plans[chosen].apply(&mut pos)?;
            history.push(Decision {
                state,
                owner,
                moves,
                rows,
                probs,
                chosen,
                ratio: 1.,
                visits,
            });
        }
        Err("self-play exceeded natural completion limit".into())
    }
}

impl Played {
    // Reuse the encoded position, legal action order and chosen index, but
    // recompute *all* activations and probabilities after the first step.
    fn refresh(&mut self, net: &Network, policy: &Policy, stats: &mut Stats) -> Result<(), String> {
        let buf = &mut self.buf;
        buf.first.clear();
        buf.second.clear();
        buf.heads.clear();
        for (turn, d) in self.history.iter_mut().enumerate() {
            net.activate(buf, turn);
            let now = policy
                .recipe
                .training_probs(&d.moves, net.scores(policy, &d.rows, &d.moves, buf));
            let ratio = now[d.chosen] / d.probs[d.chosen];
            if !ratio.is_finite() || ratio <= 0. {
                return Err("invalid replay ratio".into());
            }
            if d.moves.len() > 1 {
                stats.replayed += 1;
                stats.clipped += u64::from(!(0.8..=1.2).contains(&ratio));
                stats.replay_kl += ratio - 1. - ratio.ln();
            }
            d.probs = now;
            d.ratio = ratio;
        }
        Ok(())
    }
}

impl Policy {
    // Paired PPO-Clip: two full-batch passes. The update counter and RNG
    // track fresh batches, not optimizer steps or revisited decisions.
    pub(super) fn ppo_batch(
        &mut self,
        seeds: &[u64],
        tape: &mut Vec<u8>,
        stats: &mut Stats,
    ) -> Result<(), String> {
        let chunks: Vec<_> = seeds.chunks(seeds.len().div_ceil(4)).collect();
        let mut shards: Vec<_> = chunks.iter().map(|_| Vec::new()).collect();
        for pass in 0..2 {
            let mut grad = vec![0.; self.weights.len()];
            let policy = &*self;
            let net = policy
                .dense
                .as_ref()
                .ok_or("PPO requires spatial network")?;
            std::thread::scope(|scope| -> Result<(), String> {
                let workers: Vec<_> = shards
                    .iter_mut()
                    .zip(&chunks)
                    .map(|(games, &chunk)| {
                        scope.spawn(move || {
                            let mut partial = vec![0.; policy.weights.len()];
                            let mut log = Vec::new();
                            let mut counts = Stats::default();
                            if pass == 0 {
                                for &seed in chunk {
                                    let start = Start::sample(seed);
                                    let a = net.play(policy, start, &mut log, &mut counts)?;
                                    games.extend(net.pair(
                                        policy,
                                        start,
                                        a,
                                        &mut log,
                                        &mut counts,
                                    )?);
                                }
                            }
                            for (g, score) in games {
                                if pass == 1 {
                                    g.refresh(net, policy, &mut counts)?;
                                }
                                net.gradients(
                                    policy,
                                    &g.buf,
                                    &g.history,
                                    g.result,
                                    Some(*score),
                                    &mut partial,
                                );
                            }
                            Ok::<_, String>((partial, log, counts))
                        })
                    })
                    .collect();
                for worker in workers {
                    let (partial, log, c) = worker.join().map_err(|_| "PPO worker failed")??;
                    for (g, d) in grad.iter_mut().zip(partial) {
                        *g += d;
                    }
                    tape.extend(log);
                    stats.games += c.games;
                    stats.draws += c.draws;
                    stats.decisions += c.decisions;
                    stats.margin_ties += c.margin_ties;
                    stats.replayed += c.replayed;
                    stats.clipped += c.clipped;
                    stats.replay_kl += c.replay_kl;
                }
                Ok(())
            })?;
            self.adam(grad, 2. * f64::from(self.updates) + f64::from(pass + 1))?;
        }
        self.updates += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_surrogate_matches_finite_differences_in_both_directions() {
        for a in [-1.0_f64, 0., 1.] {
            for ratio in [0.3_f64, 0.9, 1., 1.1, 1.8] {
                let loss = |x: f64| {
                    let r = ratio * x.exp();
                    (a * r).min(a * r.clamp(0.8, 1.2))
                };
                let diff = (loss(1e-6) - loss(-1e-6)) / 2e-6;
                assert!((clipped_return(a, ratio) - diff).abs() < 1e-8);
            }
        }
    }

    #[test]
    fn replay_with_unchanged_weights_matches_every_original_decision() {
        let mut p = Policy::initial(77, 2, 0.0025, ZERO, Recipe::Ppo).unwrap();
        p.update(&mut vec![], &mut Stats::default()).unwrap();
        let net = p.dense.as_ref().unwrap();
        let mut game = net
            .play(&p, Start::sample(22), &mut vec![], &mut Stats::default())
            .unwrap();
        let before = game.buf.heads.clone();
        let mut counts = Stats::default();
        game.refresh(net, &p, &mut counts).unwrap();
        assert!(before == game.buf.heads);
        assert!(game.history.iter().all(|d| d.ratio == 1.));
        assert_eq!(counts.replay_kl, 0.);
        assert_eq!(counts.clipped, 0);
    }

    #[test]
    fn paired_ppo_reuses_games_without_double_counting() {
        let mut p = Policy::initial(44, 8, 0.0025, ZERO, Recipe::Ppo).unwrap();
        let mut base = Policy::initial(44, 8, 0.0025, ZERO, Recipe::Spatial).unwrap();
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let (mut sa, mut sb) = (Stats::default(), Stats::default());
        p.update(&mut a, &mut sa).unwrap();
        base.update(&mut b, &mut sb).unwrap();
        assert_eq!(a, b);
        assert_eq!(sa.games, 8);
        assert_eq!(sa.decisions, sb.decisions);
        assert_eq!(sa.margin_ties, sb.margin_ties);
        assert_eq!(p.updates, 1);
        assert!(sa.replayed > 0 && sa.replayed <= sa.decisions);
        assert!(sa.replay_kl.is_finite() && sa.replay_kl > 0.);
        assert!(p.weights != base.weights);
    }

    #[test]
    fn margin_training_never_samples_a_standalone_vp_payment() {
        use crate::{
            game::{Action::Economic, EconomicAction::Convert},
            resources::Conversion::AlchemistPointsToCoins,
            setup::Faction,
        };
        let policy = Policy::initial(44, 2, 0.0025, ZERO, Recipe::Margin).unwrap();
        let start = (0..100)
            .map(|s| Start::sample_for(s, policy.profile()))
            .find(|s| s.factions[0] == Faction::Alchemists)
            .unwrap();
        let mut tape = vec![];
        let game = policy
            .dense
            .as_ref()
            .unwrap()
            .play(&policy, start, &mut tape, &mut Stats::default())
            .unwrap();
        assert!(game.history.iter().all(|step| step
            .moves
            .iter()
            .all(|mv| !matches!(mv, Move::Play(Economic(Convert(AlchemistPointsToCoins, _)))))));
        let mut pos = start.position().unwrap();
        let mut indices = tape.chunks_exact(2);
        let mut bundled = false;
        for step in &game.history {
            let root = policy.search_plans(&pos, 0, 0, &|| false).unwrap();
            assert_eq!(root.choices.len(), step.moves.len());
            for (i, edge) in root.choices.iter().enumerate() {
                assert_eq!(edge.action.action, step.moves[i]);
                assert!((f64::from(edge.prior) - step.probs[i]).abs() < 1e-6);
            }
            let index = u16::from_le_bytes(indices.next().unwrap().try_into().unwrap());
            assert_eq!(usize::from(index), step.chosen);
            let plan = root.choices[step.chosen].action;
            bundled |= !pos.legal_actions().contains(&plan.action);
            plan.apply(&mut pos).unwrap();
        }
        assert!(bundled);
        assert_eq!(indices.next().unwrap(), [255, 255]);
        assert_eq!(pos.key(), tape[tape.len() - 17..tape.len() - 1]);
        assert!(pos.outcome(Player::First).is_some());
    }

    #[test]
    fn margin_keeps_the_first_batch_games_but_changes_the_update() {
        let mut margin = Policy::initial(44, 8, 0.0025, ZERO, Recipe::Margin).unwrap();
        let mut control = Policy::initial(44, 8, 0.0025, ZERO, Recipe::Competitive).unwrap();
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let (mut sa, mut sb) = (Stats::default(), Stats::default());
        margin.update(&mut a, &mut sa).unwrap();
        control.update(&mut b, &mut sb).unwrap();
        assert_eq!(a, b);
        assert_eq!(sa.games, 8);
        assert_eq!(sa.margin_ties, sb.margin_ties);
        assert!(margin.weights != control.weights);
        let score = |a, b| pair_return(Recipe::Margin, a, b);
        assert_eq!(score(-7, -7), 0.);
        assert!(score(-4, -7) > 0.);
        assert_eq!(score(-4, -7), score(5, 2));
        assert_eq!(score(2, 5), -score(5, 2));
        assert_eq!(score(8, 2), 2. * score(5, 2));
        assert_eq!(pair_return(Recipe::Competitive, 8, 2), 1.);
    }

    #[test]
    fn episodic_bias_is_per_seat_and_class_not_per_location() {
        use crate::{board::Hex, setup::Action};
        let a = Move::Setup(Action::Dwelling(Hex(1, 0)));
        let b = Move::Setup(Action::Dwelling(Hex(2, 0)));
        let c = Move::Setup(Action::BonusCard(1));
        let bias = GameBias::sample(31);
        let scores = |bias: &GameBias, owner| {
            let mut scores = [0.; 3];
            bias.add(owner, &[a, b, c], &mut scores);
            scores
        };
        let first = scores(&bias, Player::First);
        assert_eq!(first[0], first[1]);
        assert_ne!(first[0], first[2]);
        assert_ne!(first, scores(&bias, Player::Second));
        assert_eq!(first, scores(&GameBias::sample(31), Player::First));
        assert_ne!(
            first,
            scores(&GameBias::sample(31 ^ 0xa776_f009_4124_1cd3), Player::First)
        );
    }

    #[test]
    fn episodic_history_uses_perturbed_probs_but_evaluation_does_not() {
        let p = Policy::initial(19, 2, 0.0025, ZERO, Recipe::Episodic).unwrap();
        let net = p.dense.as_ref().unwrap();
        let start = Start::sample_for(36, p.profile());
        let game = net
            .play(&p, start, &mut vec![], &mut Stats::default())
            .unwrap();
        let mut pos = start.position().unwrap();
        let mut rng = Random(start.seed);
        let noise = GameBias::sample(start.seed);
        let mut changed = [false; 2];
        for step in game.history {
            let raw = p.evaluate(&pos, &step.moves, false).unwrap();
            let mut logits: Vec<_> = raw.logits.into_iter().map(f64::from).collect();
            let clean = p.recipe.training_probs(&step.moves, logits.clone());
            let seat = pos.decision_owner();
            noise.add(seat, &step.moves, &mut logits);
            let expected = p.recipe.training_probs(&step.moves, logits);
            let mut draw = rng.unit();
            for (i, &prob) in step.probs.iter().enumerate() {
                assert!((prob - expected[i]).abs() < 1e-6);
                changed[seat.index()] |= (prob - clean[i]).abs() > 0.01;
                if i < step.chosen {
                    draw -= prob;
                }
            }
            assert!(draw >= 0. && draw < step.probs[step.chosen]);
            payments::ordered(&pos)[step.chosen]
                .apply(&mut pos)
                .unwrap();
        }
        assert_eq!(changed, [true, true]);
        assert!(pos.outcome(Player::First).is_some());
    }

    #[test]
    fn log_barrier_restores_suppressed_actions_without_moving_forced_decisions() {
        assert_eq!(barrier_derivative(&[1.], 0, 1., 0.01), [0.]);
        let p = Policy::softmax(vec![0., -1000.]);
        assert_eq!(p[1], 0.);
        assert_eq!(barrier_derivative(&p, 0, 0., 0.01), [-0.005, 0.005]);
        assert_eq!(policy_derivative(&p, 0, 0., 0.01), [0., 0.]);
    }

    #[test]
    fn entropy_gradient_matches_central_difference_including_vanishing_action() {
        let logits = vec![1., -2., 3., -1000.];
        let objective = |x| {
            let p = Policy::softmax(x);
            -0.6 * p[1].ln()
                - 0.01
                    * p.iter()
                        .filter(|&&x| x > 0.)
                        .map(|x| x * x.ln())
                        .sum::<f64>()
        };
        let ds = policy_derivative(&Policy::softmax(logits.clone()), 1, -0.6, 0.01);
        for (i, d) in ds.into_iter().enumerate() {
            let mut a = logits.clone();
            a[i] += 1e-5;
            let mut b = logits.clone();
            b[i] -= 1e-5;
            assert!((d - (objective(a) - objective(b)) / 2e-5).abs() < 1e-8);
        }
    }

    #[test]
    fn all_four_game_rank_orders_match_leave_one_out_comparisons() {
        assert!(Policy::initial(1, 6, 0.01, ZERO, Recipe::Ranked).is_err());
        // Four levels cover all possible weak orderings, including ties.
        for code in 0..256usize {
            let margins =
                std::array::from_fn(|i| [i64::MIN, -1, 0, i64::MAX][(code >> (2 * i)) & 3]);
            let (returns, ties) = ranked_returns(margins);
            let mut equal = 0;
            for (m, r) in margins.into_iter().zip(returns) {
                let lower = margins.iter().filter(|&&x| x < m).count();
                let higher = margins.iter().filter(|&&x| x > m).count();
                assert_eq!(r, (lower as f64 - higher as f64) / 3.);
                equal += 3 - lower - higher;
            }
            assert_eq!(ties * 2, equal as u64);
        }
    }

    #[test]
    fn batched_shared_gradient_matches_frozen_advantage_objective() {
        gradient_check(Recipe::Entropy);
        gradient_check(Recipe::Board);
        gradient_check(Recipe::Guided);
        gradient_check(Recipe::Paired);
        gradient_check(Recipe::Ranked);
        gradient_check(Recipe::Spatial);
        gradient_check(Recipe::Links);
        gradient_check(Recipe::Tempered);
        gradient_check(Recipe::Barrier);
        gradient_check(Recipe::Episodic);
        gradient_check(Recipe::Margin);
    }

    fn gradient_check(recipe: Recipe) {
        let mut actor = Policy::initial(44, 4, 0.01, ZERO, recipe).unwrap();
        let mut rng = Random(91);
        for w in &mut actor.weights[WITH_INVENTORY + OUTPUT..WITH_INVENTORY + TABLE] {
            *w = (rng.unit() - 0.5) * 0.05;
        }
        actor.sync().unwrap();
        let net = actor.dense.as_ref().unwrap();
        let mut p = Start::sample_for(11, actor.profile()).position().unwrap();
        let mut activations = Activations::default();
        let mut history = Vec::new();
        let mut positions = Vec::new();
        let mut advantages = Vec::new();
        let preference = if recipe == Recipe::Margin {
            -0.375
        } else {
            -1.
        };
        let bias = (recipe == Recipe::Episodic).then(|| GameBias::sample(81));
        for ply in 0..8 {
            let state = net.state(&p, &mut activations).unwrap();
            let owner = p.decision_owner();
            let plans = payments::ordered(&p);
            let moves: Vec<_> = plans.iter().map(|p| p.action).collect();
            let visits = if recipe == Recipe::Guided && ply % 2 == 0 {
                let visits = teacher(&p, &actor, &plans, 99).unwrap();
                assert_eq!(visits.iter().sum::<f64>(), 1.);
                Some(visits)
            } else {
                None
            };
            let rows: Vec<_> = moves.iter().map(|&a| row(&p, a, Recipe::Faction)).collect();
            let mut logits = net.scores(&actor, &rows, &moves, &activations);
            if let Some(bias) = &bias {
                bias.add(owner, &moves, &mut logits);
            }
            let probs = recipe.training_probs(&moves, logits);
            let head = &activations.heads[activations.heads.len() - HEAD..];
            let chosen = rng.index(moves.len());
            let target = if owner == Player::First { 1. } else { -1. };
            advantages.push(if recipe.is_paired() {
                preference * target
            } else {
                target - value(&actor, &state, head)
            });
            positions.push(p.clone());
            plans[chosen].apply(&mut p).unwrap();
            history.push(Decision {
                state,
                owner,
                moves,
                rows,
                probs,
                chosen,
                ratio: 1.,
                visits,
            });
        }
        assert!(Player::ALL
            .iter()
            .all(|&p| history.iter().any(|d| d.owner == p)));
        let mut grad = vec![0.; actor.weights.len()];
        net.gradients(
            &actor,
            &activations,
            &history,
            1.,
            recipe.is_paired().then_some(preference),
            &mut grad,
        );
        let objective = |a: &Policy| {
            positions
                .iter()
                .zip(&history)
                .zip(&advantages)
                .map(|((pos, d), adv)| {
                    let y = a.evaluate(pos, &d.moves, false).unwrap();
                    let temperature = if recipe == Recipe::Tempered { 1.5 } else { 1. };
                    let probs = Policy::softmax(
                        y.logits
                            .into_iter()
                            .zip(&d.moves)
                            .map(|(x, a)| {
                                let shift = bias
                                    .as_ref()
                                    .map_or(0., |b| b.0[d.owner.index()][move_class(&a.bytes())]);
                                let copies = d.moves.iter().filter(|&other| other == a).count();
                                (f64::from(x) + shift) / temperature - (copies as f64).ln()
                            })
                            .collect(),
                    );
                    let target = if d.owner == Player::First { 1. } else { -1. };
                    let pi = if let Some(visits) = &d.visits {
                        visits
                            .iter()
                            .zip(&probs)
                            .map(|(t, p)| t * p.ln())
                            .sum::<f64>()
                    } else if recipe == Recipe::Barrier {
                        adv * probs[d.chosen].ln()
                            + 0.01 * probs.iter().map(|p| p.ln()).sum::<f64>() / probs.len() as f64
                    } else {
                        adv * probs[d.chosen].ln()
                            - 0.01 * probs.iter().map(|p| p * p.ln()).sum::<f64>()
                    };
                    pi + ((1. + target * f64::from(y.value)) * 0.5).ln()
                })
                .sum::<f64>()
        };
        let mut boundaries = vec![
            0,
            super::super::SIZE,
            WITH_VALUE,
            WITH_INVENTORY,
            WITH_INVENTORY + SECOND,
            WITH_INVENTORY + OUTPUT,
            WITH_INVENTORY + TABLE,
            SIZE,
        ];
        if actor.weights.len() >= BOARD_SIZE {
            boundaries.push(BOARD_SIZE);
        }
        if actor.weights.len() >= SPATIAL_SIZE {
            boundaries.push(SPATIAL_SIZE);
        }
        if actor.weights.len() == LINK_SIZE {
            boundaries.push(LINK_SIZE);
        }
        for w in boundaries.windows(2) {
            let i = (w[0]..w[1])
                .max_by(|&i, &j| grad[i].abs().total_cmp(&grad[j].abs()))
                .unwrap();
            assert!(grad[i].abs() > 1e-5);
            let saved = actor.weights[i];
            let mut at = |delta| {
                actor.weights[i] = saved + delta;
                actor.sync().unwrap();
                objective(&actor)
            };
            let numeric = (at(0.002) - at(-0.002)) / 0.004;
            actor.weights[i] = saved;
            actor.sync().unwrap();
            assert!(
                (numeric - grad[i]).abs() < 0.001,
                "{i}: {} vs {numeric}",
                grad[i]
            );
        }
    }

    #[test]
    fn board_expansion_preserves_predictions_then_learns() {
        let mut old = Policy::initial(44, 1, 0.01, [1; 32], Recipe::Entropy).unwrap();
        old.update(&mut vec![], &mut Stats::default()).unwrap();
        let mut pos = Start::sample(65).position().unwrap();
        let mut positions = Vec::new();
        while pos.outcome(Player::First).is_none() {
            let moves = pos.legal_actions();
            let y = old.evaluate(&pos, &moves, false).unwrap();
            positions.push((pos.clone(), moves.clone(), y));
            pos.apply(&moves[0]).unwrap();
            assert!(positions.len() <= 1024);
        }
        let (w, m, v) = (old.weights.clone(), old.first.clone(), old.second.clone());
        let mut expanded = old.with_board([2; 32]).unwrap();
        assert_eq!(&expanded.weights[..SIZE], w);
        assert_eq!(&expanded.first[..SIZE], m);
        assert_eq!(&expanded.second[..SIZE], v);
        assert_eq!(expanded.updates, 1);
        assert!(expanded.weights[SIZE..].iter().all(|x| *x == 0.));
        for (pos, moves, y) in positions {
            let z = expanded.evaluate(&pos, &moves, false).unwrap();
            assert_eq!(z.logits, y.logits);
            assert_eq!(z.value, y.value);
        }
        expanded.update(&mut vec![], &mut Stats::default()).unwrap();
        assert!(expanded.weights[SIZE..].iter().any(|x| *x != 0.));
        assert!(expanded.with_board([3; 32]).is_err());
    }
}
