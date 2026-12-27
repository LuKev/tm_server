//! Native model features. This schema is not the legacy Python schema;
//! native model files must declare this exact format.

use crate::{
    board::Hex,
    economy::Building,
    game::{Action, ConstructionAction, PowerMove, RewardAction, SpecialMove},
    position::{Move, NativePosition, Stage},
    setup, Player, Position,
};

pub const FEATURE_VERSION: u32 = 1;
pub const HEIGHT: usize = 9;
pub const WIDTH: usize = 17;
pub const CELLS: usize = HEIGHT * WIDTH;
pub const PLANES: usize = 43;
pub const GLOBALS: usize = 288;
pub const ACTIONS: usize = 100;

pub struct ActionRow<'a> {
    pub features: &'a [f32],
    pub cells: [Option<usize>; 2],
}

pub struct Encoded {
    pub spatial: Vec<f32>,
    pub global: [f32; GLOBALS],
    pub actions: Vec<[f32; ACTIONS]>,
    pub cells: Vec<[Option<usize>; 2]>,
}

impl Encoded {
    pub fn rows(&self) -> Vec<ActionRow<'_>> {
        self.actions
            .iter()
            .zip(&self.cells)
            .map(|(features, &cells)| ActionRow { features, cells })
            .collect()
    }
}

const Q_OFFSET: i32 = 4;

/// Base-board axial coordinate to row-major cell in the padded neural grid.
pub fn index(h: Hex) -> Option<usize> {
    let (q, r) = (i32::from(h.0) + Q_OFFSET, i32::from(h.1));
    (q >= 0 && q < WIDTH as i32 && r >= 0 && r < HEIGHT as i32)
        .then(|| r as usize * WIDTH + q as usize)
}

/// Center and six directional features. Off-grid cells keep their slot:
/// skipping one would rotate the learned weights for the following directions.
pub fn neighborhood(h: Hex) -> [u8; 7] {
    const _: () = assert!(CELLS <= u8::MAX as usize);
    fn gather(h: Hex) -> [u8; 7] {
        let mut cells = [u8::MAX; 7];
        for (dir, at) in std::iter::once(h).chain(h.neighbors()).enumerate() {
            if let Some(i) = index(at) {
                cells[dir] = i as u8;
            }
        }
        cells
    }
    static TABLE: std::sync::LazyLock<[[u8; 7]; CELLS]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|i| {
            gather(Hex(
                (i % WIDTH) as i16 - Q_OFFSET as i16,
                (i / WIDTH) as i16,
            ))
        })
    });
    index(h).map_or_else(|| gather(h), |i| TABLE[i])
}

#[test]
fn feature_neighbors_preserve_direction_at_every_grid_edge() {
    for r in -1..=HEIGHT as i16 {
        for col in -1..=WIDTH as i16 {
            let h = Hex(col - Q_OFFSET as i16, r);
            let cells = neighborhood(h);
            for (dir, at) in std::iter::once(h).chain(h.neighbors()).enumerate() {
                assert_eq!(cells[dir], index(at).map_or(u8::MAX, |i| i as u8));
            }
        }
    }
}

pub(crate) fn role(seat: Player, observer: Player) -> usize {
    usize::from(seat != observer)
}

pub(crate) trait Spatial {
    fn set(&mut self, plane: usize, cell: usize);
}

impl Spatial for Vec<f32> {
    fn set(&mut self, plane: usize, cell: usize) {
        self[plane * CELLS + cell] = 1.0;
    }
}

const WORDS: usize = CELLS.div_ceil(64);
pub struct BoardBits([[u64; WORDS]; PLANES]);

impl Spatial for BoardBits {
    fn set(&mut self, plane: usize, cell: usize) {
        self.0[plane][cell / 64] |= 1 << (cell % 64);
    }
}

impl BoardBits {
    pub fn count(&self, plane: usize) -> u32 {
        self.0[plane].iter().map(|x| x.count_ones()).sum()
    }

