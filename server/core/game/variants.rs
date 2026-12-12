use super::*;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VariantAction {
    pub kind: &'static str,
    pub value: u8,
    pub other: u8,
    pub at: Option<Hex>,
    pub third: u8,
    pub to: Option<Hex>,
}
impl<P: crate::Seat, const N: usize> Game<P, N> {
    pub(super) fn flight_bonus(&self, seat: P) -> u8 {
        self.town_tiles
            .values()
            .filter(|&&(p, t)| p == seat && t == TownTile::Shipping)
            .count() as u8
    }
    pub(super) fn pass_bonus(&self, seat: P) -> i32 {
        let card = if self.rounds.has_card(seat, 9) {
            3 * i32::from(self.level(seat, DevelopmentTrack::Shipping))
        } else {
            0
        };
        if !self.owns_stronghold(seat) {
            return card;
        }
        card + match self.factions[seat.index()] {
            Faction::Djinni => i32::from(self.priests_on_board(seat)),
            Faction::IceMaidens => {
                3 * i32::from(
                    self.income_context()[seat.index()]
                        .buildings
                        .count(Building::Temple),
                )
            }
            Faction::Firewalkers => {
                let mut unseen: BTreeSet<_> = self
                    .structures
                    .iter()
                    .filter_map(|(&h, s)| (s.owner == seat).then_some(h))
                    .collect();
                let mut count = 0;
                while let Some(at) = unseen.pop_first() {
                    count += 1;
                    let group = self.component(seat, at, None);
                    unseen.retain(|h| !group.contains(h));
                }
                count
            }
            _ => 0,
        }
    }
    pub(super) fn init_variants(&mut self) -> Result<(), &'static str> {
        for seat in self.seats {
            let i = seat.index();
            match self.factions[i] {
                Faction::DynionGeifr => {
                    self.favors[i][4] = true;
                    self.bump_cult(seat, crate::cult::Track::Fire, 2)?;
                }
                Faction::Djinni => {
                    self.variants[i].tokens = 3;
                    self.variants[i].cult = 2;
                }
                Faction::Treasurers => {
                    let income = self.income_preview(seat);
                    self.variants[i].deposit = [income.coins, income.workers, income.priests];
                }
                Faction::Goblins => self.variants[i].tokens = 1,
                Faction::Firewalkers => {
                    self.variants[i].blocker = (self.wallet(seat).points - 4).max(0)
                }
                Faction::Riverwalkers => {
                    self.variants[i].unlocked = 1 << self.home(seat);
                    self.variants[i].priests =
                        std::mem::take(&mut self.rounds.wallet_mut(seat).resources.priests) as u8;
                }
                Faction::Atlanteans => {
                    let at = self
                        .structures
                        .iter()
                        .find(|(_, s)| s.owner == seat)
                        .ok_or("missing Atlantean stronghold")?
                        .0;
                    self.initial_town(*at);
                    self.variants[i].town = true;
                }
                _ => (),
            }
        }
        Ok(())
    }
    pub(super) fn variant_owner(&self) -> Option<P> {
        self.seats
            .into_iter()
            .find(|p| self.variants[p.index()].town)
            .or_else(|| {
                self.seats.into_iter().find(|p| {
                    let state = self.variants[p.index()];
                    state.cult > 0
                        || state.priests > 0
                        || state.wisps.is_some()
                        || state.first.is_some()
                        || state.deposit != [0; 3]
                })
            })
    }
    pub fn pending_priests(&self, seat: P) -> u8 {
        self.variants[seat.index()].priests
    }
    pub fn pending_cult_steps(&self, seat: P) -> u8 {
        self.variants[seat.index()].cult
    }
    pub fn unlock_cost(&self, seat: P, t: u8) -> u8 {
        1 + u8::from(self.opponent_home(seat, t))
    }
    pub fn variant_tokens(&self, seat: P) -> u8 {
        self.variants[seat.index()].tokens
    }
    pub fn unlocked(&self, seat: P, t: u8) -> bool {
        t < 7 && self.variants[seat.index()].unlocked & (1 << t) != 0
    }
    pub fn chash_level(&self) -> u8 {
        self.rounds.chash
    }
    pub(super) fn can_build_on(&self, seat: P, t: u8) -> bool {
        if self.factions[seat.index()] == Faction::Riverwalkers {
            self.unlocked(seat, t)
        } else {
            t == self.home(seat)
        }
    }
    fn opponent_home(&self, seat: P, t: u8) -> bool {
        self.seats.into_iter().any(|p| {
            p != seat && self.factions[p.index()] != Faction::Riverwalkers && self.home(p) == t
        })
    }
    pub fn building_power(&self, seat: P, kind: Building) -> u8 {
        match self.factions[seat.index()] {
            Faction::DynionGeifr => 2,
            Faction::Yetis if matches!(kind, Building::Sanctuary | Building::Stronghold) => 4,
            _ => kind.power(),
        }
    }
    pub(super) fn burn_power(&mut self, seat: P, n: u32) -> Result<(), &'static str> {
        let power = &mut self.rounds.wallet_mut(seat).resources.power;
        if self.factions[seat.index()] != Faction::ChildrenOfTheWyrm {
            return power.burn(n);
        }
        if power.two / 3 < n {
            return Err("insufficient power to burn");
        }
        power.two -= 3 * n;
        power.three += 2 * n;
        Ok(())
    }
    pub(super) fn volcano_cost(&self, seat: P, from: u8) -> Option<u8> {
        let i = seat.index();
        let extra = u8::from(self.opponent_home(seat, from));
        match self.factions[i] {
            Faction::Dragonlords => (self.wallet(seat).resources.power.total()
                >= u64::from(1 + extra))
            .then_some(1 + extra),
            Faction::Firewalkers => (self.wallet(seat).points - self.variants[i].blocker
                >= i32::from(4 + 2 * extra))
            .then_some(4 + 2 * extra),
            Faction::Acolytes => self
                .cult_positions(seat)
                .iter()
                .any(|&p| p >= 3 + extra)
                .then_some(3 + extra),
            _ => None,
        }
    }
    fn remove_tokens(&mut self, seat: P, mut n: u32) -> Result<(), &'static str> {
        let power = &mut self.rounds.wallet_mut(seat).resources.power;
        if power.total() < u64::from(n) {
            return Err("not enough power tokens");
        }
        for bowl in [&mut power.one, &mut power.two, &mut power.three] {
            let take = (*bowl).min(n);
            *bowl -= take;
            n -= take;
        }
        Ok(())
    }
    pub(super) fn pay_volcano(
        &mut self,
        seat: P,
        from: u8,
        selected: Option<usize>,
    ) -> Result<(), &'static str> {
        let n = self
            .volcano_cost(seat, from)
            .ok_or("cannot afford volcano")?;
        match self.factions[seat.index()] {
            Faction::Dragonlords => self.remove_tokens(seat, u32::from(n)),
            Faction::Firewalkers => self.add_points(seat, -i32::from(n)),
            Faction::Acolytes => {
                let positions = self.cult_positions(seat);
                let track = selected
                    .unwrap_or_else(|| (0..4).max_by_key(|&i| (positions[i], 4 - i)).unwrap());
                self.keys[seat.index()] += i32::from(self.cults.spend(seat.index(), track, n)?);
                Ok(())
            }
            _ => Err("only volcano factions can transform volcanoes"),
        }
    }
    pub(super) fn converts_spades(&self, seat: P) -> bool {
        matches!(
            self.factions[seat.index()],
            Faction::Dragonlords | Faction::Prospectors | Faction::Acolytes | Faction::Firewalkers
        )
    }
    pub(super) fn convert_spades(
        &mut self,
        seat: P,
        n: u8,
        score: bool,
    ) -> Result<(), &'static str> {
        let i = seat.index();
        match self.factions[i] {
            Faction::Dragonlords => {
                self.rounds.wallet_mut(seat).resources.power.one += u32::from(n)
            }
            Faction::Firewalkers => {
                self.variants[i].blocker = (self.variants[i].blocker - 4 * i32::from(n)).max(0)
            }
            Faction::Prospectors => {
                self.rounds.wallet_mut(seat).resources.priests +=
                    self.priest_capacity(seat).min(u32::from(n))
            }
            Faction::Acolytes => {
                for _ in 0..n {
                    let positions = self.cult_positions(seat);
                    if let Some(t) = (0..4)
                        .filter(|&i| positions[i] < 10)
                        .max_by_key(|&i| (positions[i], 4 - i))
                    {
                        self.bump_cult(seat, crate::cult::TRACKS[t], 1)?;
                    }
                }
            }
            _ => return Err("faction cannot convert spades"),
        }
        if score {
            self.award_spades(seat, n, true)?;
        }
        Ok(())
    }

    pub(super) fn grow_atlantean_town(&mut self, seat: P) -> Result<(), &'static str> {
        let i = seat.index();
        if self.factions[i] != Faction::Atlanteans {
            return Ok(());
        }
        let Some((&at, _)) = self
            .structures
            .iter()
            .find(|(_, s)| s.owner == seat && s.kind == Building::Stronghold)
        else {
            return Ok(());
        };
        let connected = self.component(seat, at, None);
        let power = connected
            .iter()
            .map(|h| self.structures[h].kind.power())
            .sum::<u8>();
        self.town_buildings.extend(connected);
        let prev = self.variants[i].atlantean;
        if prev < 7 && power >= 7 {
            self.development[i].free_shipping(self.rounds.wallet_mut(seat))?;
        }
        if prev < 10 && power >= 10 {
            for t in crate::cult::TRACKS {
                self.bump_cult(seat, t, 2)?;
            }
        }
        if prev < 16 && power >= 16 {
            self.add_points(seat, 20)?;
        }
        self.variants[i].atlantean = prev.max(power);
        Ok(())
    }
    pub fn treasury(&self, seat: P) -> [u32; 3] {
        self.variants[seat.index()].treasury
    }
    pub fn pending_deposit(&self, seat: P) -> [u32; 3] {
        self.variants[seat.index()].deposit
    }
    pub fn board_tokens(&self) -> &BTreeSet<Hex> {
        &self.board_tokens
    }
    pub(super) fn queue_deposit(
        &mut self,
        seat: P,
        before: crate::resources::Resources,
        income: bool,
    ) -> Result<(), &'static str> {
        if income {
            let [coins, workers, priests] =
                std::mem::take(&mut self.variants[seat.index()].treasury);
            let amount = crate::economy::Income {
                coins: coins * 2,
                workers: workers * 2,
                priests: priests * 2,
                power: 0,
            };
            let on_board = self.priests_on_board(seat);
            amount.apply(&mut self.rounds.wallet_mut(seat).resources, on_board)?;
        }
        let after = self.wallet(seat).resources;
        let delta = [
            after.coins.saturating_sub(before.coins),
            after.workers.saturating_sub(before.workers),
            after.priests.saturating_sub(before.priests),
        ];
        if delta != [0; 3] {
            self.variants[seat.index()].deposit = delta;
        }
        Ok(())
    }
    pub(super) fn direct_for(&self, seat: P, a: Hex, b: Hex) -> bool {
        if self.direct(a, b) {
            return true;
        }
        if self.factions[seat.index()] != Faction::ChildrenOfTheWyrm || self.board_tokens.is_empty()
        {
            return false;
        }
        let mut seen = BTreeSet::new();
        let mut frontier: Vec<_> = a
            .neighbors()
            .filter(|h| self.board_tokens.contains(h) && seen.insert(*h))
            .collect();
        while let Some(h) = frontier.pop() {
            if h.distance(b) == 1 {
                return true;
            }
            frontier.extend(
                h.neighbors()
                    .filter(|n| self.board_tokens.contains(n) && seen.insert(*n)),
            );
        }
        false
    }
    fn token_choices(&self, seat: P, out: &mut Vec<VariantAction>) {
        let power = self.wallet(seat).resources.power;
        let available = power.total();
        let targets: Vec<_> = self
            .terrain
            .iter()
            .filter_map(|(&h, &t)| (t == 7 && !self.board_tokens.contains(&h)).then_some(h))
            .collect();
        let adjacent = |h: Hex| {
            h.neighbors().any(|n| {
                self.board_tokens.contains(&n) || self.structure(n).is_some_and(|(p, _)| p == seat)
            })
        };
        for &a in &targets {
            if !adjacent(a) || available == 0 {
                continue;
            }
            for to in std::iter::once(None).chain(
                targets
                    .iter()
                    .copied()
                    .filter(|&b| b != a && available >= 2 && (adjacent(b) || a.distance(b) == 1))
                    .map(Some),
            ) {
                let value = u8::from(power.one + power.two < 1 + u32::from(to.is_some()));
                out.push(VariantAction {
                    kind: "placePower",
                    value,
                    other: 0,
                    third: 0,
                    at: Some(a),
                    to,
                });
            }
        }
    }
    fn bridge_choices(&self, seat: P, out: &mut Vec<VariantAction>) {
        for (index, &(old, p)) in self.bridges.iter().enumerate() {
            if p != seat {
                continue;
            }
            let mut next = self.clone();
            next.bridges.remove(index);
            for (&a, s) in &self.structures {
                if s.owner != seat {
                    continue;
                }
                for &b in self.terrain.keys() {
                    if a.distance(b) != 2 {
                        continue;
                    }
                    let (a, b) = if (a.1, a.0) < (b.1, b.0) {
                        (a, b)
                    } else {
                        (b, a)
                    };
                    if (a, b) != old && next.can_bridge(seat, a, b) {
                        let choice = VariantAction {
                            kind: "moveBridge",
                            value: index as u8,
                            other: 0,
                            third: 0,
                            at: Some(a),
                            to: Some(b),
                        };
                        if !out.contains(&choice) {
                            out.push(choice);
                        }
                    }
                }
            }
        }
    }
    pub(super) fn snow_dwellings(&mut self, seat: P) -> Result<(), &'static str> {
        let ice: Vec<_> = self
            .terrain
            .iter()
            .filter_map(|(&h, &t)| (t == 8).then_some(h))
            .collect();
        for group in crate::scoring::components(&ice, |a, b| a.distance(b) == 1) {
            if !self.has_dwelling_supply(seat) {
                break;
            }
            if let Some(at) = group.into_iter().find(|h| !self.structures.contains_key(h)) {
                self.construct(seat, at, Building::Dwelling)?;
            }
        }
        Ok(())
    }
    pub fn variant_choices(&self) -> Vec<VariantAction> {
        let mut out = Vec::new();
        let Some(seat) = self.decision_owner() else {
            return out;
        };
        let i = seat.index();
        let state = self.variants[i];
        let mut add = |kind, value, other, at| {
            out.push(VariantAction {
                kind,
                value,
                other,
                at,
                third: 0,
                to: None,
            })
        };
        if self.obligations.leech.is_some() || state.town {
            return out;
        }
        let r = self.wallet(seat).resources;
        if state.deposit != [0; 3] {
            let [coins, workers, priests] = state.deposit.map(|n| n.min(255) as u8);
            for value in 0..=coins {
                for other in 0..=workers {
                    for third in 0..=priests {
                        out.push(VariantAction {
                            kind: "depositTreasury",
                            value,
                            other,
                            third,
                            at: None,
                            to: None,
                        });
                    }
                }
            }
            return out;
        }
        if let Some(first) = state.first {
            for &id in self.rounds.available().keys() {
                if id != first {
                    add("archivistBonus", id, 0, None);
                }
            }
            return out;
        }
        if let Some(source) = state.wisps {
            if self.structures[&source].kind == Building::Stronghold {
                for (&at, &t) in &self.terrain {
                    if t == 2 && !self.structures.contains_key(&at) {
                        add("wispsDwelling", 0, 0, Some(at));
                    }
                }
            } else {
                add("skipWisps", 0, 0, None);
                for (&at, &t) in &self.terrain {
                    if t < 7
                        && t != 2
                        && self.direct(source, at)
                        && !self.structures.contains_key(&at)
                    {
                        for target in [(t + 1) % 7, (t + 6) % 7] {
                            add("wispsSpade", target, 0, Some(at));
                        }
                    }
                }
            }
            return out;
        }
        if state.cult > 0 {
            for t in 0..4 {
                add("chooseCult", t, 0, None)
            }
            return out;
        }
        if state.priests > 0 {
            add("takePriest", 0, 0, None);
            for t in 0..7 {
                let cost = self.unlock_cost(seat, t);
                if !self.unlocked(seat, t) && r.coins >= u32::from(cost) {
                    add("unlockTerrain", t, cost, None)
                }
            }
            return out;
        }
        if self.obligations.blocking() || !matches!(self.rounds.phase(), Phase::Action { .. }) {
            return out;
        }
        let faction = self.factions[i];
        if faction == Faction::TheEnlightened {
            for amount in 1..=r.coins.min(255) as u8 {
                add("coinToPower", amount, 0, None)
            }
        }
        let strong = self.owns_stronghold(seat);
        let special = strong && self.used_special[i] & (1 << 10) == 0;
        if special {
            match faction {
                Faction::TimeTravelers => {
                    for n in 1..=r.power.one.min(4) as u8 {
                        add("timeTravel", n, 0, None)
                    }
                }
                Faction::Prospectors => add("prospectorCoins", 0, 0, None),
                _ => (),
            }
        }
        if self.construction_owner() != Some(seat) {
            if faction == Faction::Architects && special {
                self.bridge_choices(seat, &mut out);
            }
            return out;
        }
        if self.converts_spades(seat)
            && self.rounds.has_card(seat, 4)
            && self.used_special[i] & (1 << 8) == 0
        {
            add("convertSpade", 0, 0, None);
        }
        if faction == Faction::Conspirators && special {
            for old in 0..12 {
                if !self.favors[i][old] {
                    continue;
                }
                for new in 0..12 {
                    let taken = self.favors.iter().filter(|f| f[new]).count()
                        + usize::from(state.duplicates[new]);
                    if old != new && taken < if new < 4 { 1 } else { 3 } {
                        add("swapFavor", old as u8, new as u8, None);
                    }
                }
            }
        }
        if faction == Faction::Selkies && special {
            for (first, _, build) in self.spade_placements(seat, 1) {
                add(
                    "selkiesSpade",
                    first.terrain,
                    u8::from(build),
                    Some(first.at),
                );
            }
        }
        match faction {
            Faction::Acolytes => {
                for action in self.construction_choices() {
                    if let ConstructionAction::Transform {
                        at,
                        terrain: 9,
                        build,
                        ..
                    } = action
                    {
                        let from = self.terrain[&at];
                        if from == 9 {
                            continue;
                        }
                        let Some(cost) = self.volcano_cost(seat, from) else {
                            continue;
                        };
                        for (t, level) in self.cult_positions(seat).into_iter().enumerate() {
                            if level >= cost {
                                add("acolyteVolcano", t as u8, u8::from(build), Some(at));
                            }
                        }
                    }
                }
            }
            Faction::ChashDallah if self.rounds.chash < 4 && r.workers >= 2 && r.coins >= 2 => {
                add("advanceChash", 0, 0, None)
            }
            Faction::SnowShamans
                if !state.shipping && self.level(seat, DevelopmentTrack::Shipping) < 5 =>
            {
                add("snowShipping", 0, 0, None)
            }
            Faction::TheEnlightened if special => add("gainPower", 0, 0, None),
            Faction::Shapeshifters if special && r.power.total() >= 5 => {
                for t in 0..7 {
                    if self.home(seat) != t && !self.opponent_home(seat, t) {
                        add("shiftTerrain", t, u8::from(r.power.three < 5), None)
                    }
                }
            }
            Faction::Goblins if state.tokens > 0 => {
                for k in 0..4 {
                    add("goblinTreasure", k, 0, None)
                }
            }
            Faction::Djinni if state.tokens > 0 => {
                let levels = self.cult_positions(seat);
                for a in 0..4 {
                    for b in 0..4 {
                        if levels[a] != levels[b] && self.cults.clone().swap(i, a, b).is_ok() {
                            add("djinniSwap", a as u8, b as u8, None)
                        }
                    }
                }
            }
            Faction::Selkies
                if self.income_context()[i].buildings.count(Building::Dwelling) < 8
                    && r.workers >= 2
                    && r.coins >= 2 =>
            {
                for (&at, &t) in &self.terrain {
                    if t != 7 || self.structures.contains_key(&at) {
                        continue;
                    }
                    let ice: Vec<_> = at
                        .neighbors()
                        .filter(|h| {
                            self.terrain.get(h) == Some(&8)
                                && self.structure(*h).is_some_and(|(owner, _)| owner == seat)
                        })
                        .collect();
                    if ice.iter().any(|a| ice.iter().any(|b| a.distance(*b) > 1)) {
                        add("selkiesRiver", 0, 0, Some(at))
                    }
                }
            }
            _ => (),
        }
        if special {
            match faction {
                Faction::Architects => self.bridge_choices(seat, &mut out),
                Faction::ChildrenOfTheWyrm => self.token_choices(seat, &mut out),
                _ => (),
            }
        }
        out
    }
    pub(super) fn apply_variant(
        &mut self,
        seat: P,
        action: VariantAction,
    ) -> Result<(), &'static str> {
        if !self.variant_choices().contains(&action) {
            return Err("invalid variant action");
        }
        let mut next = self.clone();
        next.run_variant(seat, action)?;
        *self = next;
        Ok(())
    }
    fn run_variant(&mut self, seat: P, action: VariantAction) -> Result<(), &'static str> {
        let i = seat.index();
        let VariantAction {
            kind,
            value,
            other,
            at,
            third,
            to,
        } = action;
        let faction = self.factions[i];
        let amount = u32::from(value);
        let mut main = true;
        let mut special = false;
        match kind {
            "acolyteVolcano" => {
                let action = ConstructionAction::Transform {
                    at: at.unwrap(),
                    terrain: 9,
                    steps: 0,
                    skip: false,
                    build: other == 1,
                };
                return self.construct_with_cult(seat, action, Some(value as usize));
            }
            "moveBridge" => {
                self.bridges[value as usize].0 = (at.unwrap(), to.unwrap());
                self.bridges.sort_by_key(|&(edge, _)| edge);
                self.add_points(seat, 3)?;
                self.refresh_towns(seat);
                special = true;
                main = !self.after_main_action;
            }
            "placePower" => {
                self.remove_tokens(seat, 1 + u32::from(to.is_some()))?;
                self.board_tokens.extend(at);
                self.board_tokens.extend(to);
                self.refresh_towns(seat);
                special = true;
            }
            "depositTreasury" => {
                let [c, w, p] = [value, other, third].map(u32::from);
                let r = &mut self.rounds.wallet_mut(seat).resources;
                r.coins -= c;
                r.workers -= w;
                r.priests -= p;
                for (sum, n) in self.variants[i].treasury.iter_mut().zip([c, w, p]) {
                    *sum += n;
                }
                self.variants[i].deposit = [0; 3];
                main = false;
            }
            "archivistBonus" => {
                let first = self.variants[i]
                    .first
                    .take()
                    .ok_or("choose first bonus card")?;
                self.rounds.second_choice = Some(value);
                self.apply_economic(seat, EconomicAction::Pass(Some(first)))?;
                main = false;
            }
            "swapFavor" => {
                let old = value as usize;
                let new = other as usize;
                let n = (3 - value / 4).min(self.cult_positions(seat)[old % 4]);
                self.keys[i] += i32::from(self.cults.spend(i, old % 4, n)?);
                if self.variants[i].duplicates[old] > 0 {
                    self.variants[i].duplicates[old] -= 1;
                } else {
                    self.favors[i][old] = false;
                }
                if self.favors[i][new] {
                    self.variants[i].duplicates[new] += 1;
                } else {
                    self.favors[i][new] = true;
                }
                self.rounds.wallet_mut(seat).resources.coins += 2;
                self.bump_cult(seat, crate::cult::TRACKS[new % 4], 3 - other / 4)?;
                self.refresh_towns(seat);
                special = true;
            }
            "wispsDwelling" | "wispsSpade" | "skipWisps" => {
                self.variants[i].wisps = None;
                if kind == "wispsDwelling" {
                    self.construct(seat, at.unwrap(), Building::Dwelling)?;
                }
                if kind == "wispsSpade" {
                    self.terrain.insert(at.unwrap(), value);
                    self.award_spades(seat, 1, true)?;
                }
                main = false;
            }
            "selkiesSpade" => {
                let first = SpadeTarget {
                    at: at.unwrap(),
                    terrain: value,
                    skip: false,
                };
                let plan = self
                    .spade_plan(seat, 1, first, None, other == 1)
                    .ok_or("invalid Selkies spade")?;
                self.execute_spades(seat, first, None, other == 1, plan)?;
                special = true;
            }
            "convertSpade" => {
                self.convert_spades(seat, 1, true)?;
                self.used_special[i] |= 1 << 8;
            }
            "takePriest" | "unlockTerrain" => {
                self.variants[i].priests -= 1;
                if kind == "takePriest" {
                    if self.priest_capacity(seat) > 0 {
                        self.rounds.wallet_mut(seat).resources.priests += 1;
                    }
                } else {
                    self.variants[i].unlocked |= 1 << value;
                    self.rounds.wallet_mut(seat).resources.coins -= u32::from(other);
                }
                main = false;
            }
            "chooseCult" => {
                let n = if faction == Faction::Djinni { 2 } else { 1 };
                self.bump_cult(seat, crate::cult::TRACKS[value as usize], n)?;
                self.variants[i].cult -= n;
                main = false;
            }
            "advanceChash" => {
                self.rounds.chash += 1;
                let w = self.rounds.wallet_mut(seat);
                w.resources.coins -= 2;
                w.resources.workers -= 2;
                self.add_points(seat, i32::from(self.rounds.chash))?;
            }
            "coinToPower" => {
                let r = &mut self.rounds.wallet_mut(seat).resources;
                r.coins -= amount;
                r.power.one += amount;
                main = false;
            }
            "timeTravel" => {
                let power = &mut self.rounds.wallet_mut(seat).resources.power;
                power.one -= amount;
                power.three += amount;
                special = true;
                main = false;
            }
            "prospectorCoins" => {
                self.rounds.wallet_mut(seat).resources.coins += self
                    .structures
                    .values()
                    .filter(|s| s.owner != seat && s.kind == Building::TradingHouse)
                    .count() as u32;
                special = true;
                main = false;
            }
            "gainPower" => {
                self.rounds.wallet_mut(seat).resources.power.gain(4)?;
                special = true;
            }
            "snowShipping" => {
                self.variants[i].shipping = true;
                main = false;
            }
            "shiftTerrain" => {
                if other == 1 {
                    self.remove_tokens(seat, 5)?;
                } else {
                    self.rounds.wallet_mut(seat).resources.power.spend(5)?;
                }
                self.starting[i] = Some(value);
                special = true;
            }
            "djinniSwap" => {
                self.cults.swap(i, value as usize, other as usize)?;
                self.variants[i].tokens -= 1;
            }
            "goblinTreasure" => {
                let buildings = self.income_context()[i].buildings;
                let r = &mut self.rounds.wallet_mut(seat).resources;
                self.variants[i].tokens -= 1;
                match value {
                    0 => {
                        r.power
                            .gain(u32::from(buildings.count(Building::Dwelling)))?;
                    }
                    1 => r.coins += 2 * u32::from(buildings.count(Building::TradingHouse)),
                    2 => r.workers += u32::from(buildings.count(Building::Temple)),
                    _ => {
                        self.variants[i].cult = buildings.count(Building::Stronghold)
                            + 2 * buildings.count(Building::Sanctuary)
                    }
                }
            }
            "selkiesRiver" => {
                let cost = self.dwelling_cost(seat, at.unwrap());
                self.rounds.wallet_mut(seat).resources.pay(cost)?;
                self.construct(seat, at.unwrap(), Building::Dwelling)?;
            }
            _ => return Err("unknown faction action"),
        }
        if special {
            self.used_special[i] |= 1 << 10;
        }
        if main {
            self.complete_main_action();
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct VariantState {
    pub tokens: u8,
    pub cult: u8,
    pub priests: u8,
    pub unlocked: u8,
    pub blocker: i32,
    pub town: bool,
    pub shipping: bool,
    pub wisps: Option<Hex>,
    pub atlantean: u8,
    pub first: Option<u8>,
    pub treasury: [u32; 3],
    pub deposit: [u32; 3],
    pub duplicates: [u8; 12],
}
