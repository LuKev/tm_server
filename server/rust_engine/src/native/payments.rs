//! A search edge is a purchase, including any compulsory payment. Replay
//! still sees ordinary native moves; neither rules nor checkpoint rows change.
pub(super) mod bank;
pub(super) mod teacher;
use super::reinforce::Policy;
use crate::{
    economy::{BonusCard, Building},
    game::{
        Action::Economic,
        Decision,
        EconomicAction::{self, *},
        Game,
    },
    position::{Move, NativePosition, Stage},
    resources::{Conversion::*, Cost, Resources},
    search::{self, Evaluation, Evaluator, Request},
    setup::Faction,
    Outcome, Player, Position,
};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU32, Ordering as AtomicOrder},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Plan {
    burn: u32,
    power_priests: u32,
    power_workers: u32,
    priest_workers: u32,
    worker_coins: u32,
    payment: Option<EconomicAction>,
    pub(super) action: Move,
}

impl Plan {
    fn policy_move(self) -> Move {
        if self.action == Move::Play(Economic(FinishTurn)) && self.burn > 0 {
            return Move::Play(Economic(Burn(self.burn)));
        }
        let kind = if self.priest_workers > 0 {
            PriestsToWorkers
        } else if self.worker_coins > 0 {
            WorkersToCoins
        } else if self.power_workers > 0 {
            PowerToWorkers
        } else if self.power_priests > 0 {
            PowerToPriests
        } else if matches!(self.payment, Some(Convert(PowerToCoins, _))) && self.burn == 0 {
            PowerToCoins
        } else {
            return self.action;
        };
        Move::Play(Economic(Convert(kind, 1)))
    }

    pub(super) fn apply(self, pos: &mut NativePosition) -> Result<(), String> {
        for mv in self.moves() {
            pos.apply(&mv)?;
        }
        Ok(())
    }

    pub(super) fn moves(self) -> impl Iterator<Item = Move> {
        [
            Burn(self.burn),
            Convert(PowerToPriests, self.power_priests),
            Convert(PowerToWorkers, self.power_workers),
            Convert(PriestsToWorkers, self.priest_workers),
            Convert(WorkersToCoins, self.worker_coins),
        ]
        .into_iter()
        .filter(|e| !matches!(e, Burn(0) | Convert(_, 0)))
        .chain(self.payment)
        .map(|e| Move::Play(Economic(e)))
        .chain([self.action])
    }
}

// Only prepare for an offer the next player can actually trigger. Screen
// by adjacency before enumerating their affordable builds and upgrades.
fn potential_leech(g: &Game, seat: Player, threshold: u32) -> u32 {
    use crate::game::{Action::*, ConstructionAction::*, PowerMove, SpecialMove::*};
    if g.rounds().passed().contains(&seat.other()) {
        return 0;
    }
    let mut offers = std::collections::HashMap::new();
    for &h in g.terrain().keys() {
        let Some((owner, b)) = g.structure(h) else {
            continue;
        };
        if owner != seat {
            continue;
        }
        let bridges = g.bridges().iter().filter_map(|&((a, b), _)| {
            if a == h {
                Some(b)
            } else if b == h {
                Some(a)
            } else {
                None
            }
        });
        for to in h.neighbors().chain(bridges) {
            if g.terrain().get(&to).is_some_and(|&t| t != 7)
                && !g.structure(to).is_some_and(|(o, k)| {
                    o == seat || matches!(k, Building::Sanctuary | Building::Stronghold)
                })
            {
                *offers.entry(to).or_insert(0u32) += u32::from(g.building_power(seat, b));
            }
        }
    }
    if !offers.values().any(|&n| n > threshold) {
        return 0;
    }
    let mut next = g.clone();
    next.apply_economic(seat, FinishTurn)
        .expect("free action window");
    let other = seat.other();
    if next.decision() != Decision::Main(other) {
        return 0;
    }
    let w = next.wallet(other);
    let vp = if next.faction(other) == Faction::Alchemists {
        w.points.max(0) as u32
    } else {
        0
    };
    let mut best = threshold;
    let mut options = Vec::new();
    for (action, cost) in next.purchase_choices() {
        let at = match action {
            Construction(
                Upgrade { at, .. }
                | Transform {
                    at, build: true, ..
                },
            )
            | Special(
                WitchesRide(at)
                | SwarmlingsUpgrade(at)
                | GiantsTransform { at, build: true }
                | Sandstorm { at, build: true },
            ) => at,
            Power(PowerMove::Spades {
                first: Some(first),
                build: true,
                ..
            })
            | Special(BonusSpade { first, build: true }) => first.at,
            _ => continue,
        };
        let Some(&amount) = offers.get(&at) else {
            continue;
        };
        if amount > best {
            fund(w.resources, cost, vp, Move::Play(action), &mut options);
            if !options.is_empty() {
                best = amount;
                options.clear()
            }
        }
    }
    if best > threshold {
        best
    } else {
        0
    }
}

impl Plan {
    fn plain(action: Move) -> Self {
        Self {
            action,
            burn: 0,
            power_priests: 0,
            power_workers: 0,
            priest_workers: 0,
            worker_coins: 0,
            payment: None,
        }
    }
}

