//! Rust-only self-play, learner, and checkpoint/arena entrypoints.

mod artifact;
mod eval;
pub mod frontier;
mod payments;
pub mod position_search;
pub mod position_value;
pub mod reinforce;
mod replay;
mod rollout;
mod run;
pub mod transfer;

pub use eval::{
    arena, arena_with_profile, probe, ArenaAgent, ArenaMode, ArenaResult, Opening, Probe,
};
pub use payments::bank::{BankedDecision, BankedPlayer};
pub use payments::teacher::{sample_visit, TeacherLabel, TreeTeacher};
pub use payments::PlanSession;

pub fn competitive_game(
    seed: u64,
) -> Result<
    (
        NativePosition,
        crate::random::Random,
        [crate::setup::Faction; 2],
    ),
    String,
> {
    let start = replay::Start::sample_for(seed, crate::rounds::SetupProfile::Competitive);
    Ok((
        start.position()?,
        crate::random::Random(start.seed),
        start.factions,
    ))
}
pub fn competitive_start(seed: u64) -> Result<NativePosition, String> {
    replay::Start::sample_for(seed, crate::rounds::SetupProfile::Competitive).position()
}

/// Final actions offered to search, including purchases funded by conversions.
pub fn planned_actions(position: &NativePosition) -> impl Iterator<Item = Move> {
    payments::ordered(position)
        .into_iter()
        .map(|plan| plan.action)
}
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
    Rollout(
        &'a reinforce::Policy,
        u16,
        &'a std::cell::Cell<u64>,
        &'a dyn Fn() -> bool,
    ),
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
                Model::Rollout(policy, width, count, stop) => {
                    let (choice, steps) = policy.choose_rollout(request.position, width, stop)?;
                    let index = request
                        .actions
                        .iter()
                        .position(|a| Some(*a) == choice)
                        .ok_or("rollout did not return a legal action")?;
                    count.set(count.get() + steps);
                    let mut logits = vec![0.; request.actions.len()];
                    logits[index] = 1.;
                    Ok(Evaluation { logits, value: 0. })
                }
                Model::Actor(policy, zero) => {
                    policy.evaluate(request.position, request.actions, zero)
                }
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
