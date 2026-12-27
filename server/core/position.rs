use crate::board::Hex;
use crate::cult::TRACKS;
use crate::economy::{Building, DevelopmentTrack};
use crate::game::{
    Action, ConstructionAction, CultSource, EconomicAction, Game, PowerKind, PowerMove,
    RewardAction, SpadeTarget, SpecialMove, TownTile,
};
use crate::leech::Response;
use crate::resources::Conversion;
use crate::rounds::{Schedule, SetupDraw, SetupProfile};
use crate::setup::{self, Faction, Setup};
use crate::{Outcome, Player, Position};
use std::sync::OnceLock;

pub const NATIVE_STATE_VERSION: u8 = 1;
pub const NATIVE_ACTION_VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Move {
    Setup(setup::Action),
    Play(Action),
}

impl Move {
    /// Canonical versioned little-endian record. Zero padding is required,
    /// so a replay cannot provide multiple encodings for one action.
    pub fn bytes(self) -> [u8; 16] {
        use ConstructionAction::*;
        use EconomicAction::*;
        use RewardAction::*;
        let mut out = [0; 16];
        out[0] = NATIVE_ACTION_VERSION;
        let (tag, a, b, c) = match self {
            Self::Setup(setup::Action::Dwelling(h)) => {
                write_hex(&mut out, 5, h);
                (0, 0, 0, 0)
            }
            Self::Setup(setup::Action::BonusCard(id)) => (1, id, 0, 0),
            Self::Play(Action::Economic(action)) => match action {
                Burn(n) => {
                    out[5..9].copy_from_slice(&n.to_le_bytes());
                    (2, 0, 0, 0)
                }
                Convert(kind, n) => {
                    out[5..9].copy_from_slice(&n.to_le_bytes());
                    (3, kind as u8, 0, 0)
                }
                Advance(track) => (4, track as u8, 0, 0),
                FinishTurn => (5, 0, 0, 0),
                Pass(id) => (6, id.unwrap_or(255), 0, 0),
                DiscardCultSpades(n) => (7, n, 0, 0),
            },
            Self::Play(Action::Construction(action)) => match action {
                Transform {
                    at,
                    terrain,
                    steps,
                    build,
                    skip,
                } => {
                    write_hex(&mut out, 5, at);
                    (8, terrain, steps, u8::from(build) | (u8::from(skip) << 1))
                }
                Upgrade { at, building } => {
                    write_hex(&mut out, 5, at);
                    (9, building as u8, 0, 0)
                }
            },
            Self::Play(Action::Reward(action)) => match action {
                Leech(response) => (10, u8::from(response == Response::AcceptMaximum), 0, 0),
                Favor(tile) => (11, tile, 0, 0),
                Ordination(n) => (12, n, 0, 0),
                Cultists(track) => (13, track as u8, 0, 0),
                Town { at, tile } => {
                    write_hex(&mut out, 5, at);
                    (14, tile as u8, 0, 0)
                }
                TownCultTop(mask) => (15, mask, 0, 0),
                HalflingSpade { at, terrain } => {
                    write_hex(&mut out, 5, at);
                    (16, terrain, 0, 0)
                }
                HalflingDwelling(h) => {
                    write_hex(&mut out, 5, h);
                    (17, 0, 0, 0)
                }
                HalflingSkip => (18, 0, 0, 0),
                CultSpade { at, terrain } => {
                    write_hex(&mut out, 5, at);
                    (19, terrain, 0, 0)
                }
            },
            Self::Play(Action::Variant(_) | Action::PowerWithCoins(_)) => {
                unreachable!("variant outside neural profile")
            }
            Self::Play(Action::Priest { track, spaces }) => (20, track as u8, spaces, 0),
            Self::Play(Action::Power(action)) => match action {
                PowerMove::Block(kind) => (21, kind as u8, 0, 0),
                PowerMove::Gain(kind) => (22, kind as u8, 0, 0),
                PowerMove::Bridge { a, b, workers } => {
                    write_hex(&mut out, 5, a);
                    write_hex(&mut out, 9, b);
                    (23, u8::from(workers), 0, 0)
                }
                PowerMove::Spades {
                    double,
                    first,
                    second,
                    build,
                } => {
                    let mut flags = u8::from(build);
                    for (i, target) in [first, second].into_iter().enumerate() {
                        if let Some(t) = target {
                            write_hex(&mut out, 5 + 4 * i, t.at);
                            out[13 + i] = t.terrain;
                            flags |= 1 << (i + 1);
                            flags |= u8::from(t.skip) << (i + 3);
                        }
                    }
                    (24, u8::from(double), flags, 0)
                }
            },
            Self::Play(Action::Special(action)) => {
                let kind = action.kind();
                let b = match action {
                    SpecialMove::Cult { track, .. } => track as u8,
                    SpecialMove::WitchesRide(h) | SpecialMove::SwarmlingsUpgrade(h) => {
                        write_hex(&mut out, 5, h);
                        0
                    }
                    SpecialMove::ChaosDoubleTurn => 0,
                    SpecialMove::GiantsTransform { at, build }
                    | SpecialMove::Sandstorm { at, build } => {
                        write_hex(&mut out, 5, at);
                        u8::from(build)
                    }
                    SpecialMove::BonusSpade { first, build } => {
                        write_hex(&mut out, 5, first.at);
                        out[13] = first.terrain;
                        u8::from(build) | (u8::from(first.skip) << 1)
                    }
                };
                (25, kind, b, 0)
            }
        };
        out[1..5].copy_from_slice(&[tag, a, b, c]);
        out
    }