// Reserve the action's own costs before selling anything. An unused priest
// may supply one missing worker, but never turn paid power into a worker
// just to sell that worker for a coin.
fn fund(r: Resources, cost: Cost, vp: u32, action: Move, out: &mut Vec<Plan>) {
    let plan = Plan::plain(action);
    let coins = cost.coins.saturating_sub(r.coins);
    let workers = cost.workers.saturating_sub(r.workers);
    let power_priests = cost.priests.saturating_sub(r.priests);
    if coins == 0 && workers == 0 && power_priests == 0 {
        out.push(plan);
        return;
    }
    let spare_priests = r.priests.saturating_sub(cost.priests);
    let spare_workers = r.workers.saturating_sub(cost.workers);
    let supply = r.power.three + r.power.two / 2;
    let Some(available) = supply.checked_sub(cost.power + 5 * power_priests) else {
        return;
    };
    for power_workers in workers.saturating_sub(spare_priests)..=workers.min(available / 3) {
        let priest_workers = workers - power_workers;
        let power = available - 3 * power_workers;
        let spend = 5 * power_priests + 3 * power_workers;
        let base = Plan {
            power_priests,
            power_workers,
            priest_workers,
            burn: spend.saturating_sub(r.power.three),
            ..plan
        };
        if coins > 0 && vp >= coins {
            out.push(Plan {
                payment: Some(Convert(AlchemistPointsToCoins, coins)),
                ..base
            });
        }
        // Spending power versus preserving it for a shared action is a
        // genuine choice. Never force a worker sale instead of a burn.
        let liquid = spare_workers + spare_priests - priest_workers;
        for pw in coins.saturating_sub(liquid)..=power.min(coins) {
            let worker_coins = coins - pw;
            if power_workers > 0 && worker_coins > spare_workers {
                continue;
            }
            out.push(Plan {
                worker_coins,
                priest_workers: priest_workers + worker_coins.saturating_sub(spare_workers),
                burn: (spend + pw).saturating_sub(r.power.three),
                payment: (pw > 0).then_some(Convert(PowerToCoins, pw)),
                ..base
            });
        }
    }
}

fn plans(pos: &NativePosition) -> Vec<Plan> {
    let ordinary = || pos.legal_actions().into_iter().map(Plan::plain).collect();
    let Stage::Play(g) = pos.stage() else {
        return ordinary();
    };
    let seat = pos.decision_owner();
    let f = g.faction(seat);
    if !Faction::ALL.contains(&f) {
        return ordinary();
    }
    let wallet = g.wallet(seat);
    let r = wallet.resources;
    let capacity = 2 * r.power.one + r.power.two;
    let vp = wallet.points.max(0) as u32;
    if g.after_main_action() {
        let end = Plan::plain(Move::Play(Economic(FinishTurn)));
        // Mermaids may still claim a town after their main action.
        let mut result: Vec<_> = g
            .reward_choices()
            .into_iter()
            .map(|a| Plan::plain(Move::Play(crate::game::Action::Reward(a))))
            .collect();
        result.push(end);
        let can_burn = r.power.two >= 2 && capacity > 2;
        let can_sell = f == Faction::Alchemists && r.coins >= 2 && vp + 1 < capacity;
        let can_charge = r.power.three > 0 && capacity < vp + 1;
        if !(can_burn || can_sell || can_charge) {
            return result;
        }
        let mut threshold = if can_burn { capacity - 2 } else { capacity };
        if can_sell {
            threshold = threshold.min(vp + 1)
        }
        let offer = potential_leech(g, seat, threshold);
        if can_burn && offer.min(vp + 1) > capacity - 2 {
            result.push(Plan { burn: 1, ..end });
        }
        let excess = offer.min(vp + 1).saturating_sub(capacity);
        for n in 1..=r.power.three.min(excess.div_ceil(2)) {
            result.push(Plan {
                payment: Some(Convert(PowerToCoins, n)),
                ..end
            });
        }
        if can_sell {
            let missing = offer.min(capacity).saturating_sub(vp + 1);
            for n in 1..=missing.min(r.coins / 2) {
                result.push(Plan {
                    payment: Some(Convert(AlchemistCoinsToPoints, 2 * n)),
                    ..end
                });
            }
        }
        return result;
    }
    if !matches!(g.decision(), Decision::Main(_)) {
        return ordinary();
    }
    let income = g.next_round_income(seat).map(|(i, _)| i);
    let mut result = Vec::new();
    for (action, cost) in g.purchase_choices() {
        let mv = Move::Play(action);
        fund(
            r,
            cost,
            if f == Faction::Alchemists { vp } else { 0 },
            mv,
            &mut result,
        );
        if let (Some(income), Economic(Pass(Some(id)))) = (income, action) {
            let total = income + BonusCard::from_id(id).expect("legal card").income();
            let n = r
                .power
                .three
                .min(total.power.saturating_sub(capacity).div_ceil(2));
            let free = r
                .priests
                .min(total.priests.saturating_sub(g.priest_capacity(seat)));
            if n > 0 || free > 0 {
                result.push(Plan {
                    payment: (n > 0).then_some(Convert(PowerToCoins, n)),
                    priest_workers: free,
                    ..Plan::plain(mv)
                });
            }
        }
    }
    result
}

// Training tapes use the same ordered edges as the search tree. An
// index identifies the entire payment, not just its final move.
pub(super) fn ordered(pos: &NativePosition) -> Vec<Plan> {
    let mut edges = plans(pos);
    edges.sort_by_cached_key(SearchPosition::action_key);
    edges
}

// Score both the conversion and what it buys. All purchases funded by
// one conversion class share its prior, then compete by destination. A
// dozen build locations must not give the sale a dozen independent votes.
pub(super) struct PaymentGroups(Vec<Vec<usize>>);

impl PaymentGroups {
    pub(super) fn rows(plans: &[Plan]) -> (Vec<Move>, Self) {
        let mut moves: Vec<_> = plans.iter().map(|p| p.action).collect();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (i, p) in plans.iter().enumerate() {
            let key = p.policy_move();
            if key == p.action {
                continue;
            }
            let group = moves[plans.len()..]
                .iter()
                .position(|&m| m == key)
                .unwrap_or_else(|| {
                    moves.push(key);
                    groups.push(Vec::new());
                    groups.len() - 1
                });
            groups[group].push(i);
        }
        (moves, Self(groups))
    }

    pub(super) fn logits(&self, moves: &[Move], mut scores: Vec<f64>) -> Vec<f64> {
        let n = moves.len() - self.0.len();
        let mut counts = HashMap::new();
        for a in &moves[..n] {
            *counts.entry(a.bytes()).or_insert(0u32) += 1;
        }
        for (score, a) in scores.iter_mut().zip(&moves[..n]) {
            *score -= f64::from(counts[&a.bytes()]).ln();
        }
        self.normalize(scores, n)
    }

