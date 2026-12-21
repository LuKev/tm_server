//! A search edge is a purchase, including any compulsory payment. Replay
//! still sees ordinary native moves; neither rules nor checkpoint rows change.
use super::reinforce::Policy;
use crate::{
    economy::{Building, Development, DevelopmentTrack},
    game::{
        Action::Economic,
        Decision,
        EconomicAction::{self, *},
        Game,
    },
    position::{Move, NativePosition, Stage},
    resources::Conversion::*,
    search::{self, Evaluation, Evaluator, Request},
    setup::Faction,
    Outcome, Player, Position,
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Plan {
    burn: u32,
    payment: Option<EconomicAction>,
    pub(super) action: Move,
}

impl Plan {
    pub(super) fn apply(self, pos: &mut NativePosition) -> Result<(), String> {
        for mv in self.moves() {
            pos.apply(&mv)?;
        }
        Ok(())
    }

    fn moves(self) -> impl Iterator<Item = Move> {
        (self.burn > 0)
            .then_some(Burn(self.burn))
            .into_iter()
            .chain(self.payment)
            .map(|e| Move::Play(Economic(e)))
            .chain([self.action])
    }
}

// A potential opposing build or upgrade can charge nearby structures.
// Upper bound only: the opponent might not be able to afford it.
fn potential_leech(g: &Game, seat: Player) -> u32 {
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
    offers.into_values().max().unwrap_or(0)
}

fn prices(f: Faction) -> Vec<u32> {
    let mut prices: Vec<_> = Building::ALL
        .into_iter()
        .map(|b| b.cost(f, false).coins)
        .collect();
    prices.push(Building::TradingHouse.cost(f, true).coins);
    for track in [DevelopmentTrack::Shipping, DevelopmentTrack::Digging] {
        if let Some((cost, _)) = Development::new(f).advance(track) {
            prices.push(cost.coins);
        }
    }
    prices.sort_unstable();
    prices.dedup();
    prices
}

fn plans(pos: &NativePosition) -> Vec<Plan> {
    let raw = pos.legal_actions();
    let plain = |action| Plan {
        action,
        burn: 0,
        payment: None,
    };
    let Stage::Play(g) = pos.stage() else {
        return raw.into_iter().map(plain).collect();
    };
    let main = matches!(g.decision(), Decision::Main(_));
    if !main && !g.after_main_action() {
        return raw.into_iter().map(plain).collect();
    }
    let seat = pos.decision_owner();
    let wallet = g.wallet(seat);
    let r = wallet.resources;
    let power = r.power;
    let f = g.faction(seat);
    let capacity = 2 * power.one + power.two;
    let vp_limit = wallet.points.max(0) as u32 + 1;
    let leech = if !main && (power.two >= 2 || f == Faction::Alchemists) {
        potential_leech(g, seat)
    } else {
        0
    };
    let costs = prices(f);
    let mut result: Vec<_> = raw
        .iter()
        .copied()
        .filter(|mv| match *mv {
            // All board power actions already burn exactly their deficit.
            Move::Play(Economic(Burn(n))) => capacity - 2 * n < leech.min(vp_limit),
            Move::Play(Economic(Convert(AlchemistPointsToCoins, _))) => false,
            // Final scoring already gives 1 VP per two coins. Keep liquidity for leech.
            Move::Play(Economic(Convert(AlchemistCoinsToPoints, n))) => {
                n / 2 <= leech.min(capacity).saturating_sub(vp_limit)
            }
            Move::Play(Economic(Convert(WorkersToCoins, n))) => {
                main && n == 1 && costs.iter().any(|&c| c > r.coins)
            }
            Move::Play(Economic(Convert(PriestsToWorkers, n))) => n == 1,
            _ => true,
        })
        .map(plain)
        .collect();

    // A power conversion, unlike a shared board action, needs an explicit burn.
    for (kind, cost) in [(PowerToWorkers, 3u32), (PowerToPriests, 5)] {
        let burn = cost.saturating_sub(power.three);
        if burn > 0
            && burn <= power.two / 2
            && (kind != PowerToPriests || g.priest_capacity(seat) > 0)
        {
            result.push(Plan {
                burn,
                payment: None,
                action: Move::Play(Economic(Convert(kind, 1))),
            });
        }
    }
    if !main {
        return result;
    }

    // Only add purchases newly legal at the smallest shortfall. A VP
    // payment or burn for cash must actually be spent on that edge.
    let mut seen = std::array::from_fn::<_, 2, _>(|_| HashSet::new());
    for cost in costs {
        if cost <= r.coins {
            continue;
        }
        let n = cost - r.coins;
        let burn = n.saturating_sub(power.three);
        for (i, (payment, burn)) in [
            (Convert(AlchemistPointsToCoins, n), 0),
            (Convert(PowerToCoins, n), burn),
        ]
        .into_iter()
        .enumerate()
        {
            match payment {
                Convert(AlchemistPointsToCoins, _)
                    if f != Faction::Alchemists || n > vp_limit - 1 =>
                {
                    continue
                }
                Convert(PowerToCoins, _) if power.two < 2 || burn > power.two / 2 => continue,
                _ => (),
            }
            let mut richer = pos.clone();
            if burn > 0 {
                richer
                    .apply(&Move::Play(Economic(Burn(burn))))
                    .expect("available burn");
            }
            richer
                .apply(&Move::Play(Economic(payment)))
                .expect("available payment");
            for action in richer.legal_actions() {
                if matches!(action, Move::Play(Economic(Convert(..) | Burn(_)))) {
                    continue;
                }
                if seen[i].is_empty() {
                    seen[i].extend(raw.iter().map(|m| m.bytes()));
                }
                if seen[i].insert(action.bytes()) && (i == 0 || burn > 0) {
                    result.push(Plan {
                        action,
                        burn,
                        payment: Some(payment),
                    });
                }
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

// Alternative payments for one move share that move's prior.
pub(super) fn log_multiplicity(actions: &[Move]) -> impl Iterator<Item = f32> + '_ {
    let mut counts = std::collections::HashMap::new();
    for a in actions {
        *counts.entry(a.bytes()).or_insert(0u32) += 1;
    }
    actions
        .iter()
        .map(move |a| (counts[&a.bytes()] as f32).ln())
}

struct Entry {
    state: Vec<u8>,
    owner: Player,
    plans: Vec<Plan>,
    evaluation: Evaluation,
}
type Cache = HashMap<[u8; 16], Entry>;

#[derive(Clone)]
struct SearchPosition<'a>(NativePosition, Option<&'a Cache>);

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
        a.moves().flat_map(|m| m.bytes()).collect()
    }
    fn apply(&mut self, a: &Plan) -> Result<(), String> {
        a.apply(&mut self.0)
    }
    fn outcome(&self, p: Player) -> Option<Outcome> {
        self.0.outcome(p)
    }
}

struct Actor<'a> {
    policy: &'a Policy,
    next: Option<&'a mut Cache>,
}

