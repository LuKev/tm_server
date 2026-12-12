use super::{linear, mask, normalize, ActionRow, Network};
use crate::{objective, search::Evaluation, Outcome};

type Node = usize;

enum Op {
    Input,
    Linear(Node, usize),
    HexConv(Node, usize),
    Norm(Node, usize),
    Relu(Node),
    Mask(Node),
    Broadcast(Node, Node),
    Film {
        normalized: Node,
        coefficients: Node,
        skip: Node,
    },
    Mean(Node),
    Policy {
        board: Node,
        global: Node,
        mean: Node,
        cells: [Option<usize>; 2],
    },
    Value(Node),
    Tanh(Node),
}

struct Tape<'a> {
    network: &'a Network,
    valid: &'a [f32],
    rows: Vec<(Vec<f32>, Op)>,
}

impl Tape<'_> {
    fn push(&mut self, value: Vec<f32>, op: Op) -> Node {
        let index = self.rows.len();
        self.rows.push((value, op));
        index
    }

    fn row(&self, n: Node) -> &[f32] {
        &self.rows[n].0
    }

    fn linear(&mut self, input: Node, n: usize, offset: &mut usize) -> Node {
        let start = *offset;
        *offset += (1 + self.row(input).len()) * n;
        let y = linear(self.row(input), n, &mut &self.network.weights[start..]);
        self.push(y, Op::Linear(input, start))
    }

    fn conv_norm(&mut self, input: Node, offset: &mut usize) -> Node {
        let c = self.network.layout.channels;
        let cells = self.valid.len();
        let ins = self.row(input).len() / cells;
        let weights = &self.network.weights;
        let y = self
            .network
            .conv(self.row(input), ins, &mut &weights[*offset..]);
        let fresh = self.push(y, Op::HexConv(input, *offset));
        *offset += 9 * c * ins;
        let mut y = self.row(fresh).to_vec();
        normalize(&mut y, c, cells, &mut &weights[*offset..]);
        let normalized = self.push(y, Op::Norm(fresh, *offset));
        *offset += 2 * c;
        normalized
    }

    fn relu(&mut self, input: Node) -> Node {
        self.push(
            self.row(input).iter().map(|&v| v.max(0.0)).collect(),
            Op::Relu(input),
        )
    }

    fn masked(&mut self, input: Node) -> Node {
        let mut y = self.row(input).to_vec();
        mask(&mut y, self.valid);
        self.push(y, Op::Mask(input))
    }

    fn head(&mut self, input: Node, offset: &mut usize) -> Node {
        let hidden = self.linear(input, self.network.layout.channels, offset);
        let hidden = self.relu(hidden);
        self.linear(hidden, 1, offset)
    }

    fn forward(
        &mut self,
        spatial: &[f32],
        globals: &[f32],
        actions: &[ActionRow<'_>],
    ) -> (Vec<Node>, Node) {
        let c = self.network.layout.channels;
        let cells = self.valid.len();
        let mut offset = 0;
        let input = self.push(spatial.to_vec(), Op::Input);
        let global = self.push(globals.to_vec(), Op::Input);
        let input = self.masked(input);
        let stem = self.conv_norm(input, &mut offset);
        let bias = self.linear(global, c, &mut offset);
        let mixed = self
            .row(stem)
            .iter()
            .enumerate()
            .map(|(i, &v)| v + self.row(bias)[i / cells])
            .collect();
        let mixed = self.push(mixed, Op::Broadcast(stem, bias));
        let mixed = self.relu(mixed);
        let mut board = self.masked(mixed);
        for _ in 0..self.network.layout.blocks {
            let input = self.masked(board);
            let r1 = self.conv_norm(input, &mut offset);
            let r1 = self.relu(r1);
            let r1 = self.masked(r1);
            let r2 = self.conv_norm(r1, &mut offset);
            let film = self.linear(global, 2 * c, &mut offset);
            let data = self
                .row(r2)
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    let j = i / cells;
                    v * (1.0 + self.row(film)[j]) + self.row(film)[j + c] + self.row(board)[i]
                })
                .collect();
            let film = self.push(
                data,
                Op::Film {
                    normalized: r2,
                    coefficients: film,
                    skip: board,
                },
            );
            let film = self.relu(film);
            board = self.masked(film);
        }
        let count = self.valid.iter().sum::<f32>().max(1.0);
        let pooled = self
            .row(board)
            .chunks_exact(cells)
            .map(|plane| {
                plane
                    .iter()
                    .zip(self.valid)
                    .map(|(v, m)| v * m)
                    .sum::<f32>()
                    / count
            })
            .collect();
        let mean = self.push(pooled, Op::Mean(board));
        let action_global = self.linear(global, c, &mut offset);
        let action_global = self.relu(action_global);
        let policy_base = offset;
        let mut logits = Vec::with_capacity(actions.len());
        for a in actions {
            let mut data = a.features.to_vec();
            for cell in a.cells {
                data.extend((0..c).map(|i| cell.map_or(0.0, |h| self.row(board)[i * cells + h])));
            }
            data.extend(self.row(action_global));
            data.extend(self.row(mean));
            let x = self.push(
                data,
                Op::Policy {
                    board,
                    global: action_global,
                    mean,
                    cells: a.cells,
                },
            );
            offset = policy_base;
            logits.push(self.head(x, &mut offset));
        }
        let value_in = [self.row(mean), globals].concat();
        let value_in = self.push(value_in, Op::Value(mean));
        let value = self.head(value_in, &mut offset);
        let value = self.push(vec![self.row(value)[0].tanh()], Op::Tanh(value));
        debug_assert_eq!(offset, self.network.weights.len());
        (logits, value)
    }

    fn backwards(self, heads: &[Node], value: Node, loss: &objective::Loss, weights: &mut [f32]) {
        let c = self.network.layout.channels;
        let cells = self.valid.len();
        let mut grads: Vec<_> = self.rows.iter().map(|(x, _)| vec![0.0; x.len()]).collect();
        for (&head, &g) in heads.iter().zip(&loss.logit_gradient) {
            grads[head][0] = g as f32;
        }
        grads[value][0] = loss.value_gradient as f32;
        for id in (0..self.rows.len()).rev() {
            let incoming = std::mem::take(&mut grads[id]);
            if incoming.iter().all(|&g| g == 0.0) {
                continue;
            }
            match self.rows[id].1 {
                Op::Input => (),
                Op::Linear(input, offset) => {
                    let x = self.row(input);
                    let bias = offset + x.len() * incoming.len();
                    for (i, &g) in incoming.iter().enumerate() {
                        weights[bias + i] += g;
                        for (j, &v) in x.iter().enumerate() {
                            let w = offset + i * x.len() + j;
                            weights[w] += g * v;
                            grads[input][j] += g * self.network.weights[w];
                        }
                    }
                }
                Op::HexConv(input, offset) => self.conv_backward(
                    self.row(input),
                    &incoming,
                    offset,
                    &mut grads[input],
                    weights,
                ),
                Op::Norm(input, offset) => self.norm_backward(
                    self.row(input),
                    &incoming,
                    offset,
                    &mut grads[input],
                    weights,
                ),
                Op::Relu(input) => {
                    for (i, &g) in incoming.iter().enumerate() {
                        if self.row(input)[i] > 0.0 {
                            grads[input][i] += g;
                        }
                    }
                }
                Op::Mask(input) => {
                    for (i, &g) in incoming.iter().enumerate() {
                        grads[input][i] += g * self.valid[i % cells];
                    }
                }
                Op::Broadcast(norm, bias) => {
                    for (i, &g) in incoming.iter().enumerate() {
                        grads[norm][i] += g;
                        grads[bias][i / cells] += g;
                    }
                }
                Op::Film {
                    normalized,
                    coefficients,
                    skip,
                } => {
                    for (i, &g) in incoming.iter().enumerate() {
                        let j = i / cells;
                        grads[normalized][i] += g * (1.0 + self.row(coefficients)[j]);
                        grads[coefficients][j] += g * self.row(normalized)[i];
                        grads[coefficients][j + c] += g;
                        grads[skip][i] += g;
                    }
                }
                Op::Mean(board) => {
                    let count = self.valid.iter().sum::<f32>().max(1.0);
                    for (i, &g) in incoming.iter().enumerate() {
                        for (h, &m) in self.valid.iter().enumerate() {
                            grads[board][i * cells + h] += g * m / count;
                        }
                    }
                }
                Op::Policy {
                    board,
                    global,
                    mean,
                    cells: picked,
                } => {
                    let start = self.network.layout.action;
                    for (slot, cell) in picked.into_iter().enumerate() {
                        if let Some(h) = cell {
                            for i in 0..c {
                                grads[board][i * cells + h] += incoming[start + slot * c + i];
                            }
                        }
                    }
                    for i in 0..c {
                        grads[global][i] += incoming[start + 2 * c + i];
                        grads[mean][i] += incoming[start + 3 * c + i];
                    }
                }
                Op::Value(mean) => {
                    for i in 0..c {
                        grads[mean][i] += incoming[i];
                    }
                }
                Op::Tanh(x) => grads[x][0] += incoming[0] * (1.0 - self.row(id)[0].powi(2)),
            }
        }
    }

    fn conv_backward(
        &self,
        x: &[f32],
        dy: &[f32],
        offset: usize,
        dx: &mut [f32],
        weights: &mut [f32],
    ) {
        let super::Layout {
            height,
            width,
            channels,
            ..
        } = self.network.layout;
        let cells = height * width;
        let ins = x.len() / cells;
        #[cfg(target_os = "macos")]
        if channels >= 32 {
            let end = offset + 9 * ins * channels;
            super::accelerate::conv_backward(
                height,
                width,
                x,
                &self.network.weights[offset..end],
                dy,
                dx,
                &mut weights[offset..end],
            );
            return;
        }
        for out in 0..channels {
            for input in 0..ins {
                for (kr, kc) in super::HEX_OFFSETS {
                    let w = offset + (out * ins + input) * 9 + kr * 3 + kc;
                    let coefficient = self.network.weights[w];
                    for row in 1usize.saturating_sub(kr)..height.min(height + 1 - kr) {
                        for col in 1usize.saturating_sub(kc)..width.min(width + 1 - kc) {
                            let g = dy[out * cells + row * width + col];
                            let n = input * cells + (row + kr - 1) * width + col + kc - 1;
                            weights[w] += g * x[n];
                            dx[n] += g * coefficient;
                        }
                    }
                }
            }
        }
    }

    fn norm_backward(
        &self,
        x: &[f32],
        dy: &[f32],
        offset: usize,
        dx: &mut [f32],
        weights: &mut [f32],
    ) {
        let c = self.network.layout.channels;
        let per = self.valid.len();
        let size = c / 8 * per;
        for start in (0..x.len()).step_by(size) {
            let end = start + size;
            let mean = x[start..end].iter().map(|&v| f64::from(v)).sum::<f64>() / size as f64;
            let var = x[start..end]
                .iter()
                .map(|&v| (f64::from(v) - mean).powi(2))
                .sum::<f64>()
                / size as f64;
            let inv = (var + 1e-5).sqrt().recip();
            let mut sum = 0.0;
            let mut sum_norm = 0.0;
            for j in start..end {
                let channel = j / per;
                let norm = (f64::from(x[j]) - mean) * inv;
                weights[offset + channel] += dy[j] * norm as f32;
                weights[offset + c + channel] += dy[j];
                let g = f64::from(dy[j]) * f64::from(self.network.weights[offset + channel]);
                sum += g;
                sum_norm += g * norm;
            }
            for j in start..end {
                let norm = (f64::from(x[j]) - mean) * inv;
                let g = f64::from(dy[j]) * f64::from(self.network.weights[offset + j / per]);
                dx[j] += ((g - (sum + norm * sum_norm) / size as f64) * inv) as f32;
            }
        }
    }
}