    fn normalize(&self, mut scores: Vec<f64>, n: usize) -> Vec<f64> {
        for (j, ids) in self.0.iter().enumerate() {
            let high = ids
                .iter()
                .map(|&i| scores[i])
                .fold(f64::NEG_INFINITY, f64::max);
            let total = ids
                .iter()
                .map(|&i| (scores[i] - high).exp())
                .sum::<f64>()
                .ln()
                + high;
            let correction = scores[n + j] - total;
            for &i in ids {
                scores[i] += correction
            }
        }
        scores.truncate(n);
        scores
    }

    // Backpropagate through each conditional log-softmax. The conversion
    // receives the sum of gradients for the purchases it makes possible.
    pub(super) fn backward(&self, probs: &[f64], mut ds: Vec<f64>) -> Vec<f64> {
        for ids in &self.0 {
            let mass = ids.iter().map(|&i| probs[i]).sum::<f64>();
            let d = ids.iter().map(|&i| ds[i]).sum::<f64>();
            if mass > 0. {
                for &i in ids {
                    ds[i] -= d * (probs[i] / mass)
                }
            }
            ds.push(d);
        }
        ds
    }
}

struct Entry {
    state: Vec<u8>,
    owner: Player,
    plans: Vec<Plan>,
    evaluation: Evaluation,
}
type Cache = HashMap<[u8; 16], Entry>;
/// Payment sequence, visit count and prior for one root option.
type PlanStats = (Vec<Move>, u32, f32);

#[derive(Clone)]
struct SearchPosition<'a>(NativePosition, Option<&'a Cache>, Option<&'a AtomicU32>);

impl SearchPosition<'_> {
    fn previous(&self) -> Option<&Entry> {
        let entry = self.1?.get(&self.key())?;
        (entry.owner == self.decision_owner() && entry.state == self.0.canonical_state())
            .then_some(entry)
    }
}

impl Position for SearchPosition<'_> {
    type Action = Plan;
    fn decision_owner(&self) -> Player {
        self.0.decision_owner()
    }
    fn key(&self) -> [u8; 16] {
        self.0.key()
    }
    fn legal_actions(&self) -> Vec<Plan> {
        self.previous()
            .map_or_else(|| plans(&self.0), |e| e.plans.clone())
    }
    fn action_key(a: &Plan) -> Vec<u8> {
        let mut key = Vec::with_capacity(16);
        Self::append_action_key(a, &mut key);
        key
    }
    fn append_action_key(a: &Plan, key: &mut Vec<u8>) {
        for mv in a.moves() {
            key.extend_from_slice(&mv.bytes());
        }
    }
    fn apply(&mut self, a: &Plan) -> Result<(), String> {
        a.apply(&mut self.0)?;
        // Offline only: evaluate after an obligatory confirmation. Never
        // bypass a burn, a town choice, or the reply to ending the turn.
        if let Some(count) = self.2 {
            if a.action != Move::Play(Economic(FinishTurn)) && forced_finish(&self.0, 0, &|| false)?
            {
                self.0.apply(&Move::Play(Economic(FinishTurn)))?;
                count.fetch_add(1, AtomicOrder::Relaxed);
            }
        }
        Ok(())
    }
    fn outcome(&self, p: Player) -> Option<Outcome> {
        self.0.outcome(p)
    }
}

struct Actor<'a> {
    policy: &'a Policy,
    value_override: Option<&'a Policy>,
    next: Option<&'a mut Cache>,
}

impl Evaluator<SearchPosition<'_>> for Actor<'_> {
    fn same(&self, a: &SearchPosition<'_>, b: &SearchPosition<'_>) -> bool {
        a.0.canonical_state() == b.0.canonical_state()
    }
    fn evaluate(
        &mut self,
        batch: &[Request<'_, SearchPosition<'_>>],
    ) -> Result<Vec<Evaluation>, String> {
        batch
            .iter()
            .map(|r| {
                let pos = r.position;
                let e = if let Some(entry) = pos.previous().filter(|e| e.plans == r.actions) {
                    entry.evaluation.clone()
                } else {
                    let mut e = self.score_plans(&pos.0, r.actions)?;
                    if let Some(value) = self.value_override {
                        e.value = value.evaluate(&pos.0, &[], false)?.value;
                    }
                    e
                };
                if let Some(next) = self.next.as_mut() {
                    next.insert(
                        pos.key(),
                        Entry {
                            state: pos.0.canonical_state(),
                            owner: pos.decision_owner(),
                            plans: r.actions.to_vec(),
                            evaluation: e.clone(),
                        },
                    );
                }
                Ok(e)
            })
            .collect()
    }
}

impl Actor<'_> {
    fn new(policy: &Policy) -> Actor<'_> {
        Actor {
            policy,
            value_override: None,
            next: None,
        }
    }

    // Inference only. Score each distinct purchase once, then divide its
    // prior over all funding plans before normalizing conversion groups.
    fn score_plans(&self, pos: &NativePosition, plans: &[Plan]) -> Result<Evaluation, String> {
        if plans.iter().all(|p| *p == Plan::plain(p.action)) {
            // Search has already rejected duplicate plan keys.
            let actions: Vec<_> = plans.iter().map(|p| p.action).collect();
            return self.policy.evaluate(pos, &actions, false);
        }
        let (actions, groups) = PaymentGroups::rows(plans);
        let n = plans.len();
        let mut unique = Vec::with_capacity(actions.len());
        let mut index = HashMap::with_capacity(n);
        let mut counts = Vec::with_capacity(n);
        let mut ids = Vec::with_capacity(n);
        for a in &actions[..n] {
            let i = *index.entry(a.bytes()).or_insert_with(|| {
                counts.push(0u32);
                unique.push(*a);
                unique.len() - 1
            });
            counts[i] += 1;
            ids.push(i);
        }
        let split = unique.len();
        unique.extend_from_slice(&actions[n..]);
        let mut e = self.policy.evaluate(pos, &unique, false)?;
        let mut scores = Vec::with_capacity(actions.len());
        scores.extend(
            ids.into_iter()
                .map(|i| f64::from(e.logits[i]) - f64::from(counts[i]).ln()),
        );
        scores.extend(e.logits[split..].iter().copied().map(f64::from));
        e.logits = groups
            .normalize(scores, n)
            .into_iter()
            .map(|x| x as f32)
            .collect();
        Ok(e)
    }

    fn search(
        &mut self,
        root: SearchPosition<'_>,
        simulations: u32,
        seed: u64,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<search::ResultAtRoot<Plan>, String> {
        if simulations > 4096 {
            return Err("search budget exceeds native limit".into());
        }
        search::search_batch(
            &[root],
            super::run::config(simulations, false),
            &[seed],
            self,
            cancelled,
        )?
        .pop()
        .ok_or_else(|| "missing search root".into())
    }
}

