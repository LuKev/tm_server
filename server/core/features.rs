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

/// Base-board axial coordinate to row-major cell in the padded neural grid.
pub fn index(h: Hex) -> Option<usize> {
    let (q, r) = (i32::from(h.0) + 4, i32::from(h.1));
    (q >= 0 && q < WIDTH as i32 && r >= 0 && r < HEIGHT as i32)
        .then(|| r as usize * WIDTH + q as usize)
}

pub(crate) fn role(seat: Player, observer: Player) -> usize {
    usize::from(seat != observer)
}

pub(crate) fn mark(spatial: &mut [f32], plane: usize, h: Hex) {
    spatial[plane * CELLS + index(h).expect("base map fits native feature grid")] = 1.0;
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

pub fn encode(position: &NativePosition, actions: &[Move]) -> Result<Encoded, String> {
    let observer = position.decision_owner();
    let mut global = [0.0; GLOBALS];
    global[17] = f32::from(position.profile == crate::rounds::SetupProfile::Competitive);
    let mut spatial = vec![0.0; PLANES * CELLS];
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
                mark(&mut spatial, 0, h);
                mark(&mut spatial, 1 + usize::from(terrain), h);
            }
            for (&h, &seat) in setup.buildings() {
                mark(&mut spatial, 9 + 5 * role(seat, observer), h);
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
        Stage::Play(game) => game.fill_features(observer, &mut spatial, &mut global),
    }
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
