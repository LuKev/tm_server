use super::Game;
use crate::board::Hex;
use crate::cult::{Track, TRACKS};
use crate::economy::Building;
use crate::leech::{respond, Offer, Reaction, Response};
use crate::rounds::{Phase, ScoringAction};
use crate::setup::Faction;
use crate::Player;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum TownTile {
    Coins = 0,
    Power = 1,
    Workers = 2,
    Shipping = 3,
    Cult = 4,
    Priest = 5,
    Points = 6,
    DoubleCult = 7,
}

impl TownTile {
    pub const PLAYABLE: [Self; 8] = [
        Self::Coins,
        Self::Power,
        Self::Workers,
        Self::Shipping,
        Self::Cult,
        Self::Priest,
        Self::Points,
        Self::DoubleCult,
    ];
    pub const ALL: [Self; 5] = [
        Self::Coins,
        Self::Power,
        Self::Workers,
        Self::Cult,
        Self::Priest,
    ];
    fn points(self) -> i32 {
        [5, 6, 7, 4, 8, 9, 11, 2][self as usize]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RewardAction {
    Leech(Response),
    Favor(u8),
    Ordination(u8),
    Cultists(Track),
    Town { at: Hex, tile: TownTile },
    TownCultTop(u8),
    HalflingSpade { at: Hex, terrain: u8 },
    HalflingDwelling(Hex),
    HalflingSkip,
    CultSpade { at: Hex, terrain: u8 },
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Town {
    buildings: BTreeSet<Hex>,
    river: Option<Hex>,
}

impl Town {
    fn anchor(&self) -> Hex {
        self.river
            .unwrap_or_else(|| *self.buildings.iter().min_by_key(|h| (h.1, h.0)).unwrap())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct HalflingSpades {
    left: u8,
    targets: BTreeSet<Hex>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Obligations<P = Player> {
    pub(super) leech: Option<Offer<P>>,
    pub(super) queued: Vec<Offer<P>>,
    pub(super) accepted: bool,
    pub(super) favor: u8,
    pub(super) ordination: bool,
    cultist: bool,
    halflings: Option<HalflingSpades>,
    top: Option<(u8, u32)>,
    cult_steps: u8,
    towns: Vec<Town>,
}

impl Obligations {
    pub(super) fn encode(&self, out: &mut Vec<u8>) {
        use super::identity::hex;
        out.extend([
            self.favor,
            u8::from(self.ordination),
            u8::from(self.cultist),
        ]);
        if let Some(offer) = self.leech {
            out.extend([1, offer.from as u8]);
            hex(out, offer.source);
            out.extend(offer.amount().to_le_bytes());
        } else {
            out.push(0);
        }
        if let Some((candidates, count)) = self.top {
            out.extend([1, candidates]);
            out.extend(count.to_le_bytes());
        } else {
            out.push(0);
        }
        if let Some(spades) = &self.halflings {
            out.extend([1, spades.left, spades.targets.len() as u8]);
            for &h in &spades.targets {
                hex(out, h);
            }
        } else {
            out.push(0);
        }
        out.push(self.towns.len() as u8);
        for town in &self.towns {
            // Persistent obligations contain land towns only. Optional Mermaid
            // river choices are derived from the board and not stored here.
            debug_assert!(town.river.is_none());
            out.push(town.buildings.len() as u8);
            for &h in &town.buildings {
                hex(out, h);
            }
        }
    }
}
impl<P> Default for Obligations<P> {
    fn default() -> Self {
        Self {
            leech: None,
            queued: Vec::new(),
            accepted: false,
            favor: 0,
            ordination: false,
            cultist: false,
            halflings: None,
            top: None,
            cult_steps: 1,
            towns: Vec::new(),
        }
    }
}
impl<P> Obligations<P> {
    pub(super) fn blocking(&self) -> bool {
        self.leech.is_some()
            || self.favor > 0
            || self.ordination
            || self.cultist
            || self.halflings.is_some()
            || self.top.is_some()
            || !self.towns.is_empty()
    }
}

impl Game {
    pub(super) fn fill_reward_features(
        &self,
        observer: Player,
        spatial: &mut impl crate::features::Spatial,
        global: &mut [f32; crate::features::GLOBALS],
    ) {
        use crate::features::{mark, role};
        let pending = &self.obligations;
        global[256] = f32::from(pending.favor) / 2.0;
        global[257] = f32::from(u8::from(pending.ordination));
        global[258] = f32::from(u8::from(pending.cultist));
        if let Some(offer) = pending.leech {
            global[259] = offer.amount() as f32 / 12.0;
            global[260 + role(offer.from, observer)] = 1.0;
            mark(spatial, 42, offer.source);
        }
        if let Some((mask, count)) = pending.top {
            global[262] = 1.0;
            global[263] = count as f32 / 4.0;
            for i in 0..4 {
                global[264 + i] = f32::from(u8::from(mask & (1 << i) != 0));
            }
        }
        if let Some(spades) = &pending.halflings {
            global[268] = 1.0;
            global[269] = f32::from(spades.left) / 3.0;
            for &h in &spades.targets {
                mark(spatial, 41, h);
            }
        }
        for (i, town) in pending.towns.iter().enumerate() {
            assert!(i < 5, "base town obligation bound");
            for &h in &town.buildings {
                mark(spatial, 34 + i, h);
            }
        }
        for p in Player::ALL {
            let delayed = self.delayed_towns(p);
            global[270 + role(p, observer)] = delayed.len() as f32 / 5.0;
            for town in delayed {
                let plane = 39 + role(p, observer);
                mark(spatial, plane, town.anchor());
                for h in town.buildings {
                    mark(spatial, plane, h);
                }
            }
        }
    }
}
impl<P: crate::Seat, const N: usize> Game<P, N> {
    pub fn halfling_spades(&self) -> u8 {
        self.obligations.halflings.as_ref().map_or(0, |s| s.left)
    }
    pub fn pending_favors(&self) -> u8 {
        self.obligations.favor
    }
    pub fn town_members(&self) -> impl Iterator<Item = &BTreeSet<Hex>> {
        self.obligations.towns.iter().map(|t| &t.buildings)
    }
    pub fn town_anchor(&self, seat: P, at: Hex) -> Hex {
        if let Some(t) = self
            .obligations
            .towns
            .iter()
            .find(|t| t.buildings.contains(&at))
        {
            return t.anchor();
        }
        let towns = self.delayed_towns(seat);
        towns
            .iter()
            .find(|t| t.anchor() == at)
            .or_else(|| towns.iter().find(|t| t.buildings.contains(&at)))
            .map_or(at, Town::anchor)
    }
    pub fn pending_towns(&self) -> Vec<Hex> {
        self.obligations.towns.iter().map(Town::anchor).collect()
    }
    pub(super) fn initial_town(&mut self, at: Hex) {
        self.obligations.towns.push(Town {
            buildings: BTreeSet::from([at]),
            river: None,
        });
    }
    pub(super) fn open_halfling_spades(&mut self) {
        self.obligations.halflings = Some(HalflingSpades {
            left: 3,
            targets: BTreeSet::new(),
        });
    }

    pub fn favor_stock(&self, i: usize) -> u8 {
        let copies: u8 = if i < 4 { 1 } else { 3 };
        let taken: u8 = self
            .favors
            .iter()
            .zip(&self.variants)
            .map(|(tiles, state)| u8::from(tiles[i]) + state.duplicates[i])
            .sum();
        copies.saturating_sub(taken)
    }

    fn favor_available(&self, seat: P, id: u8) -> bool {
        let i = id as usize;
        i < 12 && !self.favors[seat.index()][i] && self.favor_stock(i) > 0
    }

    pub(super) fn grant_favors(&mut self, seat: P, count: usize) {
        self.obligations.favor = (0..12)
            .filter(|&id| self.favor_available(seat, id))
            .take(count)
            .count() as u8;
    }

    pub(super) fn bump_cult(
        &mut self,
        seat: P,
        track: Track,
        spaces: u8,
    ) -> Result<(), &'static str> {
        let credit = self.obligations.towns.len() as u32;
        self.cults.advance(
            seat,
            track,
            spaces,
            &mut self.keys[seat.index()],
            credit,
            &mut self.rounds.wallet_mut(seat).resources.power,
        )?;
        Ok(())
    }

    pub(super) fn component(&self, seat: P, origin: Hex, river: Option<Hex>) -> BTreeSet<Hex> {
        let mut seen = BTreeSet::from([origin]);
        let mut todo = vec![origin];
        while let Some(at) = todo.pop() {
            for (&h, s) in &self.structures {
                if s.owner == seat
                    && (self.direct_for(seat, at, h)
                        || river.is_some_and(|r| at.distance(r) == 1 && h.distance(r) == 1))
                    && seen.insert(h)
                {
                    todo.push(h);
                }
            }
        }
        seen
    }

    fn town_eligible(&self, seat: P, buildings: &BTreeSet<Hex>) -> bool {
        if buildings.len() < 3 || !buildings.is_disjoint(&self.town_buildings) {
            return false;
        }
        let kinds = buildings.iter().map(|h| self.structures[h].kind);
        let bridges = if self.factions[seat.index()] == Faction::Architects {
            self.bridges
                .iter()
                .filter(|&&((a, b), p)| {
                    p == seat && buildings.contains(&a) && buildings.contains(&b)
                })
                .count() as u8
        } else {
            0
        };
        (buildings.len() >= 4
            || kinds.clone().any(|b| {
                b == Building::Sanctuary
                    || (b == Building::Stronghold
                        && self.factions[seat.index()] == Faction::DynionGeifr)
            }))
            && bridges + kinds.map(|b| self.building_power(seat, b)).sum::<u8>()
                >= if self.favors(seat)[4] { 6 } else { 7 }
    }

    pub(super) fn refresh_towns(&mut self, seat: P) {
        let mermaids = self.factions[seat.index()] == Faction::Mermaids;
        if mermaids {
            self.obligations.towns.clear();
        }
        let mut visited = BTreeSet::<Hex>::new();
        let mut components = Vec::new();
        for (&hex, structure) in &self.structures {
            if structure.owner != seat || visited.contains(&hex) {
                continue;
            }
            let connected = self.component(seat, hex, None);
            visited.extend(&connected);
            if self.town_eligible(seat, &connected) {
                components.push(connected);
            }
        }
        components.sort_by_key(|c| c.iter().map(|h| (h.1, h.0)).min());
        for connected in components {
            if let Some(overlap) = self
                .obligations
                .towns
                .iter()
                .position(|town| !town.buildings.is_disjoint(&connected))
            {
                let reserved: BTreeSet<_> = self
                    .obligations
                    .towns
                    .iter()
                    .flat_map(|t| t.buildings.iter().copied())
                    .collect();
                self.obligations.towns[overlap]
                    .buildings
                    .extend(connected.difference(&reserved));
            } else {
                self.obligations.towns.push(Town {
                    buildings: connected,
                    river: None,
                });
            }
        }
    }

    #[cfg(test)]
    pub(super) fn check_delayed_towns(&self, seat: P) {
        let mut expected = Vec::new();
        for &river in self.river.iter() {
            let Some(from) = river
                .neighbors()
                .find(|h| self.structures.get(h).is_some_and(|s| s.owner == seat))
            else {
                continue;
            };
            let buildings = self.component(seat, from, Some(river));
            if buildings.len() > self.component(seat, from, None).len()
                && self.town_eligible(seat, &buildings)
            {
                expected.push(Town {
                    buildings,
                    river: Some(river),
                });
            }
        }
        expected.sort_by_key(|t| (t.anchor().1, t.anchor().0));
        assert_eq!(self.delayed_towns(seat), expected);
    }

    fn delayed_towns(&self, seat: P) -> Vec<Town> {
        if self.factions[seat.index()] != Faction::Mermaids || !self.obligations.towns.is_empty() {
            return Vec::new();
        }
        // Every legal river must connect two previously disjoint components.
        // A touched building in an existing town disqualifies the entire union.
        let coast: Vec<_> = self
            .structures
            .iter()
            .filter(|(h, s)| s.owner == seat && !self.town_buildings.contains(h))
            .map(|(&h, _)| h)
            .collect();
        if coast.len() < 3 {
            return Vec::new();
        }
        let mut towns = Vec::new();
        for &river in self.river.iter() {
            let mut adjacent = coast.iter().copied().filter(|h| h.distance(river) == 1);
            let Some(from) = adjacent.next() else {
                continue;
            };
            if !adjacent.any(|h| !self.direct_for(seat, from, h))
                || self.town_tiles.contains_key(&river)
            {
                continue;
            }
            let component = self.component(seat, from, Some(river));
            if component.len() > self.component(seat, from, None).len()
                && self.town_eligible(seat, &component)
            {
                towns.push(Town {
                    buildings: component,
                    river: Some(river),
                });
            }
        }
        towns.sort_by_key(|t| (t.anchor().1, t.anchor().0));
        towns
    }

    fn town_choices(&self, towns: &[Town], out: &mut Vec<RewardAction>) {
        for town in towns {
            for &tile in if self.promo_towns {
                TownTile::PLAYABLE.as_slice()
            } else {
                TownTile::ALL.as_slice()
            } {
                if self
                    .town_tiles
                    .values()
                    .filter(|&&(_, t)| t == tile)
                    .count()
                    < if matches!(tile, TownTile::Points | TownTile::DoubleCult) {
                        1
                    } else {
                        2
                    }
                {
                    out.push(RewardAction::Town {
                        at: town.anchor(),
                        tile,
                    });
                }
            }
        }
    }

    pub fn reward_choices(&self) -> Vec<RewardAction> {
        if self.pending_variant() {
            return Vec::new();
        }
        use RewardAction::*;
        let Some(seat) = self.decision_owner() else {
            return Vec::new();
        };
        let pending = &self.obligations;
        if pending.leech.is_some() {
            return vec![Leech(Response::AcceptMaximum), Leech(Response::Decline)];
        }
        if let Some((candidates, count)) = pending.top {
            return (0u8..16)
                .filter(|&m| m & !candidates == 0 && m.count_ones() == count)
                .map(TownCultTop)
                .collect();
        }
        let mut actions = Vec::new();
        let town = !pending.towns.is_empty();
        self.town_choices(&pending.towns, &mut actions);
        if pending.ordination {
            actions.extend((0..=self.wallet(seat).resources.workers.min(3) as u8).map(Ordination));
            if !town {
                return actions;
            }
        }
        if pending.favor > 0 {
            actions.extend(
                (0..12)
                    .filter(|&tile| self.favor_available(seat, tile))
                    .map(Favor),
            );
            if !town {
                return actions;
            }
        }
        if pending.cultist && !town {
            return TRACKS.map(Cultists).to_vec();
        }
        if let Some(spades) = &pending.halflings {
            let home = self.home(seat);
            let can_transform =
                spades.left > 0 && spades.targets.iter().all(|h| self.terrain[h] == home);
            if can_transform {
                let reachable = self.construction_reach(seat);
                for (&at, &before) in self.terrain.iter() {
                    if before >= 7
                        || self.structures.contains_key(&at)
                        || spades.targets.contains(&at)
                        || !reachable(at)
                    {
                        continue;
                    }
                    for terrain in 0..7 {
                        let Some(n) = self.halfling_steps(seat, before, terrain, spades) else {
                            continue;
                        };
                        if n > 0 {
                            actions.push(HalflingSpade { at, terrain });
                        }
                    }
                }
            }
            let cost = Building::Dwelling.cost(Faction::Halflings, false);
            if self.income_context()[seat.index()]
                .buildings
                .count(Building::Dwelling)
                < Building::Dwelling.supply()
                && self.wallet(seat).resources.pay(cost).is_ok()
            {
                actions.extend(
                    spades
                        .targets
                        .iter()
                        .copied()
                        .filter(|h| self.terrain[h] == home)
                        .map(HalflingDwelling),
                );
            }
            actions.push(HalflingSkip);
            return actions;
        }
        if town {
            return actions;
        }
        if let Phase::CultSpades { remaining, .. } = self.rounds.phase() {
            let faction = self.factions[seat.index()];
            if self.converts_spades(seat) {
                return actions;
            }
            let reachable = self.reach_for(seat, false);
            for (&at, &before) in self.terrain.iter() {
                if before >= 7
                    || before == self.home(seat)
                    || self.structures.contains_key(&at)
                    || !reachable(at)
                {
                    continue;
                }
                if faction == Faction::Giants {
                    if remaining[seat.index()] >= 2 {
                        actions.push(CultSpade {
                            at,
                            terrain: self.home(seat),
                        });
                    }
                } else {
                    if self.home(seat) == 8
                        && self.transform_distance(seat, before, 8, 0) == Some(1)
                    {
                        actions.push(CultSpade { at, terrain: 8 });
                    }
                    actions.push(CultSpade {
                        at,
                        terrain: (before + 1) % 7,
                    });
                    actions.push(CultSpade {
                        at,
                        terrain: (before + 6) % 7,
                    });
                }
            }
        } else if matches!(self.rounds.phase(), Phase::Action { .. }) {
            self.town_choices(&self.delayed_towns(seat), &mut actions);
        }
        actions
    }

    fn halfling_steps(
        &self,
        seat: P,
        before: u8,
        terrain: u8,
        state: &HalflingSpades,
    ) -> Option<u8> {
        let n = self.transform_distance(seat, before, terrain, 0)?;
        if n <= state.left {
            return Some(n);
        }
        let home = Faction::Halflings.home();
        (state.targets.is_empty()
            && self.transform_distance(seat, before, home, 0)?
                == n + self.transform_distance(seat, terrain, home, 0)?
            && self
                .wallet(seat)
                .resources
                .pay(self.terra_cost(seat, n - state.left))
                .is_ok())
        .then_some(n)
    }

    pub fn apply_reward(&mut self, seat: P, action: RewardAction) -> Result<(), &'static str> {
        if self.decision_owner() != Some(seat) || !self.reward_choices().contains(&action) {
            return Err("illegal reward action");
        }
        let mut next = self.clone();
        next.apply_reward_inner(seat, action)?;
        *self = next;
        Ok(())
    }

    fn apply_reward_inner(&mut self, seat: P, action: RewardAction) -> Result<(), &'static str> {
        use RewardAction::*;
        match action {
            Leech(answer) => {
                let mut wallets = self.seats.map(|p| self.wallet(p));
                let pending = &mut self.obligations;
                let from = pending.leech.unwrap().from;
                let last_without_acceptance = pending.queued.is_empty() && !pending.accepted;
                let change = respond(
                    &mut pending.leech,
                    seat,
                    answer,
                    self.factions,
                    &mut wallets,
                    last_without_acceptance,
                )?;
                if self.factions[from.index()] == Faction::Shapeshifters
                    && answer == Response::AcceptMaximum
                    && !pending.accepted
                {
                    if wallets[from.index()].points > 0 {
                        wallets[from.index()].points -= 1;
                        wallets[from.index()].resources.power.three += 1;
                    }
                    pending.accepted = true;
                }
                pending.accepted |= matches!(change, Reaction::ChooseCultTrack(_));
                pending.leech = pending.queued.pop();
                if pending.leech.is_none() && pending.accepted {
                    pending.cultist = self.factions[from.index()] == Faction::Cultists;
                    pending.accepted = false;
                }
                for p in self.seats {
                    *self.rounds.wallet_mut(p) = wallets[p.index()];
                }
            }
            Favor(tile) => {
                if self.factions[seat.index()] == Faction::Conspirators {
                    self.rounds.wallet_mut(seat).resources.coins += 2;
                }
                self.favors[seat.index()][tile as usize] = true;
                self.obligations.favor -= 1;
                self.refresh_towns(seat);
                self.bump_cult(seat, TRACKS[(tile % 4) as usize], 3 - tile / 4)?;
            }
            Ordination(count) => {
                let gained = u32::from(count).min(self.priest_capacity(seat));
                let r = &mut self.rounds.wallet_mut(seat).resources;
                r.workers -= u32::from(count);
                r.priests += gained;
                self.obligations.ordination = false;
            }
            Cultists(track) => {
                self.bump_cult(seat, track, 1)?;
                self.obligations.cultist = false;
            }
            Town { at, tile } => self.found_town(seat, at, tile)?,
            TownCultTop(mask) => {
                self.all_cults(seat, mask)?;
                self.obligations.top = None;
            }
            HalflingSpade { at, terrain } => {
                let before = self.terrain[&at];
                let n = self
                    .transform_distance(seat, before, terrain, 0)
                    .ok_or("invalid spade distance")?;
                let remaining = self.obligations.halflings.as_ref().unwrap().left;
                let cost = self.terra_cost(seat, n.saturating_sub(remaining));
                self.rounds.wallet_mut(seat).resources.pay(cost)?;
                std::sync::Arc::make_mut(&mut self.terrain).insert(at, terrain);
                self.award_spades(seat, n, true)?;
                let halflings = self.obligations.halflings.as_mut().unwrap();
                halflings.left = remaining.saturating_sub(n);
                halflings.targets.insert(at);
            }
            HalflingDwelling(at) => {
                self.rounds
                    .wallet_mut(seat)
                    .resources
                    .pay(Building::Dwelling.cost(Faction::Halflings, false))?;
                self.obligations.halflings = None;
                self.construct(seat, at, Building::Dwelling)?;
            }
            HalflingSkip => {
                self.obligations.halflings = None;
            }
            CultSpade { at, terrain } => {
                let n = if self.factions[seat.index()] == Faction::Giants {
                    2
                } else {
                    1
                };
                std::sync::Arc::make_mut(&mut self.terrain).insert(at, terrain);
                self.award_spades(seat, n, false)?;
                self.rounds
                    .consume_reward_spades(seat, n, self.income_context())?;
            }
        }
        Ok(())
    }

    fn found_town(&mut self, seat: P, at: Hex, tile: TownTile) -> Result<(), &'static str> {
        let town = if let Some(i) = self
            .obligations
            .towns
            .iter()
            .position(|town| town.anchor() == at)
        {
            self.obligations.towns.remove(i)
        } else {
            self.delayed_towns(seat)
                .into_iter()
                .find(|t| t.anchor() == at)
                .ok_or("town is no longer eligible")?
        };
        if self.factions[seat.index()] == Faction::Goblins && self.owns_stronghold(seat) {
            self.variants[seat.index()].tokens += 1;
        }
        self.variants[seat.index()].town = false;
        self.town_buildings.extend(town.buildings);
        self.town_tiles.insert(at, (seat, tile));
        self.keys[seat.index()] += 1;
        let bonus = self.rounds.action_points(seat, ScoringAction::Town)
            + if self.factions[seat.index()] == Faction::Witches {
                5
            } else {
                0
            };
        self.add_points(seat, tile.points() + bonus)?;
        let gained_priest = u32::from(self.priest_capacity(seat) > 0);
        let r = &mut self.rounds.wallet_mut(seat).resources;
        if self.factions[seat.index()] == Faction::Swarmlings {
            r.workers += 3;
        }
        match tile {
            TownTile::Coins => r.coins += 6,
            TownTile::Power => {
                r.power.gain(8)?;
            }
            TownTile::Workers => r.workers += 2,
            TownTile::Priest => r.priests += gained_priest,
            TownTile::Shipping => {
                self.development[seat.index()].free_shipping(self.rounds.wallet_mut(seat))?
            }
            TownTile::Points => (),
            TownTile::Cult | TownTile::DoubleCult => {
                let double = tile == TownTile::DoubleCult;
                self.keys[seat.index()] += i32::from(double);
                self.obligations.cult_steps = 1 + u8::from(double);
                let candidates = self
                    .cults
                    .top_candidates(seat, self.obligations.cult_steps)
                    .into_iter()
                    .fold(0u8, |mask, t| mask | (1 << t as u8));
                let key_capacity =
                    (self.keys[seat.index()] + self.obligations.towns.len() as i32).max(0) as u32;
                if key_capacity == 0 {
                    self.all_cults(seat, 0)?;
                } else if candidates.count_ones() > key_capacity {
                    self.obligations.top = Some((candidates, key_capacity));
                } else {
                    self.all_cults(seat, candidates)?;
                }
            }
        }
        Ok(())
    }

    fn all_cults(&mut self, seat: P, top_mask: u8) -> Result<(), &'static str> {
        for track in TRACKS {
            let before = self.cults.positions(seat)[track as usize];
            let steps = self.obligations.cult_steps;
            let amount = if top_mask & (1 << track as u8) != 0 {
                steps
            } else {
                steps.min(9u8.saturating_sub(before))
            };
            self.bump_cult(seat, track, amount)?;
        }
        Ok(())
    }
}
