//! Native base-map setup decisions and round-one income for assigned factions.

use crate::board::{base_terrain, Hex};
use crate::economy::{round_income, BonusCard, Buildings};
use crate::power::Power;
use crate::resources::Resources;
use crate::rounds::SetupProfile;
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
    Architects,
    Archivists,
    Atlanteans,
    ChashDallah,
    ChildrenOfTheWyrm,
    Conspirators,
    Djinni,
    DynionGeifr,
    Goblins,
    Prospectors,
    TheEnlightened,
    TimeTravelers,
    Treasurers,
    Wisps,
    IceMaidens,
    Yetis,
    Dragonlords,
    Acolytes,
    Shapeshifters,
    Riverwalkers,
    Firewalkers,
    Selkies,
    SnowShamans,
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

    // Keep ALL stable for the trained base-game policy.
    pub const PLAYABLE: [Self; 37] = [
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
        Self::Architects,
        Self::Archivists,
        Self::Atlanteans,
        Self::ChashDallah,
        Self::ChildrenOfTheWyrm,
        Self::Conspirators,
        Self::Djinni,
        Self::DynionGeifr,
        Self::Goblins,
        Self::Prospectors,
        Self::TheEnlightened,
        Self::TimeTravelers,
        Self::Treasurers,
        Self::Wisps,
        Self::IceMaidens,
        Self::Yetis,
        Self::Dragonlords,
        Self::Acolytes,
        Self::Shapeshifters,
        Self::Riverwalkers,
        Self::Firewalkers,
        Self::Selkies,
        Self::SnowShamans,
    ];
    pub fn allowed(self, fan: bool, fire_ice: bool) -> bool {
        match self as u8 {
            1..=14 => true,
            15..=28 => fan,
            29..=34 => fire_ice,
            _ => fan && fire_ice,
        }
    }
    pub fn color(self) -> u8 {
        match self {
            Self::Shapeshifters | Self::Riverwalkers => 10,
            _ => self.home(),
        }
    }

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
                Prospectors | TimeTravelers | Shapeshifters => 0,
                ChildrenOfTheWyrm | Goblins => 1,
                Atlanteans | Wisps => 2,
                ChashDallah | TheEnlightened => 3,
                Conspirators | DynionGeifr => 4,
                Architects | Treasurers => 5,
                Archivists | Djinni => 6,
                IceMaidens | Yetis | Selkies | SnowShamans => 8,
                Dragonlords | Acolytes | Firewalkers => 9,
                Riverwalkers => 255,
            },
            order: match self {
                Nomads => DwellingOrder::Nomads,
                ChaosMagicians | Atlanteans => DwellingOrder::ChaosMagicians,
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
            Architects => (15, 3, 0, 3),
            Atlanteans => (15, 3, 0, 11),
            ChildrenOfTheWyrm => (12, 3, 0, 5),
            DynionGeifr => (15, 2, 0, 5),
            Prospectors => (15, 2, 0, 7),
            Treasurers => (15, 4, 0, 4),
            Wisps => (15, 3, 0, 7),
            IceMaidens | Acolytes => (15, 3, 0, 6),
            Yetis => (15, 3, 0, 0),
            Dragonlords | Shapeshifters => (15, 3, 0, 4),
            Riverwalkers => (15, 3, 0, 10),
            _ => (15, 3, 0, 5),
        };
        StartingPlayer {
            resources: Resources {
                coins,
                workers,
                priests,
                power: Power {
                    one: bowl_one,
                    two: if matches!(self, Dragonlords | Shapeshifters) {
                        4
                    } else {
                        12 - bowl_one
                    },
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
                Archivists | Conspirators | Djinni => [0, 0, 0, 0],
                TheEnlightened => [0, 0, 0, 2],
                ChashDallah | DynionGeifr | Goblins | Yetis => [0, 0, 1, 1],
                Prospectors => [0, 0, 3, 0],
                Wisps | IceMaidens => [0, 1, 0, 1],
                ChildrenOfTheWyrm | SnowShamans => [0, 1, 1, 0],
                Selkies => [0, 2, 0, 0],
                Architects | Riverwalkers | Firewalkers => [1, 0, 0, 1],
                Atlanteans | Shapeshifters => [1, 1, 0, 0],
                TimeTravelers | Treasurers | Dragonlords => [2, 0, 0, 0],
                Acolytes => [3, 3, 3, 3],
            },
            shipping: u8::from(matches!(self, Mermaids | Riverwalkers)),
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

pub struct RoundOne<P = Player, const N: usize = 2> {
    pub opener: P,
    pub players: [StartingPlayer; N],
    pub leftover_coins: BTreeMap<u8, u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Dwelling(Hex),
    BonusCard(u8),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage<P> {
    Place(P),
    ChooseCard(P),
    Complete,
}

#[derive(Clone)]
pub struct Setup<P = Player, const N: usize = 2> {
    seats: [P; N],
    points: [u8; N],
    factions: [Faction; N],
    terrain: BTreeMap<Hex, u8>,
    starting: [Option<u8>; N],
    dwelling_order: Vec<P>,
    next: usize,
    buildings: BTreeMap<Hex, P>,
    available: BTreeSet<u8>,
    held: [Option<u8>; N],
}

impl From<Player> for usize {
    fn from(player: Player) -> Self {
        player.index()
    }
}

impl Setup {
    pub fn new(factions: [Faction; 2], cards: [u8; 5]) -> Result<Self, &'static str> {
        Self::new_for(factions, cards, SetupProfile::Base, [20; 2])
    }

    pub(crate) fn new_for(
        factions: [Faction; 2],
        cards: [u8; 5],
        profile: SetupProfile,
        points: [u8; 2],
    ) -> Result<Self, &'static str> {
        if cards.iter().any(|&c| usize::from(c) >= profile.deck_size())
            || factions.iter().any(|f| !Faction::ALL.contains(f))
        {
            return Err("outside setup profile");
        }
        Self::begin(Player::ALL, factions, points, &cards, base_terrain())
    }
}

impl<const N: usize> Setup<usize, N> {
    pub fn on_map(
        factions: [Faction; N],
        points: [u8; N],
        cards: &[u8],
        layout: crate::maps::Layout,
    ) -> Result<Self, &'static str> {
        Self::begin(
            std::array::from_fn(|i| i),
            factions,
            points,
            cards,
            layout.terrain,
        )
    }

    /// Seat indices follow play order after faction selection.
    pub fn multiplayer(
        factions: [Faction; N],
        points: [u8; N],
        cards: &[u8],
    ) -> Result<Self, &'static str> {
        Self::begin(
            std::array::from_fn(|i| i),
            factions,
            points,
            cards,
            base_terrain(),
        )
    }
}