    pub fn from_bytes(out: [u8; 16]) -> Option<Self> {
        use ConstructionAction::*;
        use EconomicAction::*;
        use RewardAction::*;
        let [version, tag, a, b, c, ..] = out;
        if version != NATIVE_ACTION_VERSION {
            return None;
        }
        let h = |i| read_hex(&out, i);
        let track = |i: u8| TRACKS.get(i as usize).copied();
        let building = |i: u8| Building::ALL.get(i as usize).copied();
        let power = |i: u8| {
            [
                PowerKind::Bridge,
                PowerKind::Priest,
                PowerKind::Workers,
                PowerKind::Coins,
                PowerKind::OneSpade,
                PowerKind::TwoSpades,
            ]
            .get(i as usize)
            .copied()
        };
        let amount = || u32::from_le_bytes(out[5..9].try_into().unwrap());
        let econ = |a| Self::Play(Action::Economic(a));
        let construction = |a| Self::Play(Action::Construction(a));
        let reward = |a| Self::Play(Action::Reward(a));
        let energy = |a| Self::Play(Action::Power(a));
        let special = |a| Self::Play(Action::Special(a));
        let m = match tag {
            0 => Self::Setup(setup::Action::Dwelling(h(5))),
            1 if a < 10 => Self::Setup(setup::Action::BonusCard(a)),
            2 => econ(Burn(amount())),
            3 => econ(Convert(
                [
                    Conversion::PowerToCoins,
                    Conversion::PowerToWorkers,
                    Conversion::PowerToPriests,
                    Conversion::PriestsToWorkers,
                    Conversion::WorkersToCoins,
                    Conversion::AlchemistPointsToCoins,
                    Conversion::AlchemistCoinsToPoints,
                ]
                .get(a as usize)
                .copied()?,
                amount(),
            )),
            4 => econ(Advance(
                [DevelopmentTrack::Shipping, DevelopmentTrack::Digging]
                    .get(a as usize)
                    .copied()?,
            )),
            5 => econ(FinishTurn),
            6 if a < 10 || a == 255 => econ(Pass((a < 10).then_some(a))),
            7 => econ(DiscardCultSpades(a)),
            8 => construction(Transform {
                at: h(5),
                terrain: a,
                steps: b,
                build: c & 1 != 0,
                skip: c & 2 != 0,
            }),
            9 => construction(Upgrade {
                at: h(5),
                building: building(a)?,
            }),
            10 => reward(Leech(if a == 1 {
                Response::AcceptMaximum
            } else {
                Response::Decline
            })),
            11 => reward(Favor(a)),
            12 => reward(Ordination(a)),
            13 => reward(Cultists(track(a)?)),
            14 => reward(Town {
                at: h(5),
                tile: TownTile::PLAYABLE
                    .into_iter()
                    .find(|&tile| tile as u8 == a)?,
            }),
            15 => reward(TownCultTop(a)),
            16 => reward(HalflingSpade {
                at: h(5),
                terrain: a,
            }),
            17 => reward(HalflingDwelling(h(5))),
            18 => reward(HalflingSkip),
            19 => reward(CultSpade {
                at: h(5),
                terrain: a,
            }),
            20 => Self::Play(Action::Priest {
                track: track(a)?,
                spaces: b,
            }),
            21 => energy(PowerMove::Block(power(a)?)),
            22 => energy(PowerMove::Gain(power(a)?)),
            23 => energy(PowerMove::Bridge {
                a: h(5),
                b: h(9),
                workers: a == 1,
            }),
            24 => {
                let t = |i: usize| {
                    (b & (1 << (i + 1)) != 0).then(|| SpadeTarget {
                        at: h(5 + 4 * i),
                        terrain: out[13 + i],
                        skip: b & (1 << (i + 3)) != 0,
                    })
                };
                energy(PowerMove::Spades {
                    double: a == 1,
                    first: t(0),
                    second: t(1),
                    build: b & 1 != 0,
                })
            }
            25 => special(match a {
                0 | 7 | 9 => SpecialMove::Cult {
                    source: match a {
                        0 => CultSource::Auren,
                        7 => CultSource::Favor,
                        _ => CultSource::BonusCard,
                    },
                    track: track(b)?,
                },
                1 => SpecialMove::WitchesRide(h(5)),
                3 => SpecialMove::SwarmlingsUpgrade(h(5)),
                4 => SpecialMove::ChaosDoubleTurn,
                5 => SpecialMove::GiantsTransform {
                    at: h(5),
                    build: b == 1,
                },
                6 => SpecialMove::Sandstorm {
                    at: h(5),
                    build: b == 1,
                },
                8 => SpecialMove::BonusSpade {
                    first: SpadeTarget {
                        at: h(5),
                        terrain: out[13],
                        skip: b & 2 != 0,
                    },
                    build: b & 1 != 0,
                },
                _ => return None,
            }),
            _ => return None,
        };
        (m.bytes() == out).then_some(m)
    }
}

