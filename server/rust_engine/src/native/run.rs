use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::artifact::{self, Checkpoint, Digest, ZERO};
use super::replay::{self, Sample, Start, Unpacked};
use super::Model;
use crate::network::{BatchLoss, Network, Optimizer, TrainingRow};
use crate::random::Random;
use crate::search::{Config, RootNoise};
use crate::{features, self_play};

const CONFIG: &[u8; 8] = b"TMRUN000";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RunConfig {
    pub seed: u64,
    pub channels: u32,
    pub blocks: u32,
    pub games: u32,
    pub simulations: u32,
    pub updates: u32,
    pub batch: u32,
    pub replay_cycles: u32,
    pub max_plies: u32,
    pub learning_rate: f32,
    pub momentum: f32,
    pub weight_decay: f32,
}

impl RunConfig {
    fn validate(self) -> Result<(), String> {
        if !(8..=256).contains(&self.channels)
            || !self.channels.is_multiple_of(8)
            || self.blocks > 24
            || !(1..=256).contains(&self.games)
            || !(1..=4096).contains(&self.simulations)
            || !(1..=100_000).contains(&self.updates)
            || !(1..=4096).contains(&self.batch)
            || !(1..=16).contains(&self.replay_cycles)
            || !(1..=10_000).contains(&self.max_plies)
        {
            return Err("native run configuration exceeds supported bounds".into());
        }
        Optimizer::new(self.learning_rate, self.momentum, self.weight_decay)?;
        Ok(())
    }

    fn bytes(self, runtime: Digest) -> Vec<u8> {
        let mut bytes = runtime.to_vec();
        bytes.extend(self.seed.to_le_bytes());
        for n in [
            self.channels,
            self.blocks,
            self.games,
            self.simulations,
            self.updates,
            self.batch,
            self.replay_cycles,
            self.max_plies,
        ] {
            bytes.extend(n.to_le_bytes());
        }
        for n in [self.learning_rate, self.momentum, self.weight_decay] {
            bytes.extend(n.to_le_bytes());
        }
        artifact::framed(CONFIG, bytes)
    }

    fn read(bytes: &[u8], runtime: Digest) -> Result<(Self, Digest), String> {
        let (mut r, id) = artifact::open_frame(CONFIG, bytes)?;
        if r.take::<32>()? != runtime {
            return Err("runtime differs from the immutable native run; recover with the original executable".into());
        }
        let c = Self {
            seed: r.long()?,
            channels: r.word()?,
            blocks: r.word()?,
            games: r.word()?,
            simulations: r.word()?,
            updates: r.word()?,
            batch: r.word()?,
            replay_cycles: r.word()?,
            max_plies: r.word()?,
            learning_rate: r.float()?,
            momentum: r.float()?,
            weight_decay: r.float()?,
        };
        r.done()?;
        c.validate()?;
        Ok((c, id))
    }

    fn start(self, cycle: u32) -> Vec<Start> {
        let mut rng = Random(self.seed ^ u64::from(cycle).wrapping_mul(0x5588_c2e3_0abe_f521));
        (0..self.games)
            .map(|_| Start::sample(rng.next_u64()))
            .collect()
    }

    fn initial(self, run: Digest) -> Result<Checkpoint, String> {
        let net = Network::seeded(
            features::layout(self.channels as usize, self.blocks as usize),
            self.seed ^ 0x0ad5_0a7c_7f96_dd19,
        )?;
        Ok(Checkpoint {
            net,
            optimizer: Optimizer::new(self.learning_rate, self.momentum, self.weight_decay)?,
            cycle: 0,
            run,
            parent: ZERO,
            replay: ZERO,
        })
    }
}

/// A writer lock excludes other handles. The mutex also excludes a second
/// advance through the same handle, including from its progress callback.
pub struct Writer {
    _lease: File,
    active: std::sync::Mutex<()>,
}

