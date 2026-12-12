//! Rust-only self-play, learner, and checkpoint/arena entrypoints.

mod artifact;
mod eval;
pub mod reinforce;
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
};

#[derive(Clone, Copy)]
enum Model<'a> {
    Actor(&'a reinforce::Policy, bool),
    Network(&'a Network, bool),
    Uniform,
}

impl Evaluator<NativePosition> for Model<'_> {
    fn evaluate(
        &mut self,
        requests: &[Request<'_, NativePosition>],
    ) -> Result<Vec<Evaluation>, String> {
        requests
            .iter()
            .map(|request| match *self {
                Model::Actor(policy, zero) => Ok(Evaluation {
                    logits: policy.logits(request.position, request.actions),
                    value: if zero {
                        0.
                    } else {
                        policy.value(request.position)?
                    },
                }),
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
            })
            .collect()
    }
}

fn predict(net: &Network, position: &NativePosition, moves: &[Move]) -> Result<Evaluation, String> {
    let x = features::encode(position, moves)?;
    net.forward(&x.spatial, &x.global, &x.rows())
}