impl Evaluator<SearchPosition<'_>> for Actor<'_> {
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
                    let actions: Vec<_> = r.actions.iter().map(|p| p.action).collect();
                    let mut e = self.policy.evaluate(&pos.0, &actions, false)?;
                    for (x, split) in e.logits.iter_mut().zip(log_multiplicity(&actions)) {
                        *x -= split;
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

fn best_plan(result: search::ResultAtRoot<Plan>) -> Result<Vec<Move>, String> {
    Ok(result
        .visit_policy(0.)?
        .iter()
        .position(|&p| p > 0.)
        .map(|i| result.choices[i].action.moves().collect())
        .unwrap_or_default())
}

/// One game and one immutable policy. Only legal plans and neural evaluations
/// survive a decision; every search starts with zero visits and new tie ranks.
pub struct PlanSession<'a> {
    policy: &'a Policy,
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
        let mut next = Cache::new();
        let mut actor = Actor {
            policy: self.policy,
            next: Some(&mut next),
        };
        let root = SearchPosition(pos.clone(), Some(&self.previous));
        let moves = best_plan(actor.search(root, simulations, seed, cancelled)?)?;
        self.previous = next;
        Ok(moves)
    }
}

impl Policy {
    pub fn plan_session(&self) -> PlanSession<'_> {
        PlanSession {
            policy: self,
            previous: Cache::new(),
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
        best_plan(self.search_plans(pos, simulations, seed, cancelled)?)
    }

    pub(super) fn search_plans(
        &self,
        pos: &NativePosition,
        simulations: u32,
        seed: u64,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<search::ResultAtRoot<Plan>, String> {
        Actor {
            policy: self,
            next: None,
        }
        .search(
            SearchPosition(pos.clone(), None),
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
        assert!(session.choose_plan(&other, 16, 2, &stop).is_err());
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
        let hit = |cache: &Cache| SearchPosition(p.clone(), Some(cache)).previous().is_some();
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
                let mut after = SearchPosition(position.clone(), None);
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
            let mut searched = SearchPosition(p.clone(), None);
            searched.apply(&plan).unwrap();
            assert_eq!(searched.key(), replay.key());
            if plan.burn > 0 {
                burned = true;
                let mut short = p.clone();
                if plan.burn > 1 {
                    short
                        .apply(&Move::Play(Economic(Burn(plan.burn - 1))))
                        .unwrap();
                }
                let spend = plan
                    .payment
                    .map(|e| Move::Play(Economic(e)))
                    .unwrap_or(plan.action);
                assert!(!short.legal_actions().contains(&spend));
            }
            if let Some(Convert(kind, n)) = plan.payment {
                paid_vp |= kind == AlchemistPointsToCoins;
                let mut short = p.clone();
                if plan.burn > 0 {
                    short.apply(&Move::Play(Economic(Burn(plan.burn)))).unwrap();
                }
                if n > 1 {
                    short
                        .apply(&Move::Play(Economic(Convert(kind, n - 1))))
                        .unwrap();
                }
                assert!(
                    !short.legal_actions().contains(&plan.action),
                    "{:?}",
                    plan.action
                );
            }
        }
        assert!(paid_vp && burned);
    }
}
