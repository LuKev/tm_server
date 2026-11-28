//! Native assigned-faction 1v1 game state and authoritative transitions.

mod construction;
mod encode;
mod identity;
mod power_moves;
mod rewards;
mod specials;

pub use power_moves::{PowerKind, PowerMove, SpadeTarget};
pub use rewards::{RewardAction, TownTile};
pub use specials::{CultSource, SpecialMove};

use crate::board::{Board, Hex};
use crate::cult::Cults;
use crate::economy::{Building, Buildings, Development, DevelopmentTrack};
use crate::resources::{Conversion, Wallet};
use crate::rounds::{IncomeContext, Phase, Rounds, Schedule};
use crate::scoring::{score, Connection, PlayerScoreInput, Score};
use crate::setup::{Faction, Setup};
use crate::Player;
use rewards::Obligations;
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EconomicAction {
    Burn(u32),
    Convert(Conversion, u32),
    Advance(DevelopmentTrack),
    FinishTurn,
    Pass(Option<u8>),
    DiscardCultSpades(u8),
}

#[cfg(test)]
mod rule_tests {
    use super::*;
    use crate::{cult::Track, rounds::SetupDraw};

    fn prepared(first: Faction, second: Faction) -> Game {
        let draw = SetupDraw::sample(17);
        let mut setup = Setup::new([first, second], draw.cards).unwrap();
        while let Some(owner) = setup.owner() {
            let action = setup.legal_actions()[0];
            setup.apply(owner, action).unwrap();
        }
        Game::from_setup(&setup, draw.scoring).unwrap()
    }

    #[test]
    fn pending_leech_blocks_favor_and_finish_turn_in_the_real_game() {
        use crate::leech::{Offer, Response};
        let [first, second] = Player::ALL;
        let mut g = prepared(Faction::Witches, Faction::Giants);
        g.after_main_action = true;
        g.obligations.favor = 1;
        g.obligations.leech = Offer::new(first, Hex(0, 0), 2, g.wallet(second));
        let favor = Action::Reward(RewardAction::Favor(0));
        let finish = Action::Economic(EconomicAction::FinishTurn);
        assert_eq!(g.decision_owner(), Some(second));
        assert!(!g.choices().contains(&favor));
        assert!(g.apply(first, favor).is_err());
        assert!(g.apply(first, finish).is_err());
        g.apply(
            second,
            Action::Reward(RewardAction::Leech(Response::Decline)),
        )
        .unwrap();
        assert_eq!(g.decision_owner(), Some(first));
        assert!(g.choices().contains(&favor));
        assert!(g.apply(first, finish).is_err());
        g.apply(first, favor).unwrap();
        g.apply(first, finish).unwrap();
        assert_eq!(g.decision_owner(), Some(second));
    }

    #[test]
    fn cult_slots_are_shared_and_an_open_slot_can_be_used_without_advancement() {
        let mut g = prepared(Faction::Witches, Faction::Giants);
        let p = Player::First;
        let make = |track, spaces| Action::Priest { track, spaces };
        g.rounds.wallet_mut(p).resources.priests = 1;
        g.cults = Cults::new([[9, 0, 0, 0], [0, 0, 0, 0]]).unwrap();
        g.cult_priests[1][Track::Fire as usize] = [0, 1];
        g.cult_priests[1][Track::Water as usize] = [2, 0];
        g.cult_priests[0][Track::Water as usize] = [1, 0];
        for illegal in [make(Track::Fire, 3), make(Track::Water, 2)] {
            assert!(!g.choices().contains(&illegal));
            assert!(g.apply(p, illegal).is_err());
            assert_eq!(g.wallet(p).resources.priests, 1);
        }
        assert!(g.choices().contains(&make(Track::Water, 1)));
        assert!(g.choices().contains(&make(Track::Fire, 2)));
        g.apply(p, make(Track::Fire, 2)).unwrap();
        assert_eq!(g.cult_positions(p)[0], 9);
        assert_eq!(g.wallet(p).resources.priests, 0);
        assert_eq!(g.cult_priest_counts(p)[0][0], 1);
    }