fn write_hex(out: &mut [u8], i: usize, h: Hex) {
    out[i..i + 2].copy_from_slice(&h.0.to_le_bytes());
    out[i + 2..i + 4].copy_from_slice(&h.1.to_le_bytes());
}

fn read_hex(out: &[u8], i: usize) -> Hex {
    Hex(
        i16::from_le_bytes(out[i..i + 2].try_into().unwrap()),
        i16::from_le_bytes(out[i + 2..i + 4].try_into().unwrap()),
    )
}

#[derive(Clone)]
pub enum Stage {
    Setup(Setup),
    Play(Box<Game>),
}

#[derive(Clone)]
pub struct NativePosition {
    stage: Stage,
    pub(crate) profile: SetupProfile,
    schedule: Schedule,
    key: OnceLock<[u8; 16]>,
}

impl NativePosition {
    pub fn sample(factions: [Faction; 2], seed: u64) -> Result<Self, &'static str> {
        Self::new(factions, SetupDraw::sample(seed))
    }

    pub fn new(factions: [Faction; 2], draw: SetupDraw) -> Result<Self, &'static str> {
        Self::with_starting_points(factions, draw, [20; 2])
    }

    pub fn with_starting_points(
        factions: [Faction; 2],
        draw: SetupDraw,
        points: [u8; 2],
    ) -> Result<Self, &'static str> {
        if points.iter().any(|&p| p > 40) {
            return Err("invalid starting VP");
        }
        Ok(Self {
            stage: Stage::Setup(Setup::new_for(factions, draw.cards, draw.profile, points)?),
            profile: draw.profile,
            schedule: draw.scoring,
            key: OnceLock::new(),
        })
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }
    pub fn schedule(&self) -> Schedule {
        self.schedule
    }

    pub fn canonical_state(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(1024);
        out.push(NATIVE_STATE_VERSION);
        // Keep legacy keys byte-identical. Promo towns apply even without card 9.
        if self.profile == SetupProfile::Competitive {
            out.push(255);
        }
        out.extend(self.schedule.tiles().map(|t| t as u8));
        match &self.stage {
            Stage::Setup(setup) => {
                out.push(0);
                setup.encode_state(&mut out);
                if setup.starting_points() != [20; 2] {
                    out.extend(setup.starting_points());
                }
            }
            Stage::Play(game) => {
                out.push(1);
                game.encode_state(&mut out);
            }
        }
        out
    }

    fn compute_key(&self) -> [u8; 16] {
        // Portable FNV-1a-128 lookup key; artifact provenance is not based on
        // this non-cryptographic search key.
        self.canonical_state()
            .into_iter()
            .fold(0x6c62272e07bb014262b821756295c58du128, |h, b| {
                (h ^ u128::from(b)).wrapping_mul(0x1000000000000000000013b)
            })
            .to_le_bytes()
    }
}

