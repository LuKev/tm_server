pub mod auction;
pub mod board;
pub mod cult;
pub mod economy;
pub mod features;
pub mod game;
pub mod leech;
pub mod maps;
pub mod position;
pub mod power;
pub mod random;
pub mod resources;
pub mod rounds;
pub mod scoring;
pub mod setup;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Player {
    First,
    Second,
}

impl Player {
    pub const ALL: [Self; 2] = [Self::First, Self::Second];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn other(self) -> Self {
        match self {
            Self::First => Self::Second,
            Self::Second => Self::First,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[repr(i8)]
pub enum Outcome {
    Loss = -1,
    Draw = 0,
    Win = 1,
}

/// Legal decisions, identities, and scoring come from the game implementation.
/// A position key must cover all state that affects those operations.
pub trait Position: Clone {
    type Action: Clone;

    fn decision_owner(&self) -> Player;
    fn key(&self) -> [u8; 16];
    fn legal_actions(&self) -> Vec<Self::Action>;
    fn action_key(action: &Self::Action) -> Vec<u8>;
    fn append_action_key(action: &Self::Action, buffer: &mut Vec<u8>) {
        buffer.extend(Self::action_key(action));
    }
    fn apply(&mut self, action: &Self::Action) -> Result<(), String>;
    fn outcome(&self, player: Player) -> Option<Outcome>;
}

#[cfg(test)]
mod multiplayer_tests;

/// Fixed two-seat search and variable multiplayer games use the same rules.
pub trait Seat: Copy + Eq + Into<usize> + std::fmt::Debug {
    fn index(self) -> usize {
        self.into()
    }
}
impl Seat for Player {}
impl Seat for usize {}
