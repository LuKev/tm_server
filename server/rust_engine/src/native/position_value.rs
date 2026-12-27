//! Actor-independent state inputs, always relative to the next decision owner.
use super::reinforce::{Policy, ValueTower};
use crate::{
    features,
    position::{NativePosition, Stage},
    Position,
};

pub const SIDE: usize = 80 + 5 + 12 + 16;
pub const CONTEXT: usize = 96 + 32;
pub const WIDTH: usize = CONTEXT + SIDE * 2 + features::CELLS * 2;

const PARAMS: usize = (WIDTH + 2 + 1) * 128 + (128 + 1) * 64 + (64 + 1) * 2;

/// Pure position evaluator. Normalization and the sum/difference basis are
/// folded into the exported first layer. No policy artifact is loaded.
pub struct Evaluator {
    towers: Vec<ValueTower>,
    weights: Vec<f32>,
}

/// A single-tower residual bound to its exact parent. The move scorer
/// already computed the pre-tanh value, so avoid a second board network.
#[derive(Clone, Copy)]
pub struct Correction<'a>(&'a Evaluator);

impl Correction<'_> {
    pub fn refine(&self, p: &NativePosition, logit: f32) -> Result<[f32; 2], String> {
        if p.outcome(p.decision_owner()).is_some() {
            return self.0.evaluate(p);
        }
        let mut x = inputs(p)?;
        x.extend([logit, logit]);
        self.0.predict(&x)
    }
}

fn dense<const N: usize>(x: &[f32], weights: &mut &[f32]) -> [f32; N] {
    let (matrix, rest) = weights.split_at(x.len() * N);
    let (bias, tail) = rest.split_at(N);
    *weights = tail;
    let mut y: [f32; N] = bias.try_into().unwrap();
    #[cfg(any(target_os = "macos", all(target_os = "linux", feature = "openblas")))]
    crate::network::accelerate::gemm((x, false), (matrix, true), [1, N, x.len()], &mut y, 1.);
    #[cfg(not(any(target_os = "macos", all(target_os = "linux", feature = "openblas"))))]
    for (o, row) in y.iter_mut().zip(matrix.chunks_exact(x.len())) {
        *o += row.iter().zip(x).map(|(a, b)| a * b).sum::<f32>();
    }
    y
}

