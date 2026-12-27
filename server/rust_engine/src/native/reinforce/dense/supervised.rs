//! Offline policy/value training from verified full-search self-play.
//! Play files share the competitive network layout, not the actor objective.
use super::*;
use crate::{native::TeacherLabel, objective::joint_loss, Outcome};

#[derive(Default, Debug)]
pub struct StudentMetrics {
    pub roots: u64,
    pub kl: f64,
    pub mse: f64,
    pub agree: f64,
}

struct Sample {
    state: State,
    moves: Vec<Move>,
    rows: Vec<Row>,
    dv: f64,
    ds: Vec<f64>,
}

pub struct SearchStudent {
    model: Policy,
    parent: Digest,
    buf: Activations,
    samples: Vec<Sample>,
    search_fraction: f64,
}

// Edges are backed up to the decision owner already, including same-seat
// continuations. This is the root's mean backed-up value, not its raw prior.
fn backed_up(label: &TeacherLabel, total: u64) -> Result<f64, String> {
    let mut sum = 0.;
    for &(_, visits, bits, _) in &label.3 {
        let q = f32::from_bits(bits);
        if !(-1.0..=1.0).contains(&q) {
            return Err("invalid search value".into());
        }
        sum += f64::from(q) * f64::from(visits);
    }
    Ok(sum / total as f64)
}

impl SearchStudent {
    pub fn new(parent: Option<(Policy, Digest)>, seed: u64, rate: f64) -> Result<Self, String> {
        if !rate.is_finite() || rate <= 0. {
            return Err("invalid student rate".into());
        }
        let (mut model, parent) = match parent {
            Some((model, id)) if model.recipe == Recipe::Competitive => (model, id),
            Some(_) => return Err("expected competitive play model".into()),
            None => (
                Policy::initial(seed, 2, rate, ZERO, Recipe::Competitive)?,
                ZERO,
            ),
        };
        model.first.fill(0.);
        model.second.fill(0.);
        model.updates = 0;
        model.rate = rate;
        Ok(Self {
            model,
            parent,
            buf: Activations::default(),
            samples: Vec::new(),
            search_fraction: 0.,
        })
    }

    /// Change only the training target. Always score against actual outcomes.
    pub fn with_search_fraction(mut self, fraction: f64) -> Result<Self, String> {
        if !(0.0..=1.0).contains(&fraction) || !self.samples.is_empty() || self.model.updates != 0 {
            return Err("invalid search fraction or training already started".into());
        }
        self.search_fraction = fraction;
        Ok(self)
    }

    pub fn forced(&self, p: &NativePosition) -> bool {
        payments::ordered(p).len() == 1
    }

    /// Labels are indexed by complete legal payment plans, not raw moves.
    /// The caller verifies the game and the outcome for the current decision owner.
    pub fn observe(
        &mut self,
        p: &NativePosition,
        label: &TeacherLabel,
        budget: u32,
        outcome: Outcome,
        train: bool,
        metrics: &mut StudentMetrics,
    ) -> Result<(), String> {
        let plans = payments::ordered(p);
        let (_, leader, key, edges) = label;
        if plans.len() < 2
            || payments::teacher::plan_id(&plans) != *key
            || !edges.windows(2).all(|e| e[0].0 < e[1].0)
        {
            return Err("mismatched teacher plans".into());
        }
        let mut visits = vec![0; plans.len()];
        let mut total = 0u64;
        for &(i, n, _, _) in edges {
            if i >= plans.len() || n == 0 {
                return Err("invalid visit".into());
            }
            visits[i] = n;
            total += u64::from(n);
        }
        if total != u64::from(budget) || budget == 0 || visits.get(*leader) != visits.iter().max() {
            return Err("invalid visit total or leader".into());
        }
        let mut scratch = Activations::default();
        let buf = if train { &mut self.buf } else { &mut scratch };
        let net = self.model.dense.as_ref().unwrap();
        let state = net.state(p, buf)?;
        let (moves, groups) = payments::PaymentGroups::rows(&plans);
        let rows: Vec<_> = moves.iter().map(|&a| row(p, a, Recipe::Faction)).collect();
        let scores = net.scores(&self.model, &rows, &moves, buf);
        let scores = groups.logits(
            &moves,
            scores.into_iter().map(|v| f64::from(v as f32)).collect(),
        );
        let probs = Policy::softmax(scores.clone());
        let logits: Vec<_> = scores.into_iter().map(|z| z as f32).collect();
        let v = value(&self.model, &state, &buf.heads[buf.heads.len() - HEAD..]) as f32;
        let loss = joint_loss(&logits, &visits, v, outcome)?;
        metrics.roots += 1;
        metrics.kl += loss.policy
            + edges
                .iter()
                .map(|e| {
                    let pi = f64::from(e.1) / total as f64;
                    pi * pi.ln()
                })
                .sum::<f64>();
        metrics.mse += loss.value;
        let top = logits[*leader];
        if logits.iter().all(|&l| l <= top) {
            metrics.agree += 1. / logits.iter().filter(|&&l| l == top).count() as f64;
        }
        if train {
            let mut grad = loss.value_gradient;
            if self.search_fraction > 0. {
                let search_grad = 2. * (f64::from(v) - backed_up(label, total)?);
                grad += self.search_fraction * (search_grad - grad);
            }
            let dv = -grad * (1. - f64::from(v).powi(2));
            let ds = groups.backward(
                &probs,
                loss.logit_gradient.into_iter().map(|g| -g).collect(),
            );
            self.samples.push(Sample {
                state,
                moves,
                rows,
                dv,
                ds,
            });
        }
        Ok(())
    }

