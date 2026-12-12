//! Diagnostic-only fitting. This module cannot advance or write a continual run.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use super::artifact::{self, Checkpoint, Digest};
use super::replay::{self, Sample, Start, Unpacked};
use super::{
    predict,
    run::{publish_self_play, train},
};
use crate::{
    network::{Network, Optimizer},
    objective,
    random::Random,
    Position,
};

const MAX_PLIES: u32 = 1024;
const BATCH: usize = 32;

#[derive(Clone, Copy, Debug)]
pub struct ReplayBudget {
    pub games: u32,
    pub simulations: u32,
}

impl ReplayBudget {
    fn check(self) -> Result<(), String> {
        if !(1..=64).contains(&self.games) || !(1..=512).contains(&self.simulations) {
            return Err("invalid frozen replay budgets".into());
        }
        Ok(())
    }
}

pub struct Shard {
    pub seed: u64,
    pub digest: [u8; 32],
    pub path: PathBuf,
}

pub struct ReplayReport {
    pub digest: [u8; 32],
    pub positions: usize,
}

fn load_parent(path: &Path, expected: Digest) -> Result<Checkpoint, String> {
    let (parent, actual) = Checkpoint::load(path)?;
    if actual != expected {
        return Err("frozen parent identity mismatch".into());
    }
    Ok(parent)
}

fn starts(seed: u64, games: u32) -> Vec<Start> {
    let mut random = Random(seed);
    (0..games).map(|_| Start::sample(random.next_u64())).collect()
}

fn read_shard(
    path: &Path,
    cycle: u32,
    actor: Digest,
    budget: ReplayBudget,
    starts: &[Start],
) -> Result<Unpacked, String> {
    let r = replay::unpack(
        &artifact::read(path)?,
        cycle,
        budget.simulations,
        budget.games,
        MAX_PLIES,
    )?;
    if r.actor != actor || r.starts != starts {
        return Err("frozen replay actor or start schedule mismatch".into());
    }
    Ok(r)
}

pub fn generate(
    parent: &Path,
    parent_id: [u8; 32],
    seed: u64,
    budget: ReplayBudget,
    output: &Path,
) -> Result<ReplayReport, String> {
    budget.check()?;
    let cp = load_parent(parent, parent_id)?;
    let cycle = cp.cycle.checked_add(1).ok_or("cycle overflow")?;
    let starts = starts(seed, budget.games);
    if !output.try_exists().map_err(artifact::err)? {
        publish_self_play(
            output,
            &cp,
            parent_id,
            &starts,
            budget.simulations,
            MAX_PLIES,
            &|| false,
        )?;
    }
    let r = read_shard(output, cycle, parent_id, budget, &starts)?;
    Ok(ReplayReport {
        digest: r.id,
        positions: r.samples.len(),
    })
}