impl Position for NativePosition {
    type Action = Move;

    fn decision_owner(&self) -> Player {
        match &self.stage {
            Stage::Setup(setup) => setup.owner().expect("setup stage owns a decision"),
            Stage::Play(game) => game.decision_owner().unwrap_or(Player::First),
        }
    }

    fn key(&self) -> [u8; 16] {
        *self.key.get_or_init(|| self.compute_key())
    }

    fn legal_actions(&self) -> Vec<Move> {
        match &self.stage {
            Stage::Setup(setup) => setup.legal_actions().into_iter().map(Move::Setup).collect(),
            Stage::Play(game) => game.choices().into_iter().map(Move::Play).collect(),
        }
    }

    fn action_key(action: &Move) -> Vec<u8> {
        action.bytes().into()
    }

    fn apply(&mut self, action: &Move) -> Result<(), String> {
        // Direct self-play needs only the terminal key; search may ask at every node.
        self.key.take();
        let owner = self.decision_owner();
        match (&mut self.stage, *action) {
            (Stage::Setup(setup), Move::Setup(action)) => {
                let mut next = setup.clone();
                next.apply(owner, action)?;
                if next.owner().is_some() {
                    *setup = next;
                } else {
                    let mut game = Game::from_setup(&next, self.schedule)?;
                    game.enable_promo_towns(self.profile == SetupProfile::Competitive);
                    self.stage = Stage::Play(Box::new(game));
                }
            }
            (Stage::Play(game), Move::Play(action)) => game.apply(owner, action)?,
            _ => return Err("move is outside active game stage".into()),
        }
        Ok(())
    }

    fn outcome(&self, player: Player) -> Option<Outcome> {
        let Stage::Play(game) = &self.stage else {
            return None;
        };
        let scores = game.scores()?;
        match scores[player.index()]
            .total_vp
            .cmp(&scores[player.other().index()].total_vp)
        {
            std::cmp::Ordering::Greater => Some(Outcome::Win),
            std::cmp::Ordering::Less => Some(Outcome::Loss),
            std::cmp::Ordering::Equal => Some(Outcome::Draw),
        }
    }
}

#[test]
fn passing_exchanges_only_available_cards_and_never_collects_final_round_coins() {
    use EconomicAction::Pass;
    let pass = |card| Move::Play(Action::Economic(Pass(card)));
    for profile in [SetupProfile::Base, SetupProfile::Competitive] {
        let mut draw = SetupDraw::sample_for(44, profile);
        draw.cards = [0, 1, 2, 3, 4];
        let mut pos = NativePosition::new([Faction::Mermaids, Faction::Giants], draw).unwrap();
        while matches!(pos.stage(), Stage::Setup(_)) {
            let action = match pos.legal_actions()[0] {
                Move::Setup(setup::Action::BonusCard(_)) => {
                    Move::Setup(setup::Action::BonusCard(pos.decision_owner().index() as u8))
                }
                a => a,
            };
            pos.apply(&action).unwrap();
        }
        for round in 1..=6 {
            for seat in [Player::First, Player::Second] {
                assert_eq!(pos.decision_owner(), seat);
                let Stage::Play(game) = pos.stage() else {
                    unreachable!()
                };
                let before = game.wallet(seat);
                let (board, unpaid) = game.scoring_snapshot();
                assert!(game.scores().is_none());
                let snapshot = board[seat.index()].total_vp + i64::from(unpaid[seat.index()]);
                let mut expected = if round == 6 {
                    assert_eq!(game.rounds().available()[&4], 6);
                    vec![None]
                } else {
                    let held = [
                        game.rounds().card(seat).id(),
                        game.rounds().card(seat.other()).id(),
                    ];
                    (0..5).filter(|id| !held.contains(id)).map(Some).collect()
                };
                let mut actual: Vec<_> = pos
                    .legal_actions()
                    .into_iter()
                    .filter_map(|a| match a {
                        Move::Play(Action::Economic(Pass(c))) => Some(c),
                        _ => None,
                    })
                    .collect();
                actual.sort();
                expected.sort();
                assert_eq!(actual, expected);
                for choice in std::iter::once(None).chain((0..5).map(Some)) {
                    if !expected.contains(&choice) {
                        let state = pos.canonical_state();
                        assert!(pos.apply(&pass(choice)).is_err());
                        assert_eq!(pos.canonical_state(), state);
                    }
                }
                let card = (round < 6).then_some(seat.index() as u8 + 2 * (round % 2));
                pos.apply(&pass(card)).unwrap();
                if round == 6 {
                    let Stage::Play(game) = pos.stage() else {
                        unreachable!()
                    };
                    let after = game.wallet(seat);
                    let (now, remaining) = game.scoring_snapshot();
                    assert_eq!(remaining[seat.index()], 0);
                    assert_eq!(now[seat.index()].total_vp, snapshot);
                    if seat == Player::Second {
                        assert_eq!(game.scores(), Some(now));
                    }
                    assert_eq!(after.resources, before.resources);
                    // The first player still scores the two dwellings on card 2.
                    assert_eq!(
                        after.points - before.points,
                        if seat == Player::First { 2 } else { 0 }
                    );
                }
            }
        }
        assert!(pos.outcome(Player::First).is_some());
    }
}

