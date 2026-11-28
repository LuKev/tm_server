//! Bounded minimax with sound WDL-extremum pruning.

use crate::{Outcome, Player, Position};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub nodes: usize,
    pub depth: usize,
}

#[derive(Debug)]
pub struct Report<A> {
    pub actions: Vec<(A, Option<Outcome>)>,
    pub nodes: usize,
    pub cutoffs: usize,
}

struct Solver<'a> {
    root_owner: Player,
    limits: Limits,
    nodes: usize,
    cutoffs: usize,
    cancelled: &'a dyn Fn() -> bool,
    cache: HashMap<[u8; 16], Outcome>,
    ancestors: HashSet<[u8; 16]>,
}

impl Solver<'_> {
    fn visit<P: Position>(
        &mut self,
        position: &P,
        depth: usize,
    ) -> Result<Option<Outcome>, String> {
        if (self.cancelled)() {
            return Err("exact search cancelled".into());
        }
        if self.nodes >= self.limits.nodes {
            self.cutoffs += 1;
            return Ok(None);
        }
        self.nodes += 1;
        if let Some(value) = position.outcome(self.root_owner) {
            return Ok(Some(value));
        }
        let key = position.key();
        if let Some(value) = self.cache.get(&key) {
            return Ok(Some(*value));
        }
        if depth >= self.limits.depth || !self.ancestors.insert(key) {
            self.cutoffs += 1;
            return Ok(None);
        }
        let result = self.children(position, depth);
        self.ancestors.remove(&key);
        if let Ok(Some(value)) = result {
            self.cache.insert(key, value);
        }
        result
    }

    fn children<P: Position>(
        &mut self,
        position: &P,
        depth: usize,
    ) -> Result<Option<Outcome>, String> {
        let maximizing = position.decision_owner() == self.root_owner;
        let (mut best, decisive) = if maximizing {
            (Outcome::Loss, Outcome::Win)
        } else {
            (Outcome::Win, Outcome::Loss)
        };
        let actions = position.legal_actions();
        if actions.is_empty() {
            return Err("nonterminal position has no legal actions".into());
        }
        let mut complete = true;
        for action in actions {
            let mut child = position.clone();
            child.apply(&action)?;
            match self.visit(&child, depth + 1)? {
                // An extremum proves the parent even if another child is unknown.
                Some(value) if value == decisive => return Ok(Some(value)),
                Some(value) if maximizing => best = best.max(value),
                Some(value) => best = best.min(value),
                None => complete = false,
            }
        }
        Ok(complete.then_some(best))
    }
}

pub fn solve<P: Position>(
    position: &P,
    limits: Limits,
    cancelled: &dyn Fn() -> bool,
) -> Result<Report<P::Action>, String> {
    if limits.nodes == 0 || limits.depth == 0 || limits.depth > 256 {
        return Err("exact search requires positive limits and depth at most 256".into());
    }
    if position.outcome(position.decision_owner()).is_some() {
        return Err("exact search requires a nonterminal root".into());
    }
    let mut solver = Solver {
        root_owner: position.decision_owner(),
        limits,
        nodes: 0,
        cutoffs: 0,
        cancelled,
        cache: HashMap::new(),
        ancestors: HashSet::from([position.key()]),
    };
    let mut actions = Vec::new();
    for action in position.legal_actions() {
        let mut child = position.clone();
        child.apply(&action)?;
        actions.push((action, solver.visit(&child, 1)?));
    }
    if actions.is_empty() {
        return Err("nonterminal root has no legal actions".into());
    }
    Ok(Report {
        actions,
        nodes: solver.nodes,
        cutoffs: solver.cutoffs,
    })
}
