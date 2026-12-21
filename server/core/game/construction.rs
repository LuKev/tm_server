use super::{ConstructionAction, Game, Structure};
use crate::board::{terraform_steps, Hex};
use crate::economy::{Building, DevelopmentTrack};
use crate::leech::Offer;
use crate::resources::Cost;
use crate::rounds::ScoringAction;
use crate::setup::Faction;
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy)]
struct Plan {
    cost: Cost,
    spades: u8,
}

impl<P: crate::Seat, const N: usize> Game<P, N> {
    pub(super) fn direct(&self, a: Hex, b: Hex) -> bool {
        a.distance(b) == 1
            || self
                .bridges
                .iter()
                .any(|&((x, y), _)| (a, b) == (x, y) || (b, a) == (x, y))
    }

    fn shipping_range(&self, seat: P, temporary_shipping: bool) -> u8 {
        let faction = self.factions[seat.index()];
        self.level(seat, DevelopmentTrack::Shipping)
            + u8::from(
                temporary_shipping
                    && self.rounds.has_card(seat, 1)
                    && !matches!(faction, Faction::Fakirs | Faction::Dwarves),
            )
    }

    pub fn reachable(&self, seat: P, at: Hex, temporary_shipping: bool) -> bool {
        let shipping = self.shipping_range(seat, temporary_shipping);
        let edges = self.bridge_edges();
        let geometry = crate::board::Board {
            river: &self.river,
            bridges: &edges,
        };
        self.structures.iter().any(|(&origin, s)| {
            s.owner == seat
                && (self.direct_for(seat, origin, at) || geometry.indirect(origin, at, shipping))
        })
    }