pub struct FitConfig {
    pub budget: ReplayBudget,
    pub split_seed: u64,
    pub sample_seed: u64,
    pub validation_games: usize,
    pub learning_rates: Vec<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct FoldMetrics {
    pub positions: usize,
    pub nonforced: usize,
    pub policy_kl: f64,
    pub value_mse: f64,
}

/// Score a checkpoint on authenticated, frozen self-play. Never trains or writes.
pub fn score(
    teacher: &Path,
    teacher_id: [u8; 32],
    budget: ReplayBudget,
    shard: &Shard,
    model: &Path,
) -> Result<([u8; 32], FoldMetrics), String> {
    budget.check()?;
    let cp = load_parent(teacher, teacher_id)?;
    let cycle = cp.cycle.checked_add(1).ok_or("cycle overflow")?;
    let replay = read_shard(
        &shard.path,
        cycle,
        teacher_id,
        budget,
        &starts(shard.seed, budget.games),
    )?;
    if replay.id != shard.digest {
        return Err("frozen score replay digest mismatch".into());
    }
    let (model, id) = Checkpoint::load(model)?;
    if model.net.layout() != cp.net.layout() {
        return Err("score checkpoint differs from the frozen teacher layout".into());
    }
    let rows: Vec<_> = replay.samples.iter().collect();
    Ok((id, metrics(&model.net, &rows)?))
}

pub struct FitArm {
    pub learning_rate: f32,
    pub updates: usize,
    pub digest: [u8; 32],
    pub train: FoldMetrics,
    pub validation: FoldMetrics,
}

pub struct FitReport {
    pub dataset: [u8; 32],
    pub training_games: Vec<usize>,
    pub validation_games: Vec<usize>,
    pub overlapping_validation_positions: usize,
    pub parent_train: FoldMetrics,
    pub parent_validation: FoldMetrics,
    pub arms: Vec<FitArm>,
}

fn metrics(net: &Network, rows: &[&Sample]) -> Result<FoldMetrics, String> {
    let mut out = FoldMetrics {
        positions: rows.len(),
        nonforced: 0,
        policy_kl: 0.0,
        value_mse: 0.0,
    };
    for row in rows {
        let pred = predict(net, &row.position, &row.actions)?;
        let loss = objective::joint_loss(&pred.logits, &row.visits, pred.value, row.outcome)?;
        let count: f64 = row.visits.iter().map(|&x| f64::from(x)).sum();
        let entropy: f64 = row
            .visits
            .iter()
            .copied()
            .filter(|&v| v > 0)
            .map(|v| {
                let p = f64::from(v) / count;
                -p * p.ln()
            })
            .sum();
        out.policy_kl += (loss.policy - entropy).max(0.0);
        out.value_mse += loss.value;
        out.nonforced += usize::from(row.actions.len() > 1);
    }
    out.policy_kl /= rows.len() as f64;
    out.value_mse /= rows.len() as f64;
    Ok(out)
}

fn split(game_count: usize, validation: usize, seed: u64) -> (Vec<usize>, Vec<usize>) {
    let mut order: Vec<_> = (0..game_count).collect();
    let mut rng = Random(seed);
    for i in (1..game_count).rev() {
        order.swap(i, rng.index(i + 1));
    }
    let other = order.split_off(game_count - validation);
    (order, other)
}

fn flatten<'a>(games: &[&'a [Sample]], indices: &[usize]) -> Vec<&'a Sample> {
    indices.iter().flat_map(|&i| games[i]).collect()
}

struct FitTrial<'a> {
    parent: &'a Checkpoint,
    parent_id: Digest,
    dataset: Digest,
    sample_seed: u64,
    out: &'a Path,
    training: &'a [&'a Sample],
    validation: &'a [&'a Sample],
}

impl FitTrial<'_> {
    fn one(&self, learning_rate: f32) -> Result<FitArm, String> {
        let updates = self.training.len().div_ceil(BATCH);
        let path = self.out.join(format!("lr-{learning_rate}.native"));
        let run = artifact::sha256(
            &[
                &b"frozen-transfer-lr-v2"[..],
                &self.parent_id,
                &self.dataset,
                &self.sample_seed.to_le_bytes(),
                &learning_rate.to_le_bytes(),
            ]
            .concat(),
        );
        let cycle = self.parent.cycle.checked_add(1).ok_or("cycle overflow")?;
        if !path.try_exists().map_err(artifact::err)? {
            let mut cp = Checkpoint {
                net: Network::from_flat(
                    self.parent.net.layout(),
                    self.parent.net.weights().to_vec(),
                )?,
                optimizer: Optimizer::new(learning_rate, 0.9, 0.0001)?,
                cycle,
                run,
                parent: self.parent_id,
                replay: self.dataset,
            };
            let mut rng = Random(self.sample_seed);
            for _ in 0..updates {
                let batch: Vec<_> = (0..BATCH)
                    .map(|_| self.training[rng.index(self.training.len())])
                    .collect();
                train(&mut cp, &batch)?;
            }
            artifact::publish(&path, &cp.bytes())?;
        }
        let (child, digest) = Checkpoint::load(&path)?;
        if child.parent != self.parent_id
            || child.replay != self.dataset
            || child.run != run
            || child.cycle != cycle
            || child.optimizer.updates() != updates as u64
            || child.net.layout() != self.parent.net.layout()
            || (
                child.optimizer.learning_rate,
                child.optimizer.momentum,
                child.optimizer.weight_decay,
            ) != (learning_rate, 0.9, 0.0001)
        {
            return Err("frozen-fit checkpoint identity mismatch".into());
        }
        Ok(FitArm {
            learning_rate,
            updates,
            digest,
            train: metrics(&child.net, self.training)?,
            validation: metrics(&child.net, self.validation)?,
        })
    }
}

