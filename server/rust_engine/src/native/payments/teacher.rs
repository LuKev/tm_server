//! Fixed-policy competitive self-play. One tree per seat, one model per game.
use super::*;
use crate::search::retained::{Carry, Mode, Tree};

pub type TeacherLabel = (u32, usize, u64, Vec<(usize, u32, u32, u32)>);

/// Draw one visit uniformly without altering the teacher distribution or leader.
pub fn sample_visit(label: &TeacherLabel, seed: u64) -> usize {
    let total = label.3.iter().map(|e| e.1 as usize).sum();
    let mut ticket = crate::random::Random(seed).index(total);
    for &(i, n, _, _) in &label.3 {
        if ticket < n as usize {
            return i;
        }
        ticket -= n as usize;
    }
    unreachable!("every visit belongs to an edge")
}

pub struct TreeTeacher<'a> {
    policy: &'a Policy,
    trees: [Tree<SearchPosition<'static>>; 2],
}

impl<'a> TreeTeacher<'a> {
    pub fn new(policy: &'a Policy) -> Self {
        Self {
            policy,
            trees: Default::default(),
        }
    }

    /// The label records the search winner before the final burn check. The
    /// replay records what was actually played, including all payment moves.
    pub fn step(
        &mut self,
        p: &NativePosition,
        seed: u64,
        depth: u32,
    ) -> Result<(Vec<Move>, u32, u32, Option<TeacherLabel>), String> {
        self.step_with_sample(p, seed, depth, None)
    }

    pub fn step_with_sample(
        &mut self,
        p: &NativePosition,
        seed: u64,
        depth: u32,
        sample: Option<u64>,
    ) -> Result<(Vec<Move>, u32, u32, Option<TeacherLabel>), String> {
        if !(1..=4096).contains(&depth) {
            return Err("invalid teacher budget".into());
        }
        let options = plans(p);
        if options.len() == 1 {
            return Ok((options[0].moves().collect(), 0, 0, None));
        }
        let [a, b] = &mut self.trees;
        let (tree, peer) = if p.decision_owner() == Player::First {
            (a, b)
        } else {
            (b, a)
        };
        let root = SearchPosition(p.clone(), None, None);
        let mut actor = Actor::new(self.policy);
        let result = search::run_search(
            &[root],
            super::super::run::config(depth, false),
            &[seed],
            &mut actor,
            &|| false,
            &|| false,
            Some(Carry {
                tree,
                mode: Mode::Teacher(peer),
            }),
        )?
        .pop()
        .unwrap();
        let prior = result
            .choices
            .iter()
            .map(|e| e.visits)
            .sum::<u32>()
            .checked_sub(depth)
            .ok_or("missing teacher visits")?;
        let best = result
            .visit_policy(0.)?
            .iter()
            .position(|&v| v > 0.)
            .unwrap();
        let plans: Vec<_> = result.choices.iter().map(|c| c.action).collect();
        let edges = result
            .choices
            .iter()
            .enumerate()
            .filter(|(_, e)| e.visits > 0)
            .map(|(i, e)| (i, e.visits, e.q.to_bits(), e.prior.to_bits()))
            .collect();
        let label = (result.root_value.to_bits(), best, plan_id(&plans), edges);
        let pick = sample.map_or(best, |s| sample_visit(&label, s));
        Ok((play_plan(p, &result, pick)?, prior, depth, Some(label)))
    }
}

#[test]
fn sample_counts_visits_on_sparse_edges_and_ignores_the_leader() {
    let label = (0, 5, 0, vec![(2, 1, 0, 0), (5, 3, 0, 0)]);
    for seed in 0..64 {
        let expected = if crate::random::Random(seed).next_u64() % 4 == 0 {
            2
        } else {
            5
        };
        assert_eq!(sample_visit(&label, seed), expected);
    }
}

pub(in crate::native) fn plan_id(actions: &[Plan]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for a in actions {
        SearchPosition::action_key(a).hash(&mut h);
    }
    h.finish()
}

impl Policy {
    pub fn checked_plans(&self, p: &NativePosition) -> (u64, Vec<Vec<Move>>, Vec<u32>) {
        let actions = ordered(p);
        let mut actor = Actor::new(self);
        let pos = SearchPosition(p.clone(), None, None);
        let e = actor
            .evaluate(&[Request {
                position: &pos,
                actions: &actions,
            }])
            .unwrap()
            .remove(0);
        let max = e.logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let exps: Vec<_> = e
            .logits
            .into_iter()
            .map(|x| (f64::from(x) - f64::from(max)).exp())
            .collect();
        let sum = exps.iter().sum::<f64>();
        let priors = exps.iter().map(|x| ((x / sum) as f32).to_bits()).collect();
        (
            plan_id(&actions),
            actions.iter().map(|a| a.moves().collect()).collect(),
            priors,
        )
    }
}
