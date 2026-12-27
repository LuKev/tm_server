//! Offline alpha-beta on the same bundled legal decisions as the MCTS actor.
//! A completed depth is a result on plans, not a proof over atomic game moves.
use super::{
    payments::{ordered, PaymentGroups, Plan},
    reinforce::Policy,
};
use crate::{
    game::Decision,
    position::{Move, NativePosition, Stage},
    Player, Position,
};
use std::{collections::HashMap, time::Instant};

/// Both sides bypass mandatory plan confirmations in the timed arena.
pub fn sole_plan(p: &NativePosition) -> Option<Vec<Move>> {
    let plans = ordered(p);
    (plans.len() == 1).then(|| plans[0].moves().collect())
}

#[derive(Default)]
pub struct Report {
    pub choice: Vec<Move>,
    pub depth: u8,
    pub nodes: usize,
    pub hits: usize,
    pub terminals: usize,
    pub changes: usize,
    pub max_atomic: usize,
    pub timeout: bool,
    pub horizon_free: bool,
    pub ledger_calls: usize,
    pub ledger_ns: u64,
}

/// Fitted from solved self-play siblings. No coefficients are built into play.
#[derive(Clone, Copy)]
pub struct Margin(pub [f64; 8]);

/// Current scoring components in decision-owner order, without future awards.
pub fn ledger_features(p: &NativePosition) -> Result<[f64; 6], String> {
    let Stage::Play(g) = p.stage() else {
        return Err("margin evaluation requires a play position".into());
    };
    let owner = p.decision_owner();
    let (board, unpaid) = g.scoring_snapshot();
    let seat = |s: Player| {
        let i = s.index();
        let b = &board[i];
        [
            f64::from(g.wallet(s).points),
            b.largest_area as f64,
            b.area_vp as f64,
            b.cult_vp as f64,
            b.resource_vp as f64,
            f64::from(unpaid[i]),
        ]
    };
    let a = seat(owner);
    let b = seat(owner.other());
    Ok(std::array::from_fn(|i| a[i] - b[i]))
}

/// Offline position model. The current score includes unclaimed pass
/// points, but not the value of any possible future investments.
pub fn remaining_features(p: &NativePosition, policy: &Policy) -> Result<Vec<f32>, String> {
    let mut x = vec![policy.position_value(p, p.decision_owner())?];
    x.extend(ledger_features(p)?.map(|n| n as f32));
    let enc = crate::features::encode(p, &[])?;
    x.extend(enc.global);
    x.extend(
        enc.spatial
            .chunks_exact(crate::features::CELLS)
            .skip(9)
            .take(10)
            .map(|plane| plane.iter().sum::<f32>()),
    );
    Ok(x)
}

impl Margin {
    pub fn evaluate(&self, p: &NativePosition, owner_value: f32) -> Result<f64, String> {
        let owner = p.decision_owner();
        let mut gap = self.0[0] + self.0[1] * f64::from(owner_value);
        for (delta, w) in ledger_features(p)?.into_iter().zip(&self.0[2..]) {
            gap += w * delta;
        }
        if !gap.is_finite() {
            return Err("nonfinite margin".into());
        }
        Ok(if owner == Player::First { gap } else { -gap })
    }
}

#[derive(Clone, Copy)]
enum Bound {
    Exact,
    Lower,
    Upper,
}

#[derive(Clone, Copy)]
struct Entry {
    depth: u8,
    extension: u8,
    value: f64,
    bound: Bound,
    choice: Plan,
    heuristic: bool,
}

struct Search<'a> {
    policy: &'a Policy,
    margin: Option<Margin>,
    stop: &'a dyn Fn() -> bool,
    policy_order: bool,
    cache: bool,
    table: HashMap<Vec<u8>, Entry>,
    stats: Report,
}

fn order(policy: &Policy, p: &NativePosition, plans: &mut [Plan]) -> Result<(), String> {
    if plans.len() < 2 {
        return Ok(());
    }
    let (moves, groups) = PaymentGroups::rows(plans);
    let e = policy.evaluate(p, &moves, false)?;
    let scores = groups.logits(&moves, e.logits.into_iter().map(f64::from).collect());
    if scores.iter().any(|v| !v.is_finite()) {
        return Err("nonfinite logit".into());
    }
    let mut ranked: Vec<_> = scores.into_iter().zip(plans.iter().copied()).collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (plan, (_, mv)) in plans.iter_mut().zip(ranked) {
        *plan = mv;
    }
    Ok(())
}

