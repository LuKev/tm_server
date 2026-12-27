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

pub(crate) mod retained;

pub trait Evaluator<P: Position> {
    /// A hash hit alone is not enough to reuse a prediction.
    fn same(&self, _a: &P, _b: &P) -> bool {
        false
    }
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
    /// Most visited next decision, if this branch searched a continuation.
    /// This may be the same player's decision, not necessarily an opponent.
    pub reply: Option<A>,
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
    Terminal(crate::Outcome, Option<f32>),
    Decision { value: f32, edges: Vec<Edge<A>> },
}

impl<A> Expansion<A> {
    fn value(&self) -> f32 {
        match self {
            Self::Pending => unreachable!("backup requires an expanded leaf"),
            Self::Terminal(outcome, _) => *outcome as i8 as f32,
            Self::Decision { value, .. } => *value,
        }
    }
}

#[derive(Default)]
struct SelectionOrder {
    order: Vec<usize>,
    tried: usize,
}

impl SelectionOrder {
    fn select<A>(&mut self, edges: &[Edge<A>], score: impl Fn(&Edge<A>) -> f64) -> usize {
        if self.order.is_empty() {
            self.order.extend(0..edges.len());
            self.order.sort_unstable_by(|&a, &b| {
                (edges[b].visits > 0)
                    .cmp(&(edges[a].visits > 0))
                    .then_with(|| edges[b].prior.total_cmp(&edges[a].prior))
            });
            self.tried = edges.iter().filter(|e| e.visits > 0).count();
        }
        // All untried edges have the same Q and divisor. Even after
        // rounding, later priors cannot yield a larger exploration score.
        // Keep checking equal scores, resolving ties by rank and input order.
        let mut best = 0;
        let mut top = f64::NEG_INFINITY;
        for (slot, &i) in self.order.iter().enumerate() {
            let v = score(&edges[i]);
            let prev = self.order[best];
            let cmp = v.total_cmp(&top);
            if slot >= self.tried && cmp.is_lt() {
                break;
            }
            if cmp.is_gt() || (cmp.is_eq() && (edges[i].rank, i) > (edges[prev].rank, prev)) {
                best = slot;
                top = v;
            }
        }
        let i = self.order[best];
        if best >= self.tried {
            self.order[self.tried..=best].rotate_right(1);
            self.tried += 1;
        }
        i
    }
}

#[test]
fn indexed_selection_matches_scan_even_for_collapsed_scores() {
    for n in [1usize, 8, 17, 113] {
        for mode in 0..4 {
            let mut active = SelectionOrder::default();
            let mut edges: Vec<_> = (0..n)
                .map(|i| Edge {
                    action: i,
                    child: None,
                    visits: u32::from(i % 7 == 2),
                    value_sum: 0.,
                    rank: (i % 6) as u64,
                    prior: match mode {
                        0 => 1. / n as f64,
                        1 => (i % 13) as f64 * 1e-24,
                        2 => (i % 5) as f64 / (5 * n) as f64,
                        _ => 1. / (i + 1) as f64,
                    },
                })
                .collect();
            for t in 1..=1024 {
                let score = |e: &Edge<usize>| {
                    let q = if e.visits == 0 { -0.25 } else { e.q() };
                    q + 1.5 * e.prior * (t as f64).sqrt() / (1. + f64::from(e.visits))
                };
                let scan = (0..n)
                    .max_by(|&a, &b| {
                        score(&edges[a])
                            .total_cmp(&score(&edges[b]))
                            .then_with(|| edges[a].rank.cmp(&edges[b].rank))
                    })
                    .unwrap();
                assert_eq!(active.select(&edges, score), scan);
                edges[scan].visits += 1;
                edges[scan].value_sum += (t % 9) as f64 / 4. - 1.;
            }
        }
    }
}

struct Node<P: Position> {
    selection: SelectionOrder,
    position: P,
    root_seed: u64,
    visits: u32,
    expansion: Expansion<P::Action>,
}

