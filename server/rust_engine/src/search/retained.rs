//! Each seat owns its subtree. Teachers sharing a model
//! can reuse the other seat's predictions, but never its visits or links.
use super::*;

pub(crate) struct Tree<P: Position>(pub(super) Vec<Node<P>>);

impl<P: Position> Default for Tree<P> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

pub(crate) struct Carry<'a, P: Position> {
    pub tree: &'a mut Tree<P>,
    pub mode: Mode<'a, P>,
}

pub(crate) enum Mode<'a, P: Position> {
    Teacher(&'a Tree<P>),
    Play {
        stable: fn(&P::Action) -> bool,
        fresh: &'a mut u32,
    },
}

fn lead(votes: impl Iterator<Item = u32>) -> (usize, u32) {
    let (mut best, mut high, mut second) = (0, 0, 0);
    for (index, n) in votes.enumerate() {
        if n > high {
            (best, second, high) = (index, high, n);
        } else {
            second = second.max(n);
        }
    }
    (best, high - second)
}

// Each new visit can change the lead by at most one. A tie is not
// sufficient: priors and tie ranks can still decide the winner.
pub(super) fn locked<P: Position>(
    root: &Node<P>,
    stable: fn(&P::Action) -> bool,
    spent: u32,
    limit: u32,
    next_check: &mut u32,
) -> bool {
    let Expansion::Decision { edges, .. } = &root.expansion else {
        return false;
    };
    let (best, gap) = lead(edges.iter().map(|e| e.visits));
    let remaining = limit - spent;
    if gap > remaining {
        *next_check = limit;
        return stable(&edges[best].action);
    }
    *next_check = spent + (remaining - gap) / 2 + 1;
    false
}

#[test]
fn strict_lead_certifies_exactly_the_unbeatable_winners() {
    for code in 0u32..512 {
        let votes = [code % 8, code / 8 % 8, code / 64];
        let (best, gap) = lead(votes.into_iter());
        for left in 0..=8 {
            let mut certain = true;
            for a in 0..=left {
                for b in 0..=left - a {
                    let extra = [a, b, left - a - b];
                    let final_votes = |i: usize| votes[i] + extra[i];
                    certain &= (0..3).all(|i| i == best || final_votes(best) > final_votes(i));
                    assert!(lead((0..3).map(final_votes)).1 <= gap + left);
                }
            }
            assert_eq!(certain, gap > left);
        }
    }
}

pub(super) fn rebase<P: Position>(
    tree: &mut Vec<Node<P>>,
    root: &P,
    same: impl Fn(&P) -> bool,
) -> u32 {
    let key = root.key();
    let Some(index) = tree.iter().position(|n| {
        n.position.key() == key
            && n.position.decision_owner() == root.decision_owner()
            && same(&n.position)
    }) else {
        tree.clear();
        return 0;
    };
    let mut map = vec![usize::MAX; tree.len()];
    map[index] = 0;
    let mut next = 0;
    for i in index..tree.len() {
        if map[i] == usize::MAX {
            continue;
        }
        map[i] = next;
        next += 1;
        if let Expansion::Decision { edges, .. } = &tree[i].expansion {
            for j in edges.iter().filter_map(|e| e.child) {
                assert!(j > i && map[j] == usize::MAX);
                map[j] = 0;
            }
        }
    }
    let mut i = 0;
    tree.retain_mut(|node| {
        let retain = map[i] != usize::MAX;
        i += 1;
        if retain {
            if let Expansion::Decision { edges, .. } = &mut node.expansion {
                for edge in edges {
                    edge.child = edge.child.map(|j| map[j]);
                }
            }
        }
        retain
    });
    assert_eq!(tree.len(), next);
    let Expansion::Decision { edges, .. } = &tree[0].expansion else {
        panic!("expected a live decision")
    };
    edges.iter().map(|e| e.visits).sum()
}

pub(super) fn expand_one<P: Position>(
    nodes: &mut [Node<P>],
    i: usize,
    seen: &mut HashMap<[u8; 16], usize>,
    eval: &mut impl Evaluator<P>,
    peer: &[Node<P>],
) -> Result<(), String> {
    if !matches!(nodes[i].expansion, Expansion::Pending) {
        return Ok(());
    }
    let p = &nodes[i].position;
    if let Some(v) = p.outcome(p.decision_owner()) {
        nodes[i].expansion = Expansion::Terminal(v, None);
        return Ok(());
    }
    let key = p.key();
    if let Some(&j) = seen.get(&key) {
        let src = peer.get(j).unwrap_or_else(|| &nodes[j - peer.len()]);
        let seed = nodes[i].root_seed;
        if src.position.decision_owner() == p.decision_owner() && eval.same(&src.position, p) {
            if j < peer.len() {
                seen.insert(key, peer.len() + i);
            }
            let Expansion::Decision { value, edges } = &src.expansion else {
                unreachable!()
            };
            let mut bytes = Vec::new();
            nodes[i].expansion = Expansion::Decision {
                value: *value,
                edges: edges
                    .iter()
                    .map(|e| Edge {
                        action: e.action.clone(),
                        rank: if src.root_seed == seed {
                            e.rank
                        } else {
                            bytes.clear();
                            P::append_action_key(&e.action, &mut bytes);
                            tie_rank(seed, key, &bytes)
                        },
                        prior: e.prior,
                        visits: 0,
                        value_sum: 0.,
                        child: None,
                    })
                    .collect(),
            };
            return Ok(());
        }
    }
    let actions = p.legal_actions();
    let mut bytes = Vec::with_capacity(actions.len() * 16);
    let mut rows: Vec<_> = actions
        .into_iter()
        .map(|a| {
            let start = bytes.len();
            P::append_action_key(&a, &mut bytes);
            (start..bytes.len(), a)
        })
        .collect();
    rows.sort_unstable_by(|a, b| bytes[a.0.clone()].cmp(&bytes[b.0.clone()]));
    if rows.is_empty()
        || rows
            .windows(2)
            .any(|r| bytes[r[0].0.clone()] == bytes[r[1].0.clone()])
    {
        return Err("invalid legal actions".into());
    }
    let (keys, actions): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
    let mut out = eval.evaluate(&[Request {
        position: p,
        actions: &actions,
    }])?;
    if out.len() != 1 {
        return Err("evaluation batch length mismatch".into());
    }
    let Evaluation { logits, value } = out.pop().unwrap();
    if logits.len() != actions.len()
        || logits.iter().any(|v| !v.is_finite())
        || !(-1.0..=1.0).contains(&value)
    {
        return Err("invalid logits or value".into());
    }
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let seed = nodes[i].root_seed;
    let mut edges: Vec<_> = actions
        .into_iter()
        .zip(keys)
        .zip(logits)
        .map(|((action, k), logit)| Edge {
            action,
            rank: tie_rank(seed, key, &bytes[k]),
            prior: (f64::from(logit) - f64::from(max)).exp(),
            child: None,
            visits: 0,
            value_sum: 0.,
        })
        .collect();
    let sum = edges.iter().map(|e| e.prior).sum::<f64>();
    for e in &mut edges {
        e.prior /= sum;
    }
    nodes[i].expansion = Expansion::Decision { value, edges };
    seen.insert(key, peer.len() + i);
    Ok(())
}