// Every score is from seat one's perspective. A proved terminal win/loss
// outranks even a saturated prediction; use VP only to break terminal ties.
fn terminal(margin: i64) -> f64 {
    if margin == 0 {
        0.
    } else {
        margin.signum() as f64 * 2. + margin as f64 / 65536.
    }
}

impl Search<'_> {
    fn visit(
        &mut self,
        p: &NativePosition,
        depth: u8,
        extension: u8,
        atomic: usize,
        mut alpha: f64,
        mut beta: f64,
    ) -> Result<Option<(f64, Option<Plan>, bool)>, String> {
        if (self.stop)() {
            return Ok(None);
        }
        self.stats.nodes += 1;
        self.stats.max_atomic = self.stats.max_atomic.max(atomic);
        let pending = if let Stage::Play(g) = p.stage() {
            if let Some(scores) = g.scores() {
                self.stats.terminals += 1;
                let diff = scores[0].total_vp - scores[1].total_vp;
                let score = if self.margin.is_some() {
                    diff as f64
                } else {
                    terminal(diff)
                };
                return Ok(Some((score, None, false)));
            }
            !matches!(g.decision(), Decision::Main(_))
        } else {
            false
        };
        if depth == 0 && (!pending || extension == 0) {
            if let Some(model) = self.margin {
                let v = self.policy.position_value(p, p.decision_owner())?;
                let start = Instant::now();
                let score = model.evaluate(p, v)?;
                self.stats.ledger_calls += 1;
                self.stats.ledger_ns += start.elapsed().as_nanos() as u64;
                return Ok(Some((score, None, true)));
            }
            let v = self.policy.position_value(p, Player::First)?;
            if !(-1.0..=1.0).contains(&v) {
                return Err("invalid leaf".into());
            }
            return Ok(Some((f64::from(v), None, true)));
        }
        let key = p.canonical_state();
        let prev = self.table.get(&key).copied();
        if let Some(e) = prev.filter(|e| e.depth == depth && e.extension == extension) {
            if match e.bound {
                Bound::Exact => true,
                Bound::Lower => e.value >= beta,
                Bound::Upper => e.value <= alpha,
            } {
                self.stats.hits += 1;
                return Ok(Some((e.value, Some(e.choice), e.heuristic)));
            }
        }
        let mut plans = ordered(p);
        if self.policy_order {
            order(self.policy, p, &mut plans)?;
        }
        if let Some(i) = prev.and_then(|e| plans.iter().position(|m| *m == e.choice)) {
            plans[..=i].rotate_right(1);
        }
        let max = p.decision_owner() == Player::First;
        let mut best = if max {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
        let mut choice = None;
        let mut heuristic = false;
        let window = (alpha, beta);
        for plan in plans {
            let mut next = p.clone();
            plan.apply(&mut next)?;
            let ext = if depth == 0 { extension - 1 } else { extension };
            let Some((value, _, approx)) = self.visit(
                &next,
                depth.saturating_sub(1),
                ext,
                atomic + plan.moves().count(),
                alpha,
                beta,
            )?
            else {
                return Ok(None);
            };
            heuristic |= approx;
            if (max && value > best) || (!max && value < best) {
                best = value;
                choice = Some(plan);
            }
            if max {
                alpha = alpha.max(best);
            } else {
                beta = beta.min(best);
            }
            if alpha >= beta {
                break;
            }
        }
        let choice = choice.ok_or("no plan at nonterminal")?;
        if self.cache {
            let bound = if best <= window.0 {
                Bound::Upper
            } else if best >= window.1 {
                Bound::Lower
            } else {
                Bound::Exact
            };
            self.table.insert(
                key,
                Entry {
                    depth,
                    extension,
                    value: best,
                    bound,
                    choice,
                    heuristic,
                },
            );
        }
        Ok(Some((best, Some(choice), heuristic)))
    }
}

/// Full-window offline label in the requested seat's frame. The depth counts
/// plans, not changes of seat. A static leaf is not a proved result.
pub fn teacher(
    policy: &Policy,
    p: &NativePosition,
    seat: Player,
    depth: u8,
) -> Result<(f64, usize, bool), String> {
    let mut search = Search {
        policy,
        margin: None,
        stop: &|| false,
        policy_order: false,
        cache: true,
        table: HashMap::new(),
        stats: Report::default(),
    };
    let (v, _, heuristic) = search
        .visit(p, depth, 0, 0, f64::NEG_INFINITY, f64::INFINITY)?
        .ok_or("incomplete teacher search")?;
    let score = if seat == Player::First { v } else { -v };
    Ok((score, search.stats.nodes, !heuristic))
}