pub struct TrainingRow<'a> {
    pub spatial: &'a [f32],
    pub global: &'a [f32],
    pub actions: &'a [ActionRow<'a>],
    pub visits: &'a [u32],
    pub outcome: Outcome,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BatchLoss {
    pub policy: f64,
    pub value: f64,
}

impl Network {
    pub fn gradient(
        &self,
        row: &TrainingRow<'_>,
    ) -> Result<(Evaluation, BatchLoss, Vec<f32>), String> {
        let mut gradient = vec![0.0; self.weights.len()];
        let (evaluation, loss) = self.accumulate(row, &mut gradient)?;
        Ok((evaluation, loss, gradient))
    }

    fn accumulate(
        &self,
        row: &TrainingRow<'_>,
        gradient: &mut [f32],
    ) -> Result<(Evaluation, BatchLoss), String> {
        self.validate_inputs(row.spatial, row.global, row.actions)?;
        let valid = &row.spatial[..self.layout.height * self.layout.width];
        let mut tape = Tape {
            network: self,
            valid,
            rows: Vec::new(),
        };
        let (heads, v) = tape.forward(row.spatial, row.global, row.actions);
        let logits: Vec<_> = heads.iter().map(|&head| tape.row(head)[0]).collect();
        let value = tape.row(v)[0];
        let loss = objective::joint_loss(&logits, row.visits, value, row.outcome)?;
        tape.backwards(&heads, v, &loss, gradient);
        if gradient.iter().any(|v| !v.is_finite()) {
            return Err("nonfinite network gradient".into());
        }
        Ok((
            Evaluation { logits, value },
            BatchLoss {
                policy: loss.policy,
                value: loss.value,
            },
        ))
    }
}

