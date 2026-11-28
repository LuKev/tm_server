use super::{ConstructionAction, Game, Structure};
use crate::board::{terraform_steps, Hex};
use crate::economy::{Building, DevelopmentTrack};
use crate::leech::Offer;
use crate::resources::Cost;
use crate::rounds::{Phase, ScoringAction};
use crate::setup::Faction;
use crate::Player;

#[derive(Clone, Copy)]
struct Plan {
    cost: Cost,
    spades: u8,
}

impl Game {
    pub(super) fn direct(&self, a: Hex, b: Hex) -> bool {
        a.distance(b) == 1
            || self
                .bridges
                .iter()
                .any(|&((x, y), _)| (a, b) == (x, y) || (b, a) == (x, y))
    }

    pub(super) fn reachable(&self, seat: Player, at: Hex, temporary_shipping: bool) -> bool {
        let faction = self.factions[seat.index()];
        let shipping = self.level(seat, DevelopmentTrack::Shipping)
            + u8::from(
                temporary_shipping
                    && self.rounds.card(seat).id() == 1
                    && !matches!(faction, Faction::Fakirs | Faction::Dwarves),
            );
        let edges = self.bridge_edges();
        let geometry = crate::board::Board {
            river: &self.river,
            bridges: &edges,
        };
        self.structures.iter().any(|(&origin, s)| {
            s.owner == seat
                && (geometry.direct(origin, at) || geometry.indirect(origin, at, shipping))
        })
    }

    pub(super) fn skip_cost(&self, seat: Player, at: Hex) -> Option<Cost> {
        let stronghold = self.owns_stronghold(seat);
        let (distance, cost) = match self.factions[seat.index()] {
            Faction::Fakirs => (
                2 + u32::from(stronghold),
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

    pub(super) fn transform_distance(
        &self,
        seat: Player,
        from: u8,
        to: u8,
        steps: u8,
    ) -> Option<u8> {
        let faction = self.factions[seat.index()];
        let home = faction.home();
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

    pub(super) fn terra_cost(&self, seat: Player, spades: u8) -> Cost {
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

    pub(super) fn construction_owner(&self) -> Option<Player> {
        match self.rounds.phase() {
            Phase::Action { owner, .. }
                if !self.after_main_action && !self.obligations.blocking() =>
            {
                Some(owner)
            }
            _ => None,
        }
    }

    fn construction_plan(&self, seat: Player, action: ConstructionAction) -> Option<Plan> {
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
                    .any(|(&h, s)| s.owner != seat && self.direct(h, at));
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
                let regular = self.reachable(seat, at, true);
                let mut cost = match (regular, skip) {
                    (true, false) => Cost::default(),
                    (false, true) => self.skip_cost(seat, at)?,
                    _ => return None,
                };
                let spades = self.transform_distance(seat, before, terrain, steps)?;
                if steps != 0 && self.transform_distance(seat, before, terrain, 0) == Some(steps) {
                    return None;
                }
                cost = add_cost(cost, self.terra_cost(seat, spades));
                if build {
                    if terrain != faction.home()
                        || counts.count(Building::Dwelling) >= Building::Dwelling.supply()
                    {
                        return None;
                    }
                    cost = add_cost(cost, Building::Dwelling.cost(faction, false));
                }
                (cost, spades)
            }
        };
        self.wallet(seat).resources.pay(cost).ok()?;
        Some(Plan { cost, spades })
    }

    pub fn construction_choices(&self) -> Vec<ConstructionAction> {
        let Some(seat) = self.construction_owner() else {
            return Vec::new();
        };
        let home = self.factions[seat.index()].home();
        let mut actions = Vec::new();
        for (&at, &before) in &self.terrain {
            if let Some(owned) = self.structures.get(&at) {
                for building in Building::ALL {
                    if owned.owner == seat && owned.kind.upgrade_to(building) {
                        let action = ConstructionAction::Upgrade { at, building };
                        if self.construction_plan(seat, action).is_some() {
                            actions.push(action);
                        }
                    }
                }
                continue;
            }
            if before == 7 {
                continue;
            }
            let skip = !self.reachable(seat, at, true);
            if skip && self.skip_cost(seat, at).is_none() {
                continue;
            }
            for terrain in 0..7 {
                let Some(min) = self.transform_distance(seat, before, terrain, 0) else {
                    continue;
                };
                for steps in std::iter::once(0).chain((1..=6).filter(|&n| {
                    n != min && self.transform_distance(seat, before, terrain, n).is_some()
                })) {
                    for build in [false, true] {
                        if (build && terrain != home) || (!build && terrain == before) {
                            continue;
                        }
                        let action = ConstructionAction::Transform {
                            at,
                            terrain,
                            steps,
                            build,
                            skip,
                        };
                        if self.construction_plan(seat, action).is_some() {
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
        seat: Player,
        action: ConstructionAction,
    ) -> Result<(), &'static str> {
        if self.construction_owner() != Some(seat) {
            return Err("no construction window for this seat");
        }
        let plan = self
            .construction_plan(seat, action)
            .ok_or("illegal construction")?;
        let mut next = self.clone();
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

    pub(super) fn add_points(&mut self, seat: Player, points: i32) -> Result<(), &'static str> {
        let wallet = self.rounds.wallet_mut(seat);
        wallet.points = wallet.points.checked_add(points).ok_or("points overflow")?;
        Ok(())
    }

    pub(super) fn award_spades(
        &mut self,
        seat: Player,
        spades: u8,
        scoring: bool,
    ) -> Result<(), &'static str> {
        let faction = self.factions[seat.index()];
        let n = i32::from(spades);
        let points = n
            * (i32::from(faction == Faction::Halflings)
                + if scoring {
                    self.rounds.tile().action_points(ScoringAction::Spade)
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
        seat: Player,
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
        let points = match building {
            Building::Dwelling => {
                self.rounds.tile().action_points(ScoringAction::Dwelling)
                    + 2 * i32::from(self.favors(seat)[10])
            }
            Building::TradingHouse => {
                self.rounds
                    .tile()
                    .action_points(ScoringAction::TradingHouse)
                    + 3 * i32::from(self.favors(seat)[9])
            }
            Building::Temple | Building::Sanctuary => {
                self.obligations.favor = if faction == Faction::ChaosMagicians {
                    2
                } else {
                    1
                };
                if building == Building::Sanctuary {
                    self.rounds
                        .tile()
                        .action_points(ScoringAction::StrongholdOrSanctuary)
                } else {
                    0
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
                    Faction::Auren => self.obligations.favor = 1,
                    Faction::Mermaids => self.development[seat.index()]
                        .free_shipping(self.rounds.wallet_mut(seat))?,
                    Faction::Darklings => self.obligations.ordination = true,
                    Faction::Halflings => self.open_halfling_spades(),
                    _ => (),
                }
                self.rounds
                    .tile()
                    .action_points(ScoringAction::StrongholdOrSanctuary)
            }
        };
        self.add_points(seat, points)?;
        let adjacent_power = self
            .structures
            .iter()
            .filter(|&(&h, s)| s.owner != seat && self.direct(h, at))
            .map(|(_, s)| u32::from(s.kind.power()))
            .sum();
        self.obligations.leech = Offer::new(seat, at, adjacent_power, self.wallet(seat.other()));
        if !matches!(building, Building::Temple | Building::Sanctuary) {
            self.refresh_towns(seat);
        }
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