#[test]
fn transpositions_reuse_only_predictions_and_reject_key_collisions() {
    #[derive(Clone)]
    struct Pos(u8, crate::Player);
    impl Position for Pos {
        type Action = u8;
        fn decision_owner(&self) -> crate::Player {
            self.1
        }
        fn key(&self) -> [u8; 16] {
            [0; 16]
        }
        fn legal_actions(&self) -> Vec<u8> {
            vec![self.0]
        }
        fn action_key(a: &u8) -> Vec<u8> {
            vec![*a]
        }
        fn apply(&mut self, _: &u8) -> Result<(), String> {
            unreachable!()
        }
        fn outcome(&self, _: crate::Player) -> Option<crate::Outcome> {
            None
        }
    }
    struct Eval(u32);
    impl Evaluator<Pos> for Eval {
        fn same(&self, a: &Pos, b: &Pos) -> bool {
            a.0 == b.0
        }
        fn evaluate(&mut self, b: &[Request<'_, Pos>]) -> Result<Vec<Evaluation>, String> {
            assert_eq!(b.len(), 1);
            self.0 += 1;
            Ok(vec![Evaluation {
                logits: vec![0.],
                value: 0.25,
            }])
        }
    }
    let p = Pos(3, crate::Player::First);
    let mut nodes = vec![
        Node::new(p.clone(), 0),
        Node::new(p.clone(), 0),
        Node::new(p.clone(), 1),
        Node::new(Pos(3, p.1.other()), 1),
        Node::new(Pos(4, p.1.other()), 1),
    ];
    let mut seen = HashMap::new();
    let mut eval = Eval(0);
    expand_one(&mut nodes, 0, &mut seen, &mut eval, &[]).unwrap();
    let Expansion::Decision { edges, .. } = &mut nodes[0].expansion else {
        unreachable!()
    };
    edges[0].child = Some(1);
    edges[0].visits = 5;
    edges[0].value_sum = 1.;
    for (pos, expected) in [(p.clone(), 0), (Pos(3, p.1.other()), 1), (Pos(9, p.1), 1)] {
        let mut index = HashMap::from([([0; 16], 0)]);
        let mut receiver = vec![Node::new(pos.clone(), 42)];
        let mut counter = Eval(0);
        expand_one(&mut receiver, 0, &mut index, &mut counter, &nodes[..1]).unwrap();
        assert_eq!(counter.0, expected);
        let Expansion::Decision { edges, .. } = &receiver[0].expansion else {
            unreachable!()
        };
        let edge = &edges[0];
        assert_eq!(
            (edge.action, edge.visits, edge.value_sum, edge.child),
            (pos.0, 0, 0., None)
        );
        assert_eq!(edge.rank, tie_rank(42, [0; 16], &[pos.0]));
    }
    for i in 1..5 {
        expand_one(&mut nodes, i, &mut seen, &mut eval, &[]).unwrap();
        assert_eq!(eval.0, [0, 1, 1, 2, 3][i]);
        let Expansion::Decision { edges, value } = &nodes[i].expansion else {
            unreachable!()
        };
        assert_eq!(*value, 0.25);
        assert_eq!(
            edges[0].rank,
            tie_rank(nodes[i].root_seed, [0; 16], &[nodes[i].position.0])
        );
        assert_eq!(
            (
                edges[0].action,
                edges[0].child,
                edges[0].visits,
                edges[0].value_sum
            ),
            (nodes[i].position.0, None, 0, 0.)
        );
    }
    // Discard the previous root and its unrelated branches. All keys collide.
    let root = Pos(3, p.1.other());
    let Expansion::Decision { edges, .. } = &mut nodes[3].expansion else {
        unreachable!()
    };
    edges[0].child = Some(4);
    edges[0].visits = 2;
    assert_eq!(rebase(&mut nodes, &root, |x| eval.same(x, &root)), 2);
    assert_eq!(nodes.len(), 2);
    let Expansion::Decision { edges, .. } = &nodes[0].expansion else {
        unreachable!()
    };
    assert_eq!(edges[0].child, Some(1));
    assert_eq!(nodes[1].position.0, 4);
    assert_eq!(rebase(&mut nodes, &p, |x| eval.same(x, &p)), 0);
    assert!(nodes.is_empty());
}