#[derive(Clone, Debug)]
pub struct Optimizer {
    pub learning_rate: f32,
    pub momentum: f32,
    pub weight_decay: f32,
    history: History,
}

#[derive(Clone, Debug)]
enum History {
    Fresh,
    Trained {
        updates: std::num::NonZeroU64,
        velocity: Vec<f32>,
    },
}

impl Optimizer {
    pub fn new(learning_rate: f32, momentum: f32, weight_decay: f32) -> Result<Self, String> {
        let optimizer = Self {
            learning_rate,
            momentum,
            weight_decay,
            history: History::Fresh,
        };
        optimizer.validate()?;
        Ok(optimizer)
    }

    fn validate(&self) -> Result<(), String> {
        let Self {
            learning_rate,
            momentum,
            weight_decay,
            ..
        } = *self;
        if !learning_rate.is_finite()
            || learning_rate <= 0.0
            || !(0.0..1.0).contains(&momentum)
            || !weight_decay.is_finite()
            || weight_decay < 0.0
        {
            return Err("invalid SGD hyperparameters".into());
        }
        Ok(())
    }

    pub fn updates(&self) -> u64 {
        match &self.history {
            History::Fresh => 0,
            History::Trained { updates, .. } => updates.get(),
        }
    }

    pub(crate) fn velocity(&self) -> &[f32] {
        match &self.history {
            History::Fresh => &[],
            History::Trained { velocity, .. } => velocity,
        }
    }

