//! One-step policy improvement by deterministic terminal rollouts.
//! Both seats use the same frozen actor for every simulated continuation.
use super::reinforce::Policy;
use crate::position::{Move, NativePosition};
use crate::{Outcome, Position};

impl Policy {
    /// Compare up to `width` highest-logit moves by following the actor to a
    /// natural result. Keep its preferred move on equal outcomes. The second
    /// return value counts simulated decisions, including the trial moves.
    pub fn choose_rollout(
        &self,
        position: &NativePosition,
        width: u16,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Option<Move>, u64), String> {
        if width == 0 {
            return Err("rollout width must be positive".into());
        }
        if cancelled() {
            return Err("rollout cancelled".into());
        }
        if position.outcome(crate::Player::First).is_some() {
            return Ok((None, 0));
        }
        let actions = position.legal_actions();
        if actions.len() == 1 {
            return Ok((Some(actions[0]), 0));
        }
        let mut steps = 0;
        let mut choices = ranked(self, position, actions)?;
        let mut best = choices.next().ok_or("nonterminal without choices")?;
        if width == 1 {
            return Ok((Some(best), 0));
        }
        let owner = position.decision_owner();
        let mut trial = |m: Move| -> Result<Outcome, String> {
            let mut game = position.clone();
            let mut next = m;
            for _ in 0..1024 {
                if cancelled() {
                    return Err("rollout cancelled".into());
                }
                game.apply(&next)?;
                steps += 1;
                if let Some(outcome) = game.outcome(owner) {
                    return Ok(outcome);
                }
                next = ranked(self, &game, game.legal_actions())?
                    .next()
                    .ok_or("rollout has no legal continuation")?;
            }
            Err("rollout exceeded natural completion limit".into())
        };
        let mut result = trial(best)?;
        for action in choices.take(usize::from(width) - 1) {
            if result == Outcome::Win {
                break;
            }
            let alternative = trial(action)?;
            if alternative > result {
                best = action;
                result = alternative;
            }
        }
        Ok((Some(best), steps))
    }
}

// Canonical ties make the continuation independent of move generation order.
fn ranked(
    policy: &Policy,
    pos: &NativePosition,
    actions: Vec<Move>,
) -> Result<impl Iterator<Item = Move>, String> {
    let mut candidates: Vec<_> = policy
        .evaluate(pos, &actions, true)?
        .logits
        .into_iter()
        .zip(actions)
        .collect();
    candidates
        .sort_unstable_by(|(x, a), (y, b)| y.total_cmp(x).then_with(|| a.bytes().cmp(&b.bytes())));
    Ok(candidates.into_iter().map(|(_, a)| a))
}
