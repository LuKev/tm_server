//! Native base-map setup decisions and round-one income for assigned factions.

use crate::board::{base_terrain, Hex};
use crate::economy::{round_income, BonusCard, Buildings};
use crate::power::Power;
use crate::resources::Resources;
use crate::Player;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DwellingOrder {
    Standard,
    Nomads,
    ChaosMagicians,
}

#[derive(Clone, Copy)]
struct FactionSetup {
    home: u8,
    order: DwellingOrder,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Faction {
    Nomads = 1,
    Fakirs,
    ChaosMagicians,
    Giants,
    Swarmlings,
    Mermaids,
    Witches,
    Auren,
    Halflings,
    Cultists,
    Alchemists,
    Darklings,
    Engineers,
    Dwarves,
}

impl Faction {
    pub const ALL: [Self; 14] = [
        Self::Nomads,
        Self::Fakirs,
        Self::ChaosMagicians,
        Self::Giants,
        Self::Swarmlings,
        Self::Mermaids,
        Self::Witches,
        Self::Auren,
        Self::Halflings,
        Self::Cultists,
        Self::Alchemists,
        Self::Darklings,
        Self::Engineers,
        Self::Dwarves,
    ];

    pub fn home(self) -> u8 {
        self.setup().home
    }

    fn setup(self) -> FactionSetup {
        use Faction::*;
        FactionSetup {
            home: match self {
                Halflings | Cultists => 0,
                Alchemists | Darklings => 1,
                Swarmlings | Mermaids => 2,
                Witches | Auren => 3,
                Engineers | Dwarves => 4,
                ChaosMagicians | Giants => 5,
                Nomads | Fakirs => 6,
            },
            order: match self {
                Nomads => DwellingOrder::Nomads,
                ChaosMagicians => DwellingOrder::ChaosMagicians,
                _ => DwellingOrder::Standard,
            },
        }
    }