    pub(crate) fn restore(
        mut self,
        updates: u64,
        velocity: Vec<f32>,
        parameters: usize,
    ) -> Result<Self, String> {
        self.history = match std::num::NonZeroU64::new(updates) {
            None if velocity.is_empty() => History::Fresh,
            Some(updates)
                if velocity.len() == parameters && velocity.iter().all(|v| v.is_finite()) =>
            {
                History::Trained { updates, velocity }
            }
            _ => return Err("checkpoint has invalid optimizer state".into()),
        };
        Ok(self)
    }

    pub fn step(
        &mut self,
        network: &mut Network,
        rows: &[TrainingRow<'_>],
    ) -> Result<BatchLoss, String> {
        // Hyperparameters are public so callers can change them between steps.
        self.validate()?;
        if rows.is_empty()
            || (!self.velocity().is_empty() && self.velocity().len() != network.weights.len())
        {
            return Err("invalid SGD batch or parameter identity".into());
        }
        let n = rows.len() as f32;
        let updates = self
            .updates()
            .checked_add(1)
            .and_then(std::num::NonZeroU64::new)
            .ok_or("learner update counter overflow")?;
        let mut d = vec![0.0; network.weights.len()];
        let mut total = BatchLoss::default();
        for row in rows {
            let (_, loss) = network.accumulate(row, &mut d)?;
            total.policy += loss.policy / f64::from(n);
            total.value += loss.value / f64::from(n);
        }
        let mut velocity = self.velocity().to_vec();
        velocity.resize(d.len(), 0.0);
        let mut next = network.weights.clone();
        for ((w, v), g) in next.iter_mut().zip(&mut velocity).zip(d) {
            *v = self.momentum * *v + g / n + self.weight_decay * *w;
            *w -= self.learning_rate * *v;
            if !v.is_finite() || !w.is_finite() {
                return Err("nonfinite SGD update".into());
            }
        }
        self.history = History::Trained { updates, velocity };
        network.weights = next;
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optimizer_history_and_failed_steps_are_atomic() {
        let fresh = Optimizer::new(0.01, 0.9, 0.0001).unwrap();
        for (count, velocity) in [(0, vec![0.0]), (1, vec![]), (1, vec![f32::NAN])] {
            assert!(fresh.clone().restore(count, velocity, 1).is_err());
        }
        let mut net = Network::seeded(
            super::super::Layout {
                height: 1,
                width: 1,
                spatial: 1,
                global: 1,
                action: 1,
                channels: 8,
                blocks: 0,
            },
            42,
        )
        .unwrap();
        let row = TrainingRow {
            spatial: &[1.0],
            global: &[0.0],
            actions: &[ActionRow {
                features: &[1.0],
                cells: [None; 2],
            }],
            visits: &[1],
            outcome: Outcome::Draw,
        };
        let mut opt = fresh;
        opt.step(&mut net, std::slice::from_ref(&row)).unwrap();
        let before = net.weights().to_vec();
        let velocity = opt.velocity().to_vec();
        assert_eq!(velocity.len(), before.len());
        opt.momentum = 1.0;
        assert!(opt.step(&mut net, std::slice::from_ref(&row)).is_err());
        opt.momentum = 0.9;
        let invalid = TrainingRow {
            visits: &[0],
            ..row
        };
        assert!(opt.step(&mut net, &[row, invalid]).is_err());
        assert_eq!(opt.updates(), 1);
        assert_eq!(opt.velocity(), velocity);
        assert_eq!(net.weights(), before);
    }
}