// A burn committed before an opponent acts can never be taken back.
// Require a searched reply on at least one branch that would change the
// amount we could leech. Check holding too: burning may deter the build.
fn supported_burn(
    pos: &NativePosition,
    burn: Plan,
    replies: impl IntoIterator<Item = Plan>,
) -> Result<bool, String> {
    let seat = pos.decision_owner();
    let mut hold = pos.clone();
    Plan::plain(burn.action).apply(&mut hold)?;
    let mut spent = pos.clone();
    burn.apply(&mut spent)?;
    let Stage::Play(g) = spent.stage() else {
        return Ok(false);
    };
    if hold.decision_owner() != seat.other() {
        return Ok(false);
    }
    for reply in replies {
        let mut next = hold.clone();
        reply.apply(&mut next)?;
        let Stage::Play(after) = next.stage() else {
            continue;
        };
        if let Some(o) = after.leech_offer() {
            if o.to == seat && o.maximum(after.wallet(seat)) > o.maximum(g.wallet(seat)) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn best_plan(
    pos: &NativePosition,
    result: search::ResultAtRoot<Plan>,
) -> Result<Vec<Move>, String> {
    let Some(index) = result.visit_policy(0.)?.iter().position(|&p| p > 0.) else {
        return Ok(vec![]);
    };
    play_plan(pos, &result, index)
}

fn play_plan(
    pos: &NativePosition,
    result: &search::ResultAtRoot<Plan>,
    index: usize,
) -> Result<Vec<Move>, String> {
    let choice = &result.choices[index];
    let mut best = choice.action;
    if best.burn > 0 && best.action == Move::Play(Economic(FinishTurn)) {
        let hold = Plan::plain(best.action);
        let alternative = result
            .choices
            .iter()
            .find(|c| c.action == hold)
            .ok_or("missing unburned turn end")?;
        if !supported_burn(
            pos,
            best,
            [alternative.reply, choice.reply].into_iter().flatten(),
        )? {
            best = hold;
        }
    }
    Ok(best.moves().collect())
}

// Do not spend a full search on a mandatory turn confirmation. Preserve
// the caller's per-decision random seed and all actual native steps.
fn forced_finish(
    pos: &NativePosition,
    simulations: u32,
    cancelled: &dyn Fn() -> bool,
) -> Result<bool, String> {
    if !matches!(pos.stage(),Stage::Play(g) if g.after_main_action()) {
        return Ok(false);
    }
    if simulations > 4096 {
        return Err("search budget exceeds native limit".into());
    }
    if cancelled() {
        return Err("search cancelled".into());
    }
    Ok(plans(pos).len() == 1)
}

/// One game and fixed models. Only legal plans and neural evaluations
/// survive a decision; every search starts with zero visits and new tie ranks.
pub struct PlanSession<'a> {
    policy: &'a Policy,
    value_override: Option<&'a Policy>,
    previous: Cache,
}

impl PlanSession<'_> {
    pub fn choose_plan(
        &mut self,
        pos: &NativePosition,
        simulations: u32,
        seed: u64,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Move>, String> {
        if forced_finish(pos, simulations, cancelled)? {
            self.previous.clear();
            return Ok(vec![Move::Play(Economic(FinishTurn))]);
        }
        let mut next = Cache::new();
        let mut actor = Actor {
            policy: self.policy,
            value_override: self.value_override,
            next: Some(&mut next),
        };
        let root = SearchPosition(pos.clone(), Some(&self.previous), None);
        let moves = best_plan(pos, actor.search(root, simulations, seed, cancelled)?)?;
        self.previous = next;
        Ok(moves)
    }
}

impl Policy {
    /// Offline same-clock comparison. A zero-visit timeout uses the prior.
    pub fn timed_plan(
        &self,
        pos: &NativePosition,
        seed: u64,
        expired: &dyn Fn() -> bool,
    ) -> Result<(Vec<Move>, u32), String> {
        self.bounded_plan(pos, seed, 4096, expired, None)
    }

    /// Offline experiment: keep the same root choices and confirmation
    /// clicks in the replay. Only compress forced edges inside the tree.
    pub fn compressed_plan(
        &self,
        pos: &NativePosition,
        seed: u64,
        fixed: bool,
        expired: &dyn Fn() -> bool,
    ) -> Result<(Vec<Move>, u32, u32), String> {
        let count = AtomicU32::new(0);
        let (moves, visits) = self.bounded_plan(
            pos,
            seed,
            if fixed { 256 } else { 4096 },
            &|| !fixed && expired(),
            Some(&count),
        )?;
        Ok((moves, visits, count.into_inner()))
    }

    fn bounded_plan(
        &self,
        pos: &NativePosition,
        seed: u64,
        limit: u32,
        expired: &dyn Fn() -> bool,
        compress: Option<&AtomicU32>,
    ) -> Result<(Vec<Move>, u32), String> {
        let result = search::search_until(
            &[SearchPosition(pos.clone(), None, compress)],
            super::run::config(limit, false),
            &[seed],
            &mut Actor::new(self),
            &|| false,
            expired,
        )?
        .pop()
        .ok_or("missing root")?;
        let count = result.choices.iter().map(|c| c.visits).sum();
        Ok((best_plan(pos, result)?, count))
    }

    /// Diagnostics only: preserve full payment sequences and the post-search
    /// burn guard when comparing the selected plan with legal continuations.
    pub fn inspect_plans(
        &self,
        pos: &NativePosition,
        simulations: u32,
        seed: u64,
    ) -> Result<(Vec<Move>, Vec<PlanStats>), String> {
        if forced_finish(pos, simulations, &|| false)? {
            let finish = vec![Move::Play(Economic(FinishTurn))];
            return Ok((finish.clone(), vec![(finish, 0, 1.)]));
        }
        let result = self.search_plans(pos, simulations, seed, &|| false)?;
        let visits = result
            .choices
            .iter()
            .map(|c| (c.action.moves().collect(), c.visits, c.prior))
            .collect();
        Ok((best_plan(pos, result)?, visits))
    }

    /// Position-only evaluation for the offline audit, including same-seat subturns.
    pub fn position_value(&self, pos: &NativePosition, seat: Player) -> Result<f32, String> {
        if let Some(outcome) = pos.outcome(seat) {
            return Ok(outcome as i8 as f32);
        }
        let v = self.evaluate(pos, &[], false)?.value;
        Ok(crate::perspective(v, pos.decision_owner(), seat))
    }

    /// Offline teacher label, from the current decision owner's perspective.
    /// This is a visit-weighted prediction, never a minimax bound.
    pub fn search_value(
        &self,
        pos: &NativePosition,
        simulations: u32,
        seed: u64,
    ) -> Result<f64, String> {
        let result = self.search_plans(pos, simulations, seed, &|| false)?;
        let visits: u32 = result.choices.iter().map(|c| c.visits).sum();
        if visits == 0 || visits != simulations {
            return Err("missing search visits".into());
        }
        let sum: f64 = result
            .choices
            .iter()
            .map(|c| f64::from(c.visits) * f64::from(c.q))
            .sum();
        Ok(sum / f64::from(visits))
    }

    pub fn plan_session(&self) -> PlanSession<'_> {
        PlanSession {
            policy: self,
            value_override: None,
            previous: Cache::new(),
        }
    }

    /// Offline ablation: take priors from this model but all leaf values
    /// from another. Construct a fresh cache whenever either model changes.
    pub fn split_plan_session<'a>(&'a self, value: &'a Policy) -> PlanSession<'a> {
        PlanSession {
            value_override: Some(value),
            ..self.plan_session()
        }
    }

    /// A bot decision is a short sequence of legal moves by the same seat.
    /// Execute the entire returned payment and purchase before searching again.
    pub fn choose_plan(
        &self,
        pos: &NativePosition,
        simulations: u32,
        seed: u64,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Move>, String> {
        if forced_finish(pos, simulations, cancelled)? {
            return Ok(vec![Move::Play(Economic(FinishTurn))]);
        }
        best_plan(pos, self.search_plans(pos, simulations, seed, cancelled)?)
    }

    pub(super) fn search_plans(
        &self,
        pos: &NativePosition,
        simulations: u32,
        seed: u64,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<search::ResultAtRoot<Plan>, String> {
        Actor::new(self).search(
            SearchPosition(pos.clone(), None, None),
            simulations,
            seed,
            cancelled,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        economy::DevelopmentTrack,
        rounds::{SetupDraw, SetupProfile},
        setup::Faction,
    };

    fn opening() -> NativePosition {
        let mut p = NativePosition::new(
            [Faction::Alchemists, Faction::Halflings],
            SetupDraw::sample_for(42, SetupProfile::Competitive),
        )
        .unwrap();
        while matches!(p.stage(), Stage::Setup(_)) {
            p.apply(&p.legal_actions()[0]).unwrap();
        }
        p
    }

    #[test]
    fn compressed_search_preserves_root_legality_and_visit_budget() {
        let policy = Policy::test_dense();
        let p = opening();
        let (fixed, visits, skipped) = policy.compressed_plan(&p, 31, true, &|| true).unwrap();
        assert_eq!(visits, 256);
        assert!(skipped > 0 && skipped <= visits);
        assert!(plans(&p)
            .iter()
            .any(|m| m.moves().eq(fixed.iter().copied())));
        let calls = std::cell::Cell::new(0);
        let timed = policy
            .compressed_plan(&p, 31, false, &|| {
                calls.set(calls.get() + 1);
                calls.get() > 256
            })
            .unwrap();
        assert_eq!(timed, (fixed, visits, skipped));
        let (fallback, visits, skipped) = policy.compressed_plan(&p, 31, false, &|| true).unwrap();
        assert_eq!((visits, skipped), (0, 0));
        assert_eq!(fallback, policy.choose_plan(&p, 0, 31, &|| false).unwrap());
    }

    #[test]
    fn inference_matches_full_payment_rows_with_shared_destinations() {
        let pos = opening();
        let advance = |t| Plan::plain(Move::Play(Economic(Advance(t))));
        let ship = advance(DevelopmentTrack::Shipping);
        let dig = advance(DevelopmentTrack::Digging);
        let options = [
            ship,
            dig,
            Plan {
                worker_coins: 1,
                ..ship
            },
            Plan {
                worker_coins: 1,
                ..dig
            },
            Plan {
                priest_workers: 1,
                worker_coins: 1,
                ..ship
            },
        ];
        for policy in [Policy::test_policy(), Policy::test_dense()] {
            let actor = Actor::new(&policy);
            for plans in [&options[..2], &options[..]] {
                let reduced = actor.score_plans(&pos, plans).unwrap();
                let (moves, groups) = PaymentGroups::rows(plans);
                let full = policy.evaluate(&pos, &moves, false).unwrap();
                let scores =
                    groups.logits(&moves, full.logits.into_iter().map(f64::from).collect());
                assert_eq!(full.value.to_bits(), reduced.value.to_bits());
                assert_eq!(reduced.logits.len(), scores.len());
                for (got, expected) in reduced.logits.iter().zip(scores) {
                    assert_eq!(got.to_bits(), (expected as f32).to_bits());
                }
            }
        }
    }

    #[test]
    fn worker_sale_shares_one_prior_but_preserves_destination_preferences() {
        let step = |action| Plan::plain(Move::Play(Economic(action)));
        let sale = |track| Plan {
            worker_coins: 1,
            ..step(Advance(track))
        };
        let (moves, groups) = PaymentGroups::rows(&[
            step(Pass(None)),
            sale(DevelopmentTrack::Shipping),
            sale(DevelopmentTrack::Digging),
        ]);
        let scores = vec![0., 3f64.ln(), 0., 0.];
        let weights = |s| {
            groups
                .logits(&moves, s)
                .into_iter()
                .map(f64::exp)
                .collect::<Vec<_>>()
        };
        let w = weights(scores.clone());
        assert_eq!(w.len(), 3);
        assert!((w[1] + w[2] - w[0]).abs() < 1e-10);
        assert!((w[1] / w[2] - 3.).abs() < 1e-10);
        let prob = |s| {
            let w = weights(s);
            w[1] / w.iter().sum::<f64>()
        };
        let grad = groups.backward(&[0.5, 0.375, 0.125], vec![-0.5, 0.625, -0.125]);
        for i in 0..scores.len() {
            let mut s = scores.clone();
            s[i] += 1e-5;
            let plus = prob(s.clone()).ln();
            s[i] -= 2e-5;
            assert!((grad[i] - (plus - prob(s).ln()) / 2e-5).abs() < 1e-8);
        }
    }

    #[test]
    fn split_session_keeps_the_selected_priors_and_values_on_cache_hits() {
        let p = opening();
        let policies = [Policy::test_dense(), Policy::test_distinct()];
        let eval = policies
            .each_ref()
            .map(|policy| Actor::new(policy).score_plans(&p, &ordered(&p)).unwrap());
        assert_ne!(eval[0].value, eval[1].value);
        assert_ne!(eval[0].logits, eval[1].logits);
        for i in 0..2 {
            let mut session = policies[i].split_plan_session(&policies[1 - i]);
            for _ in 0..2 {
                session.choose_plan(&p, 8, 21, &|| false).unwrap();
                let root = &session.previous[&p.key()].evaluation;
                assert_eq!(root.logits, eval[i].logits);
                assert_eq!(root.value, eval[1 - i].value);
            }
        }
    }

    #[test]
    fn session_publishes_only_completed_searches_and_does_not_reuse_visits() {
        let policy = Policy::test_policy();
        let mut session = policy.plan_session();
        let p = opening();
        let first = session.choose_plan(&p, 16, 1, &|| false).unwrap();
        assert_eq!(first, policy.choose_plan(&p, 16, 1, &|| false).unwrap());
        assert!(session.previous.contains_key(&p.key()));
        assert!(policy.plan_session().previous.is_empty());
        let size = session.previous.len();
        let mut other = p.clone();
        for mv in first {
            other.apply(&mv).unwrap();
        }
        let calls = std::cell::Cell::new(0);
        let stop = || {
            calls.set(calls.get() + 1);
            calls.get() > 2
        };
        // The follow-up may be a forced confirmation, which never reaches
        // the third cancellation poll. Interrupt a real search instead.
        assert!(plans(&p).len() > 1);
        assert!(session.choose_plan(&p, 16, 2, &stop).is_err());
        assert!(session.choose_plan(&other, 4097, 2, &|| false).is_err());
        assert_eq!(session.previous.len(), size);
        assert!(session.previous.contains_key(&p.key()));
        for (pos, budget, seed) in [(&p, 0, 7), (&other, 8, 9), (&p, 2, 11)] {
            assert_eq!(
                session.choose_plan(pos, budget, seed, &|| false).unwrap(),
                policy.choose_plan(pos, budget, seed, &|| false).unwrap()
            );
            assert!(session.previous.len() <= budget as usize + 1);
        }
    }

    #[test]
    fn matching_lookup_key_is_not_enough_to_reuse_a_plan() {
        let p = opening();
        let policy = Policy::test_policy();
        let mut session = policy.plan_session();
        session.choose_plan(&p, 0, 0, &|| false).unwrap();
        let key = p.key();
        let hit = |cache: &Cache| {
            SearchPosition(p.clone(), Some(cache), None)
                .previous()
                .is_some()
        };
        assert!(hit(&session.previous));
        let owner = p.decision_owner();
        session.previous.get_mut(&key).unwrap().owner = owner.other();
        assert!(!hit(&session.previous));
        let e = session.previous.get_mut(&key).unwrap();
        e.owner = owner;
        e.state.push(1);
        assert!(!hit(&session.previous));
        let e = session.previous.get_mut(&key).unwrap();
        e.state.pop();
        e.plans.reverse();
        e.evaluation.logits.fill(f32::NAN);
        assert_eq!(
            session.choose_plan(&p, 0, 12, &|| false).unwrap(),
            policy.choose_plan(&p, 0, 12, &|| false).unwrap()
        );
    }

    #[test]
    fn do_not_search_unfunded_burn_or_round_trip() {
        let p = opening();
        let raw = p.legal_actions();
        let burn = Move::Play(Economic(Burn(1)));
        let buy = Move::Play(Economic(Convert(AlchemistPointsToCoins, 20)));
        let sell = Move::Play(Economic(Convert(AlchemistCoinsToPoints, 2)));
        for mv in [burn, buy, sell] {
            assert!(raw.contains(&mv));
        }
        let plans = plans(&p);
        for mv in [burn, buy, sell] {
            assert!(!plans.iter().any(|plan| plan.action == mv), "{mv:?}");
        }
        assert!(plans.len() < raw.len());
    }

    fn assert_minimal(before: &NativePosition, plan: Plan) {
        if matches!(plan.action, Move::Play(Economic(Pass(_) | FinishTurn))) {
            return;
        }
        let moves: Vec<_> = plan.moves().collect();
        for (i, mv) in moves[..moves.len() - 1].iter().enumerate() {
            let mut short = before.clone();
            let affordable = moves.iter().copied().enumerate().all(|(j, step)| {
                let step = if i != j {
                    step
                } else {
                    match step {
                        Move::Play(Economic(Convert(c, n))) if n > 1 => {
                            Move::Play(Economic(Convert(c, n - 1)))
                        }
                        Move::Play(Economic(Burn(n))) if n > 1 => Move::Play(Economic(Burn(n - 1))),
                        _ => return true,
                    }
                };
                short.apply(&step).is_ok()
            });
            assert!(!affordable, "unnecessary {mv:?} in {moves:?}");
        }
    }

    #[test]
    fn giants_keep_the_fourth_token_for_round_six() {
        use crate::{
            game::{Action::Power, PowerKind, PowerMove},
            rounds::{Schedule, ScoringTile::*},
        };
        // Giants vs Fakirs, canonical native move indices, independent of plan ordering.
        let draw = SetupDraw {
            profile: SetupProfile::Competitive,
            cards: [3, 0, 1, 4, 7],
            scoring: Schedule::new([
                TemplePriest,
                Spades,
                StrongholdAir,
                TradingHouseAir,
                DwellingWater,
                DwellingFire,
            ])
            .unwrap(),
        };
        let mut p = NativePosition::with_starting_points(
            [Faction::Giants, Faction::Fakirs],
            draw,
            [40, 30],
        )
        .unwrap();
        let mut saved = p.clone();
        let history: &[usize] = &[
            3, 2, 6, 2, 0, 1, 26, 10, 86, 9, 15, 6, 44, 7, 23, 1, 5, 68, 5, 4, 6, 12, 0, 41, 7, 4,
            2, 13, 4, 6, 16, 1, 4, 123, 8, 11, 4, 96, 2, 8, 1, 4, 2, 5, 3, 103, 8, 23, 7, 75, 6,
            13, 1, 10, 6, 50, 5, 4, 42, 1, 4, 14, 5, 8, 3, 7, 7, 2, 2, 149, 12, 38, 1, 1, 13, 143,
            12, 6, 26, 1, 10, 127, 10, 6, 1, 42, 1, 6, 88, 8, 9, 9, 1, 0, 0, 3, 12, 0, 8, 1, 3, 17,
            14, 145, 13, 11, 10, 149, 13, 97, 1, 7, 99, 12, 1, 20, 0, 7, 12, 9, 10, 1, 5, 123, 9,
            8, 4, 95, 8, 1, 0, 0, 7, 1, 5, 0, 1, 114, 9, 5, 1, 109, 8, 0, 2, 51, 3, 5, 8, 0, 115,
            13, 140, 11, 6, 0, 12, 8, 120, 9, 4, 4, 0, 6, 2, 109, 9, 4, 0, 2, 98, 4, 4, 11, 11, 2,
            3, 61, 5, 3, 4, 1, 8, 3, 0, 0, 8, 3, 14, 6, 44, 0, 0,
        ];
        let coins = Move::Play(Power(PowerMove::Gain(PowerKind::Coins)));
        let policy = Policy::test_policy();
        let mut checked_forced = false;
        for (i, &index) in history.iter().enumerate() {
            let mut raw = p.legal_actions();
            raw.sort_by_key(|m| m.bytes());
            let mv = raw[index];
            let choices = plans(&p);
            if !checked_forced && forced_finish(&p, 256, &|| false).unwrap() {
                let expected =
                    best_plan(&p, policy.search_plans(&p, 8, 11, &|| false).unwrap()).unwrap();
                assert_eq!(expected, vec![Move::Play(Economic(FinishTurn))]);
                assert_eq!(policy.choose_plan(&p, 8, 11, &|| false).unwrap(), expected);
                let mut session = policy.plan_session();
                assert_eq!(session.choose_plan(&p, 8, 11, &|| false).unwrap(), expected);
                assert!(session.previous.is_empty());
                assert!(session.choose_plan(&p, 4097, 11, &|| false).is_err());
                assert!(policy.choose_plan(&p, 8, 11, &|| true).is_err());
                checked_forced = true;
            }
            if i == 135 {
                assert!(!forced_finish(&p, 256, &|| false).unwrap());
                // Fakirs could upgrade at (2,5), offering seven power. This
                // is a real leech exception, not an unconditional burn.
                let Stage::Play(g) = p.stage() else {
                    unreachable!()
                };
                assert_eq!(potential_leech(g, Player::First, 3), 7);
                assert_eq!(potential_leech(g, Player::First, 10), 0);
                let end = Plan::plain(Move::Play(Economic(FinishTurn)));
                let burn = Plan { burn: 1, ..end };
                assert!(choices.contains(&burn));
                let mut opponent = p.clone();
                end.apply(&mut opponent).unwrap();
                let replies = plans(&opponent);
                let upgrade = replies
                    .iter()
                    .find(|r| {
                        matches!(
                            r.action,
                            Move::Play(crate::game::Action::Construction(
                                crate::game::ConstructionAction::Upgrade {
                                    at: crate::board::Hex(2, 5),
                                    ..
                                }
                            ))
                        )
                    })
                    .unwrap();
                let cult = replies
                    .iter()
                    .find(|r| {
                        matches!(
                            r.action,
                            Move::Play(crate::game::Action::Special(
                                crate::game::SpecialMove::Cult { .. }
                            ))
                        )
                    })
                    .unwrap();
                assert!(!supported_burn(&p, burn, []).unwrap());
                assert!(!supported_burn(&p, burn, [*cult]).unwrap());
                assert!(supported_burn(&p, burn, [*cult, *upgrade]).unwrap());
                assert!(choices
                    .iter()
                    .any(|plan| plan.burn == 0 && plan.action == Move::Play(Economic(FinishTurn))));
            }
            assert!(!choices.is_empty());
            let mut unique = std::collections::HashSet::new();
            for choice in choices {
                assert!(unique.insert(SearchPosition::action_key(&choice)));
                assert!(!matches!(
                    choice.action,
                    Move::Play(Economic(Burn(_) | Convert(..)))
                ));
                assert_minimal(&p, choice);
                let mut replay = p.clone();
                for step in choice.moves() {
                    assert_eq!(replay.decision_owner(), p.decision_owner());
                    assert!(
                        replay.legal_actions().contains(&step),
                        "illegal step {step:?} at {i}"
                    );
                    replay.apply(&step).unwrap();
                }
                let count = AtomicU32::new(0);
                let mut compressed = SearchPosition(p.clone(), None, Some(&count));
                compressed.apply(&choice).unwrap();
                let skip = choice.action != Move::Play(Economic(FinishTurn))
                    && matches!(replay.stage(),Stage::Play(g) if g.after_main_action())
                    && plans(&replay) == vec![Plan::plain(Move::Play(Economic(FinishTurn)))];
                if skip {
                    replay.apply(&Move::Play(Economic(FinishTurn))).unwrap();
                }
                assert_eq!(count.load(AtomicOrder::Relaxed), u32::from(skip));
                assert_eq!(compressed.0.canonical_state(), replay.canonical_state());
            }
            p.apply(&mv).unwrap();
            if i == 135 {
                assert_eq!(mv, Move::Play(Economic(Burn(1))));
            } else if i == 143 {
                assert_eq!(mv, Move::Play(Economic(Convert(PowerToCoins, 1))));
            } else if i < 148 {
                saved.apply(&mv).unwrap();
            }
            if i == 147 {
                assert!(!p.legal_actions().contains(&coins));
                assert!(plans(&saved).iter().any(|e| e.action == coins));
                saved.apply(&coins).unwrap();
            }
        }
        let Stage::Play(game) = p.stage() else {
            unreachable!()
        };
        assert!(checked_forced);
        assert_eq!(game.scores().unwrap().map(|s| s.total_vp), [134, 141]);
    }

    #[test]
    fn alchemists_pay_only_the_missing_coins_on_the_purchase_edge() {
        use crate::game::{
            Action::{Construction, Reward},
            ConstructionAction::Upgrade,
            RewardAction::Leech,
        };
        use crate::setup::Action::{BonusCard, Dwelling};

        let mut draw = SetupDraw::sample_for(42, SetupProfile::Competitive);
        draw.cards = [0, 1, 2, 3, 4];
        let mut p = NativePosition::new([Faction::Alchemists, Faction::Halflings], draw).unwrap();
        let Move::Setup(Dwelling(at)) = p.legal_actions()[0] else {
            unreachable!()
        };
        for _ in 0..4 {
            p.apply(&p.legal_actions()[0]).unwrap();
        }
        // Alchemists take the priest card so shipping and a Temple are both possible.
        let upgrade = |building| Move::Play(Construction(Upgrade { at, building }));
        for mv in [
            Move::Setup(BonusCard(1)),
            Move::Setup(BonusCard(0)),
            upgrade(Building::TradingHouse),
        ] {
            p.apply(&mv).unwrap();
        }
        let apply_choice = |p: &mut NativePosition, matches: fn(Move) -> bool| {
            let mv = p
                .legal_actions()
                .into_iter()
                .find(|&mv| matches(mv))
                .unwrap();
            p.apply(&mv).unwrap();
        };
        if p.decision_owner() == Player::Second {
            apply_choice(&mut p, |mv| matches!(mv, Move::Play(Reward(Leech(_)))));
        }
        p.apply(&Move::Play(Economic(FinishTurn))).unwrap();
        apply_choice(&mut p, |mv| matches!(mv, Move::Play(Economic(Pass(_)))));
        let temple = upgrade(Building::Temple);
        let ship = Move::Play(Economic(Advance(DevelopmentTrack::Shipping)));
        let Stage::Play(g) = p.stage() else {
            unreachable!()
        };
        let starting_coins = g.wallet(Player::First).resources.coins;
        for coins in 0..=6 {
            let mut position = p.clone();
            let excess = starting_coins - coins;
            // Arrange the test balance using ordinary legal conversions.
            if excess % 2 == 1 {
                position
                    .apply(&Move::Play(Economic(Convert(AlchemistPointsToCoins, 1))))
                    .unwrap();
            }
            position
                .apply(&Move::Play(Economic(Convert(
                    AlchemistCoinsToPoints,
                    excess + excess % 2,
                ))))
                .unwrap();
            let choices = plans(&position);
            assert!(!choices.iter().any(|plan| matches!(
                plan.action,
                Move::Play(Economic(Convert(AlchemistPointsToCoins, _)))
            )));
            for (action, price) in [(ship, 4u32), (temple, 5)] {
                let expected = price.saturating_sub(coins);
                let mut funded = choices.iter().filter(|plan| {
                    plan.action == action
                        && plan.worker_coins == 0
                        && matches!(
                            plan.payment,
                            None | Some(Convert(AlchemistPointsToCoins, _))
                        )
                });
                let plan = funded.next().expect("purchase must remain available");
                assert!(funded.next().is_none(), "duplicate payment for {action:?}");
                let mut moves = plan.moves();
                if expected > 0 {
                    assert_eq!(
                        moves.next(),
                        Some(Move::Play(Economic(Convert(
                            AlchemistPointsToCoins,
                            expected
                        ))))
                    );
                }
                assert_eq!(moves.next(), Some(action));
                assert_eq!(moves.next(), None);
                let mut after = SearchPosition(position.clone(), None, None);
                after.apply(plan).unwrap();
                let Stage::Play(game) = after.0.stage() else {
                    unreachable!()
                };
                assert_eq!(
                    game.wallet(Player::First).resources.coins,
                    coins.saturating_sub(price)
                );
            }
        }
    }

    #[test]
    fn a_funded_purchase_is_replayable_and_needs_every_coin() {
        let mut p = opening();
        let Stage::Play(g) = p.stage() else {
            unreachable!()
        };
        let coins = g.wallet(Player::First).resources.coins;
        p.apply(&Move::Play(Economic(Convert(
            AlchemistCoinsToPoints,
            coins / 2 * 2,
        ))))
        .unwrap();
        let mut paid_vp = false;
        let mut burned = false;
        for plan in plans(&p) {
            let mut replay = p.clone();
            for mv in plan.moves() {
                assert_eq!(replay.decision_owner(), Player::First);
                assert!(replay.legal_actions().contains(&mv), "{mv:?}");
                replay.apply(&mv).unwrap();
            }
            let mut searched = SearchPosition(p.clone(), None, None);
            searched.apply(&plan).unwrap();
            assert_eq!(searched.key(), replay.key());
            burned |= plan.burn > 0;
            paid_vp |= matches!(plan.payment, Some(Convert(AlchemistPointsToCoins, _)));
            assert_minimal(&p, plan);
        }
        assert!(paid_vp && burned);
    }
}
