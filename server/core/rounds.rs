//! Round order, bonus-card transfers and the cult-reward income interlude.

use crate::cult::{Cults, Track};
use crate::economy::{air_favor_pass_points, round_income, BonusCard, Building, Buildings, Income};
use crate::random::Random;
use crate::resources::Wallet;
use crate::setup::{Faction, Setup};
use crate::Player;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScoringTile {
    DwellingWater = 0,
    DwellingFire = 1,
    TradingHouseWater = 2,
    TradingHouseAir = 3,
    TemplePriest = 4,
    StrongholdFire = 5,
    StrongholdAir = 6,
    Spades = 7,
    Town = 8,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum ScoringAction {
    Dwelling,
    TradingHouse,
    Temple,
    StrongholdOrSanctuary,
    Spade,
    Town,
}

impl ScoringTile {
    pub const PLAYABLE: [Self; 9] = [
        Self::DwellingWater,
        Self::DwellingFire,
        Self::TradingHouseWater,
        Self::TradingHouseAir,
        Self::TemplePriest,
        Self::StrongholdFire,
        Self::StrongholdAir,
        Self::Spades,
        Self::Town,
    ];
    pub const ALL: [Self; 8] = [
        Self::DwellingWater,
        Self::DwellingFire,
        Self::TradingHouseWater,
        Self::TradingHouseAir,
        Self::StrongholdFire,
        Self::StrongholdAir,
        Self::Spades,
        Self::Town,
    ];

    pub fn action_points(self, action: ScoringAction) -> i32 {
        let (kind, points) = match self {
            Self::DwellingWater | Self::DwellingFire => (ScoringAction::Dwelling, 2),
            Self::TradingHouseWater | Self::TradingHouseAir => (ScoringAction::TradingHouse, 3),
            Self::StrongholdFire | Self::StrongholdAir => (ScoringAction::StrongholdOrSanctuary, 5),
            Self::TemplePriest => (ScoringAction::Temple, 4),
            Self::Spades => (ScoringAction::Spade, 2),
            Self::Town => (ScoringAction::Town, 5),
        };
        if kind == action {
            points
        } else {
            0
        }
    }

    fn cult_reward(self, positions: [u8; 4]) -> (Income, u8) {
        let at = |track: Track| positions[track as usize];
        let mut income = Income::default();
        let mut spades = 0;
        match self {
            Self::DwellingWater => income.priests = u32::from(at(Track::Water) / 4),
            Self::DwellingFire => income.power = u32::from(at(Track::Fire) / 4) * 4,
            Self::TradingHouseWater => spades = at(Track::Water) / 4,
            Self::TradingHouseAir => spades = at(Track::Air) / 4,
            Self::StrongholdFire => income.workers = u32::from(at(Track::Fire) / 2),
            Self::StrongholdAir => income.workers = u32::from(at(Track::Air) / 2),
            Self::TemplePriest => (),
            Self::Spades => income.coins = u32::from(at(Track::Earth)),
            Self::Town => spades = at(Track::Earth) / 4,
        }
        (income, spades)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Schedule([ScoringTile; 6]);

impl Schedule {
    pub fn new(tiles: [ScoringTile; 6]) -> Result<Self, &'static str> {
        if tiles[4..].contains(&ScoringTile::Spades)
            || tiles
                .iter()
                .enumerate()
                .any(|(i, t)| tiles[..i].contains(t))
        {
            return Err("invalid base-map scoring schedule");
        }
        Ok(Self(tiles))
    }

    pub fn multiplayer(rng: &mut Random) -> Self {
        Self::sample(rng, ScoringTile::PLAYABLE.to_vec())
    }
    fn sample(rng: &mut Random, mut tiles: Vec<ScoringTile>) -> Self {
        let mut scoring = [ScoringTile::Spades; 6];
        for round in (0..6).rev() {
            let eligible: Vec<_> = tiles
                .iter()
                .enumerate()
                .filter(|(_, tile)| round < 4 || **tile != ScoringTile::Spades)
                .map(|(i, _)| i)
                .collect();
            scoring[round] = tiles.remove(eligible[rng.index(eligible.len())]);
        }
        Self(scoring)
    }
    pub fn tiles(self) -> [ScoringTile; 6] {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SetupDraw {
    pub scoring: Schedule,
    pub cards: [u8; 5],
}

impl SetupDraw {
    pub fn sample(seed: u64) -> Self {
        let mut rng = Random(seed);
        let scoring = Schedule::sample(&mut rng, ScoringTile::ALL.to_vec());
        let mut cards = [0, 1, 2, 3, 4, 5, 6, 7, 8];
        for i in 0..5 {
            cards.swap(i, i + rng.index(9 - i));
        }
        Self {
            scoring,
            cards: cards[..5].try_into().unwrap(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase<P = Player, const N: usize = 2> {
    Action { owner: P, first_passer: Option<P> },
    CultSpades { opener: P, remaining: [u8; N] },
    Finished,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IncomeContext {
    pub buildings: Buildings,
    pub favors: [bool; 12],
    pub priests_on_board: u8,
    pub engineer_bridge_count: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TurnOrder {
    PassOrder,
    CyclicFromFirstPasser,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rounds<P = Player, const N: usize = 2> {
    order: [P; N],
    policy: TurnOrder,
    passed: [P; N],
    pass_count: usize,
    factions: [Faction; N],
    schedule: Schedule,
    round: u8,
    phase: Phase<P, N>,
    cards: [BonusCard; N],
    available: BTreeMap<u8, u8>,
    wallets: [Wallet; N],
    priests_sent: [u8; N],
    pub(crate) chash: u8,
    extra: Option<BonusCard>,
    pub(crate) second_choice: Option<u8>,
}

impl Rounds {
    pub(crate) fn encode_state(&self, out: &mut Vec<u8>) {
        out.push(self.round);
        out.extend(match self.phase {
            Phase::Action {
                owner,
                first_passer,
            } => [0, owner as u8, first_passer.map_or(255, |p| p as u8), 0],
            Phase::CultSpades { opener, remaining } => {
                [1, opener as u8, remaining[0], remaining[1]]
            }
            Phase::Finished => [2, 0, 0, 0],
        });
        out.extend(self.cards.map(BonusCard::id));
        out.push(self.available.len() as u8);
        for (&card, &coins) in &self.available {
            out.extend([card, coins]);
        }
        for wallet in self.wallets {
            let r = wallet.resources;
            for amount in [
                r.coins,
                r.workers,
                r.priests,
                r.power.one,
                r.power.two,
                r.power.three,
            ] {
                out.extend(amount.to_le_bytes());
            }
            out.extend(wallet.points.to_le_bytes());
        }
    }
}

impl<P: Copy + Eq + Into<usize>, const N: usize> Rounds<P, N> {
    pub fn new(setup: &Setup<P, N>, schedule: Schedule) -> Result<Self, &'static str> {
        Self::with_policy(setup, schedule, TurnOrder::PassOrder)
    }

    pub fn with_policy(
        setup: &Setup<P, N>,
        schedule: Schedule,
        policy: TurnOrder,
    ) -> Result<Self, &'static str> {
        let initial = setup.round_one()?;
        let cards = setup
            .held_cards()
            .map(|id| BonusCard::from_id(id.expect("completed setup")).expect("validated card"));
        Ok(Self {
            order: setup.seats(),
            passed: setup.seats(),
            pass_count: 0,
            policy,
            factions: setup.factions(),
            schedule,
            round: 1,
            phase: Phase::Action {
                owner: initial.opener,
                first_passer: None,
            },
            cards,
            available: initial.leftover_coins,
            priests_sent: [0; N],
            chash: 0,
            extra: None,
            second_choice: None,
            wallets: initial.players.map(|player| Wallet {
                resources: player.resources,
                points: i32::from(player.points),
            }),
        })
    }

    pub fn round(&self) -> u8 {
        self.round
    }
    pub fn phase(&self) -> Phase<P, N> {
        self.phase
    }
    pub fn card(&self, seat: P) -> BonusCard {
        self.cards[seat.into()]
    }
    pub fn extra_card(&self, seat: P) -> Option<BonusCard> {
        self.extra
            .filter(|_| self.factions[seat.into()] == Faction::Archivists)
    }
    pub fn has_card(&self, seat: P, id: u8) -> bool {
        self.card(seat).id() == id || self.extra_card(seat).is_some_and(|c| c.id() == id)
    }
    pub fn available(&self) -> &BTreeMap<u8, u8> {
        &self.available
    }
    pub fn wallet(&self, seat: P) -> Wallet {
        self.wallets[seat.into()]
    }
    pub(crate) fn wallet_mut(&mut self, seat: P) -> &mut Wallet {
        &mut self.wallets[seat.into()]
    }
    pub(crate) fn action_points(&self, seat: P, action: ScoringAction) -> i32 {
        if self.factions[seat.into()] != Faction::TimeTravelers {
            return self.tile().action_points(action);
        }
        let i = self.round as usize;
        [(i + 4) % 6, i % 6]
            .map(|idx| self.schedule.tiles()[idx].action_points(action))
            .into_iter()
            .sum()
    }
    pub fn tile(&self) -> ScoringTile {
        self.schedule.0[self.round as usize - 1]
    }

    pub fn owner(&self) -> Option<P> {
        match self.phase {
            Phase::Action { owner, .. } => Some(owner),
            Phase::CultSpades { remaining, .. } => self
                .passed
                .into_iter()
                .find(|&seat| remaining[seat.into()] != 0),
            Phase::Finished => None,
        }
    }

    pub fn pass_choices(&self) -> Vec<Option<u8>> {
        let Phase::Action { owner, .. } = self.phase else {
            return Vec::new();
        };
        let mut choices: Vec<_> = self.available.keys().copied().collect();
        choices.push(self.card(owner).id());
        choices.sort_unstable();
        (self.round == 6)
            .then_some(None)
            .into_iter()
            .chain(choices.into_iter().map(Some))
            .collect()
    }

    pub fn order(&self) -> &[P; N] {
        &self.order
    }

    pub fn passed(&self) -> &[P] {
        &self.passed[..self.pass_count]
    }

    fn successor(&self, seat: P) -> P {
        let start = self
            .order
            .iter()
            .position(|&s| s == seat)
            .expect("owner is seated");
        (1..=N)
            .map(|offset| self.order[(start + offset) % N])
            .find(|p| !self.passed().contains(p))
            .expect("active seat")
    }

    // Call only after all mandatory reactions and the free-action window end.
    pub fn end_turn(&mut self, seat: P) -> Result<(), &'static str> {
        let Phase::Action {
            owner,
            first_passer,
        } = self.phase
        else {
            return Err("not in action phase");
        };
        if seat != owner {
            return Err("not this seat's turn");
        }
        self.phase = Phase::Action {
            owner: self.successor(seat),
            first_passer,
        };
        Ok(())
    }

    pub(crate) fn sent_priest(&mut self, seat: P) {
        let count = &mut self.priests_sent[seat.into()];
        *count = count.saturating_add(1);
    }
    pub fn priests_sent(&self, seat: P) -> u8 {
        self.priests_sent[seat.into()]
    }
    pub fn pass(
        &mut self,
        seat: P,
        chosen: Option<u8>,
        cults: Cults<N>,
        context: [IncomeContext; N],
    ) -> Result<(), &'static str> {
        let Phase::Action {
            owner,
            first_passer,
        } = self.phase
        else {
            return Err("not in action phase");
        };
        if seat != owner || !self.pass_choices().contains(&chosen) {
            return Err("invalid pass choice");
        }
        let mut next = self.clone();
        let i = seat.into();
        let old_card = self.card(seat);
        let snapshot = context[i];
        let bonus = old_card.pass_points(snapshot.buildings)
            + self
                .extra_card(seat)
                .map_or(0, |card| card.pass_points(snapshot.buildings))
            + air_favor_pass_points(snapshot.buildings, snapshot.favors[11])
            + if self.factions[i] == Faction::Engineers
                && snapshot.buildings.count(Building::Stronghold) != 0
            {
                i32::from(snapshot.engineer_bridge_count) * 3
            } else {
                0
            };
        let wallet = next.wallet_mut(seat);
        wallet.points = wallet
            .points
            .checked_add(bonus)
            .ok_or("pass points overflow")?;
        if let Some(card) = chosen {
            next.available.insert(old_card.id(), 0);
            let mut coins = next.available.remove(&card).ok_or("missing pass card")?;
            if self.factions[i] == Faction::Archivists {
                if let Some(extra) = self.extra_card(seat) {
                    next.available.insert(extra.id(), 0);
                }
                if snapshot.buildings.count(Building::Stronghold) > 0 {
                    let second = next
                        .second_choice
                        .take()
                        .ok_or("choose a second bonus card")?;
                    if !self.available.contains_key(&second) {
                        return Err("cannot take returned card");
                    }
                    coins += next
                        .available
                        .remove(&second)
                        .ok_or("second bonus card unavailable")?;
                    next.extra = Some(BonusCard::from_id(second)?);
                }
                next.wallet_mut(seat)
                    .resources
                    .power
                    .gain(2 * u32::from(coins))?;
            }
            let held = &mut next.wallet_mut(seat).resources.coins;
            *held = held.checked_add(u32::from(coins)).ok_or("coins overflow")?;
            next.cards[i] = BonusCard::from_id(card)?;
        }
        next.passed[next.pass_count] = seat;
        next.pass_count += 1;
        if next.pass_count == N {
            let opener = next.passed[0];
            next.advance(opener, cults, context)?;
        } else {
            next.phase = Phase::Action {
                owner: next.successor(seat),
                first_passer: first_passer.or(Some(seat)),
            };
        }
        *self = next;
        Ok(())
    }

    fn advance(
        &mut self,
        opener: P,
        cults: Cults<N>,
        context: [IncomeContext; N],
    ) -> Result<(), &'static str> {
        if self.round == 6 {
            self.phase = Phase::Finished;
            return Ok(());
        }
        self.available.values_mut().for_each(|coins| *coins += 1);
        let previous = self.tile();
        self.round += 1;
        let mut remaining = [0; N];
        for seat in self.order {
            let i = seat.into();
            let (mut reward, mut spades) = previous.cult_reward(cults.positions(seat));
            if previous == ScoringTile::TemplePriest {
                reward.coins += 2 * u32::from(self.priests_sent[i]);
                self.priests_sent[i] = 0;
            }
            match self.factions[i] {
                Faction::Archivists => continue,
                Faction::Treasurers if context[i].buildings.count(Building::Stronghold) > 0 => {
                    reward.coins *= 2;
                    reward.priests *= 2;
                    reward.workers *= 2;
                }
                Faction::Prospectors => {
                    reward.priests += u32::from(spades);
                    spades = 0;
                }
                Faction::Riverwalkers => spades = 0,
                Faction::Dragonlords => {
                    self.wallet_mut(seat).resources.power.one += u32::from(spades);
                    spades = 0;
                }
                _ => (),
            }
            reward.apply(
                &mut self.wallet_mut(seat).resources,
                context[i].priests_on_board,
            )?;
            remaining[i] = spades;
        }
        if remaining == [0; N] {
            self.start_income(opener, context)
        } else {
            self.phase = Phase::CultSpades { opener, remaining };
            Ok(())
        }
    }

    pub fn consume_reward_spades(
        &mut self,
        seat: P,
        count: u8,
        context: [IncomeContext; N],
    ) -> Result<(), &'static str> {
        let Phase::CultSpades {
            opener,
            mut remaining,
        } = self.phase
        else {
            return Err("no cult-spade interlude");
        };
        if self.owner() != Some(seat) || count == 0 || count > remaining[seat.into()] {
            return Err("invalid cult-spade consumption");
        }
        remaining[seat.into()] -= count;
        let mut next = self.clone();
        if remaining == [0; N] {
            next.start_income(opener, context)?;
        } else {
            next.phase = Phase::CultSpades { opener, remaining };
        }
        *self = next;
        Ok(())
    }

    pub(crate) fn income(&self, seat: P, ctx: IncomeContext) -> Income {
        let faction = self.factions[seat.into()];
        let mut income = round_income(faction, ctx.buildings, self.card(seat), ctx.favors);
        if let Some(extra) = self.extra_card(seat) {
            let other = extra.income();
            income.coins += other.coins;
            income.workers += other.workers;
            income.priests += other.priests;
            income.power += other.power;
        }
        if faction == Faction::ChashDallah {
            let track = u32::from(self.chash);
            income.coins += track / 2 * 2;
            income.workers += track.div_ceil(2);
        }
        income
    }
    fn start_income(&mut self, opener: P, context: [IncomeContext; N]) -> Result<(), &'static str> {
        match self.policy {
            TurnOrder::PassOrder => self.order = self.passed,
            TurnOrder::CyclicFromFirstPasser => {
                let offset = self
                    .order
                    .iter()
                    .position(|&s| s == opener)
                    .expect("first passer is seated");
                self.order.rotate_left(offset);
            }
        }
        self.pass_count = 0;
        for seat in self.order {
            let i = seat.into();
            let ctx = context[i];
            if self.factions[i] == Faction::Firewalkers
                && ctx.buildings.count(Building::Temple) >= 2
            {
                self.wallet_mut(seat).points += 2;
            }
            self.income(seat, ctx)
                .apply(&mut self.wallet_mut(seat).resources, ctx.priests_on_board)?;
        }
        self.phase = Phase::Action {
            owner: opener,
            first_passer: None,
        };
        Ok(())
    }
}

#[cfg(any(test, debug_assertions))]
impl<P: crate::Seat, const N: usize> Rounds<P, N> {
    /// Check only stable states. Card exchange and income may temporarily
    /// violate these relations while operating on an unpublished clone.
    pub(crate) fn assert_invariants(&self) {
        assert!((1..=6).contains(&self.round));
        for (i, seat) in self.order.iter().enumerate() {
            assert!(seat.index() < N && !self.order[..i].contains(seat));
        }
        for (i, seat) in self.passed().iter().enumerate() {
            assert!(self.order.contains(seat) && !self.passed[..i].contains(seat));
        }
        match self.phase {
            Phase::Action {
                owner,
                first_passer,
            } => {
                assert!(self.order.contains(&owner) && !self.passed().contains(&owner));
                assert!(first_passer.as_ref() == self.passed().first());
            }
            Phase::CultSpades { opener, remaining } => {
                assert!(self.round > 1 && self.pass_count == N && opener == self.passed[0]);
                assert!(remaining.iter().any(|&n| n != 0));
                assert!(remaining.iter().all(|&n| n <= 2));
            }
            Phase::Finished => assert!(self.round == 6 && self.pass_count == N),
        }

        let archivists = self.factions.contains(&Faction::Archivists);
        assert!(archivists || self.extra.is_none());
        let mut seen = [false; 10];
        for id in self
            .cards
            .into_iter()
            .chain(self.extra)
            .map(BonusCard::id)
            .chain(self.available.keys().copied())
        {
            assert!(
                !std::mem::replace(&mut seen[id as usize], true),
                "duplicate card {id}"
            );
        }
        assert_eq!(
            seen.iter().filter(|&&x| x).count(),
            N + 3 + usize::from(archivists)
        );
        assert!(self.available.values().all(|&coins| coins <= self.round));
        assert!(self.second_choice.is_none());
    }
}

#[test]
#[should_panic(expected = "duplicate card")]
fn detects_reintroduced_held_card() {
    let draw = SetupDraw::sample(17);
    let mut setup = Setup::new([Faction::Witches, Faction::Giants], draw.cards).unwrap();
    while let Some(owner) = setup.owner() {
        setup.apply(owner, setup.legal_actions()[0]).unwrap();
    }
    let mut rounds = Rounds::new(&setup, draw.scoring).unwrap();
    rounds.assert_invariants();
    rounds.available.insert(rounds.cards[0].id(), 0);
    rounds.assert_invariants();
}
