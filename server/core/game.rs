//! Base-faction game state and authoritative transitions.

mod construction;
mod decision;
pub use decision::Decision;
mod encode;
mod expansion_scoring;
mod identity;
mod power_moves;
mod rewards;
mod specials;
#[cfg(test)]
mod variant_tests;
mod variants;
pub use variants::VariantAction;

pub use power_moves::{PowerKind, PowerMove, SpadeTarget};
pub use rewards::{RewardAction, TownTile};
pub use specials::{CultSource, SpecialMove};

use crate::board::{Board, Hex};
use crate::cult::Cults;
use crate::economy::{Building, Buildings, Development, DevelopmentTrack};
use crate::resources::{Conversion, Wallet};
use crate::rounds::{IncomeContext, Phase, Rounds, Schedule};
use crate::scoring::{score_with_rules, Connection, PlayerScoreInput, Score};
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

    #[test]
    fn cultists_wait_for_every_neighbor_and_gain_only_one_bonus() {
        use crate::leech::Response::{AcceptMaximum, Decline};
        let draw = SetupDraw::sample(17);
        let mut setup = Setup::multiplayer(
            [Faction::Cultists, Faction::Witches, Faction::Dwarves],
            [20; 3],
            &[0, 1, 2, 3, 4, 5],
        )
        .unwrap();
        while let Some(owner) = setup.owner() {
            setup.apply(owner, setup.legal_actions()[0]).unwrap();
        }
        let mut start = Game::from_setup(&setup, draw.scoring).unwrap();
        start.structures.clear();
        for (owner, at) in [(1, Hex(1, 0)), (2, Hex(0, 1)), (1, Hex(-1, 1))] {
            start.structures.insert(
                at,
                Structure {
                    owner,
                    kind: Building::Dwelling,
                },
            );
        }
        for seat in 0..3 {
            start.rounds.wallet_mut(seat).resources.power = crate::power::Power {
                one: 6,
                two: 6,
                three: 0,
            };
        }
        start.construct(0, Hex(0, 0), Building::Dwelling).unwrap();
        for first in [AcceptMaximum, Decline] {
            for second in [AcceptMaximum, Decline] {
                let mut g = start.clone();
                for (seat, amount, response) in [(1, 2, first), (2, 1, second)] {
                    assert_eq!(g.decision_owner(), Some(seat));
                    assert_eq!(g.leech_offer().unwrap().amount(), amount);
                    assert_eq!(g.wallet(0).resources.power.one, 6);
                    g.apply(seat, Action::Reward(RewardAction::Leech(response)))
                        .unwrap();
                }
                assert!(g.leech_offer().is_none());
                assert_eq!(g.decision_owner(), Some(0));
                if first == Decline && second == Decline {
                    assert_eq!(g.wallet(0).resources.power.one, 5);
                    assert!(!g
                        .reward_choices()
                        .contains(&RewardAction::Cultists(Track::Fire)));
                } else {
                    assert_eq!(g.wallet(0).resources.power.one, 6);
                    g.apply(0, Action::Reward(RewardAction::Cultists(Track::Fire)))
                        .unwrap();
                    assert!(!g
                        .reward_choices()
                        .contains(&RewardAction::Cultists(Track::Fire)));
                }
            }
        }
    }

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
    fn competitive_town_supply_is_independent_of_shipping_card_draw() {
        use crate::position::{Move, NativePosition, Stage};
        use crate::{rounds::SetupProfile, Position};
        let mut base_key = None;
        for profile in [SetupProfile::Base, SetupProfile::Competitive] {
            let mut draw = SetupDraw::sample(17);
            draw.profile = profile;
            let mut p = NativePosition::new([Faction::Mermaids, Faction::Giants], draw).unwrap();
            let key = p.key();
            while matches!(p.stage(), Stage::Setup(_)) {
                p.apply(&p.legal_actions()[0]).unwrap();
            }
            let Stage::Play(g) = p.stage() else {
                unreachable!()
            };
            let mut g = g.clone();
            let mut anchors = g
                .structures
                .iter()
                .filter(|(_, b)| b.owner == Player::First)
                .map(|(&h, _)| h);
            let at = anchors.next().unwrap();
            let next = anchors.next().unwrap();
            g.initial_town(at);
            let tiles = |g: &Game| {
                g.reward_choices()
                    .into_iter()
                    .filter_map(|a| match a {
                        RewardAction::Town { tile, .. } => Some(tile),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            if profile == SetupProfile::Base {
                base_key = Some((key, p.key()));
                assert_eq!(tiles(&g), TownTile::ALL);
                continue;
            }
            let (setup, play) = base_key.unwrap();
            assert_ne!(key, setup);
            assert_ne!(p.key(), play);
            assert_eq!(tiles(&g), TownTile::PLAYABLE);
            for (i, tile) in [TownTile::Shipping, TownTile::Points, TownTile::DoubleCult]
                .into_iter()
                .enumerate()
            {
                let reward = Action::Reward(RewardAction::Town { at, tile });
                let action = Move::Play(reward);
                assert_eq!(Move::from_bytes(action.bytes()), Some(action));
                let mut taken = g.clone();
                taken.apply(Player::First, reward).unwrap();
                taken.initial_town(next);
                assert_eq!(tiles(&taken).contains(&tile), tile == TownTile::Shipping);
                let mut global = [0.; crate::features::GLOBALS];
                let mut board = vec![0.; crate::features::PLANES * crate::features::CELLS];
                taken.fill_features(Player::Second, &mut board, &mut global);
                assert_eq!(global[176 + 74 + i], 0.5);
                if tile == TownTile::Shipping {
                    taken.town_tiles.insert(next, (Player::Second, tile));
                    assert!(!tiles(&taken).contains(&tile));
                }
            }
        }
    }

    #[test]
    fn sanctuary_town_and_favor_can_spend_the_key_in_either_order() {
        let mut g = prepared(Faction::Witches, Faction::Giants);
        let p = Player::First;
        g.structures.clear();
        g.cults = Cults::new([[7, 0, 9, 0], [0; 4]]).unwrap();
        for x in [0, 2] {
            g.construct(p, Hex(x, 0), Building::TradingHouse).unwrap();
        }
        g.construct(p, Hex(1, 0), Building::Sanctuary).unwrap();
        let town = RewardAction::Town {
            at: g.pending_towns()[0],
            tile: TownTile::Cult,
        };
        let favor = RewardAction::Favor(0);
        for (first, second, expected) in
            [(town, favor, [9, 1, 10, 1]), (favor, town, [10, 1, 9, 1])]
        {
            let mut test = g.clone();
            test.apply_reward(p, first).unwrap();
            test.apply_reward(p, second).unwrap();
            assert_eq!(test.cult_positions(p), expected);
            assert!(test.pending_towns().is_empty());
            assert_eq!(test.pending_favors(), 0);
        }
    }

    #[test]
    fn chaos_magicians_cannot_be_forced_to_take_unavailable_favors() {
        let mut g = prepared(Faction::ChaosMagicians, Faction::Witches);
        let p = Player::First;
        g.structures.clear();
        g.favors[1][..4].fill(true);
        g.favors[0][4..11].fill(true);
        g.construct(p, Hex(0, 0), Building::Temple).unwrap();
        assert_eq!(g.pending_favors(), 1);
        assert_eq!(g.reward_choices(), vec![RewardAction::Favor(11)]);
        g.apply_reward(p, RewardAction::Favor(11)).unwrap();
        g.construct(p, Hex(0, 0), Building::Sanctuary).unwrap();
        assert_eq!(g.pending_favors(), 0);
        assert!(!g.choices().is_empty());
    }

    #[test]
    fn fourth_player_cannot_take_a_fourth_copy_of_a_favor() {
        use Faction::*;
        let mut setup = Setup::multiplayer(
            [Witches, Dwarves, Fakirs, Mermaids],
            [20; 4],
            &[0, 1, 2, 3, 4, 5, 6],
        )
        .unwrap();
        while let Some(owner) = setup.owner() {
            setup.apply(owner, setup.legal_actions()[0]).unwrap();
        }
        let mut g = Game::from_setup(&setup, SetupDraw::sample(17).scoring).unwrap();
        for i in 1..4 {
            g.favors[i][4] = true;
        }
        g.structures.clear();
        g.construct(0, Hex(0, 0), Building::Temple).unwrap();
        assert_eq!(g.favor_stock(4), 0);
        assert!(!g.reward_choices().contains(&RewardAction::Favor(4)));
        assert!(g.apply_reward(0, RewardAction::Favor(4)).is_err());
        g.apply_reward(0, RewardAction::Favor(5)).unwrap();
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
        assert_eq!(g.decision(), Decision::Leech(second));
        assert!(!g.choices().contains(&favor));
        assert!(g.apply(first, favor).is_err());
        assert!(g.apply(first, finish).is_err());
        g.apply(
            second,
            Action::Reward(RewardAction::Leech(Response::Decline)),
        )
        .unwrap();
        assert_eq!(g.decision(), Decision::Reward(first));
        assert!(g.choices().contains(&favor));
        assert!(g.apply(first, finish).is_err());
        g.apply(first, favor).unwrap();
        assert_eq!(g.decision(), Decision::FreeActions(first));
        g.apply(first, finish).unwrap();
        assert_eq!(g.decision(), Decision::Main(second));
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
    fn mermaid_anchor_filter_matches_flood_fill() {
        let mut g = prepared(Faction::Mermaids, Faction::Witches);
        let p = Player::First;
        let center = Hex(0, 0);
        g.river = std::sync::Arc::new(HashSet::from([center]));
        let sites: Vec<_> = center
            .neighbors()
            .chain(center.neighbors().map(|Hex(q, r)| Hex(q * 2, r * 2)))
            .collect();
        for bridge in [false, true] {
            if bridge {
                g.bridges.push(((sites[0], sites[3]), p));
            }
            for mask in 0..(1 << sites.len()) {
                g.structures.clear();
                for (i, &h) in sites.iter().enumerate() {
                    if mask & (1 << i) != 0 {
                        g.structures.insert(
                            h,
                            Structure {
                                owner: p,
                                kind: Building::Stronghold,
                            },
                        );
                    }
                }
                g.town_buildings.clear();
                g.check_delayed_towns(p);
                if let Some(&claimed) = g.structures.keys().next() {
                    g.town_buildings.insert(claimed);
                    g.check_delayed_towns(p);
                }
            }
        }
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
            std::sync::Arc::make_mut(&mut g.river).remove(&h);
            std::sync::Arc::make_mut(&mut g.terrain).insert(h, Faction::Mermaids.home());
            g.structures.insert(h, Structure { owner: p, kind });
        }
        let anchors = [Hex(3, 2), Hex(2, 3)];
        for h in anchors {
            std::sync::Arc::make_mut(&mut g.river).insert(h);
            std::sync::Arc::make_mut(&mut g.terrain).insert(h, 7);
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
    PowerWithCoins(PowerMove),
    Special(SpecialMove),
    Variant(VariantAction),
    Priest {
        track: crate::cult::Track,
        spaces: u8,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Structure<P> {
    owner: P,
    kind: Building,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Game<P = Player, const N: usize = 2> {
    seats: [P; N],
    terrain: std::sync::Arc<BTreeMap<Hex, u8>>,
    river: std::sync::Arc<HashSet<Hex>>,
    structures: BTreeMap<Hex, Structure<P>>,
    bridges: Vec<((Hex, Hex), P)>,
    rounds: Rounds<P, N>,
    cults: Cults<N>,
    factions: [Faction; N],
    board_tokens: BTreeSet<Hex>,
    promo_towns: bool,
    final_tile: Option<expansion_scoring::FinalTile>,
    variants: [variants::VariantState; N],
    starting: [Option<u8>; N],
    development: [Development; N],
    favors: [[bool; 12]; N],
    keys: [i32; N],
    town_tiles: BTreeMap<Hex, (P, TownTile)>,
    town_buildings: BTreeSet<Hex>,
    obligations: Obligations<P>,
    cult_priests: [[[u8; 2]; 4]; N],
    used_power: u8,
    used_special: [u16; N],
    extra_actions: u8,
    after_main_action: bool,
}

impl<P: crate::Seat, const N: usize> Game<P, N> {
    pub fn from_setup(setup: &Setup<P, N>, schedule: Schedule) -> Result<Self, &'static str> {
        Self::with_policy(setup, schedule, crate::rounds::TurnOrder::PassOrder)
    }
    pub fn with_policy(
        setup: &Setup<P, N>,
        schedule: Schedule,
        policy: crate::rounds::TurnOrder,
    ) -> Result<Self, &'static str> {
        let factions = setup.factions();
        let mut game = Self {
            seats: setup.seats(),
            terrain: std::sync::Arc::new(setup.terrain().clone()),
            river: std::sync::Arc::new(
                setup
                    .terrain()
                    .iter()
                    .filter_map(|(&h, &t)| (t == 7).then_some(h))
                    .collect(),
            ),
            structures: setup
                .buildings()
                .iter()
                .map(|(&hex, &owner)| {
                    (
                        hex,
                        Structure {
                            owner,
                            kind: if factions[owner.index()] == Faction::Atlanteans {
                                Building::Stronghold
                            } else {
                                Building::Dwelling
                            },
                        },
                    )
                })
                .collect(),
            bridges: Vec::new(),
            rounds: Rounds::with_policy(setup, schedule, policy)?,
            cults: Cults::new(factions.map(|f| f.starting_player().cult))?,
            factions,
            board_tokens: BTreeSet::new(),
            promo_towns: false,
            final_tile: None,
            variants: [variants::VariantState::default(); N],
            starting: setup.seats().map(|p| setup.starting_terrain(p)),
            development: factions.map(Development::new),
            favors: [[false; 12]; N],
            keys: [0; N],
            town_tiles: BTreeMap::new(),
            town_buildings: BTreeSet::new(),
            obligations: Obligations::default(),
            cult_priests: [[[0; 2]; 4]; N],
            used_power: 0,
            used_special: [0; N],
            extra_actions: 0,
            after_main_action: false,
        };
        game.init_variants()?;
        #[cfg(any(test, debug_assertions))]
        game.assert_invariants();
        Ok(game)
    }

    pub fn enable_promo_towns(&mut self, enabled: bool) {
        self.promo_towns = enabled;
    }
    pub fn starting_terrain(&self, seat: P) -> Option<u8> {
        self.starting[seat.index()]
    }
    pub fn faction(&self, seat: P) -> Faction {
        self.factions[seat.index()]
    }
    pub fn home(&self, seat: P) -> u8 {
        let f = self.factions[seat.index()];
        if f.color() == 10 {
            self.starting_terrain(seat).unwrap_or(f.home())
        } else {
            f.home()
        }
    }

    pub fn rounds(&self) -> &Rounds<P, N> {
        &self.rounds
    }
    pub fn wallet(&self, player: P) -> Wallet {
        self.rounds.wallet(player)
    }
    pub fn level(&self, player: P, track: DevelopmentTrack) -> u8 {
        self.development[player.index()].level(track)
    }
    pub fn main_action_taken(&self) -> bool {
        self.after_main_action
    }

    pub fn after_main_action(&self) -> bool {
        matches!(self.decision(), Decision::FreeActions(_))
    }

    fn complete_main_action(&mut self) {
        self.extra_actions = self.extra_actions.saturating_sub(1);
        self.after_main_action = self.extra_actions == 0;
    }

    pub fn choices(&self) -> Vec<Action> {
        if self.pending_variant() {
            return self
                .variant_choices()
                .into_iter()
                .map(Action::Variant)
                .collect();
        }
        let mut actions: Vec<_> = self
            .economic_choices()
            .into_iter()
            .map(Action::Economic)
            .chain(
                self.construction_choices()
                    .into_iter()
                    .map(Action::Construction),
            )
            .collect();
        self.other_choices(|a, _| actions.push(a));
        actions
    }

    fn other_choices(&self, mut emit: impl FnMut(Action, crate::resources::Cost)) {
        use crate::resources::Cost;
        for a in self.reward_choices() {
            emit(Action::Reward(a), Cost::default());
        }
        if let Some(seat) = self.construction_owner() {
            self.power_choices(seat, |a, cost| emit(Action::Power(a), cost));
            self.special_choices(seat, |a, cost| emit(Action::Special(a), cost));
            if self.wallet(seat).resources.priests > 0 {
                for track in crate::cult::TRACKS {
                    for spaces in 1..=3 {
                        if self.cult_priest_slot_open(track, spaces) {
                            emit(
                                Action::Priest { track, spaces },
                                Cost {
                                    priests: 1,
                                    ..Cost::default()
                                },
                            );
                        }
                    }
                }
            }
        }
        for a in self.variant_choices() {
            emit(Action::Variant(a), Cost::default());
        }
    }

    /// Base-game decisions, including purchases that might be funded by
    /// conversions. Credit is only for enumeration; callers must cover the
    /// quoted cost with real resources before playing the action.
    pub fn purchase_choices(&self) -> Vec<(Action, crate::resources::Cost)> {
        use crate::resources::Cost;
        let Some(seat) = self.construction_owner() else {
            return Vec::new();
        };
        let faction = self.faction(seat);
        if !Faction::ALL.contains(&faction) {
            return Vec::new();
        }
        let r = self.wallet(seat).resources;
        let power = r.power.three + r.power.two / 2;
        let mut funded = self.clone();
        let budget = &mut funded.rounds.wallet_mut(seat).resources;
        budget.coins += if faction == Faction::Alchemists {
            self.wallet(seat).points.max(0) as u32
        } else {
            0
        } + r.workers
            + r.priests
            + power;
        budget.workers += r.priests + power / 3;
        budget.priests += self.priest_capacity(seat).min(power / 5);
        let reachable = funded.construction_reach(seat);
        let mut purchases = Vec::new();
        if funded.pending_variant() {
            purchases.extend(
                funded
                    .variant_choices()
                    .into_iter()
                    .map(|a| (Action::Variant(a), Cost::default())),
            );
        } else {
            for action in funded.economic_options(false) {
                let cost = match action {
                    EconomicAction::Burn(_) | EconomicAction::Convert(..) => continue,
                    EconomicAction::Advance(track) => {
                        funded.development[seat.index()].advance(track).unwrap().0
                    }
                    _ => Cost::default(),
                };
                purchases.push((Action::Economic(action), cost));
            }
            funded.construction_options(seat, &reachable, |action, cost| {
                purchases.push((Action::Construction(action), cost));
            });
            funded.other_choices(|action, cost| {
                // Hypothetical priests must not consume real priest slots.
                if action == Action::Power(PowerMove::Gain(PowerKind::Priest)) {
                    return;
                }
                if action == Action::Power(PowerMove::Block(PowerKind::Priest))
                    && self.priest_capacity(seat) > 0
                {
                    purchases.push((
                        Action::Power(PowerMove::Gain(PowerKind::Priest)),
                        Cost::default(),
                    ));
                }
                purchases.push((action, cost));
            });
        }
        purchases
    }

    pub fn apply(&mut self, seat: P, action: Action) -> Result<(), &'static str> {
        if self.decision_owner() != Some(seat) {
            return Err("wrong decision owner");
        }
        if self.pending_variant() && !matches!(action, Action::Variant(_)) {
            return Err("resolve pending faction decision");
        }
        let treasurer = self
            .seats
            .into_iter()
            .find(|p| self.factions[p.index()] == Faction::Treasurers)
            .map(|p| (p, self.wallet(p).resources));
        let phase = self.rounds.phase();
        let round = self.rounds.round();
        let river = self
            .seats
            .into_iter()
            .find(|p| self.factions[p.index()] == Faction::Riverwalkers);
        let prior = river
            .map(|p| self.wallet(p).resources.priests)
            .unwrap_or_default();
        match action {
            Action::Economic(action) => self.apply_economic(seat, action),
            Action::Construction(action) => self.apply_construction(seat, action),
            Action::Reward(action) => self.apply_reward(seat, action),
            Action::Power(action) => self.apply_power(seat, action, false),
            Action::PowerWithCoins(action) => self.apply_power(seat, action, true),
            Action::Variant(action) => self.apply_variant(seat, action),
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
                if spaces > 1 {
                    next.rounds.sent_priest(seat);
                }
                let extra =
                    next.factions[seat.index()] == Faction::Acolytes && next.owns_stronghold(seat);
                next.bump_cult(seat, track, spaces + u8::from(extra))?;
                if spaces > 1 {
                    next.cult_priests[seat.index()][track as usize][usize::from(spaces - 2)] += 1;
                }
                next.complete_main_action();
                *self = next;
                Ok(())
            }
        }?;
        if matches!(
            action,
            Action::Construction(_)
                | Action::Power(PowerMove::Bridge { .. } | PowerMove::Spades { .. })
                | Action::PowerWithCoins(PowerMove::Bridge { .. } | PowerMove::Spades { .. })
                | Action::Special(_)
        ) {
            self.grow_atlantean_town(seat)?;
        }
        if let Some((p, before)) = treasurer {
            let income = matches!(self.rounds.phase(), Phase::Action { .. })
                && (round != self.rounds.round() || matches!(phase, Phase::CultSpades { .. }));
            if income || self.owns_stronghold(p) {
                self.queue_deposit(p, before, income)?;
            }
        }
        if let Some(p) = river {
            if !matches!(
                action,
                Action::Variant(VariantAction {
                    kind: "takePriest",
                    ..
                })
            ) {
                let r = &mut self.rounds.wallet_mut(p).resources;
                let gain = r.priests.saturating_sub(prior);
                r.priests -= gain;
                self.variants[p.index()].priests += gain as u8;
            }
        }
        #[cfg(any(test, debug_assertions))]
        self.assert_invariants();
        Ok(())
    }

    pub fn terrain(&self) -> &BTreeMap<Hex, u8> {
        &self.terrain
    }

    pub fn structure(&self, at: Hex) -> Option<(P, Building)> {
        self.structures.get(&at).map(|s| (s.owner, s.kind))
    }

    pub fn town_buildings(&self) -> &BTreeSet<Hex> {
        &self.town_buildings
    }
    pub fn town_tiles(&self) -> &BTreeMap<Hex, (P, TownTile)> {
        &self.town_tiles
    }
    pub fn favors(&self, player: P) -> [bool; 12] {
        self.favors[player.index()]
    }
    pub fn key_balance(&self, player: P) -> i32 {
        self.keys[player.index()]
    }
    pub fn cult_positions(&self, player: P) -> [u8; 4] {
        self.cults.positions(player)
    }
    pub fn leech_offer(&self) -> Option<crate::leech::Offer<P>> {
        self.obligations.leech
    }

    pub fn bridges(&self) -> &[((Hex, Hex), P)] {
        &self.bridges
    }
    pub fn used_power_mask(&self) -> u8 {
        self.used_power
    }
    pub fn used_special_mask(&self, seat: P) -> u16 {
        self.used_special[seat.index()]
    }
    pub fn extra_actions(&self) -> u8 {
        self.extra_actions
    }
    pub fn cult_priest_counts(&self, seat: P) -> [[u8; 2]; 4] {
        self.cult_priests[seat.index()]
    }

    fn cult_priest_slot_open(&self, track: crate::cult::Track, spaces: u8) -> bool {
        let cap = match spaces {
            1 => return true,
            2 => 3,
            3 => 1,
            _ => return false,
        };
        let used: u8 = self
            .seats
            .into_iter()
            .map(|p| self.cult_priests[p.index()][track as usize][usize::from(spaces - 2)])
            .sum();
        used < cap
    }

    pub fn owns_stronghold(&self, seat: P) -> bool {
        self.structures
            .values()
            .any(|s| s.owner == seat && s.kind == Building::Stronghold)
    }

    fn bridge_edges(&self) -> Vec<(Hex, Hex)> {
        self.bridges.iter().map(|&(edge, _)| edge).collect()
    }

    fn priests_on_board(&self, seat: P) -> u8 {
        self.cult_priests[seat.index()].iter().flatten().sum()
    }

    pub fn priest_capacity(&self, seat: P) -> u32 {
        7u32.saturating_sub(
            self.wallet(seat).resources.priests
                + u32::from(self.priests_on_board(seat))
                + self.treasury(seat)[2],
        )
    }

    pub fn economic_choices(&self) -> Vec<EconomicAction> {
        self.economic_options(true)
    }

    fn economic_options(&self, include_payments: bool) -> Vec<EconomicAction> {
        if self.pending_variant() {
            return Vec::new();
        }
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
        let mut actions = Vec::new();
        if include_payments {
            actions.extend(
                (1..=r.power.two
                    / if self.factions[owner.index()] == Faction::ChildrenOfTheWyrm {
                        3
                    } else {
                        2
                    })
                    .map(Burn),
            );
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

    /// Gross resources due before the next action round and the cult portion of that total.
    pub fn next_round_income(
        &self,
        seat: P,
    ) -> Option<(crate::economy::Income, crate::rounds::CultReward)> {
        self.rounds.next_income(
            seat,
            self.cult_positions(seat),
            self.income_context()[seat.index()],
        )
    }

    /// Income phase only, using the held cards (also used by automatic actions).
    pub fn income_preview(&self, seat: P) -> crate::economy::Income {
        self.rounds
            .income(seat, self.income_context()[seat.index()])
    }
    fn income_context(&self) -> [IncomeContext; N] {
        let mut counts = [[0; 5]; N];
        for structure in self.structures.values() {
            counts[structure.owner.index()][structure.kind as usize] += 1;
        }
        self.seats.map(|seat| IncomeContext {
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

    pub fn apply_replay_conversion(
        &mut self,
        seat: P,
        kind: Conversion,
        amount: u32,
    ) -> Result<(), &'static str> {
        let capacity = self.priest_capacity(seat);
        let enlightened =
            self.factions[seat.index()] == Faction::TheEnlightened && self.owns_stronghold(seat);
        let wallet = self.rounds.wallet_mut(seat);
        wallet.resources.convert(
            &mut wallet.points,
            kind,
            amount,
            capacity,
            self.factions[seat.index()] == Faction::Alchemists,
        )?;
        let r = &mut wallet.resources;
        if enlightened {
            match kind {
                Conversion::PowerToCoins => r.coins += amount,
                Conversion::PowerToWorkers => r.workers += amount,
                Conversion::PowerToPriests => {
                    r.priests += amount.min(capacity.saturating_sub(amount))
                }
                _ => (),
            }
        }
        if self.factions[seat.index()] == Faction::DynionGeifr
            && kind == Conversion::PriestsToWorkers
        {
            r.coins += 2 * amount;
            r.workers += amount;
        }
        Ok(())
    }
    pub fn apply_economic(&mut self, seat: P, action: EconomicAction) -> Result<(), &'static str> {
        use EconomicAction::*;
        if self.pending_variant()
            || self.obligations.blocking()
            || self.rounds.owner() != Some(seat)
        {
            return Err("not this seat's decision");
        }
        if let DiscardCultSpades(count) = action {
            if self.converts_spades(seat) {
                let mut next = self.clone();
                next.convert_spades(seat, count, false)?;
                next.rounds
                    .consume_reward_spades(seat, count, next.income_context())?;
                *self = next;
                return Ok(());
            }
            return self
                .rounds
                .consume_reward_spades(seat, count, self.income_context());
        }
        if !matches!(self.rounds.phase(), Phase::Action { .. }) {
            return Err("not in an action window");
        }
        match action {
            Burn(amount) if amount > 0 => self.burn_power(seat, amount),
            Convert(kind, amount) => self.apply_replay_conversion(seat, kind, amount),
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
                if let Some(first) = card {
                    if self.factions[seat.index()] == Faction::Archivists
                        && self.owns_stronghold(seat)
                        && self.rounds.second_choice.is_none()
                    {
                        if !self.rounds.pass_choices().contains(&card) {
                            return Err("invalid pass choice");
                        }
                        self.variants[seat.index()].first = Some(first);
                        return Ok(());
                    }
                }
                let round = self.rounds.round();
                let bonus = self.pass_bonus(seat);
                self.rounds
                    .pass(seat, card, self.cults, self.income_context())?;
                self.add_points(seat, bonus)?;
                if self.factions[seat.index()] == Faction::SnowShamans {
                    self.development[seat.index()].snow_pass(self.variants[seat.index()].shipping);
                    self.variants[seat.index()].shipping = false;
                }
                self.extra_actions = 0;
                if self.rounds.round() != round {
                    self.used_power = 0;
                    self.used_special = [0; N];
                }
                Ok(())
            }
            _ => Err("action not available in this window"),
        }
    }

    pub fn scores(&self) -> Option<[Score; N]> {
        (self.rounds.phase() == Phase::Finished).then(|| self.board_scores())
    }

    /// Current board awards and uncollected pass points, kept separate.
    /// This does not apply pending choices or imply that passing is legal.
    pub fn scoring_snapshot(&self) -> ([Score; N], [i32; N]) {
        let context = self.income_context();
        let unpaid = self.seats.map(|seat| {
            if !matches!(self.rounds.phase(), Phase::CultSpades { .. })
                && self.rounds.passed().contains(&seat)
            {
                0
            } else {
                self.rounds.pass_points(seat, context[seat.index()]) + self.pass_bonus(seat)
            }
        });
        (self.board_scores(), unpaid)
    }

    fn board_scores(&self) -> [Score; N] {
        let mut buildings: [Vec<_>; N] = std::array::from_fn(|_| Vec::new());
        for (&hex, structure) in &self.structures {
            buildings[structure.owner.index()].push(hex);
        }
        let players = self.seats.map(|seat| {
            let w = self.wallet(seat);
            let faction = self.factions[seat.index()];
            PlayerScoreInput {
                buildings: &buildings[seat.index()],
                connection: match faction {
                    Faction::Dwarves => Connection::Dwarves,
                    Faction::Fakirs => Connection::Fakirs {
                        flight_range: 1
                            + u8::from(self.owns_stronghold(seat))
                            + self.flight_bonus(seat),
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
        let board = Board {
            river: &self.river,
            bridges: &self.bridge_edges(),
        };
        let mut scores = score_with_rules(
            &board,
            players,
            self.factions.map(|f| f == Faction::ChildrenOfTheWyrm),
            |i, a, b| self.direct_for(self.seats[i], a, b),
        );
        self.score_expansion(&board, &players, &mut scores);
        scores
    }
}
