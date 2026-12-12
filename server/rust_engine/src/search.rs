//! AlphaZero PUCT with decision-owner-relative edge values.

use crate::random::Random;
use crate::{perspective, Position};
use std::collections::{HashMap, HashSet};

#[derive(Clone)]
pub struct Evaluation {
    pub logits: Vec<f32>,
    pub value: f32,
}

pub struct Request<'a, P: Position> {
    pub position: &'a P,
    pub actions: &'a [P::Action],
}

pub trait Evaluator<P: Position> {
    fn evaluate(&mut self, batch: &[Request<'_, P>]) -> Result<Vec<Evaluation>, String>;
}

#[derive(Clone, Copy, PartialEq)]
pub struct Config {
    pub simulations: u32,
    pub c_puct: f64,
    pub seed: u64,
    pub root_noise: Option<RootNoise>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct RootNoise {
    pub weight: f64,
    pub total_concentration: f64,
}

#[derive(Debug)]
pub struct Choice<A> {
    pub action: A,
    pub prior: f32,
    pub visits: u32,
    pub q: f32,
    rank: u64,
}

#[derive(Debug)]
pub struct ResultAtRoot<A> {
    pub choices: Vec<Choice<A>>,
    pub root_value: f32,
}

impl<A> ResultAtRoot<A> {
    pub fn visit_policy(&self, temperature: f64) -> Result<Vec<f32>, String> {
        if !temperature.is_finite() || temperature < 0.0 {
            return Err("temperature must be finite and nonnegative".into());
        }
        if self.choices.is_empty() {
            return Ok(Vec::new());
        }
        if temperature == 0.0 {
            let best = self
                .choices
                .iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| {
                    a.visits
                        .cmp(&b.visits)
                        .then_with(|| a.prior.total_cmp(&b.prior))
                        .then_with(|| a.rank.cmp(&b.rank))
                })
                .expect("nonempty choices")
                .0;
            let mut policy = vec![0.0; self.choices.len()];
            policy[best] = 1.0;
            return Ok(policy);
        }
        let max = self.choices.iter().map(|c| c.visits).max().unwrap_or(0);
        let weights: Vec<f64> = self
            .choices
            .iter()
            .map(|c| {
                if max == 0 {
                    f64::from(c.prior)
                } else if c.visits == 0 {
                    0.0
                } else {
                    ((f64::from(c.visits) / f64::from(max)).ln() / temperature).exp()
                }
            })
            .collect();
        let sum: f64 = weights.iter().sum();
        Ok(weights
            .into_iter()
            .map(|weight| (weight / sum) as f32)
            .collect())
    }
}

struct Edge<A> {
    action: A,
    child: Option<usize>,
    prior: f64,
    visits: u32,
    value_sum: f64,
    rank: u64,
}

impl<A> Edge<A> {
    fn q(&self) -> f64 {
        if self.visits == 0 {
            0.0
        } else {
            self.value_sum / f64::from(self.visits)
        }
    }
}

/// Expansion is monotone. Only decision nodes can gain children.
enum Expansion<A> {
    Pending,
    Terminal(crate::Outcome),
    Decision { value: f32, edges: Vec<Edge<A>> },
}

impl<A> Expansion<A> {
    fn value(&self) -> f32 {
        match self {
            Self::Pending => unreachable!("backup requires an expanded leaf"),
            Self::Terminal(outcome) => *outcome as i8 as f32,
            Self::Decision { value, .. } => *value,
        }
    }
}

struct Node<P: Position> {
    position: P,
    root_seed: u64,
    expansion: Expansion<P::Action>,
}

impl<P: Position> Node<P> {
    fn new(position: P, root_seed: u64) -> Self {
        Self {
            position,
            root_seed,
            expansion: Expansion::Pending,
        }
    }
}

/// One tree per root, with synchronized leaf batches and shared evaluation
/// deduplication. `root_seeds` may be empty to use the default seed for all roots.
pub fn search_batch<P: Position>(
    roots: &[P],
    config: Config,
    root_seeds: &[u64],
    evaluator: &mut impl Evaluator<P>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<ResultAtRoot<P::Action>>, String> {
    if !config.c_puct.is_finite() || config.c_puct <= 0.0 {
        return Err("c_puct must be finite and positive".into());
    }
    if !root_seeds.is_empty() && roots.len() != root_seeds.len() {
        return Err("one seed per root is required".into());
    }
    let mut nodes: Vec<_> = roots
        .iter()
        .enumerate()
        .map(|(i, p)| Node::new(p.clone(), root_seeds.get(i).copied().unwrap_or(config.seed)))
        .collect();
    let mut cache = HashMap::new();
    let root_indices: Vec<_> = (0..roots.len()).collect();
    if cancelled() {
        return Err("search cancelled".into());
    }
    expand(&mut nodes, &root_indices, &mut cache, evaluator)?;
    if let Some(noise) = config.root_noise {
        if !(0.0..=1.0).contains(&noise.weight)
            || !noise.total_concentration.is_finite()
            || noise.total_concentration <= 0.0
        {
            return Err("invalid root noise configuration".into());
        }
        if noise.weight > 0.0 {
            for root in &mut nodes {
                let mut random = Random(mix_seed(root.root_seed, root.position.key()));
                let Expansion::Decision { edges, .. } = &mut root.expansion else {
                    continue;
                };
                if edges.len() < 2 {
                    continue;
                }
                let shape = noise.total_concentration / edges.len() as f64;
                let logs: Vec<_> = edges.iter().map(|_| random.log_gamma(shape)).collect();
                let max = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                if !max.is_finite() {
                    return Err("root noise underflow".into());
                }
                let weights: Vec<_> = logs.into_iter().map(|x| (x - max).exp()).collect();
                let sum: f64 = weights.iter().sum();
                for (edge, weight) in edges.iter_mut().zip(weights) {
                    edge.prior = (1.0 - noise.weight) * edge.prior + noise.weight * weight / sum;
                }
            }
        }
    }
    for _ in 0..config.simulations {
        if cancelled() {
            return Err("search cancelled".into());
        }
        let mut frontiers = Vec::new();
        for i in 0..roots.len() {
            if matches!(nodes[i].expansion, Expansion::Terminal(_)) {
                continue;
            }
            let mut path = Vec::new();
            let mut leaf = i;
            while let Expansion::Decision { edges, .. } = &nodes[leaf].expansion {
                let scale = f64::from(edges.iter().map(|e| e.visits).sum::<u32>().max(1)).sqrt();
                let score = |e: &Edge<P::Action>| {
                    e.q() + config.c_puct * e.prior * scale / (1.0 + f64::from(e.visits))
                };
                let (index, edge) = edges
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| {
                        score(a)
                            .total_cmp(&score(b))
                            .then_with(|| a.rank.cmp(&b.rank))
                    })
                    .expect("expanded nonterminal node has edges");
                let child = match edge.child {
                    Some(child) => child,
                    None => {
                        let mut position = nodes[leaf].position.clone();
                        position.apply(&edge.action)?;
                        let child = nodes.len();
                        let seed = nodes[leaf].root_seed;
                        nodes.push(Node::new(position, seed));
                        let Expansion::Decision { edges, .. } = &mut nodes[leaf].expansion else {
                            unreachable!("only decisions link to children")
                        };
                        edges[index].child = Some(child);
                        child
                    }
                };
                path.push((leaf, index));
                leaf = child;
                if cancelled() {
                    return Err("search cancelled".into());
                }
            }
            frontiers.push((leaf, path));
        }
        let leaves: Vec<_> = frontiers.iter().map(|(leaf, _)| *leaf).collect();
        expand(&mut nodes, &leaves, &mut cache, evaluator)?;
        for (leaf, path) in frontiers {
            let from = nodes[leaf].position.decision_owner();
            let value = nodes[leaf].expansion.value();
            for (parent, edge) in path {
                let to = nodes[parent].position.decision_owner();
                let backed = nodes[leaf].position.outcome(to).map_or_else(
                    || perspective(value, from, to),
                    |outcome| outcome as i8 as f32,
                );
                let Expansion::Decision { edges, .. } = &mut nodes[parent].expansion else {
                    unreachable!("only decision nodes enter a backup path")
                };
                let edge = &mut edges[edge];
                edge.visits += 1;
                edge.value_sum += f64::from(backed);
            }
        }
    }
    Ok(nodes
        .into_iter()
        .take(roots.len())
        .map(|node| {
            let root_value = node.expansion.value();
            let edges = match node.expansion {
                Expansion::Decision { edges, .. } => {
                    debug_assert_eq!(
                        edges.iter().map(|e| e.visits).sum::<u32>(),
                        config.simulations
                    );
                    edges
                }
                Expansion::Terminal(_) => Vec::new(),
                Expansion::Pending => unreachable!("root expansion precedes simulation"),
            };
            let choices = edges
                .into_iter()
                .map(|e| {
                    let q = e.q() as f32;
                    Choice {
                        action: e.action,
                        prior: e.prior as f32,
                        visits: e.visits,
                        q,
                        rank: e.rank,
                    }
                })
                .collect();
            ResultAtRoot {
                choices,
                root_value,
            }
        })
        .collect())
}

type Key = ([u8; 16], Vec<Vec<u8>>);

fn expand<P: Position>(
    nodes: &mut [Node<P>],
    indices: &[usize],
    cache: &mut HashMap<Key, Evaluation>,
    evaluator: &mut impl Evaluator<P>,
) -> Result<(), String> {
    let mut pending = Vec::new();
    for &i in indices {
        if !matches!(nodes[i].expansion, Expansion::Pending) {
            continue;
        }
        let p = &nodes[i].position;
        if let Some(value) = p.outcome(p.decision_owner()) {
            nodes[i].expansion = Expansion::Terminal(value);
            continue;
        }
        let mut actions = p.legal_actions();
        actions.sort_by_cached_key(P::action_key);
        let action_keys: Vec<_> = actions.iter().map(P::action_key).collect();
        if actions.is_empty() || action_keys.iter().collect::<HashSet<_>>().len() != actions.len() {
            return Err("nonterminal action list must be nonempty and unique".into());
        }
        pending.push((i, (p.key(), action_keys), actions));
    }
    let mut seen = HashSet::new();
    let misses: Vec<_> = pending
        .iter()
        .filter(|(_, key, _)| !cache.contains_key(key) && seen.insert(key))
        .collect();
    if !misses.is_empty() {
        let requests: Vec<_> = misses
            .iter()
            .map(|(i, _, actions)| Request {
                position: &nodes[*i].position,
                actions,
            })
            .collect();
        let results = evaluator.evaluate(&requests)?;
        if results.len() != requests.len() {
            return Err("evaluation batch length mismatch".into());
        }
        for ((_, key, actions), evaluation) in misses.into_iter().zip(results) {
            if evaluation.logits.len() != actions.len()
                || evaluation.logits.iter().any(|x| !x.is_finite())
                || !(-1.0..=1.0).contains(&evaluation.value)
            {
                return Err("invalid logits or value".into());
            }
            cache.insert(key.clone(), evaluation);
        }
    }
    for (i, key, actions) in pending {
        let evaluation = &cache[&key];
        let max = evaluation
            .logits
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max);
        let weights: Vec<_> = evaluation
            .logits
            .iter()
            .map(|&x| (f64::from(x) - f64::from(max)).exp())
            .collect();
        let sum: f64 = weights.iter().sum();
        let node = &mut nodes[i];
        node.expansion = Expansion::Decision {
            value: evaluation.value,
            edges: actions
                .into_iter()
                .zip(weights)
                .zip(key.1)
                .map(|((action, weight), action_key)| Edge {
                    action,
                    child: None,
                    prior: weight / sum,
                    visits: 0,
                    value_sum: 0.0,
                    rank: tie_rank(node.root_seed, key.0, &action_key),
                })
                .collect(),
        };
    }
    Ok(())
}

fn mix_seed(seed: u64, key: [u8; 16]) -> u64 {
    let a = u64::from_le_bytes(key[..8].try_into().unwrap());
    let b = u64::from_le_bytes(key[8..].try_into().unwrap());
    let mut value = seed ^ a ^ b.wrapping_add(0x9e3779b97f4a7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
    value ^ (value >> 31)
}

fn tie_rank(seed: u64, key: [u8; 16], action_key: &[u8]) -> u64 {
    let hash = mix_seed(seed, key)
        .to_le_bytes()
        .iter()
        .chain(action_key)
        .fold(0xcbf29ce484222325u64, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    mix_seed(hash, key)
}