    #[test]
    fn mermaids_can_choose_either_river_anchor_in_both_free_action_windows() {
        let mut g = prepared(Faction::Mermaids, Faction::Witches);
        let p = Player::First;
        g.structures.clear();
        for (h, kind) in [
            (Hex(1, 2), Building::TradingHouse),
            (Hex(2, 2), Building::Dwelling),
            (Hex(3, 3), Building::Stronghold),
            (Hex(4, 3), Building::Dwelling),
        ] {
            g.river.remove(&h);
            g.terrain.insert(h, Faction::Mermaids.home());
            g.structures.insert(h, Structure { owner: p, kind });
        }
        let anchors = [Hex(3, 2), Hex(2, 3)];
        for h in anchors {
            g.river.insert(h);
            g.terrain.insert(h, 7);
        }
        let choice = |at| RewardAction::Town {
            at,
            tile: TownTile::Workers,
        };
        for after in [false, true] {
            g.after_main_action = after;
            assert!(anchors
                .into_iter()
                .all(|at| g.reward_choices().contains(&choice(at))));
            for at in anchors {
                let mut test = g.clone();
                let workers = test.wallet(p).resources.workers;
                test.apply(p, Action::Reward(choice(at))).unwrap();
                assert_eq!(test.town_tiles[&at], (p, TownTile::Workers));
                assert_eq!(test.town_buildings.len(), 4);
                assert_eq!(test.wallet(p).resources.workers, workers + 2);
                assert_eq!(test.after_main_action(), after);
                assert!(!test
                    .reward_choices()
                    .iter()
                    .any(|x| matches!(x, RewardAction::Town { .. })));
            }
        }
    }