pub(super) struct Reader {
    _lease: File,
}

pub struct Run<L = Writer> {
    root: PathBuf,
    conf: RunConfig,
    id: Digest,
    lease: L,
}

/// Journal state after validating the last committed checkpoint. A replay
/// becomes eligible for learning only after full reconstruction.
enum NextStage {
    Act,
    Learn(Unpacked),
}

#[derive(Debug)]
pub struct Cycle {
    pub number: u32,
    pub positions: usize,
    pub mean_loss: BatchLoss,
    pub reused_replay: bool,
    pub replay_time: Duration,
    pub learner_time: Duration,
}

fn is_present(path: &Path) -> Result<bool, String> {
    path.try_exists().map_err(artifact::err)
}

pub fn runtime_id() -> Result<[u8; 32], String> {
    let exe = std::env::current_exe().map_err(artifact::err)?;
    Ok(artifact::sha256(&artifact::read(&exe)?))
}

impl Run {
    /// Create a fresh run or recover its immutable configuration. Locking is
    /// process-scoped; an interrupted publisher does not leave a stale lease.
    pub fn open(root: &Path, new: Option<RunConfig>) -> Result<Self, String> {
        if let Some(c) = new {
            c.validate()?;
        }
        if new.is_some() {
            fs::create_dir_all(root).map_err(artifact::err)?;
        }
        let manifest = root.join("run.native");
        if new.is_none() && !is_present(&manifest)? {
            return Err("native run manifest does not exist".into());
        }
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(root.join(".native.lock"))
            .map_err(artifact::err)?;
        lock.try_lock()
            .map_err(|e| format!("cannot acquire native run lease: {e}"))?;
        let runtime = runtime_id()?;
        if let Some(c) = new {
            if is_present(&manifest)? {
                return Err("native run already exists; use run to resume".into());
            }
            for entry in fs::read_dir(root).map_err(artifact::err)? {
                let name = entry.map_err(artifact::err)?.file_name();
                if name != ".native.lock" && !name.to_string_lossy().starts_with(".run.native.tmp.")
                {
                    return Err("fresh native run needs an empty output directory".into());
                }
            }
            artifact::publish(&manifest, &c.bytes(runtime))?;
        }
        let (conf, id) = RunConfig::read(&artifact::read(&manifest)?, runtime)?;
        let run = Self {
            root: root.into(),
            conf,
            id,
            lease: Writer {
                _lease: lock,
                active: std::sync::Mutex::new(()),
            },
        };
        if !is_present(&run.weights(0))? {
            if run.highest()? != 0 || is_present(&run.replay(1))? {
                return Err("missing initial checkpoint in a nonempty run".into());
            }
            artifact::publish(&run.weights(0), &conf.initial(id)?.bytes())?;
        }
        Ok(run)
    }
}

impl<L> Run<L> {
    pub(super) fn weights(&self, c: u32) -> PathBuf {
        self.root.join(format!("weights-{c:06}.native"))
    }
    fn replay(&self, c: u32) -> PathBuf {
        self.root.join(format!("replay-{c:06}.native"))
    }

    fn highest(&self) -> Result<u32, String> {
        let mut highest = 0;
        let mut replays = Vec::new();
        for entry in fs::read_dir(&self.root).map_err(artifact::err)? {
            let name = entry.map_err(artifact::err)?.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some(stem) = name.strip_suffix(".native") else {
                continue;
            };
            let (weights, n) = if let Some(n) = stem.strip_prefix("weights-") {
                (true, n)
            } else if let Some(n) = stem.strip_prefix("replay-") {
                (false, n)
            } else {
                continue;
            };
            let c: u32 = n
                .parse()
                .map_err(|_| format!("invalid native stage name {name}"))?;
            if n != format!("{c:06}") || (!weights && c == 0) || c > 1_000_000 {
                return Err(format!("invalid native stage name {name}"));
            }
            if weights {
                highest = highest.max(c);
            } else {
                replays.push(c);
            }
        }
        if replays.into_iter().any(|c| c > highest + 1) {
            return Err("orphaned replay beyond next cycle".into());
        }
        Ok(highest)
    }