impl<P: Position> Node<P> {
    fn new(position: P, root_seed: u64) -> Self {
        Self {
            position,
            root_seed,
            visits: 0,
            expansion: Expansion::Pending,
            selection: SelectionOrder::default(),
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
    search_until(roots, config, root_seeds, evaluator, cancelled, &|| false)
}

// A soft clock returns the last fully backed-up simulation. Hard
// cancellation still returns an error, including during traversal.
pub(crate) fn search_until<P: Position>(
    roots: &[P],
    config: Config,
    root_seeds: &[u64],
    evaluator: &mut impl Evaluator<P>,
    cancelled: &dyn Fn() -> bool,
    expired: &dyn Fn() -> bool,
) -> Result<Vec<ResultAtRoot<P::Action>>, String> {
    run_search(
        roots, config, root_seeds, evaluator, cancelled, expired, None,
    )
}

pub(crate) fn run_search<P: Position>(
    roots: &[P],
    config: Config,
    root_seeds: &[u64],
    evaluator: &mut impl Evaluator<P>,
    cancelled: &dyn Fn() -> bool,
    expired: &dyn Fn() -> bool,
    mut carry: Option<retained::Carry<'_, P>>,
) -> Result<Vec<ResultAtRoot<P::Action>>, String> {
    if !config.c_puct.is_finite() || config.c_puct <= 0.0 {
        return Err("c_puct must be finite and positive".into());
    }
    if !root_seeds.is_empty() && roots.len() != root_seeds.len() {
        return Err("one seed per root is required".into());
    }
    let mut nodes = if let Some(tree) = carry.as_mut() {
        assert!(roots.len() == 1 && root_seeds.len() == 1 && config.root_noise.is_none());
        // Keep the seed that actually determined each inherited edge rank.
        std::mem::take(&mut tree.tree.0)
    } else {
        Vec::new()
    };
    let inherited = if carry.is_some() {
        retained::rebase(&mut nodes, &roots[0], |p| evaluator.same(p, &roots[0]))
    } else {
        0
    };
    if nodes.is_empty() {
        nodes = roots
            .iter()
            .enumerate()
            .map(|(i, p)| Node::new(p.clone(), root_seeds.get(i).copied().unwrap_or(config.seed)))
            .collect();
    }
    let (peer, stable) = match carry.as_ref().map(|c| &c.mode) {
        Some(retained::Mode::Teacher(peer)) => (peer.0.as_slice(), None),
        Some(retained::Mode::Play { stable, .. }) => (&[][..], Some(*stable)),
        None => (&[][..], None),
    };
    let mut cache = HashMap::new();
    let mut seen = HashMap::new();
    let solo = carry.is_some();
    let root_indices: Vec<_> = (0..roots.len()).collect();
    if cancelled() {
        return Err("search cancelled".into());
    }
    if solo {
        // Prefer this seat's own predictions when both trees match.
        seen.reserve(peer.len() + nodes.len());
        for (i, node) in peer.iter().chain(nodes.iter()).enumerate() {
            if matches!(node.expansion, Expansion::Decision { .. }) {
                seen.insert(node.position.key(), i);
            }
        }
        retained::expand_one(&mut nodes, 0, &mut seen, evaluator, peer)?;
    } else {
        expand(&mut nodes, &root_indices, &mut cache, evaluator)?;
    }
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
    let mut completed = 0;
    let mut paths: Vec<_> = root_indices
        .into_iter()
        .filter(|&i| !matches!(nodes[i].expansion, Expansion::Terminal(..)))
        .map(|i| (i, Vec::new()))
        .collect();
    let mut leaves = Vec::with_capacity(paths.len());
    let mut next_check = 0;
    for _ in 0..config.simulations {
        if cancelled() {
            return Err("search cancelled".into());
        }
        if expired() {
            break;
        }
        if let Some(allowed) = stable.filter(|_| completed == next_check) {
            if retained::locked(
                &nodes[0],
                allowed,
                completed,
                config.simulations,
                &mut next_check,
            ) {
                break;
            }
        }
        leaves.clear();
        for (root, path) in &mut paths {
            let mut leaf = *root;
            loop {
                let node = &mut nodes[leaf];
                let Expansion::Decision { edges, value } = &node.expansion else {
                    break;
                };
                let scale = f64::from(node.visits.max(1)).sqrt();
                let score = |e: &Edge<P::Action>| {
                    let q = if solo && e.visits == 0 {
                        f64::from(value.min(0.0))
                    } else {
                        e.q()
                    };
                    q + config.c_puct * e.prior * scale / (1.0 + f64::from(e.visits))
                };
                // Sorting pays off only when we repeatedly visit a wide decision.
                let index = if node.visits >= 4 && edges.len() >= 8 {
                    node.selection.select(edges, score)
                } else {
                    edges
                        .iter()
                        .enumerate()
                        .map(|(i, e)| (i, e, score(e)))
                        .max_by(|(_, a, x), (_, b, y)| {
                            x.total_cmp(y).then_with(|| a.rank.cmp(&b.rank))
                        })
                        .expect("expanded nonterminal node has edges")
                        .0
                };
                let edge = &edges[index];
                let child = match edge.child {
                    Some(child) => child,
                    None => {
                        let mut position = node.position.clone();
                        position.apply(&edge.action)?;
                        let seed = if solo { root_seeds[0] } else { node.root_seed };
                        let child = nodes.len();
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
            leaves.push(leaf);
        }
        if solo {
            if let Some(&leaf) = leaves.first() {
                retained::expand_one(&mut nodes, leaf, &mut seen, evaluator, peer)?;
            }
        } else {
            expand(&mut nodes, &leaves, &mut cache, evaluator)?;
        }
        for (&leaf, (_, path)) in leaves.iter().zip(&mut paths) {
            let from = nodes[leaf].position.decision_owner();
            let value = nodes[leaf].expansion.value();
            let mut other = None;
            for (parent, edge) in path.drain(..) {
                let to = nodes[parent].position.decision_owner();
                let backed = if to == from {
                    value
                } else {
                    *other.get_or_insert_with(|| {
                        let node = &mut nodes[leaf];
                        let compute = || {
                            node.position.outcome(to).map_or_else(
                                || perspective(value, from, to),
                                |outcome| outcome as i8 as f32,
                            )
                        };
                        // Repeated terminal visits need not redo final scoring.
                        if let Expansion::Terminal(_, cached) = &mut node.expansion {
                            *cached.get_or_insert_with(compute)
                        } else {
                            compute()
                        }
                    })
                };
                nodes[parent].visits += 1;
                let Expansion::Decision { edges, .. } = &mut nodes[parent].expansion else {
                    unreachable!("only decision nodes enter a backup path")
                };
                let edge = &mut edges[edge];
                edge.visits += 1;
                edge.value_sum += f64::from(backed);
            }
        }
        completed += 1;
    }
    let results = nodes[..roots.len()]
        .iter()
        .map(|node| {
            let root_value = node.expansion.value();
            let edges = match &node.expansion {
                Expansion::Decision { edges, .. } => {
                    debug_assert_eq!(
                        edges.iter().map(|e| e.visits).sum::<u32>(),
                        inherited + completed
                    );
                    edges.as_slice()
                }
                Expansion::Terminal(..) => &[],
                Expansion::Pending => unreachable!("root expansion precedes simulation"),
            };
            let choices = edges
                .iter()
                .map(|e| {
                    let q = e.q() as f32;
                    let reply = e.child.and_then(|index| {
                        let Expansion::Decision { edges, .. } = &nodes[index].expansion else {
                            return None;
                        };
                        edges
                            .iter()
                            .filter(|edge| edge.visits > 0)
                            .max_by(|a, b| {
                                a.visits
                                    .cmp(&b.visits)
                                    .then_with(|| (a.prior as f32).total_cmp(&(b.prior as f32)))
                                    .then_with(|| a.rank.cmp(&b.rank))
                            })
                            .map(|edge| edge.action.clone())
                    });
                    Choice {
                        action: e.action.clone(),
                        reply,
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
        .collect();
    if let Some(c) = carry {
        if let retained::Mode::Play { fresh, .. } = c.mode {
            *fresh = completed;
        }
        c.tree.0 = nodes;
    }
    Ok(results)
}

#[derive(Clone, Eq, PartialEq)]
struct Key([u8; 16], Vec<Vec<u8>>);

// Bucket by position, but still require identical ordered action keys.
impl std::hash::Hash for Key {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.0.hash(h);
    }
}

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
            nodes[i].expansion = Expansion::Terminal(value, None);
            continue;
        }
        let mut rows: Vec<_> = p
            .legal_actions()
            .into_iter()
            .map(|a| (P::action_key(&a), a))
            .collect();
        rows.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        if rows.is_empty() || rows.windows(2).any(|r| r[0].0 == r[1].0) {
            return Err("nonterminal action list must be nonempty and unique".into());
        }
        let (keys, actions): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        pending.push((i, Key(p.key(), keys), actions));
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
