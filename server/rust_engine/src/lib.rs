pub mod board;
pub mod cult;
pub mod economy;
pub mod exact;
pub mod features;
pub mod game;
pub mod leech;
pub mod native;
pub mod network;
pub mod objective;
pub mod position;
pub mod power;
mod random;
pub mod resources;
pub mod rounds;
pub mod scoring;
pub mod search;
pub mod self_play;
pub mod setup;

#[cfg(test)]
mod tests;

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
    fn apply(&mut self, action: &Self::Action) -> Result<(), String>;
    fn outcome(&self, player: Player) -> Option<Outcome>;
}

fn perspective(value: f32, from: Player, to: Player) -> f32 {
    if from == to {
        value
    } else {
        -value
    }
}