    pub(super) fn load_replay(&self, cycle: u32, actor: Digest) -> Result<Unpacked, String> {
        let r = replay::unpack(
            &artifact::read(&self.replay(cycle))?,
            cycle,
            self.conf.simulations,
            self.conf.games,
            self.conf.max_plies,
        )?;
        if r.actor != actor || r.starts != self.conf.start(cycle) {
            return Err(format!(
                "replay {cycle} does not belong to this actor or root schedule"
            ));
        }
        Ok(r)
    }

    pub(super) fn load_chain(&self) -> Result<(Checkpoint, Vec<Digest>), String> {
        let last = self.highest()?;
        let mut chain = Vec::new();
        let mut previous = ZERO;
        let initial = self.conf.initial(self.id)?.bytes();
        if artifact::read(&self.weights(0))? != initial {
            return Err("initial weights do not match the immutable initialization".into());
        }
        let mut result = None;
        for cycle in 0..=last {
            // Check each replay fully, not just the stored winner or digest.
            let replay = if cycle == 0 {
                ZERO
            } else {
                self.load_replay(cycle, previous)?.id
            };
            let (cp, id) = Checkpoint::load(&self.weights(cycle))?;
            if cp.cycle != cycle
                || cp.run != self.id
                || cp.parent != previous
                || cp.replay != replay
                || cp.net.layout()
                    != features::layout(self.conf.channels as usize, self.conf.blocks as usize)
                || cp.optimizer.updates() != u64::from(cycle) * u64::from(self.conf.updates)
                || (
                    cp.optimizer.learning_rate,
                    cp.optimizer.momentum,
                    cp.optimizer.weight_decay,
                ) != (
                    self.conf.learning_rate,
                    self.conf.momentum,
                    self.conf.weight_decay,
                )
            {
                return Err(format!(
                    "native checkpoint lineage/configuration mismatch at cycle {cycle}"
                ));
            }
            previous = id;
            chain.push(id);
            result = Some(cp);
        }
        Ok((result.expect("nonempty checkpoint chain"), chain))
    }

    fn next_stage(&self, cycle: u32, parent: Digest) -> Result<NextStage, String> {
        if is_present(&self.replay(cycle))? {
            Ok(NextStage::Learn(self.load_replay(cycle, parent)?))
        } else {
            Ok(NextStage::Act)
        }
    }
}

impl Run {
    fn ensure_actor(
        &self,
        cp: &Checkpoint,
        parent: Digest,
        stop: &dyn Fn() -> bool,
    ) -> Result<(Unpacked, bool), String> {
        let cycle = cp.cycle + 1;
        match self.next_stage(cycle, parent)? {
            NextStage::Learn(replay) => Ok((replay, true)),
            NextStage::Act => {
                let starts = self.conf.start(cycle);
                publish_self_play(
                    &self.replay(cycle),
                    cp,
                    parent,
                    &starts,
                    self.conf.simulations,
                    self.conf.max_plies,
                    stop,
                )?;
                Ok((self.load_replay(cycle, parent)?, false))
            }
        }
    }

