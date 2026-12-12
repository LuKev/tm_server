use crate::board::Hex;
use crate::cult::TRACKS;
use crate::economy::{Building, DevelopmentTrack};
use crate::game::{
    Action, ConstructionAction, CultSource, EconomicAction, Game, PowerKind, PowerMove,
    RewardAction, SpadeTarget, SpecialMove, TownTile,
};
use crate::leech::Response;
use crate::resources::Conversion;
use crate::rounds::{Schedule, SetupDraw};
use crate::setup::{self, Faction, Setup};
use crate::{Outcome, Player, Position};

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
            1 if a < 9 => Self::Setup(setup::Action::BonusCard(a)),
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
            6 if a < 9 || a == 255 => econ(Pass((a < 9).then_some(a))),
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
                tile: TownTile::ALL.into_iter().find(|&tile| tile as u8 == a)?,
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
    schedule: Schedule,
    key: [u8; 16],
}

impl NativePosition {
    pub fn sample(factions: [Faction; 2], seed: u64) -> Result<Self, &'static str> {
        Self::new(factions, SetupDraw::sample(seed))
    }

    pub fn new(factions: [Faction; 2], draw: SetupDraw) -> Result<Self, &'static str> {
        let mut pos = Self {
            stage: Stage::Setup(Setup::new(factions, draw.cards)?),
            schedule: draw.scoring,
            key: [0; 16],
        };
        pos.refresh_key();
        Ok(pos)
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }
    pub fn schedule(&self) -> Schedule {
        self.schedule
    }

    pub fn canonical_state(&self) -> Vec<u8> {
        let mut out = vec![NATIVE_STATE_VERSION];
        out.extend(self.schedule.tiles().map(|t| t as u8));
        match &self.stage {
            Stage::Setup(setup) => {
                out.push(0);
                setup.encode_state(&mut out);
            }
            Stage::Play(game) => {
                out.push(1);
                game.encode_state(&mut out);
            }
        }
        out
    }

    fn refresh_key(&mut self) {
        // Portable FNV-1a-128 lookup key; artifact provenance is not based on
        // this non-cryptographic search key.
        self.key = self
            .canonical_state()
            .into_iter()
            .fold(0x6c62272e07bb014262b821756295c58du128, |h, b| {
                (h ^ u128::from(b)).wrapping_mul(0x1000000000000000000013b)
            })
            .to_le_bytes();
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
        self.key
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
        let owner = self.decision_owner();
        match (&mut self.stage, *action) {
            (Stage::Setup(setup), Move::Setup(action)) => {
                let mut next = setup.clone();
                next.apply(owner, action)?;
                if next.owner().is_some() {
                    *setup = next;
                } else {
                    self.stage = Stage::Play(Box::new(Game::from_setup(&next, self.schedule)?));
                }
            }
            (Stage::Play(game), Move::Play(action)) => game.apply(owner, action)?,
            _ => return Err("move is outside active game stage".into()),
        }
        self.refresh_key();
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
