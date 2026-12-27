use super::{construction::add_cost, Game};
use crate::{
    board::{Board, Hex},
    economy::Building,
    resources::Cost,
    setup::Faction,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum PowerKind {
    Bridge,
    Priest,
    Workers,
    Coins,
    OneSpade,
    TwoSpades,
}

impl PowerKind {
    pub(super) fn price(self) -> u32 {
        [3, 3, 4, 4, 4, 6][self as usize]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpadeTarget {
    pub at: Hex,
    pub terrain: u8,
    pub skip: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PowerMove {
    Block(PowerKind),
    Gain(PowerKind),
    Bridge {
        a: Hex,
        b: Hex,
        workers: bool,
    },
    Spades {
        double: bool,
        first: Option<SpadeTarget>,
        second: Option<SpadeTarget>,
        build: bool,
    },
}

#[derive(Clone, Copy)]
pub(super) struct SpadePlan {
    pub(super) cost: Cost,
    spades: u8,
    paid_spades: u8,
}

impl<P: crate::Seat, const N: usize> Game<P, N> {
    fn price(&self, seat: P, kind: PowerKind) -> u32 {
        kind.price() - u32::from(self.factions[seat.index()] == Faction::Yetis)
    }

    fn power_open(&self, seat: P, kind: PowerKind) -> bool {
        let f = self.factions[seat.index()];
        if f == Faction::Riverwalkers && matches!(kind, PowerKind::OneSpade | PowerKind::TwoSpades)
        {
            return false;
        }
        let r = self.wallet(seat).resources;
        let cost = self.price(seat, kind);
        let burn = if f == Faction::ChildrenOfTheWyrm {
            r.power.two / 3 * 2
        } else {
            r.power.two / 2
        };
        let open = self.used_power & (1 << kind as u8) == 0
            || (f == Faction::Yetis && self.owns_stronghold(seat));
        open && (cost <= r.power.three + burn
            || (f == Faction::ChashDallah && self.owns_stronghold(seat) && cost <= r.coins))
    }

    fn claim_power(&mut self, seat: P, kind: PowerKind, coins: bool) -> Result<(), &'static str> {
        if !self.power_open(seat, kind) {
            return Err("power action is taken or unaffordable");
        }
        let cost = self.price(seat, kind);
        let r = self.wallet(seat).resources;
        let need = cost.saturating_sub(r.power.three);
        let f = self.factions[seat.index()];
        let can_pay_coins =
            f == Faction::ChashDallah && self.owns_stronghold(seat) && r.coins >= cost;
        if coins && !can_pay_coins {
            return Err("cannot pay coins for power action");
        }
        if can_pay_coins && (coins || need > 0) {
            self.rounds.wallet_mut(seat).resources.coins -= cost;
        } else {
            self.burn_power(
                seat,
                if f == Faction::ChildrenOfTheWyrm {
                    need.div_ceil(2)
                } else {
                    need
                },
            )?;
            self.rounds.wallet_mut(seat).resources.power.spend(cost)?;
        }
        self.used_power |= 1 << kind as u8;
        Ok(())
    }

    pub(super) fn bridge_cost(&self, seat: P) -> Option<Cost> {
        match self.factions[seat.index()] {
            Faction::Engineers | Faction::Atlanteans => Some(Cost {
                workers: 2,
                ..Cost::default()
            }),
            Faction::Architects => Some(Cost {
                priests: 1,
                ..Cost::default()
            }),
            _ => None,
        }
    }

    pub(super) fn can_bridge(&self, seat: P, a: Hex, b: Hex) -> bool {
        if order(a) >= order(b)
            || self.bridges.iter().filter(|&&(_, p)| p == seat).count() >= 3
            || ![a, b]
                .iter()
                .any(|h| self.structures.get(h).is_some_and(|s| s.owner == seat))
        {
            return false;
        }
        Board {
            river: &self.river,
            bridges: &self.bridge_edges(),
        }
        .can_bridge_on(a, b, |h| self.terrain.get(&h).is_some_and(|&t| t != 7))
    }

    pub(super) fn power_choices(&self, seat: P, mut emit: impl FnMut(PowerMove, Cost)) {
        use PowerKind::*;

        for kind in [Bridge, Priest, Workers, Coins] {
            if !self.power_open(seat, kind) {
                continue;
            }
            emit(PowerMove::Block(kind), Cost::default());
            if kind != Bridge && (kind != Priest || self.priest_capacity(seat) > 0) {
                emit(PowerMove::Gain(kind), Cost::default());
            }
        }
        let worker_bridge = self
            .bridge_cost(seat)
            .is_some_and(|cost| self.wallet(seat).resources.pay(cost).is_ok());
        let power_bridge = self.power_open(seat, Bridge);
        if (worker_bridge || power_bridge)
            && self.bridges.iter().filter(|&&(_, p)| p == seat).count() < 3
        {
            for (&a, building) in &self.structures {
                if building.owner != seat {
                    continue;
                }
                for b in a.bridge_ends() {
                    if order(a) > order(b)
                        && self.structures.get(&b).is_some_and(|s| s.owner == seat)
                    {
                        continue;
                    }
                    let (a, b) = if order(a) < order(b) { (a, b) } else { (b, a) };
                    if self.can_bridge(seat, a, b) {
                        if power_bridge {
                            emit(
                                PowerMove::Bridge {
                                    a,
                                    b,
                                    workers: false,
                                },
                                Cost::default(),
                            );
                        }
                        if worker_bridge {
                            emit(
                                PowerMove::Bridge {
                                    a,
                                    b,
                                    workers: true,
                                },
                                self.bridge_cost(seat).unwrap(),
                            );
                        }
                    }
                }
            }
        }
        for (kind, double) in [(OneSpade, false), (TwoSpades, true)] {
            if !self.power_open(seat, kind) {
                continue;
            }
            emit(
                PowerMove::Spades {
                    double,
                    first: None,
                    second: None,
                    build: false,
                },
                Cost::default(),
            );
            // The Enlightened may pay extra spades in power, and Chash Dallah
            // may pay for the action with the same coins needed for the build.
            let mut paid;
            let origin = if matches!(
                self.factions[seat.index()],
                Faction::TheEnlightened | Faction::ChashDallah
            ) {
                paid = self.clone();
                if paid.claim_power(seat, kind, false).is_err() {
                    continue;
                }
                &paid
            } else {
                self
            };
            for (first, second, build, mut cost) in
                origin.spade_placements(seat, 1 + u8::from(double))
            {
                cost.power += kind.price();
                emit(
                    PowerMove::Spades {
                        double,
                        first: Some(first),
                        second,
                        build,
                    },
                    cost,
                );
            }
        }
    }

    fn target(&self, seat: P, t: SpadeTarget, reach: bool) -> Option<(u8, Cost)> {
        let before = *self.terrain.get(&t.at)?;
        if before == 7 || self.structures.contains_key(&t.at) {
            return None;
        }
        let cost = match (reach, t.skip) {
            (false, true) => self.skip_cost(seat, t.at)?,
            (true, false) => Cost::default(),
            _ => return None,
        };
        let n = self.transform_distance(seat, before, t.terrain, 0)?;
        (n > 0).then_some((n, cost))
    }

    pub(super) fn spade_plan(
        &self,
        seat: P,
        free: u8,
        first: SpadeTarget,
        second: Option<SpadeTarget>,
        build: bool,
    ) -> Option<SpadePlan> {
        let reachable = |at| self.reachable(seat, at, true);
        if self.converts_spades(seat) {
            return None;
        }
        let first_cost = self.target(seat, first, reachable(first.at))?;
        let second = match second {
            Some(t) => Some((t, self.target(seat, t, reachable(t.at))?)),
            None => None,
        };
        self.spade_quote(seat, free, (first, first_cost), second, build)
    }

    // Price each combination using the two targets as they were on the
    // original board. Enumerating pairs needn't revalidate the same hex.
    fn spade_quote(
        &self,
        seat: P,
        free: u8,
        (first, (n, skip)): (SpadeTarget, (u8, Cost)),
        second: Option<(SpadeTarget, (u8, Cost))>,
        build: bool,
    ) -> Option<SpadePlan> {
        let faction = self.factions[seat.index()];
        let home = self.home(seat);
        if n > free
            && faction != Faction::Giants
            && self.transform_distance(seat, self.terrain[&first.at], home, 0)?
                != n + self.transform_distance(seat, first.terrain, home, 0)?
        {
            return None;
        }
        let paid_spades = n.saturating_sub(free);
        let mut cost = add_cost(skip, self.terra_cost(seat, paid_spades));
        let mut spades = n;
        if let Some((second, (needed, skip))) = second {
            if free != 2
                || n != 1
                || first.terrain != home
                || first.at == second.at
                || (first.skip && second.skip)
            {
                return None;
            }
            if needed != 1 {
                return None;
            }
            cost = add_cost(cost, skip);
            spades += 1;
        }
        if build {
            if first.terrain != home || !self.has_dwelling_supply(seat) {
                return None;
            }
            cost = add_cost(cost, self.dwelling_cost(seat, first.at));
        }
        let mut r = self.wallet(seat).resources;
        r.power
            .burn(cost.power.saturating_sub(r.power.three))
            .ok()?;
        r.pay(cost).ok()?;
        Some(SpadePlan {
            cost,
            spades,
            paid_spades,
        })
    }

    pub(super) fn has_dwelling_supply(&self, seat: P) -> bool {
        self.structures
            .values()
            .filter(|s| s.owner == seat && s.kind == Building::Dwelling)
            .count()
            < Building::Dwelling.supply() as usize
    }

    pub(super) fn spade_placements(
        &self,
        seat: P,
        free: u8,
    ) -> Vec<(SpadeTarget, Option<SpadeTarget>, bool, Cost)> {
        let home = self.home(seat);
        if self.converts_spades(seat) {
            return vec![];
        }
        // Both spades use the position before either transformation.
        // The single-action path still validates each target independently.
        let reachable = self.construction_reach(seat);
        let mut targets = Vec::new();
        for (&at, &before) in self.terrain.iter() {
            if before == 7 || self.structures.contains_key(&at) {
                continue;
            }
            let skip = !reachable(at);
            let cost = if skip {
                let Some(cost) = self.skip_cost(seat, at) else {
                    continue;
                };
                cost
            } else {
                Cost::default()
            };
            for terrain in 0..=home.max(6) {
                if let Some(n) = self.transform_distance(seat, before, terrain, 0) {
                    if n > 0 {
                        targets.push((SpadeTarget { at, terrain, skip }, (n, cost)));
                    }
                }
            }
        }
        let mut out = Vec::new();
        let singles: Vec<_> = targets
            .iter()
            .copied()
            .filter(|&(_, (n, _))| n == 1)
            .collect();
        for &a @ (first, (n, _)) in &targets {
            for build in [false, true] {
                if build && first.terrain != home {
                    continue;
                }
                if let Some(plan) = self.spade_quote(seat, free, a, None, build) {
                    out.push((first, None, build, plan.cost));
                }
                if free == 2 && n == 1 && first.terrain == home {
                    for &b in &singles {
                        if let Some(plan) = self.spade_quote(seat, free, a, Some(b), build) {
                            out.push((first, Some(b.0), build, plan.cost));
                        }
                    }
                }
            }
        }
        out
    }

    pub(super) fn execute_spades(
        &mut self,
        seat: P,
        first: SpadeTarget,
        second: Option<SpadeTarget>,
        build: bool,
        plan: SpadePlan,
    ) -> Result<(), &'static str> {
        let r = &mut self.rounds.wallet_mut(seat).resources;
        r.power
            .burn(plan.cost.power.saturating_sub(r.power.three))?;
        r.pay(plan.cost)?;
        std::sync::Arc::make_mut(&mut self.terrain).insert(first.at, first.terrain);
        if let Some(second) = second {
            std::sync::Arc::make_mut(&mut self.terrain).insert(second.at, second.terrain);
        }
        let mut points = 4 * i32::from(first.skip || second.is_some_and(|t| t.skip));
        if self.factions[seat.index()] == Faction::Darklings {
            points += 2 * i32::from(plan.paid_spades);
        }
        self.add_points(seat, points)?;
        self.award_spades(seat, plan.spades, true)?;
        if build {
            self.construct(seat, first.at, Building::Dwelling)?;
        }
        Ok(())
    }

    pub(super) fn apply_power(
        &mut self,
        seat: P,
        action: PowerMove,
        coins: bool,
    ) -> Result<(), &'static str> {
        use PowerKind::*;
        if self.construction_owner() != Some(seat) {
            return Err("power action is outside a main action window");
        }
        let mut next = self.clone();
        match action {
            PowerMove::Block(kind) if !matches!(kind, OneSpade | TwoSpades) => {
                next.claim_power(seat, kind, coins)?
            }
            PowerMove::Gain(kind) if matches!(kind, Priest | Workers | Coins) => {
                if kind == Priest && self.priest_capacity(seat) == 0 {
                    return Err("no priest available");
                }
                next.claim_power(seat, kind, coins)?;
                let r = &mut next.rounds.wallet_mut(seat).resources;
                match kind {
                    Priest => r.priests += 1,
                    Workers => r.workers += 2,
                    Coins => r.coins += 7,
                    _ => unreachable!(),
                }
            }
            PowerMove::Bridge { a, b, workers } => {
                if !self.can_bridge(seat, a, b) {
                    return Err("invalid bridge endpoints or exhausted pieces");
                }
                if workers {
                    next.rounds
                        .wallet_mut(seat)
                        .resources
                        .pay(self.bridge_cost(seat).ok_or("faction bridge unavailable")?)?;
                } else {
                    next.claim_power(seat, Bridge, coins)?;
                }
                next.bridges.push(((a, b), seat));
                next.bridges.sort_by_key(|&(edge, _)| edge);
                next.refresh_towns(seat);
            }
            PowerMove::Spades {
                double,
                first,
                second,
                build,
            } => {
                next.claim_power(seat, if double { TwoSpades } else { OneSpade }, coins)?;
                if let Some(first) = first {
                    let plan = next
                        .spade_plan(seat, 1 + u8::from(double), first, second, build)
                        .ok_or("invalid spade placement")?;
                    next.execute_spades(seat, first, second, build, plan)?;
                } else if second.is_some() || build {
                    return Err("missing first spade placement");
                } else if self.converts_spades(seat) {
                    next.convert_spades(seat, 1 + u8::from(double), true)?;
                }
            }
            _ => return Err("unsupported power action parameters"),
        }
        next.complete_main_action();
        *self = next;
        Ok(())
    }
}

fn order(h: Hex) -> (i16, i16) {
    (h.1, h.0)
}