    // Construction tests each land hex and then several transforms on it.
    // Flood from all owned land structures together, once per decision.
    // Only river hexes count against shipping; direct links stay independent.
    pub(super) fn construction_reach(&self, seat: P) -> impl Fn(Hex) -> bool + '_ {
        let limit = self.shipping_range(seat, true);
        let mut banks = HashSet::new();
        if limit > 0 {
            let mut seen = HashSet::new();
            let mut queue = VecDeque::new();
            for (&at, s) in &self.structures {
                if s.owner == seat && !self.river.contains(&at) {
                    for h in at.neighbors() {
                        if self.river.contains(&h) && seen.insert(h) {
                            queue.push_back((h, 1));
                        }
                    }
                }
            }
            while let Some((at, depth)) = queue.pop_front() {
                for h in at.neighbors() {
                    if !self.river.contains(&h) {
                        banks.insert(h);
                    } else if depth < limit && seen.insert(h) {
                        queue.push_back((h, depth + 1));
                    }
                }
            }
        }
        move |at| {
            banks.contains(&at)
                || self
                    .structures
                    .iter()
                    .any(|(&origin, s)| s.owner == seat && self.direct_for(seat, origin, at))
        }
    }

    pub(super) fn skip_cost(&self, seat: P, at: Hex) -> Option<Cost> {
        let stronghold = self.owns_stronghold(seat);
        let (distance, cost) = match self.factions[seat.index()] {
            Faction::Fakirs => (
                2 + u32::from(stronghold) + u32::from(self.flight_bonus(seat)),
                Cost {
                    priests: 1,
                    ..Cost::default()
                },
            ),
            Faction::Dwarves => (
                2,
                Cost {
                    workers: 2 - u32::from(stronghold),
                    ..Cost::default()
                },
            ),
            _ => return None,
        };
        self.structures
            .iter()
            .any(|(&from, s)| s.owner == seat && (2..=distance).contains(&from.distance(at)))
            .then_some(cost)
    }

    pub(super) fn transform_distance(&self, seat: P, from: u8, to: u8, steps: u8) -> Option<u8> {
        let faction = self.factions[seat.index()];
        let home = self.home(seat);
        if faction == Faction::Riverwalkers {
            return (from == to && to < 7 && steps == 0 && self.unlocked(seat, to)).then_some(0);
        }
        if home >= 8 {
            if steps != 0 || from == 7 || (from >= 8 && from != to) {
                return None;
            }
            if to == home {
                if from == to || home == 9 {
                    return Some(0);
                }
                let d = from.abs_diff(self.starting_terrain(seat)?);
                return Some(d.min(7 - d).max(1));
            }
            return if home == 8 && to < 7 {
                terraform_steps(from, to, to, 0)
            } else {
                None
            };
        }
        if faction == Faction::Giants {
            match (from < 7, from == home, to == home, steps) {
                (true, true, true, 0) => Some(0),
                (true, false, true, 0 | 2) => Some(2),
                _ => None,
            }
        } else {
            terraform_steps(from, to, home, steps)
        }
    }

    pub(super) fn terra_cost(&self, seat: P, spades: u8) -> Cost {
        if self.factions[seat.index()] == Faction::Prospectors {
            return Cost {
                coins: u32::from(spades) * (4 - u32::from(self.owns_stronghold(seat))),
                ..Cost::default()
            };
        }
        if self.factions[seat.index()] == Faction::TheEnlightened {
            return Cost {
                power: u32::from(spades)
                    * u32::from(3 - self.level(seat, DevelopmentTrack::Digging)),
                ..Cost::default()
            };
        }
        if self.factions[seat.index()] == Faction::Darklings {
            Cost {
                priests: u32::from(spades),
                ..Cost::default()
            }
        } else {
            Cost {
                workers: u32::from(spades)
                    * u32::from(3 - self.level(seat, DevelopmentTrack::Digging)),
                ..Cost::default()
            }
        }
    }

    pub(super) fn dwelling_cost(&self, seat: P, at: Hex) -> Cost {
        let faction = self.factions[seat.index()];
        let discount = faction == Faction::ChildrenOfTheWyrm
            && self
                .structures
                .iter()
                .any(|(&h, s)| s.owner != seat && self.direct_for(seat, h, at));
        let mut cost = Building::Dwelling.cost(faction, discount);
        if faction == Faction::Selkies && self.river.contains(&at) {
            cost.workers += 1;
        }
        cost
    }

    pub(super) fn construction_owner(&self) -> Option<P> {
        match self.decision() {
            super::Decision::Main(owner) => Some(owner),
            _ => None,
        }
    }

    fn construction_plan(
        &self,
        seat: P,
        action: ConstructionAction,
        reachable: impl Fn(Hex) -> bool,
    ) -> Option<Plan> {
        let faction = self.factions[seat.index()];
        let counts = self.income_context()[seat.index()].buildings;
        let (cost, spades) = match action {
            ConstructionAction::Upgrade { at, building } => {
                let owned = self.structures.get(&at)?;
                if owned.owner != seat
                    || !owned.kind.upgrade_to(building)
                    || counts.count(building) >= building.supply()
                {
                    return None;
                }
                let near_opponent = self
                    .structures
                    .iter()
                    .any(|(&h, s)| s.owner != seat && self.direct_for(seat, h, at));
                (building.cost(faction, near_opponent), 0)
            }
            ConstructionAction::Transform {
                at,
                terrain,
                steps,
                build,
                skip,
            } => {
                let before = *self.terrain.get(&at)?;
                if before == 7 || self.structures.contains_key(&at) || (before == terrain && !build)
                {
                    return None;
                }
                if faction == Faction::Riverwalkers
                    && !at.neighbors().any(|h| self.river.contains(&h))
                {
                    return None;
                }
                if terrain == 9 && before != 9 {
                    self.volcano_cost(seat, before)?;
                }
                let regular = reachable(at);
                let mut cost = match (regular, skip) {
                    (true, false) => Cost::default(),
                    (false, true) => self.skip_cost(seat, at)?,
                    _ => return None,
                };
                let spades = self.transform_distance(seat, before, terrain, steps)?;
                if steps != 0 && self.transform_distance(seat, before, terrain, 0) == Some(steps) {
                    return None;
                }
                let spades = if faction == Faction::Architects && build {
                    spades.saturating_sub(
                        self.bridges
                            .iter()
                            .filter(|&&((a, b), owner)| owner == seat && (a == at || b == at))
                            .count() as u8,
                    )
                } else {
                    spades
                };
                cost = add_cost(cost, self.terra_cost(seat, spades));
                if build {
                    if !self.can_build_on(seat, terrain)
                        || counts.count(Building::Dwelling) >= Building::Dwelling.supply()
                    {
                        return None;
                    }
                    cost = add_cost(cost, self.dwelling_cost(seat, at));
                }
                (cost, spades)
            }
        };
        let mut resources = self.wallet(seat).resources;
        resources
            .power
            .burn(cost.power.saturating_sub(resources.power.three))
            .ok()?;
        resources.pay(cost).ok()?;
        Some(Plan { cost, spades })
    }

    pub fn construction_choices(&self) -> Vec<ConstructionAction> {
        let Some(seat) = self.construction_owner() else {
            return Vec::new();
        };
        self.construction_choices_in(seat, self.construction_reach(seat))
    }

    fn construction_choices_in(
        &self,
        seat: P,
        reachable: impl Fn(Hex) -> bool,
    ) -> Vec<ConstructionAction> {
        let home = self.home(seat);
        let mut actions = Vec::new();
        for (&at, &before) in &self.terrain {
            if let Some(owned) = self.structures.get(&at) {
                for building in Building::ALL {
                    if owned.owner == seat && owned.kind.upgrade_to(building) {
                        let action = ConstructionAction::Upgrade { at, building };
                        if self.construction_plan(seat, action, &reachable).is_some() {
                            actions.push(action);
                        }
                    }
                }
                continue;
            }
            if before == 7 {
                continue;
            }
            let skip = !reachable(at);
            if skip && self.skip_cost(seat, at).is_none() {
                continue;
            }
            for terrain in 0..=home.max(6) {
                let Some(min) = self.transform_distance(seat, before, terrain, 0) else {
                    continue;
                };
                for steps in std::iter::once(0).chain((1..=6).filter(|&n| {
                    n != min && self.transform_distance(seat, before, terrain, n).is_some()
                })) {
                    for build in [false, true] {
                        if (build && !self.can_build_on(seat, terrain))
                            || (!build && terrain == before)
                        {
                            continue;
                        }
                        let action = ConstructionAction::Transform {
                            at,
                            terrain,
                            steps,
                            build,
                            skip,
                        };
                        if self.construction_plan(seat, action, &reachable).is_some() {
                            actions.push(action);
                        }
                    }
                }
            }
        }
        actions
    }

    pub fn apply_construction(
        &mut self,
        seat: P,
        action: ConstructionAction,
    ) -> Result<(), &'static str> {
        self.construct_with_cult(seat, action, None)
    }

    pub(super) fn construct_with_cult(
        &mut self,
        seat: P,
        action: ConstructionAction,
        track: Option<usize>,
    ) -> Result<(), &'static str> {
        if self.construction_owner() != Some(seat) {
            return Err("no construction window for this seat");
        }
        let plan = self
            .construction_plan(seat, action, |at| self.reachable(seat, at, true))
            .ok_or("illegal construction")?;
        let mut next = self.clone();
        let p = &mut next.rounds.wallet_mut(seat).resources.power;
        p.burn(plan.cost.power.saturating_sub(p.three))?;
        next.rounds.wallet_mut(seat).resources.pay(plan.cost)?;
        match action {
            ConstructionAction::Upgrade { at, building } => next.construct(seat, at, building)?,
            ConstructionAction::Transform {
                at,
                terrain,
                build,
                skip,
                ..
            } => {
                if terrain == 9 && self.terrain[&at] != 9 {
                    next.pay_volcano(seat, self.terrain[&at], track)?;
                }
                next.terrain.insert(at, terrain);
                let darklings = self.factions[seat.index()] == Faction::Darklings;
                next.add_points(
                    seat,
                    4 * i32::from(skip)
                        + if darklings {
                            2 * i32::from(plan.spades)
                        } else {
                            0
                        },
                )?;
                next.award_spades(seat, plan.spades, true)?;
                if build {
                    next.construct(seat, at, Building::Dwelling)?;
                }
            }
        }
        next.complete_main_action();
        *self = next;
        Ok(())
    }

    pub(super) fn add_points(&mut self, seat: P, points: i32) -> Result<(), &'static str> {
        let wallet = self.rounds.wallet_mut(seat);
        wallet.points = wallet.points.checked_add(points).ok_or("points overflow")?;
        Ok(())
    }

    pub(super) fn award_spades(
        &mut self,
        seat: P,
        spades: u8,
        scoring: bool,
    ) -> Result<(), &'static str> {
        let faction = self.factions[seat.index()];
        let n = i32::from(spades);
        let points = n
            * (i32::from(faction == Faction::Halflings)
                + if scoring {
                    self.rounds.action_points(seat, ScoringAction::Spade)
                } else {
                    0
                });
        self.add_points(seat, points)?;
        if faction == Faction::Alchemists && self.owns_stronghold(seat) {
            self.rounds
                .wallet_mut(seat)
                .resources
                .power
                .gain(2 * u32::from(spades))?;
        }
        Ok(())
    }

    /// The caller has already validated placement, supply and costs.
    pub(super) fn construct(
        &mut self,
        seat: P,
        at: Hex,
        building: Building,
    ) -> Result<(), &'static str> {
        self.structures.insert(
            at,
            Structure {
                owner: seat,
                kind: building,
            },
        );
        let faction = self.factions[seat.index()];
        let i = seat.index();
        match (faction, building) {
            (Faction::SnowShamans, Building::Stronghold) => self.snow_dwellings(seat)?,
            (Faction::Dragonlords, Building::Stronghold) => {
                self.rounds.wallet_mut(seat).resources.power.one += N as u32
            }
            (Faction::Wisps, Building::Stronghold) => {
                self.add_points(seat, 7)?;
                if self.has_dwelling_supply(seat)
                    && self
                        .terrain
                        .iter()
                        .any(|(h, &t)| t == 2 && !self.structures.contains_key(h))
                {
                    self.variants[i].wisps = Some(at);
                }
            }
            (Faction::Wisps, Building::TradingHouse) => self.variants[i].wisps = Some(at),
            (Faction::Goblins, Building::Temple | Building::Sanctuary) => {
                self.variants[i].tokens += 1
            }
            (Faction::Conspirators, Building::Stronghold) => self.grant_favors(seat, 1),
            (Faction::ChildrenOfTheWyrm, Building::Stronghold) => {
                let power = &mut self.rounds.wallet_mut(seat).resources.power;
                power.one += 12u32.saturating_sub(power.total() as u32);
            }
            (Faction::DynionGeifr, Building::Stronghold) => {
                self.rounds.wallet_mut(seat).resources.priests += 2.min(self.priest_capacity(seat))
            }
            _ => (),
        }
        let points = match building {
            Building::Dwelling => {
                self.rounds.action_points(seat, ScoringAction::Dwelling)
                    + 2 * i32::from(self.favors(seat)[10])
            }
            Building::TradingHouse => {
                self.rounds.action_points(seat, ScoringAction::TradingHouse)
                    + 3 * i32::from(self.favors(seat)[9])
            }
            Building::Temple | Building::Sanctuary => {
                self.grant_favors(
                    seat,
                    if faction == Faction::ChaosMagicians {
                        2
                    } else {
                        1
                    },
                );
                if building == Building::Sanctuary {
                    self.rounds
                        .action_points(seat, ScoringAction::StrongholdOrSanctuary)
                } else {
                    self.rounds.action_points(seat, ScoringAction::Temple)
                }
            }
            Building::Stronghold => {
                match faction {
                    Faction::Alchemists => {
                        self.rounds.wallet_mut(seat).resources.power.gain(12)?;
                    }
                    Faction::Cultists => {
                        self.add_points(seat, 7)?;
                    }
                    Faction::Auren => self.grant_favors(seat, 1),
                    Faction::Mermaids => self.development[seat.index()]
                        .free_shipping(self.rounds.wallet_mut(seat))?,
                    Faction::Darklings => self.obligations.ordination = true,
                    Faction::Halflings => self.open_halfling_spades(),
                    _ => (),
                }
                self.rounds
                    .action_points(seat, ScoringAction::StrongholdOrSanctuary)
            }
        };
        self.add_points(seat, points)?;
        let mut power = [0u32; N];
        for (&h, s) in &self.structures {
            if s.owner != seat && (self.direct_for(seat, h, at) || self.direct_for(s.owner, h, at))
            {
                power[s.owner.index()] += u32::from(self.building_power(s.owner, s.kind));
            }
        }
        let order = self.rounds.order();
        let start = order
            .iter()
            .position(|&p| p == seat)
            .expect("builder seated");
        for offset in (1..N).rev() {
            let to = order[(start + offset) % N];
            if let Some(offer) = Offer::for_target(seat, to, at, power[to.index()], self.wallet(to))
            {
                if let Some(next) = self.obligations.leech.replace(offer) {
                    self.obligations.queued.push(next);
                }
            }
        }
        self.refresh_towns(seat);
        Ok(())
    }
}