    #[test]
    fn split_spade_failure_preserves_wallet_board_and_round_rights() {
        use crate::power::Power;
        let mut g = prepared(Faction::Witches, Faction::Giants);
        let p = Player::First;
        g.rounds.wallet_mut(p).resources.power = Power {
            one: 0,
            two: 0,
            three: 12,
        };
        let valid = g
            .choices()
            .into_iter()
            .find_map(|a| match a {
                Action::Power(PowerMove::Spades {
                    double: true,
                    first: Some(first),
                    second: Some(second),
                    build: false,
                }) => Some((first, second)),
                _ => None,
            })
            .expect("a funded split-spade action exists in the fixture");
        let mut before = Vec::new();
        g.encode_state(&mut before);
        let bad = PowerMove::Spades {
            double: true,
            first: Some(valid.0),
            second: Some(SpadeTarget {
                terrain: 7,
                ..valid.1
            }),
            build: false,
        };
        assert!(g.apply(p, Action::Power(bad)).is_err());
        let mut after = Vec::new();
        g.encode_state(&mut after);
        assert_eq!(before, after);
        let good = PowerMove::Spades {
            double: true,
            first: Some(valid.0),
            second: Some(valid.1),
            build: false,
        };
        g.apply(p, Action::Power(good)).unwrap();
        assert_eq!(g.terrain[&valid.0.at], valid.0.terrain);
        assert_eq!(g.terrain[&valid.1.at], valid.1.terrain);
        assert_ne!(g.wallet(p).resources.power.three, 12);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConstructionAction {
    Transform {
        at: Hex,
        terrain: u8,
        steps: u8,
        build: bool,
        skip: bool,
    },
    Upgrade {
        at: Hex,
        building: Building,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Economic(EconomicAction),
    Construction(ConstructionAction),
    Reward(RewardAction),
    Power(PowerMove),
    Special(SpecialMove),
    Priest {
        track: crate::cult::Track,
        spaces: u8,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Structure {
    owner: Player,
    kind: Building,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Game {
    terrain: BTreeMap<Hex, u8>,
    river: HashSet<Hex>,
    structures: BTreeMap<Hex, Structure>,
    bridges: Vec<((Hex, Hex), Player)>,
    rounds: Rounds,
    cults: Cults,
    factions: [Faction; 2],
    development: [Development; 2],
    favors: [[bool; 12]; 2],
    keys: [i32; 2],
    town_tiles: BTreeMap<Hex, (Player, TownTile)>,
    town_buildings: BTreeSet<Hex>,
    obligations: Obligations,
    cult_priests: [[[u8; 2]; 4]; 2],
    used_power: u8,
    used_special: [u16; 2],
    extra_actions: u8,
    after_main_action: bool,
}

impl Game {
    pub fn from_setup(setup: &Setup, schedule: Schedule) -> Result<Self, &'static str> {
        let factions = setup.factions();
        Ok(Self {
            terrain: setup.terrain().clone(),
            river: setup
                .terrain()
                .iter()
                .filter_map(|(&h, &t)| (t == 7).then_some(h))
                .collect(),
            structures: setup
                .buildings()
                .iter()
                .map(|(&hex, &owner)| {
                    (
                        hex,
                        Structure {
                            owner,
                            kind: Building::Dwelling,
                        },
                    )
                })
                .collect(),
            bridges: Vec::new(),
            rounds: Rounds::new(setup, schedule)?,
            cults: Cults::new(factions.map(|f| f.starting_player().cult))?,
            factions,
            development: factions.map(Development::new),
            favors: [[false; 12]; 2],
            keys: [0; 2],
            town_tiles: BTreeMap::new(),
            town_buildings: BTreeSet::new(),
            obligations: Obligations::default(),
            cult_priests: [[[0; 2]; 4]; 2],
            used_power: 0,
            used_special: [0; 2],
            extra_actions: 0,
            after_main_action: false,
        })
    }

    pub fn rounds(&self) -> &Rounds {
        &self.rounds
    }
    pub fn wallet(&self, player: Player) -> Wallet {
        self.rounds.wallet(player)
    }
    pub fn level(&self, player: Player, track: DevelopmentTrack) -> u8 {
        self.development[player.index()].level(track)
    }
    pub fn after_main_action(&self) -> bool {
        self.after_main_action && !self.obligations.blocking()
    }

    fn complete_main_action(&mut self) {
        self.extra_actions = self.extra_actions.saturating_sub(1);
        self.after_main_action = self.extra_actions == 0;
    }

    pub fn decision_owner(&self) -> Option<Player> {
        self.obligations
            .leech
            .map(|offer| offer.from.other())
            .or_else(|| self.rounds.owner())
    }

    pub fn choices(&self) -> Vec<Action> {
        let mut actions: Vec<_> = self
            .economic_choices()
            .into_iter()
            .map(Action::Economic)
            .chain(
                self.construction_choices()
                    .into_iter()
                    .map(Action::Construction),
            )
            .chain(self.reward_choices().into_iter().map(Action::Reward))
            .collect();
        if let Some(seat) = self.construction_owner() {
            actions.extend(self.power_choices(seat).into_iter().map(Action::Power));
            actions.extend(self.special_choices(seat).into_iter().map(Action::Special));
            if self.wallet(seat).resources.priests > 0 {
                for track in crate::cult::TRACKS {
                    actions.extend(
                        (1..=3)
                            .filter(|&spaces| self.cult_priest_slot_open(track, spaces))
                            .map(|spaces| Action::Priest { track, spaces }),
                    );
                }
            }
        }
        actions
    }

    pub fn apply(&mut self, seat: Player, action: Action) -> Result<(), &'static str> {
        match action {
            Action::Economic(action) => self.apply_economic(seat, action),
            Action::Construction(action) => self.apply_construction(seat, action),
            Action::Reward(action) => self.apply_reward(seat, action),
            Action::Power(action) => self.apply_power(seat, action),
            Action::Special(action) => self.apply_special(seat, action),
            Action::Priest { track, spaces } => {
                if self.construction_owner() != Some(seat)
                    || !self.cult_priest_slot_open(track, spaces)
                    || self.wallet(seat).resources.priests == 0
                {
                    return Err("illegal cult priest action");
                }
                let mut next = self.clone();
                next.rounds.wallet_mut(seat).resources.priests -= 1;
                next.bump_cult(seat, track, spaces)?;
                if spaces > 1 {
                    next.cult_priests[seat.index()][track as usize][usize::from(spaces - 2)] += 1;
                }
                next.complete_main_action();
                *self = next;
                Ok(())
            }
        }
    }

    pub fn terrain(&self) -> &BTreeMap<Hex, u8> {
        &self.terrain
    }

    pub fn structure(&self, at: Hex) -> Option<(Player, Building)> {
        self.structures.get(&at).map(|s| (s.owner, s.kind))
    }

    pub fn town_buildings(&self) -> &BTreeSet<Hex> {
        &self.town_buildings
    }
    pub fn town_tiles(&self) -> &BTreeMap<Hex, (Player, TownTile)> {
        &self.town_tiles
    }
    pub fn favors(&self, player: Player) -> [bool; 12] {
        self.favors[player.index()]
    }
    pub fn key_balance(&self, player: Player) -> i32 {
        self.keys[player.index()]
    }
    pub fn cult_positions(&self, player: Player) -> [u8; 4] {
        self.cults.positions(player)
    }
    pub fn leech_offer(&self) -> Option<crate::leech::Offer> {
        self.obligations.leech
    }

    pub fn bridges(&self) -> &[((Hex, Hex), Player)] {
        &self.bridges
    }
    pub fn used_power_mask(&self) -> u8 {
        self.used_power
    }
    pub fn used_special_mask(&self, seat: Player) -> u16 {
        self.used_special[seat.index()]
    }
    pub fn extra_actions(&self) -> u8 {
        self.extra_actions
    }
    pub fn cult_priest_counts(&self, seat: Player) -> [[u8; 2]; 4] {
        self.cult_priests[seat.index()]
    }

    fn cult_priest_slot_open(&self, track: crate::cult::Track, spaces: u8) -> bool {
        let cap = match spaces {
            1 => return true,
            2 => 3,
            3 => 1,
            _ => return false,
        };
        let used: u8 = Player::ALL
            .into_iter()
            .map(|p| self.cult_priests[p.index()][track as usize][usize::from(spaces - 2)])
            .sum();
        used < cap
    }

    fn owns_stronghold(&self, seat: Player) -> bool {
        self.structures
            .values()
            .any(|s| s.owner == seat && s.kind == Building::Stronghold)
    }

    fn bridge_edges(&self) -> Vec<(Hex, Hex)> {
        self.bridges.iter().map(|&(edge, _)| edge).collect()
    }

    fn priests_on_board(&self, seat: Player) -> u8 {
        self.cult_priests[seat.index()].iter().flatten().sum()
    }

    fn priest_capacity(&self, seat: Player) -> u32 {
        7u32.saturating_sub(
            self.wallet(seat).resources.priests + u32::from(self.priests_on_board(seat)),
        )
    }

    pub fn economic_choices(&self) -> Vec<EconomicAction> {
        use EconomicAction::*;
        if self.obligations.blocking() {
            return Vec::new();
        }
        let Some(owner) = self.rounds.owner() else {
            return Vec::new();
        };
        if let Phase::CultSpades { remaining, .. } = self.rounds.phase() {
            return (1..=remaining[owner.index()])
                .map(DiscardCultSpades)
                .collect();
        }
        let wallet = self.wallet(owner);
        let r = wallet.resources;
        let mut actions: Vec<_> = (1..=r.power.two / 2).map(Burn).collect();
        let domains = [
            (Conversion::PowerToCoins, r.power.three, 1),
            (Conversion::PowerToWorkers, r.power.three / 3, 1),
            (
                Conversion::PowerToPriests,
                (r.power.three / 5).min(self.priest_capacity(owner)),
                1,
            ),
            (Conversion::PriestsToWorkers, r.priests, 1),
            (Conversion::WorkersToCoins, r.workers, 1),
        ];
        for (kind, available, step) in domains.into_iter().chain(
            (self.factions[owner.index()] == Faction::Alchemists)
                .then_some([
                    (
                        Conversion::AlchemistPointsToCoins,
                        wallet.points.max(0) as u32,
                        1,
                    ),
                    (Conversion::AlchemistCoinsToPoints, r.coins, 2),
                ])
                .into_iter()
                .flatten(),
        ) {
            actions.extend(
                (step..=available)
                    .step_by(step as usize)
                    .map(|n| Convert(kind, n)),
            );
        }
        if self.after_main_action {
            actions.push(FinishTurn);
        } else {
            for track in [DevelopmentTrack::Shipping, DevelopmentTrack::Digging] {
                if let Some((cost, _)) = self.development[owner.index()].advance(track) {
                    let mut available = r;
                    if available.pay(cost).is_ok() {
                        actions.push(Advance(track));
                    }
                }
            }
            actions.extend(self.rounds.pass_choices().into_iter().map(Pass));
        }
        actions
    }

    fn income_context(&self) -> [IncomeContext; 2] {
        let mut counts = [[0; 5]; 2];
        for structure in self.structures.values() {
            counts[structure.owner.index()][structure.kind as usize] += 1;
        }
        Player::ALL.map(|seat| IncomeContext {
            buildings: Buildings::new(counts[seat.index()])
                .expect("structures respect piece supplies"),
            favors: self.favors(seat),
            priests_on_board: self.priests_on_board(seat),
            engineer_bridge_count: self
                .bridges
                .iter()
                .filter(|&&((a, b), _)| {
                    [a, b]
                        .iter()
                        .all(|h| self.structures.get(h).is_some_and(|s| s.owner == seat))
                })
                .count() as u8,
        })
    }

    pub fn apply_economic(
        &mut self,
        seat: Player,
        action: EconomicAction,
    ) -> Result<(), &'static str> {
        use EconomicAction::*;
        if self.obligations.blocking() || self.rounds.owner() != Some(seat) {
            return Err("not this seat's decision");
        }
        if let DiscardCultSpades(count) = action {
            return self
                .rounds
                .consume_reward_spades(seat, count, self.income_context());
        }
        if !matches!(self.rounds.phase(), Phase::Action { .. }) {
            return Err("not in an action window");
        }
        match action {
            Burn(amount) if amount > 0 => self.rounds.wallet_mut(seat).resources.power.burn(amount),
            Convert(kind, amount) => {
                let capacity = self.priest_capacity(seat);
                let wallet = self.rounds.wallet_mut(seat);
                wallet.resources.convert(
                    &mut wallet.points,
                    kind,
                    amount,
                    capacity,
                    self.factions[seat.index()] == Faction::Alchemists,
                )
            }
            Advance(track) if !self.after_main_action => {
                self.development[seat.index()].buy(track, self.rounds.wallet_mut(seat))?;
                self.complete_main_action();
                Ok(())
            }
            FinishTurn if self.after_main_action => {
                self.rounds.end_turn(seat)?;
                self.after_main_action = false;
                Ok(())
            }
            Pass(card) if !self.after_main_action => {
                let round = self.rounds.round();
                self.rounds
                    .pass(seat, card, self.cults, self.income_context())?;
                self.extra_actions = 0;
                if self.rounds.round() != round {
                    self.used_power = 0;
                    self.used_special = [0; 2];
                }
                Ok(())
            }
            _ => Err("action not available in this window"),
        }
    }

    pub fn scores(&self) -> Option<[Score; 2]> {
        if self.rounds.phase() != Phase::Finished {
            return None;
        }
        let mut buildings = [Vec::new(), Vec::new()];
        for (&hex, structure) in &self.structures {
            buildings[structure.owner.index()].push(hex);
        }
        let players = Player::ALL.map(|seat| {
            let w = self.wallet(seat);
            let faction = self.factions[seat.index()];
            PlayerScoreInput {
                buildings: &buildings[seat.index()],
                connection: match faction {
                    Faction::Dwarves => Connection::Dwarves,
                    Faction::Fakirs => Connection::Fakirs {
                        flight_range: 1 + u8::from(self.owns_stronghold(seat)),
                    },
                    _ => Connection::Shipping(self.level(seat, DevelopmentTrack::Shipping)),
                },
                cult: self.cults.positions(seat),
                vp: w.points,
                coins: w.resources.coins,
                workers: w.resources.workers,
                priests: w.resources.priests,
                bowl_two: w.resources.power.two,
                bowl_three: w.resources.power.three,
                alchemist: faction == Faction::Alchemists,
            }
        });
        Some(score(
            &Board {
                river: &self.river,
                bridges: &self.bridge_edges(),
            },
            players,
        ))
    }
}
