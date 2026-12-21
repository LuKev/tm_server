//! CPU reference inference for the existing masked hex-CNN architecture.

use crate::search::Evaluation;
#[cfg(any(target_os = "macos", all(target_os = "linux", feature = "openblas")))]
pub(crate) mod accelerate;
mod learn;
pub use learn::{BatchLoss, Optimizer, TrainingRow};

const HEX_OFFSETS: [(usize, usize); 7] = [(0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (2, 0), (2, 1)];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Layout {
    pub height: usize,
    pub width: usize,
    pub spatial: usize,
    pub global: usize,
    pub action: usize,
    pub channels: usize,
    pub blocks: usize,
}

pub use tm_core::features::ActionRow;

pub struct Network {
    layout: Layout,
    weights: Vec<f32>,
}

impl Layout {
    pub fn parameters(self) -> Result<usize, String> {
        let Self {
            height,
            width,
            spatial,
            global,
            action,
            channels: c,
            blocks,
        } = self;
        if [height, width, spatial, global, action, c]
            .iter()
            .any(|&n| n == 0 || n > 4096)
            || c % 8 != 0
            || blocks > 64
            || height * width > 4096
        {
            return Err("invalid hex-CNN layout".into());
        }
        let stem = 9 * spatial * c + 2 * c + (global + 1) * c;
        let block = 18 * c * c + 4 * c + (global + 1) * 2 * c;
        let heads =
            (global + 1) * c + (action + 4 * c + 1) * c + c + 1 + (c + global + 1) * c + c + 1;
        let n = stem + blocks * block + heads;
        if n > 64 * 1024 * 1024 {
            return Err("hex-CNN exceeds the parameter format limit".into());
        }
        Ok(n)
    }
}

fn take<'a>(cursor: &mut &'a [f32], len: usize) -> &'a [f32] {
    let (weights, rest) = cursor.split_at(len);
    *cursor = rest;
    weights
}

fn linear(input: &[f32], output: usize, weights: &mut &[f32]) -> Vec<f32> {
    let matrix = take(weights, input.len() * output);
    let bias = take(weights, output);
    matrix
        .chunks_exact(input.len())
        .zip(bias)
        .map(|(row, bias)| row.iter().zip(input).fold(*bias, |sum, (w, x)| sum + w * x))
        .collect()
}

fn normalize(board: &mut [f32], channels: usize, cells: usize, weights: &mut &[f32]) {
    let scale = take(weights, channels);
    let bias = take(weights, channels);
    let channels_per_group = channels / 8;
    for (group_index, group) in board
        .chunks_exact_mut(channels_per_group * cells)
        .enumerate()
    {
        let mean = group.iter().map(|&x| f64::from(x)).sum::<f64>() / group.len() as f64;
        let variance = group
            .iter()
            .map(|&x| (f64::from(x) - mean).powi(2))
            .sum::<f64>()
            / group.len() as f64;
        let inverse_std = (variance + 1e-5).sqrt().recip();
        for (index, channel) in group.chunks_exact_mut(cells).enumerate() {
            let c = group_index * channels_per_group + index;
            for x in channel {
                *x = ((f64::from(*x) - mean) * inverse_std) as f32 * scale[c] + bias[c];
            }
        }
    }
}

fn mask(board: &mut [f32], valid: &[f32]) {
    for channel in board.chunks_exact_mut(valid.len()) {
        for (x, &m) in channel.iter_mut().zip(valid) {
            *x *= m;
        }
    }
}

impl Network {
    // Parameters use the matching PyTorch declaration order, excluding fixed
    // convolution masks. The caller owns their archive format and identity.
    pub fn from_flat(layout: Layout, weights: Vec<f32>) -> Result<Self, String> {
        if weights.len() != layout.parameters()? || weights.iter().any(|x| !x.is_finite()) {
            return Err("wrong parameter count or nonfinite parameters".into());
        }
        Ok(Self { layout, weights })
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }
    pub fn weights(&self) -> &[f32] {
        &self.weights
    }

    pub fn seeded(layout: Layout, seed: u64) -> Result<Self, String> {
        let mut rng = crate::random::Random(seed);
        let mut weights = Vec::with_capacity(layout.parameters()?);
        let Layout {
            channels: c,
            spatial,
            global,
            action,
            blocks,
            ..
        } = layout;
        let mut op = |size: usize, fan: usize, ones: usize, zeros: usize| {
            let bound = (1.0 / fan as f64).sqrt();
            weights.extend((0..size).map(|_| ((2.0 * rng.unit() - 1.0) * bound) as f32));
            weights.extend(std::iter::repeat_n(1.0, ones));
            weights.extend(std::iter::repeat_n(0.0, zeros));
        };
        op(9 * spatial * c, 7 * spatial, c, c);
        op(global * c, global, 0, c);
        for _ in 0..blocks {
            op(9 * c * c, 7 * c, c, c);
            op(9 * c * c, 7 * c, c, c);
            op(global * 2 * c, global, 0, 2 * c);
        }
        op(global * c, global, 0, c);
        op((action + 4 * c) * c, action + 4 * c, 0, c);
        op(c, c, 0, 1);
        op((c + global) * c, c + global, 0, c);
        op(c, c, 0, 1);
        Self::from_flat(layout, weights)
    }

