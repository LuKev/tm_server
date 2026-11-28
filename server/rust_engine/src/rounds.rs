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
    StrongholdFire = 5,
    StrongholdAir = 6,
    Spades = 7,
    Town = 8,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum ScoringAction {
    Dwelling,
    TradingHouse,
    StrongholdOrSanctuary,
    Spade,
    Town,
}

impl ScoringTile {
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
        let mut tiles = ScoringTile::ALL.to_vec();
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
        let mut cards = [0, 1, 2, 3, 4, 5, 6, 7, 8];
        for i in 0..5 {
            cards.swap(i, i + rng.index(9 - i));
        }
        Self {
            scoring: Schedule(scoring),
            cards: cards[..5].try_into().unwrap(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Action {
        owner: Player,
        first_passer: Option<Player>,
    },
    CultSpades {
        opener: Player,
        remaining: [u8; 2],
    },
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
pub struct Rounds {
    factions: [Faction; 2],
    schedule: Schedule,
    round: u8,
    phase: Phase,
    cards: [BonusCard; 2],
    available: BTreeMap<u8, u8>,
    wallets: [Wallet; 2],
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

    pub fn new(setup: &Setup, schedule: Schedule) -> Result<Self, &'static str> {
        let initial = setup.round_one()?;
        let [Some(a), Some(b)] = setup.held_cards() else {
            return Err("setup has no cards");
        };
        Ok(Self {
            factions: setup.factions(),
            schedule,
            round: 1,
            phase: Phase::Action {
                owner: initial.opener,
                first_passer: None,
            },
            cards: [BonusCard::from_id(a)?, BonusCard::from_id(b)?],
            available: initial.leftover_coins,
            wallets: initial.players.map(|player| Wallet {
                resources: player.resources,
                points: i32::from(player.points),
            }),
        })
    }

    pub fn round(&self) -> u8 {
        self.round
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn card(&self, seat: Player) -> BonusCard {
        self.cards[seat.index()]
    }
    pub fn available(&self) -> &BTreeMap<u8, u8> {
        &self.available
    }
    pub fn wallet(&self, seat: Player) -> Wallet {
        self.wallets[seat.index()]
    }
    pub(crate) fn wallet_mut(&mut self, seat: Player) -> &mut Wallet {
        &mut self.wallets[seat.index()]
    }
    pub fn tile(&self) -> ScoringTile {
        self.schedule.0[self.round as usize - 1]
    }

    pub fn owner(&self) -> Option<Player> {
        match self.phase {
            Phase::Action { owner, .. } => Some(owner),
            Phase::CultSpades { opener, remaining } => [opener, opener.other()]
                .into_iter()
                .find(|seat| remaining[seat.index()] != 0),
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

    // Call only after all mandatory reactions and the free-action window end.
    pub fn end_turn(&mut self, seat: Player) -> Result<(), &'static str> {
        let Phase::Action {
            owner,
            first_passer,
        } = &mut self.phase
        else {
            return Err("not in action phase");
        };
        if seat != *owner {
            return Err("not this seat's turn");
        }
        if first_passer.is_none() {
            *owner = owner.other();
        }
        Ok(())
    }

    pub fn pass(
        &mut self,
        seat: Player,
        chosen: Option<u8>,
        cults: Cults,
        context: [IncomeContext; 2],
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
        let i = seat.index();
        let old_card = self.card(seat);
        let snapshot = context[i];
        let bonus = old_card.pass_points(snapshot.buildings)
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
            let coins = next.available.remove(&card).ok_or("missing pass card")?;
            let held = &mut next.wallet_mut(seat).resources.coins;
            *held = held.checked_add(u32::from(coins)).ok_or("coins overflow")?;
            next.cards[i] = BonusCard::from_id(card)?;
        }
        if let Some(opener) = first_passer {
            next.advance(opener, cults, context)?;
        } else {
            next.phase = Phase::Action {
                owner: seat.other(),
                first_passer: Some(seat),
            };
        }
        *self = next;
        Ok(())
    }

    fn advance(
        &mut self,
        opener: Player,
        cults: Cults,
        context: [IncomeContext; 2],
    ) -> Result<(), &'static str> {
        if self.round == 6 {
            self.phase = Phase::Finished;
            return Ok(());
        }
        self.available.values_mut().for_each(|coins| *coins += 1);
        let previous = self.tile();
        self.round += 1;
        let mut remaining = [0; 2];
        for seat in Player::ALL {
            let i = seat.index();
            let (reward, spades) = previous.cult_reward(cults.positions(seat));
            reward.apply(
                &mut self.wallet_mut(seat).resources,
                context[i].priests_on_board,
            )?;
            remaining[i] = spades;
        }
        if remaining == [0, 0] {
            self.start_income(opener, context)
        } else {
            self.phase = Phase::CultSpades { opener, remaining };
            Ok(())
        }
    }

    pub fn consume_reward_spades(
        &mut self,
        seat: Player,
        count: u8,
        context: [IncomeContext; 2],
    ) -> Result<(), &'static str> {
        let Phase::CultSpades {
            opener,
            mut remaining,
        } = self.phase
        else {
            return Err("no cult-spade interlude");
        };
        if self.owner() != Some(seat) || count == 0 || count > remaining[seat.index()] {
            return Err("invalid cult-spade consumption");
        }
        remaining[seat.index()] -= count;
        let mut next = self.clone();
        if remaining == [0, 0] {
            next.start_income(opener, context)?;
        } else {
            next.phase = Phase::CultSpades { opener, remaining };
        }
        *self = next;
        Ok(())
    }

    fn start_income(
        &mut self,
        opener: Player,
        context: [IncomeContext; 2],
    ) -> Result<(), &'static str> {
        for seat in Player::ALL {
            let i = seat.index();
            let ctx = context[i];
            round_income(self.factions[i], ctx.buildings, self.card(seat), ctx.favors)
                .apply(&mut self.wallet_mut(seat).resources, ctx.priests_on_board)?;
        }
        self.phase = Phase::Action {
            owner: opener,
            first_passer: None,
        };
        Ok(())
    }
}