    fn gradient(&self) -> Vec<f64> {
        let mut grad = vec![0.; self.model.weights.len()];
        self.model.dense.as_ref().unwrap().backprop(
            &self.buf,
            self.samples
                .iter()
                .map(|s| (&s.state, &s.moves[..], &s.rows[..], s.dv, s.ds.clone())),
            &mut grad,
        );
        grad
    }

    pub fn update(&mut self) -> Result<(), String> {
        if self.samples.is_empty() {
            return Err("empty student batch".into());
        }
        let grad = self.gradient();
        let n = self.samples.len();
        self.samples.clear();
        self.buf = Activations::default();
        self.model.updates += 1;
        self.model
            .adam_mean(grad, f64::from(self.model.updates), n as f64)
    }

    pub fn save(&self, out: &Path, run: Digest) -> Result<Digest, String> {
        if !self.samples.is_empty() || self.model.updates == 0 {
            return Err("unfinished student batch".into());
        }
        let mut data = self.model.recipe.format().0.to_vec();
        data.extend(self.parent);
        data.extend(run);
        data.extend(1f64.to_le_bytes());
        for w in &self.model.weights {
            data.extend(w.to_le_bytes());
        }
        artifact::publish(out, &artifact::framed(PLAY, data))?;
        let (model, id) = Policy::load(out)?;
        if model.weights != self.model.weights {
            return Err("play export mismatch".into());
        }
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_targets_use_visits_not_prior_and_leave_metrics_unchanged() {
        let (p, _, _) = crate::native::competitive_game(261263400000).unwrap();
        let key = payments::teacher::plan_id(&payments::ordered(&p));
        let mut label = (
            1f32.to_bits(),
            1,
            key,
            vec![(0, 1, 1f32.to_bits(), 0), (1, 3, (-1f32).to_bits(), 0)],
        );
        assert_eq!(backed_up(&label, 4).unwrap(), -0.5);
        for (fraction, dv) in [(0., 2.), (0.5, 0.5), (1., -1.)] {
            let mut s = SearchStudent::new(None, 41, 0.003)
                .unwrap()
                .with_search_fraction(fraction)
                .unwrap();
            let mut m = StudentMetrics::default();
            s.observe(&p, &label, 4, Outcome::Win, true, &mut m)
                .unwrap();
            assert_eq!(m.mse, 1.);
            assert_eq!(s.samples[0].dv, dv);
        }
        label.3[0].2 = f32::NAN.to_bits();
        assert!(backed_up(&label, 4).is_err());
    }

    #[test]
    fn joint_ascent_follows_search_and_owner_outcome() {
        let (p, _, _) = crate::native::competitive_game(261263400000).unwrap();
        let plans = payments::ordered(&p);
        let key = payments::teacher::plan_id(&plans);
        let target = (0, 1, key, vec![(0, 1, 0, 0), (1, 3, 0, 0)]);
        let mut s = SearchStudent::new(None, 41, 0.001).unwrap();
        let mut m = StudentMetrics::default();
        assert!(s.update().is_err());
        assert!(s
            .observe(&p, &target, 3, Outcome::Win, true, &mut m)
            .is_err());
        let mut wrong = target.clone();
        wrong.2 ^= 1;
        assert!(s
            .observe(&p, &wrong, 4, Outcome::Win, true, &mut m)
            .is_err());
        s.observe(&p, &target, 4, Outcome::Loss, true, &mut m)
            .unwrap();
        assert_eq!(m.agree, 1. / plans.len() as f64);
        assert_eq!(m.mse, 1.);
        s.update().unwrap();
        let mut next = StudentMetrics::default();
        s.observe(&p, &target, 4, Outcome::Loss, true, &mut next)
            .unwrap();
        assert!(next.kl < m.kl && next.mse < m.mse);
        let grad = s.gradient();
        for range in [
            0..super::super::super::SIZE,
            super::super::super::SIZE..WITH_VALUE,
            WITH_INVENTORY + OUTPUT..WITH_INVENTORY + TABLE,
        ] {
            let i = range
                .max_by(|&a, &b| grad[a].abs().total_cmp(&grad[b].abs()))
                .unwrap();
            let original = s.model.weights[i];
            let mut loss = |change: f64| {
                s.model.weights[i] = original + change;
                s.model.sync().unwrap();
                let mut stats = StudentMetrics::default();
                s.observe(&p, &target, 4, Outcome::Loss, false, &mut stats)
                    .unwrap();
                stats.kl + stats.mse
            };
            let observed = (loss(-0.002) - loss(0.002)) / 0.004;
            loss(0.);
            assert!(
                grad[i].abs() > 0.001 && (observed - grad[i]).abs() < 0.0002,
                "{i}: {observed} vs {}",
                grad[i]
            );
        }
    }
}