/// One terminal-only attempt on payment plans. Never return a heuristic
/// cutoff or reuse its scores in the separate MCTS fallback.
pub fn finish(
    policy: &Policy,
    p: &NativePosition,
    stop: &dyn Fn() -> bool,
) -> Result<Option<Vec<Move>>, String> {
    let mut s = Search {
        policy,
        margin: None,
        stop,
        policy_order: false,
        cache: true,
        table: HashMap::new(),
        stats: Report::default(),
    };
    let result = s.visit(p, 32, 0, 0, f64::NEG_INFINITY, f64::INFINITY)?;
    match result {
        Some((_, Some(plan), false)) if !stop() => Ok(Some(plan.moves().collect())),
        _ => Ok(None),
    }
}

pub fn choose(
    policy: &Policy,
    p: &NativePosition,
    policy_order: bool,
    stop: &dyn Fn() -> bool,
) -> Result<Report, String> {
    iterative(policy, p, policy_order, None, stop)
}

pub fn iterative(
    policy: &Policy,
    p: &NativePosition,
    policy_order: bool,
    margin: Option<Margin>,
    stop: &dyn Fn() -> bool,
) -> Result<Report, String> {
    let mut plans = ordered(p);
    order(policy, p, &mut plans)?;
    let mut previous = *plans.first().ok_or("no plans")?;
    let mut s = Search {
        policy,
        margin,
        stop,
        policy_order,
        cache: true,
        table: HashMap::new(),
        stats: Report::default(),
    };
    for depth in 1..=32 {
        let Some((_, best, approx)) = s.visit(p, depth, 4, 0, f64::NEG_INFINITY, f64::INFINITY)?
        else {
            s.stats.timeout = true;
            break;
        };
        if stop() {
            s.stats.timeout = true;
            break;
        }
        let best = best.ok_or("terminal root")?;
        if s.stats.depth > 0 && previous != best {
            s.stats.changes += 1;
        }
        previous = best;
        s.stats.depth = depth;
        s.stats.horizon_free = !approx;
        if !approx {
            break;
        }
    }
    s.stats.choice = previous.moves().collect();
    Ok(s.stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::Faction;
    use std::cell::Cell;

    fn brute(p: &NativePosition, model: &Policy, depth: u8) -> f64 {
        if depth == 0 {
            return f64::from(model.position_value(p, Player::First).unwrap());
        }
        let max = p.decision_owner() == Player::First;
        ordered(p)
            .into_iter()
            .map(|m| {
                let mut q = p.clone();
                m.apply(&mut q).unwrap();
                brute(&q, model, depth - 1)
            })
            .reduce(if max { f64::max } else { f64::min })
            .unwrap()
    }

    #[test]
    fn opening_search_matches_exhaustive_with_both_owners() {
        let policy = Policy::test_dense();
        let mut p = NativePosition::sample([Faction::Giants, Faction::Witches], 42).unwrap();
        for _ in 0..2 {
            let value = brute(&p, &policy, 3);
            for seat in Player::ALL {
                let (score, nodes, closed) = teacher(&policy, &p, seat, 3).unwrap();
                assert_eq!(score, if seat == Player::First { value } else { -value });
                assert!(nodes > 1 && !closed);
            }
            for cache in [false, true] {
                for policy_order in [false, true] {
                    let mut search = Search {
                        policy: &policy,
                        margin: None,
                        stop: &|| false,
                        policy_order,
                        cache,
                        table: HashMap::new(),
                        stats: Report::default(),
                    };
                    for (a, b) in [
                        (value - 2., value - 1.),
                        (value + 1., value + 2.),
                        (-10., 10.),
                    ] {
                        let (score, choice, _) = search.visit(&p, 3, 0, 0, a, b).unwrap().unwrap();
                        if a < value && value < b {
                            assert_eq!(score, value);
                            let mut q = p.clone();
                            choice.unwrap().apply(&mut q).unwrap();
                            assert_eq!(brute(&q, &policy, 2), value);
                        }
                    }
                }
            }
            ordered(&p)[0].apply(&mut p).unwrap();
        }
    }

    #[test]
    fn margin_search_keeps_seat_one_units_across_owner_changes_and_terminal() {
        use crate::game::{Action::Economic, EconomicAction::Pass};
        let policy = Policy::test_dense();
        let mut p = NativePosition::sample([Faction::Giants, Faction::Witches], 42).unwrap();
        let model = Margin([2., 3., 1., 0., 1., 1., 1., 1.]);
        for _ in 0..128 {
            if matches!(p.stage(),Stage::Play(g) if g.rounds().round()==6 && g.rounds().pass_choices().contains(&None))
            {
                break;
            }
            let moves = p.legal_actions();
            let m = moves
                .iter()
                .find(|m| matches!(m, Move::Play(Economic(Pass(_)))))
                .unwrap_or(&moves[0]);
            p.apply(m).unwrap();
        }
        let mut search = Search {
            policy: &policy,
            margin: Some(model),
            stop: &|| false,
            policy_order: true,
            cache: true,
            table: HashMap::new(),
            stats: Report::default(),
        };
        for _ in 0..2 {
            let Stage::Play(g) = p.stage() else { panic!() };
            let (board, unpaid) = g.scoring_snapshot();
            let gap =
                (board[0].total_vp - board[1].total_vp) as f64 + f64::from(unpaid[0] - unpaid[1]);
            let first = p.decision_owner() == Player::First;
            assert_eq!(
                model.evaluate(&p, 0.5).unwrap(),
                gap + if first { 3.5 } else { -3.5 }
            );
            let v = search
                .visit(&p, 1, 0, 0, f64::NEG_INFINITY, f64::INFINITY)
                .unwrap()
                .unwrap()
                .0;
            let brute = ordered(&p)
                .into_iter()
                .map(|m| {
                    let mut q = p.clone();
                    m.apply(&mut q).unwrap();
                    if let Stage::Play(g) = q.stage() {
                        if let Some(s) = g.scores() {
                            return (s[0].total_vp - s[1].total_vp) as f64;
                        }
                    }
                    model
                        .evaluate(&q, policy.position_value(&q, q.decision_owner()).unwrap())
                        .unwrap()
                })
                .reduce(if first { f64::max } else { f64::min })
                .unwrap();
            assert_eq!(v, brute);
            p.apply(&Move::Play(Economic(Pass(None)))).unwrap();
        }
        assert!(search.stats.ledger_calls > 0 && search.stats.terminals > 0);
        assert!(p.outcome(Player::First).is_some());
    }

    #[test]
    fn interrupted_finish_never_claims_a_proof() {
        let policy = Policy::test_policy();
        let p = NativePosition::sample([Faction::Giants, Faction::Witches], 72).unwrap();
        let calls = Cell::new(0);
        assert!(finish(&policy, &p, &|| {
            calls.set(calls.get() + 1);
            calls.get() > 4
        })
        .unwrap()
        .is_none());
        assert_eq!(calls.get(), 5);
    }

    #[test]
    fn timed_mcts_matches_fixed_at_every_complete_boundary() {
        let policy = Policy::test_dense();
        let p = NativePosition::sample([Faction::Giants, Faction::Witches], 72).unwrap();
        for n in [0, 1, 17, 256] {
            let calls = Cell::new(0);
            let (choice, count) = policy
                .timed_plan(&p, 31, &|| {
                    calls.set(calls.get() + 1);
                    calls.get() > n
                })
                .unwrap();
            assert_eq!(count, n);
            assert_eq!(choice, policy.choose_plan(&p, n, 31, &|| false).unwrap());
        }
    }

    #[test]
    fn cancellation_falls_back_or_keeps_completed_iteration() {
        let policy = Policy::test_policy();
        let p = NativePosition::sample([Faction::Nomads, Faction::Engineers], 1).unwrap();
        for (limit, depth) in [(0, 0), (ordered(&p).len() + 4, 1)] {
            let calls = Cell::new(0);
            let report = choose(&policy, &p, true, &|| {
                calls.set(calls.get() + 1);
                calls.get() > limit
            })
            .unwrap();
            assert!(report.timeout);
            assert_eq!(report.depth, depth);
            assert!(ordered(&p)
                .iter()
                .any(|m| m.moves().eq(report.choice.iter().copied())));
        }
    }
}
