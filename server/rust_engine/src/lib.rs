pub use tm_core::{
    board, cult, economy, game, leech, position, power, random, resources, rounds, scoring, setup,
    Outcome, Player, Position,
};
pub mod exact;
pub mod features;
pub mod native;
pub mod network;
pub mod objective;
pub mod search;
pub mod self_play;

#[cfg(test)]
mod tests;

fn perspective(value: f32, from: Player, to: Player) -> f32 {
    if from == to {
        value
    } else {
        -value
    }
}