impl Evaluator {
    pub fn bind(&self, policy: &Policy) -> Result<Correction<'_>, String> {
        if self.towers.len() != 1
            || self.towers[0].parameters() != policy.value_tower()?.parameters()
        {
            return Err("evaluator does not match policy value tower".into());
        }
        Ok(Correction(self))
    }

    pub fn decode(data: &[u8]) -> Result<Self, String> {
        let (count, payload) = match data {
            [b'T', b'M', b'V', b'A', b'L', b'0', b'0', b'2', n @ 0..=2, tail @ ..] => {
                (*n as usize, tail)
            }
            _ => return Err("invalid evaluator version".into()),
        };
        if payload.len() < count * ValueTower::LEN * 4 {
            return Err("truncated towers".into());
        }
        let (base, payload) = payload.split_at(count * ValueTower::LEN * 4);
        let mut towers = Vec::new();
        for bytes in base.chunks_exact(ValueTower::LEN * 4) {
            towers.push(ValueTower::new(
                bytes
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
                    .collect(),
            )?);
        }
        if payload.is_empty() || payload.len() % (PARAMS * 4) != 0 {
            return Err("invalid evaluator length".into());
        }
        let w: Vec<_> = payload
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        if !w.iter().all(|x| x.is_finite()) {
            return Err("non-finite evaluator parameters".into());
        }
        Ok(Self { towers, weights: w })
    }

    /// Signed game points (win = 1, draw = 0, loss = −1) and expected VP margin.
    fn predict(&self, x: &[f32]) -> Result<[f32; 2], String> {
        if x.len() != WIDTH + 2 || !x.iter().all(|v| v.is_finite()) {
            return Err("invalid evaluator inputs".into());
        }
        let mut sum = [0.; 2];
        for mut weights in self.weights.chunks_exact(PARAMS) {
            let a = dense::<128>(x, &mut weights).map(|v| v.max(0.));
            let b = dense::<64>(&a, &mut weights).map(|v| v.max(0.));
            let [logit, margin] = dense::<2>(&b, &mut weights);
            sum[0] += ((logit + x[WIDTH] + x[WIDTH + 1]) * 0.5).tanh();
            sum[1] += margin * 20.;
        }
        if !sum.iter().all(|v| v.is_finite()) {
            return Err("non-finite evaluator output".into());
        }
        Ok(sum.map(|v| v / (self.weights.len() / PARAMS) as f32))
    }

    pub fn evaluate(&self, p: &NativePosition) -> Result<[f32; 2], String> {
        let who = p.decision_owner();
        if let Some(result) = p.outcome(who) {
            let Stage::Play(g) = p.stage() else {
                return Err("terminal setup".into());
            };
            let vp = g
                .scores()
                .ok_or("missing terminal score")?
                .map(|s| s.total_vp);
            return Ok([
                result as i8 as f32,
                (vp[who.index()] - vp[who.other().index()]) as f32,
            ]);
        }
        let mut x = inputs(p)?;
        x.resize(WIDTH + 2, 0.);
        for (k, tower) in self.towers.iter().enumerate() {
            x[WIDTH + k] = tower.logit(p)?;
        }
        if self.towers.len() == 1 {
            x[WIDTH + 1] = x[WIDTH];
        }
        self.predict(&x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actor_free_value_checks_layout_and_averages_predictions() {
        let mut bytes = b"TMVAL002\0".to_vec();
        assert!(Evaluator::decode(&bytes).is_err());
        for v in [1f32, -2.] {
            let mut w = vec![0f32; PARAMS];
            w[WIDTH - 1] = 1.;
            w[(WIDTH + 3) * 128] = 1.;
            w[PARAMS - 130] = v;
            w[PARAMS - 1] = v;
            bytes.extend(w.into_iter().flat_map(f32::to_le_bytes));
        }
        let e = Evaluator::decode(&bytes).unwrap();
        let mut x = [0f32; WIDTH + 2];
        x[WIDTH - 1] = 2.;
        let y = e.predict(&x).unwrap();
        assert!((y[0] - (1f32.tanh() - 2f32.tanh()) * 0.5).abs() < 1e-6);
        assert_eq!(y[1], -10.);
        x[0] = f32::NAN;
        assert!(e.predict(&x).is_err());
        assert!(e.predict(&[0.]).is_err());
        bytes[9..13].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(Evaluator::decode(&bytes).is_err());
        bytes.pop();
        assert!(Evaluator::decode(&bytes).is_err());
        assert!(Evaluator::decode(b"bad").is_err());
    }
}

pub fn inputs(p: &NativePosition) -> Result<Vec<f32>, String> {
    let encoded = features::encode(p, &[])?;
    let mut out = Vec::with_capacity(WIDTH);
    out.extend(&encoded.global[..96]);
    out.extend(&encoded.global[256..]);
    let owner = p.decision_owner();
    let scores = match p.stage() {
        Stage::Play(g) => Some(g.scoring_snapshot()),
        Stage::Setup(_) => None,
    };
    let cells = features::CELLS;
    let mut board = [[0.; features::CELLS]; 2];
    for (i, seat) in [owner, owner.other()].into_iter().enumerate() {
        let first = 96 + 80 * i;
        out.extend(&encoded.global[first..first + 80]);
        let base = (9 + i * 5) * cells;
        for plane in encoded.spatial[base..base + 5 * cells].chunks_exact(cells) {
            out.push(plane.iter().sum());
            for (v, flag) in board[i].iter_mut().zip(plane) {
                *v += flag;
            }
        }
        if let (Stage::Play(g), Some((table, unpaid))) = (p.stage(), &scores) {
            let j = seat.index();
            let b = &table[j];
            let inc = g.next_round_income(seat).map(|v| v.0).unwrap_or_default();
            out.extend([
                g.wallet(seat).points as f32,
                b.largest_area as f32,
                b.area_vp as f32,
                b.cult_vp as f32,
                b.resource_vp as f32,
                unpaid[j] as f32,
                b.total_vp as f32,
                inc.coins as f32,
                inc.workers as f32,
                inc.priests as f32,
                inc.power as f32,
                f32::from(g.rounds().passed().contains(&seat)),
            ]);
        } else {
            out.extend([0.; 12]);
        }
        // Counts of adjacent occupancy and terrain, not strategy bonuses.
        let mut local = [0.; 16];
        for (k, &v) in board[i].iter().enumerate() {
            if v == 0. {
                continue;
            }
            let h = crate::board::Hex(
                (k % features::WIDTH) as i16 - 4,
                (k / features::WIDTH) as i16,
            );
            for nb in h.neighbors() {
                let Some(t) = features::index(nb) else {
                    continue;
                };
                if encoded.spatial[t] == 0. {
                    continue;
                }
                for (idx, count) in local.iter_mut().take(8).enumerate() {
                    *count += encoded.spatial[(idx + 1) * cells + t];
                }
                for j in 0..2 {
                    for building in 0..5 {
                        local[8 + (j ^ i)] += encoded.spatial[(9 + j * 5 + building) * cells + t];
                    }
                }
            }
            for dir in 0..6 {
                local[10 + dir] += encoded.spatial[(22 + i * 6 + dir) * cells + k];
            }
        }
        out.extend(local);
    }
    out.extend(board.into_iter().flatten());
    debug_assert_eq!(out.len(), WIDTH);
    Ok(out)
}