pub fn fit(
    parent: &Path,
    parent_id: [u8; 32],
    shards: &[Shard],
    config: &FitConfig,
    output: &Path,
) -> Result<FitReport, String> {
    config.budget.check()?;
    let mut rates = HashSet::new();
    if config.learning_rates.is_empty()
        || config.learning_rates.len() > 8
        || config
            .learning_rates
            .iter()
            .any(|&r| !r.is_finite() || r <= 0.0 || !rates.insert(r.to_bits()))
    {
        return Err("expected 1–8 distinct finite positive learning rates".into());
    }
    let count = shards.len() * config.budget.games as usize;
    if shards.is_empty()
        || shards.len() > 8
        || config.validation_games == 0
        || config.validation_games >= count
    {
        return Err("invalid frozen replay split".into());
    }
    let cp = load_parent(parent, parent_id)?;
    let cycle = cp.cycle.checked_add(1).ok_or("cycle overflow")?;
    let mut shard_seeds = HashSet::new();
    let mut replay_ids = HashSet::new();
    let mut game_starts = HashSet::new();
    let mut all = Vec::new();
    let mut identity = Vec::new();
    identity.extend(config.split_seed.to_le_bytes());
    identity.extend((config.validation_games as u64).to_le_bytes());
    for shard in shards {
        if !shard_seeds.insert(shard.seed) || !replay_ids.insert(shard.digest) {
            return Err("duplicate frozen replay shard".into());
        }
        let starts = starts(shard.seed, config.budget.games);
        let replay = read_shard(&shard.path, cycle, parent_id, config.budget, &starts)?;
        if replay.id != shard.digest || replay.starts.iter().any(|s| !game_starts.insert(s.seed)) {
            return Err("frozen replay digest or game identity mismatch".into());
        }
        identity.extend(replay.id);
        all.push(replay);
    }
    let dataset = artifact::sha256(&identity);
    let games: Vec<_> = all
        .iter()
        .flat_map(|r| {
            let mut start = 0;
            r.game_ends.iter().map(move |&end| {
                let game = &r.samples[start..end];
                start = end;
                game
            })
        })
        .collect();
    let (training_games, validation_games) =
        split(games.len(), config.validation_games, config.split_seed);
    let training = flatten(&games, &training_games);
    let validation = flatten(&games, &validation_games);
    let seen: HashSet<_> = training.iter().map(|s| s.position.key()).collect();
    let overlap = validation
        .iter()
        .filter(|s| seen.contains(&s.position.key()))
        .count();
    let parent_train = metrics(&cp.net, &training)?;
    let parent_validation = metrics(&cp.net, &validation)?;
    let trial = FitTrial {
        parent: &cp,
        parent_id,
        dataset,
        sample_seed: config.sample_seed,
        out: output,
        training: &training,
        validation: &validation,
    };
    let arms = config
        .learning_rates
        .iter()
        .map(|&rate| trial.one(rate))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(FitReport {
        dataset,
        training_games,
        validation_games,
        overlapping_validation_positions: overlap,
        parent_train,
        parent_validation,
        arms,
    })
}