    /// Run through the requested total cycle count (not that many more cycles).
    pub fn advance(
        &self,
        target: u32,
        stop: &dyn Fn() -> bool,
        mut progress: impl FnMut(Cycle),
    ) -> Result<u32, String> {
        if target > 1_000_000 {
            return Err("too many native cycles".into());
        }
        let _guard = self
            .lease
            .active
            .try_lock()
            .map_err(|_| "native run already advancing or interrupted")?;
        let (mut cp, mut chain) = self.load_chain()?;
        if cp.cycle >= target {
            return Ok(cp.cycle);
        }
        while cp.cycle < target {
            if stop() {
                return Err("native run cancelled".into());
            }
            let cycle = cp.cycle + 1;
            let parent = *chain.last().unwrap();
            let acting = Instant::now();
            let (newest, reused_replay) = self.ensure_actor(&cp, parent, stop)?;
            let replay_time = acting.elapsed();
            let learning = Instant::now();
            let positions = newest.samples.len();
            let replay_id = newest.id;
            let mut samples = newest.samples;
            let first = cycle.saturating_sub(self.conf.replay_cycles - 1).max(1);
            for old in first..cycle {
                samples.extend(self.load_replay(old, chain[old as usize - 1])?.samples);
            }
            let n = f64::from(self.conf.updates);
            let mut loss = BatchLoss::default();
            let mut rng =
                Random(self.conf.seed ^ u64::from(cycle).wrapping_mul(0xb169_d475_d91a_295f));
            for _ in 0..self.conf.updates {
                if stop() {
                    return Err("native learner cancelled before checkpoint publication".into());
                }
                let batch = (0..self.conf.batch)
                    .map(|_| &samples[rng.index(samples.len())])
                    .collect::<Vec<_>>();
                let l = train(&mut cp, &batch)?;
                loss.policy += l.policy / n;
                loss.value += l.value / n;
            }
            cp.cycle = cycle;
            cp.parent = parent;
            cp.replay = replay_id;
            if stop() {
                return Err("cancelled before native checkpoint publication".into());
            }
            let bytes = cp.bytes();
            artifact::publish(&self.weights(cycle), &bytes)?;
            // Validate the committed file; the next actor uses the loaded model.
            let (loaded, id) = Checkpoint::load(&self.weights(cycle))?;
            cp = loaded;
            chain.push(id);
            progress(Cycle {
                number: cycle,
                positions,
                mean_loss: loss,
                reused_replay,
                replay_time,
                learner_time: learning.elapsed(),
            });
        }
        Ok(cp.cycle)
    }
}

pub(super) fn publish_self_play(
    path: &Path,
    cp: &Checkpoint,
    parent: Digest,
    starts: &[Start],
    simulations: u32,
    max_plies: u32,
    stop: &dyn Fn() -> bool,
) -> Result<(), String> {
    let cycle = cp.cycle.checked_add(1).ok_or("cycle overflow")?;
    let search = config(simulations, true);
    let mut output = Vec::new();
    // Limit the number of simultaneously resident search trees.
    for batch in starts.chunks(8) {
        let games = games(batch)?;
        let mut model = Model::Network(&cp.net, false);
        output.extend(self_play::play(
            &games,
            search,
            1.0,
            max_plies as usize,
            &mut model,
            stop,
        )?);
    }
    let bytes = replay::pack(cycle, parent, simulations, starts, &output)?;
    if stop() {
        return Err("cancelled before native replay publication".into());
    }
    artifact::publish(path, &bytes)
}

pub(super) fn train(cp: &mut Checkpoint, samples: &[&Sample]) -> Result<BatchLoss, String> {
    let enc = samples
        .iter()
        .map(|s| features::encode(&s.position, &s.actions))
        .collect::<Result<Vec<_>, _>>()?;
    let rows = enc.iter().map(|e| e.rows()).collect::<Vec<_>>();
    let batch = enc
        .iter()
        .zip(&rows)
        .zip(samples)
        .map(|((e, actions), s)| TrainingRow {
            spatial: &e.spatial,
            global: &e.global,
            actions,
            visits: &s.visits,
            outcome: s.outcome,
        })
        .collect::<Vec<_>>();
    cp.optimizer.step(&mut cp.net, &batch)
}

pub(super) fn config(simulations: u32, noise: bool) -> Config {
    Config {
        simulations,
        c_puct: 1.5,
        seed: 0xebd9_bc72_a686_9c10,
        root_noise: noise.then_some(RootNoise {
            weight: 0.25,
            total_concentration: 10.0,
        }),
    }
}