impl<P: Copy + Eq + Into<usize>, const N: usize> Setup<P, N> {
    fn begin(
        seats: [P; N],
        factions: [Faction; N],
        points: [u8; N],
        cards: &[u8],
        terrain: BTreeMap<Hex, u8>,
    ) -> Result<Self, &'static str> {
        if !(2..=5).contains(&N)
            || (cards.len() != N + 3
                && !(factions.contains(&Faction::Archivists) && cards.len() == N + 4))
        {
            return Err("expected two to five seats and three extra bonus cards");
        }

        let rules = factions.map(Faction::setup);
        let homes = factions.map(Faction::color);
        let mut available = cards.iter().copied().collect::<BTreeSet<_>>();
        if homes
            .iter()
            .enumerate()
            .any(|(i, h)| homes[..i].contains(h))
            || available.len() != cards.len()
            || cards.iter().any(|&card| card >= 10)
        {
            return Err("invalid base-profile faction homes or bonus cards");
        }
        if factions.contains(&Faction::Archivists) && cards.len() == N + 3 {
            if let Some(card) = (0..10).find(|id| !available.contains(id)) {
                available.insert(card);
            }
        }
        let order = |p: P| rules[p.into()].order;
        let normal = |p: &P| order(*p) != DwellingOrder::ChaosMagicians;
        let mut dwelling_order: Vec<_> = seats.into_iter().filter(normal).collect();
        dwelling_order.extend(seats.into_iter().rev().filter(normal));
        for special in [DwellingOrder::Nomads, DwellingOrder::ChaosMagicians] {
            dwelling_order.extend(seats.into_iter().filter(|&p| order(p) == special));
        }
        Ok(Self {
            seats,
            points,
            factions,
            terrain,
            starting: [None; N],
            dwelling_order,
            next: 0,
            buildings: BTreeMap::new(),
            available,
            held: [None; N],
        })
    }

    pub(crate) fn seats(&self) -> [P; N] {
        self.seats
    }

    pub fn starting_points(&self) -> [u8; N] {
        self.points
    }

    pub fn dwelling_order(&self) -> &[P] {
        &self.dwelling_order
    }

    pub fn stage(&self) -> Stage<P> {
        if let Some(&seat) = self.dwelling_order.get(self.next) {
            Stage::Place(seat)
        } else {
            let chosen = self.next - self.dwelling_order.len();
            self.seats
                .iter()
                .rev()
                .nth(chosen)
                .copied()
                .map_or(Stage::Complete, Stage::ChooseCard)
        }
    }

    pub fn owner(&self) -> Option<P> {
        match self.stage() {
            Stage::Place(p) | Stage::ChooseCard(p) => Some(p),
            Stage::Complete => None,
        }
    }

    pub fn starting_terrain(&self, seat: P) -> Option<u8> {
        self.starting[seat.into()]
    }
    fn valid_start(&self, player: P, at: Hex, terrain: u8) -> bool {
        let faction = self.factions[player.into()];
        if faction.color() < 7 {
            return faction.home() == terrain;
        }
        if terrain >= 7 || self.starting_terrain(player).is_some_and(|t| t != terrain) {
            return false;
        }
        faction != Faction::Riverwalkers || at.neighbors().any(|h| self.terrain.get(&h) == Some(&7))
    }

    pub fn legal_actions(&self) -> Vec<Action> {
        match self.stage() {
            Stage::Complete => Vec::new(),
            Stage::Place(player) => self
                .terrain
                .iter()
                .filter(|(hex, terrain)| {
                    self.valid_start(player, **hex, **terrain) && !self.buildings.contains_key(hex)
                })
                .map(|(&hex, _)| Action::Dwelling(hex))
                .collect(),
            Stage::ChooseCard(_) => self
                .available
                .iter()
                .copied()
                .map(Action::BonusCard)
                .collect(),
        }
    }

    pub fn apply(&mut self, player: P, action: Action) -> Result<(), &'static str> {
        if self.owner() != Some(player) {
            return Err("wrong setup decision owner");
        }
        if !self.legal_actions().contains(&action) {
            return Err("illegal setup action");
        }
        match action {
            Action::Dwelling(hex) => {
                let f = self.factions[player.into()];
                if f.color() >= 7 {
                    self.starting[player.into()] = Some(self.terrain[&hex]);
                    if matches!(f.home(), 8 | 9) {
                        self.terrain.insert(hex, f.home());
                    }
                }
                self.buildings.insert(hex, player);
            }
            Action::BonusCard(card) => {
                self.available.remove(&card);
                self.held[player.into()] = Some(card);
            }
        }
        self.next += 1;
        debug_assert_eq!(
            self.next,
            self.buildings.len() + self.held.iter().flatten().count()
        );
        debug_assert_eq!(
            self.owner().is_none(),
            self.held.iter().all(Option::is_some)
        );
        Ok(())
    }

    pub fn buildings(&self) -> &BTreeMap<Hex, P> {
        &self.buildings
    }
    pub fn held_cards(&self) -> [Option<u8>; N] {
        self.held
    }
    pub fn terrain(&self) -> &BTreeMap<Hex, u8> {
        &self.terrain
    }

    pub fn factions(&self) -> [Faction; N] {
        self.factions
    }

    pub fn available_cards(&self) -> impl Iterator<Item = u8> + '_ {
        self.available.iter().copied()
    }

    pub fn round_one(&self) -> Result<RoundOne<P, N>, &'static str> {
        let mut players = self.factions.map(Faction::starting_player);
        for (i, held) in self.held.iter().enumerate() {
            let card = held.ok_or("setup is not complete")?;
            players[i].points = self.points[i];
            let dwellings = self.buildings.values().filter(|&&p| p.into() == i).count() as u8;
            let counts = Buildings::new(if self.factions[i] == Faction::Atlanteans {
                [0, 0, 0, 0, 1]
            } else {
                [dwellings, 0, 0, 0, 0]
            })?;
            round_income(
                self.factions[i],
                counts,
                BonusCard::from_id(card)?,
                [false; 12],
            )
            .apply(&mut players[i].resources, 0)?;
        }
        Ok(RoundOne {
            opener: self.seats[0],
            players,
            leftover_coins: self.available.iter().map(|&card| (card, 1)).collect(),
        })
    }
}

impl Setup {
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
}