    /// Visit nonzero cells in dense order, excluding the map mask (plane 0).
    /// The projection sums must use the same floating-point addition order.
    pub fn active(&self, mut visit: impl FnMut(usize, usize)) {
        for (plane, row) in self.0.iter().enumerate().skip(1) {
            for (word, &bits) in row.iter().enumerate() {
                let mut remaining = bits;
                while remaining != 0 {
                    let cell = word * 64 + remaining.trailing_zeros() as usize;
                    visit(plane, cell);
                    remaining &= remaining - 1;
                }
            }
        }
    }
}

pub(crate) fn mark(spatial: &mut impl Spatial, plane: usize, h: Hex) {
    spatial.set(plane, index(h).expect("base map fits native feature grid"));
}

pub(crate) fn seat_start(seat: Player, observer: Player) -> usize {
    96 + 80 * role(seat, observer)
}

// The legacy card ranges end immediately before faction and favor inputs.
// Use reserved slots for the shipping card rather than shifting learned weights.
pub(crate) fn available_card_slot(card: u8) -> usize {
    if card == 9 {
        272
    } else {
        78 + 2 * usize::from(card)
    }
}

pub(crate) fn held_card_slot(card: u8) -> usize {
    if card == 9 {
        77
    } else {
        30 + usize::from(card)
    }
}

/// The two spatial gathers in canonical target order, if present.
pub fn hexes(action: Move) -> [Option<Hex>; 2] {
    let first = match action {
        Move::Setup(setup::Action::Dwelling(h)) => Some(h),
        Move::Play(Action::Construction(
            ConstructionAction::Transform { at, .. } | ConstructionAction::Upgrade { at, .. },
        )) => Some(at),
        Move::Play(Action::Reward(
            RewardAction::Town { at, .. }
            | RewardAction::HalflingSpade { at, .. }
            | RewardAction::HalflingDwelling(at)
            | RewardAction::CultSpade { at, .. },
        )) => Some(at),
        Move::Play(Action::Power(PowerMove::Bridge { a, b, .. })) => return [Some(a), Some(b)],
        Move::Play(Action::Power(PowerMove::Spades { first, second, .. })) => {
            return [first.map(|t| t.at), second.map(|t| t.at)]
        }
        Move::Play(Action::Special(
            SpecialMove::WitchesRide(at)
            | SpecialMove::SwarmlingsUpgrade(at)
            | SpecialMove::GiantsTransform { at, .. }
            | SpecialMove::Sandstorm { at, .. },
        )) => Some(at),
        Move::Play(Action::Special(SpecialMove::BonusSpade { first, .. })) => Some(first.at),
        _ => None,
    };
    [first, None]
}

fn encode_action(action: Move) -> Result<([f32; ACTIONS], [Option<usize>; 2]), String> {
    let mut row = [0.0; ACTIONS];
    let args = action.bytes();
    row[args[1] as usize] = 1.0;
    row[26 + usize::from(args[2].min(16))] = 1.0;
    row[43 + usize::from(args[3].min(31))] = 1.0;
    row[75 + usize::from(args[4].min(3))] = 1.0;
    if matches!(args[1], 24 | 25) {
        row[79 + usize::from(args[13].min(6))] = 1.0;
        row[86 + usize::from(args[14].min(6))] = 1.0;
    }
    if matches!(args[1], 2 | 3) {
        row[93] = u32::from_le_bytes(args[5..9].try_into().unwrap()) as f32 / 20.0;
    }
    let mut cells = [None; 2];
    for (i, h) in hexes(action).into_iter().enumerate() {
        if let Some(h) = h {
            cells[i] = Some(index(h).ok_or("action coordinate outside native feature grid")?);
            row[94 + 3 * i..97 + 3 * i].copy_from_slice(&[
                1.0,
                f32::from(h.0) / 12.0,
                f32::from(h.1) / 8.0,
            ]);
        }
    }
    Ok((row, cells))
}

pub fn encode_bits(position: &NativePosition) -> (BoardBits, [f32; GLOBALS]) {
    let mut spatial = BoardBits([[0; WORDS]; PLANES]);
    let global = encode_position(position, &mut spatial);
    (spatial, global)
}