#[test]
fn competitive_shipping_card_is_drawn_not_forced_and_scores_on_pass() {
    let mut seen = [false; 10];
    let mut omitted = false;
    for seed in 0..1024 {
        let base = SetupDraw::sample(seed);
        let draw = SetupDraw::sample_for(seed, SetupProfile::Competitive);
        assert_eq!(base.scoring, draw.scoring);
        assert!(!base.cards.contains(&9));
        omitted |= !draw.cards.contains(&9);
        for (i, &id) in draw.cards.iter().enumerate() {
            assert!(!draw.cards[..i].contains(&id));
            seen[id as usize] = true;
        }
    }
    assert!(omitted && seen.into_iter().all(|v| v));

    let mut draw = SetupDraw::sample_for(44, SetupProfile::Competitive);
    draw.cards = [0, 1, 2, 3, 9];
    let factions = [Faction::Mermaids, Faction::Giants];
    let mut p = NativePosition::new(factions, draw).unwrap();
    draw.profile = SetupProfile::Base;
    assert!(NativePosition::new(factions, draw).is_err());
    let inputs = |pos: &NativePosition| crate::features::encode(pos, &[]).unwrap().global;
    let x = inputs(&p);
    assert_eq!((x[17], x[272], x[273]), (1., 1., 0.));
    assert_eq!(x[96..110].iter().sum::<f32>(), 1.);
    while matches!(p.stage(), Stage::Setup(_)) {
        let action = match p.legal_actions()[0] {
            Move::Setup(setup::Action::BonusCard(_)) => Move::Setup(setup::Action::BonusCard(
                if p.decision_owner() == Player::First {
                    9
                } else {
                    1
                },
            )),
            a => a,
        };
        assert_eq!(Move::from_bytes(action.bytes()), Some(action));
        p.apply(&action).unwrap();
    }
    let x = inputs(&p);
    assert_eq!((x[272], x[96 + 77], x[96 + 39]), (0., 1., 0.));
    let points = |pos: &NativePosition| match pos.stage() {
        Stage::Play(g) => g.wallet(Player::First).points,
        _ => unreachable!(),
    };
    let before = points(&p);
    p.apply(&Move::Play(Action::Economic(EconomicAction::Pass(Some(0)))))
        .unwrap();
    assert_eq!(points(&p) - before, 3);
    assert_eq!(inputs(&p)[272], 1.);
    let take = Move::Play(Action::Economic(EconomicAction::Pass(Some(9))));
    assert_eq!(Move::from_bytes(take.bytes()), Some(take));
    p.apply(&take).unwrap();
}

#[test]
fn position_keys_follow_clones_and_transitions() {
    let mut p = NativePosition::sample([Faction::Giants, Faction::Swarmlings], 44).unwrap();
    let mut rng = crate::random::Random(44);
    let setup_action = p.legal_actions()[0];
    let mut checked_rejection = false;
    for _ in 0..1024 {
        let previous = p.key();
        assert_eq!(previous, p.compute_key());
        if p.outcome(Player::First).is_some() {
            assert!(checked_rejection);
            return;
        }
        if !checked_rejection && matches!(p.stage(), Stage::Play(_)) {
            assert!(p.apply(&setup_action).is_err());
            assert_eq!(p.key(), previous);
            checked_rejection = true;
        }
        let parent = p.clone();
        let moves = p.legal_actions();
        p.apply(&moves[rng.index(moves.len())]).unwrap();
        assert_eq!(parent.key(), previous);
        assert_eq!(p.key(), p.compute_key());
        assert_ne!(previous, p.key());
    }
    panic!("game did not reach a terminal state");
}
