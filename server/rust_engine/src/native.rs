//! Rust-only self-play, learner, and checkpoint/arena entrypoints.

mod artifact;
mod eval;
mod replay;
mod run;
pub mod transfer;

pub use eval::{arena, probe, ArenaAgent, ArenaMode, ArenaResult, Probe};
pub use run::{runtime_id, verify, Cycle, Run, RunConfig, Verification};

use crate::{
    features,
    network::Network,
    position::{Move, NativePosition},
    search::{Evaluation, Evaluator, Request},
    Player, Position,
};

#[derive(Clone, Copy)]
enum Model<'a> {
    Network(&'a Network, bool),
    Uniform,
}

struct Models<'a>([Model<'a>; 2]);

impl Evaluator<NativePosition> for Models<'_> {
    fn evaluate(
        &mut self,
        requests: &[Request<'_, NativePosition>],
    ) -> Result<Vec<Evaluation>, String> {
        requests
            .iter()
            .map(
                |request| match self.0[request.position.decision_owner().index()] {
                    Model::Network(net, zero_value) => {
                        let mut e = predict(net, request.position, request.actions)?;
                        if zero_value {
                            e.value = 0.0;
                        }
                        Ok(e)
                    }
                    Model::Uniform => Ok(Evaluation {
                        logits: vec![0.0; request.actions.len()],
                        value: 0.0,
                    }),
                },
            )
            .collect()
    }
}

fn predict(net: &Network, position: &NativePosition, moves: &[Move]) -> Result<Evaluation, String> {
    let x = features::encode(position, moves)?;
    net.forward(&x.spatial, &x.global, &x.rows())
}

fn model_pair<'a>(candidate: Model<'a>, baseline: Model<'a>, seat: Player) -> Models<'a> {
    match seat {
        Player::First => Models([candidate, baseline]),
        Player::Second => Models([baseline, candidate]),
    }
}