    pub fn starting_player(self) -> StartingPlayer {
        use Faction::*;
        let (coins, workers, priests, bowl_one) = match self {
            Nomads => (15, 2, 0, 5),
            Fakirs => (15, 3, 0, 7),
            ChaosMagicians => (15, 4, 0, 5),
            Swarmlings => (20, 8, 0, 3),
            Mermaids | Halflings => (15, 3, 0, 3),
            Darklings => (15, 1, 1, 5),
            Engineers => (10, 2, 0, 3),
            _ => (15, 3, 0, 5),
        };
        StartingPlayer {
            resources: Resources {
                coins,
                workers,
                priests,
                power: Power {
                    one: bowl_one,
                    two: 12 - bowl_one,
                    three: 0,
                },
            },
            cult: match self {
                Nomads | Cultists => [1, 0, 1, 0],
                Fakirs | Giants => [1, 0, 0, 1],
                ChaosMagicians => [2, 0, 0, 0],
                Swarmlings => [1; 4],
                Mermaids => [0, 2, 0, 0],
                Witches => [0, 0, 0, 2],
                Auren => [0, 1, 0, 1],
                Halflings => [0, 0, 1, 1],
                Alchemists => [1, 1, 0, 0],
                Darklings => [0, 1, 1, 0],
                Engineers => [0; 4],
                Dwarves => [0, 0, 2, 0],
            },
            shipping: u8::from(self == Mermaids),
            points: 20,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StartingPlayer {
    pub resources: Resources,
    pub cult: [u8; 4],
    pub shipping: u8,
    pub points: u8,
}

pub struct RoundOne {
    pub opener: Player,
    pub players: [StartingPlayer; 2],
    pub leftover_coins: BTreeMap<u8, u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Dwelling(Hex),
    BonusCard(u8),
}

#[derive(Clone)]
pub struct Setup {
    factions: [Faction; 2],
    terrain: BTreeMap<Hex, u8>,
    homes: [u8; 2],
    dwelling_order: Vec<Player>,
    next: usize,
    buildings: BTreeMap<Hex, Player>,
    available: BTreeSet<u8>,
    held: [Option<u8>; 2],
}

impl Setup {
    pub fn new(factions: [Faction; 2], cards: [u8; 5]) -> Result<Self, &'static str> {
        let terrain = base_terrain();
        let rules = factions.map(Faction::setup);
        let homes = rules.map(|f| f.home);
        let available = BTreeSet::from(cards);
        if homes[0] == homes[1] || available.len() != 5 || cards.iter().any(|&card| card >= 9) {
            return Err("invalid base-profile faction homes or bonus cards");
        }
        let order = |p: Player| rules[p.index()].order;
        let normal = |p: &Player| order(*p) != DwellingOrder::ChaosMagicians;
        let mut dwelling_order: Vec<_> = Player::ALL.into_iter().filter(normal).collect();
        dwelling_order.extend(Player::ALL.into_iter().rev().filter(normal));
        for special in [DwellingOrder::Nomads, DwellingOrder::ChaosMagicians] {
            dwelling_order.extend(
                Player::ALL
                    .into_iter()
                    .rev()
                    .filter(|&p| order(p) == special),
            );
        }
        Ok(Self {
            factions,
            terrain,
            homes,
            dwelling_order,
            next: 0,
            buildings: BTreeMap::new(),
            available,
            held: [None; 2],
        })
    }

    pub fn owner(&self) -> Option<Player> {
        if let Some(&player) = self.dwelling_order.get(self.next) {
            Some(player)
        } else {
            [Player::Second, Player::First]
                .get(self.next - self.dwelling_order.len())
                .copied()
        }
    }

    pub fn legal_actions(&self) -> Vec<Action> {
        let Some(player) = self.owner() else {
            return Vec::new();
        };
        if self.next < self.dwelling_order.len() {
            self.terrain
                .iter()
                .filter(|(hex, terrain)| {
                    **terrain == self.homes[player.index()] && !self.buildings.contains_key(hex)
                })
                .map(|(&hex, _)| Action::Dwelling(hex))
                .collect()
        } else {
            self.available
                .iter()
                .copied()
                .map(Action::BonusCard)
                .collect()
        }
    }

    pub fn apply(&mut self, player: Player, action: Action) -> Result<(), &'static str> {
        if self.owner() != Some(player) {
            return Err("wrong setup decision owner");
        }
        if !self.legal_actions().contains(&action) {
            return Err("illegal setup action");
        }
        match action {
            Action::Dwelling(hex) => {
                self.buildings.insert(hex, player);
            }
            Action::BonusCard(card) => {
                self.available.remove(&card);
                self.held[player.index()] = Some(card);
            }
        }
        self.next += 1;
        Ok(())
    }

    pub fn buildings(&self) -> &BTreeMap<Hex, Player> {
        &self.buildings
    }
    pub fn held_cards(&self) -> [Option<u8>; 2] {
        self.held
    }
    pub fn terrain(&self) -> &BTreeMap<Hex, u8> {
        &self.terrain
    }

    pub fn factions(&self) -> [Faction; 2] {
        self.factions
    }

    pub fn available_cards(&self) -> impl Iterator<Item = u8> + '_ {
        self.available.iter().copied()
    }

    pub(crate) fn encode_state(&self, out: &mut Vec<u8>) {
        out.extend(self.factions.map(|f| f as u8));
        out.extend([self.next as u8, self.buildings.len() as u8]);
        for (&hex, &owner) in &self.buildings {
            out.extend(hex.0.to_le_bytes());
            out.extend(hex.1.to_le_bytes());
            out.push(owner as u8);
        }
        out.push(self.available.len() as u8);
        out.extend(self.available.iter().copied());
        out.extend(self.held.map(|id| id.unwrap_or(255)));
    }

    pub fn round_one(&self) -> Result<RoundOne, &'static str> {
        let [Some(card_a), Some(card_b)] = self.held else {
            return Err("setup is not complete");
        };
        let mut players = self.factions.map(Faction::starting_player);
        for (i, card) in [card_a, card_b].into_iter().enumerate() {
            let dwellings = self.buildings.values().filter(|&&p| p.index() == i).count() as u8;
            let counts = Buildings::new([dwellings, 0, 0, 0, 0])?;
            round_income(
                self.factions[i],
                counts,
                BonusCard::from_id(card)?,
                [false; 12],
            )
            .apply(&mut players[i].resources, 0)?;
        }
        Ok(RoundOne {
            opener: Player::First,
            players,
            leftover_coins: self.available.iter().map(|&card| (card, 1)).collect(),
        })
    }
}