    fn validate_inputs(
        &self,
        spatial: &[f32],
        global: &[f32],
        actions: &[ActionRow<'_>],
    ) -> Result<(), String> {
        let cells = self.layout.height * self.layout.width;
        if spatial.len() != self.layout.spatial * cells
            || global.len() != self.layout.global
            || actions.is_empty()
            || spatial.iter().chain(global).any(|x| !x.is_finite())
            || actions.iter().any(|a| {
                a.features.len() != self.layout.action
                    || a.features.iter().any(|x| !x.is_finite())
                    || a.cells.into_iter().flatten().any(|i| i >= cells)
            })
        {
            return Err("invalid network input shape, index or value".into());
        }
        Ok(())
    }

    fn conv(&self, board: &[f32], inputs: usize, weights: &mut &[f32]) -> Vec<f32> {
        let Layout {
            height,
            width,
            channels,
            ..
        } = self.layout;
        let cells = height * width;
        let matrix = take(weights, 9 * channels * inputs);
        #[cfg(target_os = "macos")]
        if channels >= 32 {
            return accelerate::conv(height, width, board, matrix, channels);
        }
        let mut result = vec![0.0; channels * cells];
        for (out, plane) in result.chunks_exact_mut(cells).enumerate() {
            for (input, src) in board.chunks_exact(cells).enumerate() {
                let kernel = &matrix[(out * inputs + input) * 9..][..9];
                for (kr, kc) in HEX_OFFSETS {
                    let w = kernel[kr * 3 + kc];
                    for row in (1usize.saturating_sub(kr))..height.min(height + 1 - kr) {
                        for col in (1usize.saturating_sub(kc))..width.min(width + 1 - kc) {
                            plane[row * width + col] +=
                                w * src[(row + kr - 1) * width + col + kc - 1];
                        }
                    }
                }
            }
        }
        result
    }

    pub fn forward(
        &self,
        spatial: &[f32],
        global: &[f32],
        actions: &[ActionRow<'_>],
    ) -> Result<Evaluation, String> {
        let Layout {
            height,
            width,
            spatial: features,
            global: _,
            action,
            channels,
            blocks,
        } = self.layout;
        let cells = height * width;
        self.validate_inputs(spatial, global, actions)?;
        let valid = &spatial[..cells];
        let mut weights = self.weights.as_slice();
        let mut input = spatial.to_vec();
        mask(&mut input, valid);
        let mut board = self.conv(&input, features, &mut weights);
        normalize(&mut board, channels, cells, &mut weights);
        let broadcast = linear(global, channels, &mut weights);
        for (plane, &bias) in board.chunks_exact_mut(cells).zip(&broadcast) {
            for (x, &m) in plane.iter_mut().zip(valid) {
                *x = (*x + bias).max(0.0) * m;
            }
        }
        for _ in 0..blocks {
            input = board.clone();
            mask(&mut input, valid);
            let mut residual = self.conv(&input, channels, &mut weights);
            normalize(&mut residual, channels, cells, &mut weights);
            residual.iter_mut().for_each(|x| *x = x.max(0.0));
            mask(&mut residual, valid);
            let mut next = self.conv(&residual, channels, &mut weights);
            normalize(&mut next, channels, cells, &mut weights);
            let film = linear(global, 2 * channels, &mut weights);
            for c in 0..channels {
                for (x, &valid_cell) in valid.iter().enumerate() {
                    let i = c * cells + x;
                    next[i] = (next[i] * (1.0 + film[c]) + film[c + channels] + board[i]).max(0.0)
                        * valid_cell;
                }
            }
            board = next;
        }
        let count = valid.iter().sum::<f32>().max(1.0);
        let pooled: Vec<_> = board
            .chunks_exact(cells)
            .map(|plane| plane.iter().zip(valid).map(|(x, m)| x * m).sum::<f32>() / count)
            .collect();
        let action_global: Vec<_> = linear(global, channels, &mut weights)
            .into_iter()
            .map(|x| x.max(0.0))
            .collect();
        let policy_weights = take(
            &mut weights,
            (action + 4 * channels + 1) * channels + channels + 1,
        );
        let logits = actions
            .iter()
            .map(|a| {
                let mut input = a.features.to_vec();
                for cell in a.cells {
                    input.extend((0..channels).map(|c| cell.map_or(0.0, |x| board[c * cells + x])));
                }
                input.extend_from_slice(&action_global);
                input.extend_from_slice(&pooled);
                head(&input, channels, &mut &policy_weights[..])
            })
            .collect::<Vec<_>>();
        let value_input = [pooled.as_slice(), global].concat();
        let value = head(&value_input, channels, &mut weights).tanh();
        debug_assert!(
            weights.is_empty(),
            "inference must consume the complete layout"
        );
        if !value.is_finite() || logits.iter().any(|x| !x.is_finite()) {
            return Err("network produced nonfinite outputs".into());
        }
        Ok(Evaluation { logits, value })
    }
}

fn head(input: &[f32], channels: usize, weights: &mut &[f32]) -> f32 {
    let mut hidden = linear(input, channels, weights);
    hidden.iter_mut().for_each(|x| *x = x.max(0.0));
    linear(&hidden, 1, weights)[0]
}