pub(super) fn add_cost(a: Cost, b: Cost) -> Cost {
    Cost {
        coins: a.coins + b.coins,
        workers: a.workers + b.workers,
        priests: a.priests + b.priests,
        power: a.power + b.power,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{rounds::SetupDraw, setup::Setup, Player};

    #[test]
    fn construction_frontier_matches_single_targets_and_ordered_moves() {
        let mut ranges = [false; 7];
        for faction in Faction::ALL {
            let other = if faction.home() == 3 {
                Faction::Nomads
            } else {
                Faction::Witches
            };
            // The second player chooses card zero before the first takes +1 shipping.
            let mut setup = Setup::new([faction, other], [0, 1, 2, 3, 4]).unwrap();
            while let Some(owner) = setup.owner() {
                setup.apply(owner, setup.legal_actions()[0]).unwrap();
            }
            let mut g = Game::from_setup(&setup, SetupDraw::sample(41).scoring).unwrap();
            for p in Player::ALL {
                loop {
                    ranges[g.shipping_range(p, true) as usize] = true;
                    let reachable = g.construction_reach(p);
                    for &h in g.terrain.keys() {
                        assert_eq!(reachable(h), g.reachable(p, h, true));
                    }
                    assert_eq!(
                        g.construction_choices_in(p, reachable),
                        g.construction_choices_in(p, |h| g.reachable(p, h, true))
                    );
                    for free in [1, 2] {
                        for (first, second, build) in g.spade_placements(p, free) {
                            assert!(g.spade_plan(p, free, first, second, build).is_some());
                        }
                    }
                    let track = &mut g.development[p.index()];
                    if track.advance(DevelopmentTrack::Shipping).is_none() {
                        break;
                    }
                    track.free_shipping(g.rounds.wallet_mut(p)).unwrap();
                }
            }
        }
        assert_eq!(ranges, [true; 7]);
    }
}