fn encode_position(position: &NativePosition, spatial: &mut impl Spatial) -> [f32; GLOBALS] {
    let observer = position.decision_owner();
    let mut global = [0.0; GLOBALS];
    global[17] = f32::from(position.profile == crate::rounds::SetupProfile::Competitive);
    for (i, tile) in position.schedule().tiles().into_iter().enumerate() {
        global[18 + 9 * i + tile as usize] = 1.0;
    }
    match position.stage() {
        Stage::Setup(setup) => {
            let phase = match setup.stage() {
                setup::Stage::Place(_) => 0,
                setup::Stage::ChooseCard(_) => 1,
                setup::Stage::Complete => unreachable!("completed setup enters play immediately"),
            };
            global[phase] = 1.0;
            for (&h, &terrain) in setup.terrain() {
                mark(spatial, 0, h);
                mark(spatial, 1 + usize::from(terrain), h);
            }
            for (&h, &seat) in setup.buildings() {
                mark(spatial, 9 + 5 * role(seat, observer), h);
            }
            for p in Player::ALL {
                let f = setup.factions()[p.index()];
                let start = f.starting_player();
                seat_features(
                    &mut global,
                    seat_start(p, observer),
                    f as usize,
                    crate::resources::Wallet {
                        points: i32::from(start.points),
                        resources: start.resources,
                    },
                    start.shipping,
                    0,
                    start.cult,
                );
                if let Some(card) = setup.held_cards()[p.index()] {
                    global[seat_start(p, observer) + held_card_slot(card)] = 1.0;
                }
            }
            for card in setup.available_cards() {
                global[available_card_slot(card)] = 1.0;
            }
        }
        Stage::Play(game) => game.fill_features(observer, spatial, &mut global),
    }
    global
}

pub fn encode(position: &NativePosition, actions: &[Move]) -> Result<Encoded, String> {
    let mut spatial = vec![0.0; PLANES * CELLS];
    let global = encode_position(position, &mut spatial);
    let (actions, cells) = actions
        .iter()
        .copied()
        .map(encode_action)
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .unzip();
    Ok(Encoded {
        spatial,
        global,
        actions,
        cells,
    })
}

pub(crate) fn seat_features(
    out: &mut [f32; GLOBALS],
    i: usize,
    faction: usize,
    wallet: crate::resources::Wallet,
    shipping: u8,
    digging: u8,
    cult: [u8; 4],
) {
    let r = wallet.resources;
    out[i + faction - 1] = 1.0;
    out[i + 14..i + 27].copy_from_slice(&[
        wallet.points as f32 / 100.0,
        r.coins as f32 / 30.0,
        r.workers as f32 / 20.0,
        r.priests as f32 / 7.0,
        r.power.one as f32 / 12.0,
        r.power.two as f32 / 12.0,
        r.power.three as f32 / 12.0,
        f32::from(shipping) / 5.0,
        f32::from(digging) / 2.0,
        f32::from(cult[0]) / 10.0,
        f32::from(cult[1]) / 10.0,
        f32::from(cult[2]) / 10.0,
        f32::from(cult[3]) / 10.0,
    ]);
}

pub(crate) fn building_plane(kind: Building, seat: Player, observer: Player) -> usize {
    9 + 5 * role(seat, observer) + kind as usize
}

#[test]
fn sparse_inputs_match_dense_features_in_order() {
    use crate::setup::Faction;
    for (seed, faction) in Faction::ALL.into_iter().enumerate() {
        let other = if faction.home() == Faction::Witches.home() {
            Faction::Nomads
        } else {
            Faction::Witches
        };
        let mut p = NativePosition::sample([faction, other], seed as u64).unwrap();
        for step in 0..64 {
            if p.outcome(Player::First).is_some() {
                break;
            }
            let dense = encode(&p, &[]).unwrap();
            let (bits, global) = encode_bits(&p);
            assert_eq!(global, dense.global);
            let mut entries = dense
                .spatial
                .iter()
                .enumerate()
                .skip(CELLS)
                .filter(|(_, v)| **v != 0.);
            bits.active(|plane, cell| {
                assert_eq!(entries.next(), Some((plane * CELLS + cell, &1.0)));
            });
            assert!(entries.next().is_none());
            for (i, plane) in dense.spatial.chunks_exact(CELLS).enumerate() {
                assert_eq!(bits.count(i) as f32, plane.iter().sum::<f32>());
            }
            let moves = p.legal_actions();
            p.apply(&moves[(seed + step * 13) % moves.len()]).unwrap();
        }
    }
}