pub(super) fn games(
    starts: &[Start],
) -> Result<Vec<self_play::Game<crate::position::NativePosition>>, String> {
    starts
        .iter()
        .map(|s| {
            Ok(self_play::Game {
                start: s.position()?,
                seed: s.seed,
            })
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub struct Verification {
    pub cycles: u32,
    pub accepted_games: u64,
    pub learner_updates: u64,
    pub pending_positions: Option<usize>,
}

/// Read only: no missing stages are regenerated by verification.
pub fn verify(root: &Path) -> Result<Verification, String> {
    let run = Run::open_reader(root)?;
    let (cp, chain) = run.load_chain()?;
    let pending_positions = match run.next_stage(cp.cycle + 1, *chain.last().unwrap())? {
        NextStage::Act => None,
        NextStage::Learn(replay) => Some(replay.samples.len()),
    };
    Ok(Verification {
        cycles: cp.cycle,
        accepted_games: u64::from(cp.cycle) * u64::from(run.conf.games),
        learner_updates: cp.optimizer.updates(),
        pending_positions,
    })
}

impl Run {
    pub(super) fn open_reader(root: &Path) -> Result<Run<Reader>, String> {
        let (conf, id) =
            RunConfig::read(&artifact::read(&root.join("run.native"))?, runtime_id()?)?;
        let lease = File::open(root.join(".native.lock")).map_err(artifact::err)?;
        lease
            .try_lock_shared()
            .map_err(|e| format!("cannot acquire native reader lease: {e}"))?;
        Ok(Run {
            root: root.into(),
            conf,
            id,
            lease: Reader { _lease: lease },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn scratch(name: &str) -> PathBuf {
        let base =
            std::env::var_os("TEST_TMPDIR").expect("run native artifact tests through Bazel");
        PathBuf::from(base).join(name)
    }

    fn small(seed: u64) -> RunConfig {
        RunConfig {
            seed,
            channels: 8,
            blocks: 0,
            games: 1,
            simulations: 2,
            updates: 2,
            batch: 1,
            replay_cycles: 2,
            max_plies: 1024,
            learning_rate: 0.001,
            momentum: 0.9,
            weight_decay: 0.0001,
        }
    }

    #[test]
    fn one_simulation_opponent_value_cannot_affect_the_searching_player() {
        use crate::native::{arena, ArenaAgent, ArenaMode};
        let dir = scratch("arena-isolation");
        let run = Run::open(&dir, Some(small(39))).unwrap();
        let weights = run.weights(0);
        let play = |mode| {
            arena(
                [
                    ArenaAgent {
                        checkpoint: Some(&weights),
                        mode: ArenaMode::Search,
                        simulations: 8,
                    },
                    ArenaAgent {
                        checkpoint: Some(&weights),
                        mode,
                        simulations: 1,
                    },
                ],
                55,
                2,
                1024,
                &|| false,
            )
            .unwrap()
        };
        // One simulation always plays the first selected edge. Its leaf value
        // cannot affect the opponent's move or leak into our own search.
        let normal = play(ArenaMode::Search);
        let zero = play(ArenaMode::ZeroValue);
        assert_eq!(normal.points, zero.points);
        assert_eq!(normal.visits, zero.visits);
    }

    #[test]
    fn interrupted_stages_recover_without_new_games_and_reproduce_exact_weights() {
        let dir = scratch("native-recovery");
        let config = small(39);
        let run = Run::open(&dir, Some(config)).unwrap();
        assert!(Run::open(&dir, None).is_err());
        assert!(verify(&dir).is_err());
        let nested = || {
            assert!(run
                .advance(0, &|| false, |_| {})
                .unwrap_err()
                .contains("already advancing"));
            true
        };
        assert!(run
            .advance(1, &nested, |_| unreachable!())
            .unwrap_err()
            .contains("cancelled"));
        let parent = run.load_chain().unwrap();
        assert!(run.ensure_actor(&parent.0, parent.1[0], &|| true).is_err());
        assert!(!run.replay(1).exists());
        run.ensure_actor(&parent.0, parent.1[0], &|| false).unwrap();
        let actor_bytes = artifact::read(&run.replay(1)).unwrap();
        drop(run);
        let before = verify(&dir).unwrap();
        assert_eq!(
            (before.cycles, before.accepted_games, before.learner_updates),
            (0, 0, 0)
        );
        assert!(before.pending_positions.is_some_and(|n| n > 0));

        let run = Run::open(&dir, None).unwrap();
        let calls = Cell::new(0);
        let stop = || {
            calls.set(calls.get() + 1);
            calls.get() > 2
        };
        // Existing replay, then one SGD step, then interruption.
        assert!(run
            .advance(1, &stop, |_| panic!("partial checkpoint committed"))
            .unwrap_err()
            .contains("learner cancelled"));
        assert!(!run.weights(1).exists());
        assert_eq!(artifact::read(&run.replay(1)).unwrap(), actor_bytes);
        drop(run);
        let resumed = Run::open(&dir, None).unwrap();
        assert_eq!(
            resumed
                .advance(2, &|| false, |c| assert!(
                    c.mean_loss.policy.is_finite() && c.mean_loss.value.is_finite()
                ))
                .unwrap(),
            2
        );
        assert_eq!(artifact::read(&resumed.replay(1)).unwrap(), actor_bytes);
        let control = Run::open(&scratch("native-uninterrupted"), Some(config)).unwrap();
        control.advance(2, &|| false, |_| {}).unwrap();
        for cycle in 1..=2 {
            assert_eq!(
                artifact::read(&resumed.replay(cycle)).unwrap(),
                artifact::read(&control.replay(cycle)).unwrap()
            );
            assert_eq!(
                artifact::read(&resumed.weights(cycle)).unwrap(),
                artifact::read(&control.weights(cycle)).unwrap()
            );
        }
        let second = resumed
            .load_replay(2, resumed.load_chain().unwrap().1[1])
            .unwrap();
        assert!(!second.samples.is_empty());
        let initial = Checkpoint::load(&resumed.weights(0)).unwrap().0;
        let learned = Checkpoint::load(&resumed.weights(2)).unwrap().0;
        assert_ne!(initial.net.weights(), learned.net.weights());
        assert!(resumed
            .advance(2, &|| false, |_| panic!("existing checkpoint repeated"))
            .is_ok());
        drop(resumed);
        assert_eq!(
            verify(&dir).unwrap(),
            Verification {
                cycles: 2,
                accepted_games: 2,
                learner_updates: 4,
                pending_positions: None
            }
        );
    }

    #[test]
    fn corruption_cross_run_replay_and_foreign_runtime_fail_closed() {
        let config = small(77);
        let d = scratch("native-corruption");
        let run = Run::open(&d, Some(config)).unwrap();
        let other = Run::open(&scratch("native-foreign"), Some(small(81))).unwrap();
        let (cp, chain) = other.load_chain().unwrap();
        other.ensure_actor(&cp, chain[0], &|| false).unwrap();
        fs::copy(other.replay(1), run.replay(1)).unwrap();
        assert!(run
            .advance(1, &|| false, |_| unreachable!())
            .unwrap_err()
            .contains("does not belong"));
        assert!(!run.weights(1).exists());
        let file = run.replay(1);
        drop(run);
        let mut bytes = fs::read(&file).unwrap();
        bytes[34] ^= 1;
        fs::write(&file, bytes).unwrap();
        assert!(verify(&d).unwrap_err().contains("digest"));
        fs::write(d.join("run.native"), config.bytes([0x22; 32])).unwrap();
        assert!(verify(&d).unwrap_err().contains("immutable native run"));
    }
}
