//! Self-play records emitted only after natural game completion.

use crate::random::Random;
use crate::search::{search_batch, Config, Evaluator};
use crate::{Outcome, Player, Position};

pub struct Game<P> {
    pub start: P,
    pub seed: u64,
}

pub struct Step<P: Position> {
    pub position: P,
    pub owner: Player,
    pub actions: Vec<P::Action>,
    pub visits: Vec<u32>,
    pub chosen: usize,
    pub next_key: [u8; 16],
}

pub struct Trajectory<P: Position> {
    pub seed: u64,
    pub steps: Vec<Step<P>>,
    pub terminal: P,
    pub first_outcome: Outcome,
}

impl<P: Position> Trajectory<P> {
    pub fn target(&self, step: usize) -> Option<Outcome> {
        self.steps
            .get(step)
            .and_then(|step| self.terminal.outcome(step.owner))
    }

    /// Independently reconstruct the recorded transition sequence from its start.
    pub fn verify(&self, start: &P, required_visits: u32) -> Result<(), String> {
        if required_visits == 0 {
            return Err("required visits must be positive".into());
        }
        self.verify_by_owner(start, [required_visits; 2])
    }

    pub(crate) fn verify_by_owner(
        &self,
        start: &P,
        required_visits: [u32; 2],
    ) -> Result<(), String> {
        if self.steps.is_empty() {
            return Err("a trajectory must include at least one decision".into());
        }
        let mut position = start.clone();
        for (i, step) in self.steps.iter().enumerate() {
            let budget = required_visits[position.decision_owner().index()];
            if position.outcome(Player::First).is_some()
                || position.key() != step.position.key()
                || position.decision_owner() != step.owner
            {
                return Err(format!("state or owner mismatch at step {i}"));
            }
            let mut legal: Vec<_> = position.legal_actions().iter().map(P::action_key).collect();
            legal.sort();
            if legal.windows(2).any(|pair| pair[0] == pair[1])
                || legal != step.actions.iter().map(P::action_key).collect::<Vec<_>>()
                || step.actions.len() != step.visits.len()
                || step.visits.iter().map(|&n| u64::from(n)).sum::<u64>() != u64::from(budget)
                || !step
                    .visits
                    .get(step.chosen)
                    .is_some_and(|&n| budget == 0 || n > 0)
            {
                return Err(format!(
                    "legal actions or visit accounting mismatch at step {i}"
                ));
            }
            position.apply(&step.actions[step.chosen])?;
            if position.key() != step.next_key {
                return Err(format!("transition mismatch at step {i}"));
            }
        }
        let second = match self.first_outcome {
            Outcome::Win => Outcome::Loss,
            Outcome::Draw => Outcome::Draw,
            Outcome::Loss => Outcome::Win,
        };
        if position.key() != self.terminal.key()
            || position.outcome(Player::First) != Some(self.first_outcome)
            || self.terminal.outcome(Player::First) != Some(self.first_outcome)
            || position.outcome(Player::Second) != Some(second)
            || self.terminal.outcome(Player::Second) != Some(second)
        {
            return Err("terminal identity or outcome mismatch".into());
        }
        Ok(())
    }
}

pub fn play<P: Position>(
    games: &[Game<P>],
    config: Config,
    temperature: f64,
    max_plies: usize,
    evaluator: &mut impl Evaluator<P>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<Trajectory<P>>, String> {
    if config.simulations == 0 {
        return Err("self-play requires positive simulations".into());
    }
    play_by_owner(
        games,
        [config; 2],
        temperature,
        max_plies,
        Evaluators::Shared(evaluator),
        cancelled,
    )
}

pub(crate) enum Evaluators<'a, E> {
    Shared(&'a mut E),
    ByOwner([E; 2]),
}

pub(crate) fn play_by_owner<P: Position>(
    games: &[Game<P>],
    configs: [Config; 2],
    temperature: f64,
    max_plies: usize,
    mut evaluators: Evaluators<'_, impl Evaluator<P>>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<Trajectory<P>>, String> {
    if max_plies == 0
        || !temperature.is_finite()
        || temperature < 0.0
        || configs[0].seed != configs[1].seed
        || (matches!(evaluators, Evaluators::Shared(_)) && configs[0] != configs[1])
    {
        return Err("invalid self-play budget or temperature".into());
    }
    let mut positions: Vec<_> = games.iter().map(|g| g.start.clone()).collect();
    if positions.iter().any(|p| p.outcome(Player::First).is_some()) {
        return Err("self-play start must be nonterminal".into());
    }
    let mut randoms: Vec<_> = games
        .iter()
        .map(|g| Random(g.seed ^ configs[0].seed))
        .collect();
    let mut histories: Vec<Vec<Step<P>>> = games.iter().map(|_| Vec::new()).collect();
    loop {
        if cancelled() {
            return Err("self-play cancelled".into());
        }
        let active: Vec<_> = positions
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.outcome(Player::First).is_none().then_some(i))
            .collect();
        if active.is_empty() {
            break;
        }
        if active.iter().any(|&i| histories[i].len() >= max_plies) {
            return Err("game exceeded natural-completion ply limit".into());
        }
        let roots: Vec<_> = active.iter().map(|&i| positions[i].clone()).collect();
        let seeds: Vec<_> = active.iter().map(|&i| randoms[i].next_u64()).collect();
        let results = match &mut evaluators {
            Evaluators::Shared(evaluator) => {
                search_batch(&roots, configs[0], &seeds, *evaluator, cancelled)?
            }
            // Even with equal budgets, each agent searches the entire tree
            // with its own network. A change of leaf owner only changes POV.
            Evaluators::ByOwner(models) => roots
                .iter()
                .zip(&seeds)
                .map(|(root, seed)| {
                    let owner = root.decision_owner().index();
                    search_batch(
                        std::slice::from_ref(root),
                        configs[owner],
                        std::slice::from_ref(seed),
                        &mut models[owner],
                        cancelled,
                    )
                    .map(|mut result| result.pop().expect("one arena root"))
                })
                .collect::<Result<_, _>>()?,
        };
        for ((i, position), result) in active.into_iter().zip(roots).zip(results) {
            let probabilities = result.visit_policy(temperature)?;
            let mut draw =
                randoms[i].unit() * probabilities.iter().map(|&p| f64::from(p)).sum::<f64>();
            let mut chosen = None;
            for (j, &probability) in probabilities.iter().enumerate().filter(|(_, p)| **p > 0.0) {
                chosen = Some(j);
                draw -= f64::from(probability);
                if draw < 0.0 {
                    break;
                }
            }
            let chosen = chosen.ok_or("empty root policy")?;
            positions[i].apply(&result.choices[chosen].action)?;
            let (actions, visits) = result
                .choices
                .into_iter()
                .map(|choice| (choice.action, choice.visits))
                .unzip();
            histories[i].push(Step {
                owner: position.decision_owner(),
                position,
                actions,
                visits,
                chosen,
                next_key: positions[i].key(),
            });
        }
    }
    games
        .iter()
        .zip(positions)
        .zip(histories)
        .map(|((game, terminal), steps)| {
            let first_outcome = terminal
                .outcome(Player::First)
                .ok_or("missing terminal WDL")?;
            Ok(Trajectory {
                seed: game.seed,
                steps,
                terminal,
                first_outcome,
            })
        })
        .collect()
}
