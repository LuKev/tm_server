use engine::native::{
    arena_with_profile, probe, runtime_id, verify, ArenaAgent, ArenaMode, Run, RunConfig,
};
use engine::rounds::SetupProfile;
use std::{collections::BTreeMap, env, path::Path, process::ExitCode, str::FromStr};

const HELP: &str = "Native Terra Mystica AlphaZero engine (assigned factions, base map, 1v1)
  init DIR [--seed N] [--channels N] [--blocks N] [--games N] [--simulations N]
           [--updates N] [--batch N] [--replay-cycles N] [--max-plies N]
           [--learning-rate F] [--momentum F] [--weight-decay F]
  run DIR --cycles N                 total cycle target; safe to repeat after interruption
  verify DIR                         validate natural replay and checkpoint lineage
  reinforce OUT [--parent PATH] --seed N --games N --updates N --learning-rate F
                [--recipe linear|baseline|local|inventory|faction|dense|entropy|slow|board|guided|paired|spatial|ranked|ppo|links|competitive|tempered|barrier|episodic|margin]
                tempered uses competitive rules and temperature 1.5 in self-play only.
                barrier replaces competitive entropy with a uniform log barrier.
                episodic perturbs competitive move-class biases per seat per self-play game.
                margin weights competitive pairs by the difference in final VP margins.
                Dense actors (including margin and guided) sample complete payment plans.
                Their TMPGT002 tapes index plans, not individual native moves.
  branch OUT --source PATH --recipe board|guided|paired|spatial|ranked|ppo|links|competitive|tempered|barrier|episodic|margin --learning-rate F
  expand-board OUT --source PATH     extend a trained entropy checkpoint with board inputs
  reproduce OUT [same options]       regenerate and compare the tape and checkpoint
  export OUT --source PATH [--average PATH] [--temperature F]   play-only actor
  arena CANDIDATE BASELINE --seed N --pairs N --simulations N [--max-plies N]
        [--profile base|competitive] (competitive if either actor was trained with that recipe)
        [--candidate-mode MODE] [--baseline-mode MODE] [--baseline-simulations N] [--openings true]
        MODE is search, zero-value, policy, actor, actor-zero, rollout:N or uniform; use '-' for uniform weights.
        rollout:N compares up to N actor moves by terminal play (0 PUCT simulations).
        actor uses a REINFORCE checkpoint (learned value if present; 0 sims = raw policy).
  probe DIR --cycle N --position N --simulations N --nodes N --depth N
                                     read-only exact search at a verified replay position";

struct Flags(BTreeMap<String, String>);

impl Flags {
    fn new(args: &[String]) -> Result<Self, String> {
        let mut out = BTreeMap::new();
        let mut pairs = args.chunks_exact(2);
        if !pairs.remainder().is_empty() {
            return Err("expected a value for each named option".into());
        }
        for p in &mut pairs {
            if !p[0].starts_with("--") || out.insert(p[0].clone(), p[1].clone()).is_some() {
                return Err(format!("invalid or repeated option {}", p[0]));
            }
        }
        Ok(Self(out))
    }

    fn get<T: FromStr>(&mut self, flag: &str, default: Option<T>) -> Result<T, String> {
        match self.0.remove(flag) {
            Some(s) => s
                .parse()
                .map_err(|_| format!("invalid value for {flag}: {s}")),
            None => default.ok_or_else(|| format!("expected {flag}")),
        }
    }

    fn done(self) -> Result<(), String> {
        if let Some((unknown, _)) = self.0.first_key_value() {
            return Err(format!("unknown option {unknown}"));
        }
        Ok(())
    }
}

fn hex<const N: usize>(hash: [u8; N]) -> String {
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

fn mode(x: String) -> Result<ArenaMode, String> {
    match x.as_str() {
        "search" => Ok(ArenaMode::Search),
        "zero-value" => Ok(ArenaMode::ZeroValue),
        "policy" => Ok(ArenaMode::Policy),
        "actor" => Ok(ArenaMode::Actor),
        "actor-zero" => Ok(ArenaMode::ActorZero),
        _ if x.starts_with("rollout:") => Ok(ArenaMode::Rollout(
            x[8..].parse().map_err(|_| "invalid rollout width")?,
        )),
        "uniform" => Ok(ArenaMode::Uniform),
        _ => Err(format!("unknown arena mode {x}")),
    }
}

fn execute(args: &[String]) -> Result<(), String> {
    if args == ["--help"] || args == ["help"] || args.is_empty() {
        println!("{HELP}");
        return Ok(());
    }
    let [command, direct, rest @ ..] = args else {
        return Err(HELP.into());
    };
    let path = Path::new(direct);
    let stop = || false; // Process interruption leaves only committed stage files visible.
    match command.as_str() {
        "branch" => {
            use engine::native::reinforce::{branch, Recipe};
            let mut f = Flags::new(rest)?;
            let source: String = f.get("--source", None)?;
            let recipe = match f.get::<String>("--recipe", None)?.as_str() {
                "board" => Recipe::Board,
                "guided" => Recipe::Guided,
                "paired" => Recipe::Paired,
                "spatial" => Recipe::Spatial,
                "ranked" => Recipe::Ranked,
                "ppo" => Recipe::Ppo,
                "links" => Recipe::Links,
                "competitive" => Recipe::Competitive,
                "tempered" => Recipe::Tempered,
                "barrier" => Recipe::Barrier,
                "episodic" => Recipe::Episodic,
                "margin" => Recipe::Margin,
                _ => return Err("invalid board branch".into()),
            };
            let rate = f.get("--learning-rate", None)?;
            f.done()?;
            println!(
                "branch={}",
                hex(branch(path, Path::new(&source), recipe, rate)?)
            );
        }
        "expand-board" => {
            let mut f = Flags::new(rest)?;
            let source: String = f.get("--source", None)?;
            f.done()?;
            let id = engine::native::reinforce::expand_board(path, Path::new(&source))?;
            println!("board={}", hex(id));
        }
        "export" => {
            let mut f = Flags::new(rest)?;
            let source: String = f.get("--source", None)?;
            let other = f.0.remove("--average");
            let temperature = f.get("--temperature", Some(1.0))?;
            f.done()?;
            let id = engine::native::reinforce::export(
                path,
                Path::new(&source),
                other.as_deref().map(Path::new),
                temperature,
            )?;
            println!("play={}", hex(id));
        }
        "reinforce" | "reproduce" => {
            let mut f = Flags::new(rest)?;
            let parent = f.0.remove("--parent");
            let seed = f.get("--seed", None)?;
            let games = f.get("--games", None)?;
            let updates = f.get("--updates", None)?;
            let rate = f.get("--learning-rate", None)?;
            use engine::native::reinforce::Recipe;
            let recipe = match f.0.remove("--recipe").as_deref() {
                None | Some("linear") => Recipe::Linear,
                Some("baseline") => Recipe::Baseline,
                Some("local") => Recipe::Local,
                Some("inventory") => Recipe::Inventory,
                Some("faction") => Recipe::Faction,
                Some("dense") => Recipe::Dense,
                Some("entropy") => Recipe::Entropy,
                Some("slow") => Recipe::SlowDense,
                Some("board") => Recipe::Board,
                Some("guided") => Recipe::Guided,
                Some("paired") => Recipe::Paired,
                Some("spatial") => Recipe::Spatial,
                Some("ranked") => Recipe::Ranked,
                Some("ppo") => Recipe::Ppo,
                Some("links") => Recipe::Links,
                Some("competitive") => Recipe::Competitive,
                Some("tempered") => Recipe::Tempered,
                Some("barrier") => Recipe::Barrier,
                Some("episodic") => Recipe::Episodic,
                Some("margin") => Recipe::Margin,
                _ => return Err("unknown self-play recipe".into()),
            };
            f.done()?;
            let stats = engine::native::reinforce::segment(
                path,
                parent.as_deref().map(Path::new),
                engine::native::reinforce::Training {
                    seed,
                    games,
                    rate,
                    updates,
                    recipe,
                },
                command == "reproduce",
            )?;
            println!(
                "runtime={} updates={} natural_games={} decisions={} draws={}",
                hex(runtime_id()?),
                stats.updates,
                stats.games,
                stats.decisions,
                stats.draws
            );
            if recipe == Recipe::Guided || recipe.is_paired() {
                println!(
                    "searches={} changes={} margin_ties={}",
                    stats.searches, stats.changes, stats.margin_ties
                );
            }
            if recipe == Recipe::Ppo {
                println!(
                    "replayed={} clipped={} replay_kl_sum={}",
                    stats.replayed, stats.clipped, stats.replay_kl
                );
            }
        }
        "init" => {
            let mut f = Flags::new(rest)?;
            let cfg = RunConfig {
                seed: f.get("--seed", None)?,
                channels: f.get("--channels", Some(128))?,
                blocks: f.get("--blocks", Some(10))?,
                games: f.get("--games", Some(32))?,
                simulations: f.get("--simulations", Some(32))?,
                updates: f.get("--updates", Some(100))?,
                batch: f.get("--batch", Some(32))?,
                replay_cycles: f.get("--replay-cycles", Some(4))?,
                max_plies: f.get("--max-plies", Some(1024))?,
                learning_rate: f.get("--learning-rate", Some(0.0001))?,
                momentum: f.get("--momentum", Some(0.9))?,
                weight_decay: f.get("--weight-decay", Some(0.0001))?,
            };
            f.done()?;
            Run::open(path, Some(cfg))?;
            println!(
                "initialized cycle 0 runtime={}: {cfg:?}",
                hex(runtime_id()?)
            );
        }
        "run" => {
            let mut f = Flags::new(rest)?;
            let cycles = f.get("--cycles", None)?;
            f.done()?;
            let n = Run::open(path, None)?.advance(cycles, &stop, |c| {
                println!(
                    "committed cycle={} positions={} policy_loss={:.8} value_loss={:.8} reused_replay={} replay_seconds={:.3} learner_seconds={:.3}",
                    c.number, c.positions, c.mean_loss.policy, c.mean_loss.value, c.reused_replay, c.replay_time.as_secs_f64(), c.learner_time.as_secs_f64(),
                );
            })?;
            println!("verified through cycle {n}");
        }
        "verify" if rest.is_empty() => {
            let v = verify(path)?;
            println!(
                "cycles={} natural_games={} learner_updates={} pending_positions={:?}",
                v.cycles, v.accepted_games, v.learner_updates, v.pending_positions
            );
        }
        "arena" => {
            let [baseline, flags @ ..] = rest else {
                return Err(HELP.into());
            };
            let mut f = Flags::new(flags)?;
            let seed = f.get("--seed", None)?;
            let pairs = f.get("--pairs", None)?;
            let candidate_mode = mode(f.get("--candidate-mode", Some("search".into()))?)?;
            let baseline_mode = mode(f.get("--baseline-mode", Some("search".into()))?)?;
            let default_sims = |m| {
                matches!(
                    m,
                    ArenaMode::Policy | ArenaMode::Uniform | ArenaMode::Rollout(_)
                )
                .then_some(0)
            };
            let sims = f.get("--simulations", default_sims(candidate_mode))?;
            let baseline_sims = f.get(
                "--baseline-simulations",
                default_sims(baseline_mode).or(Some(sims)),
            )?;
            let limit = f.get("--max-plies", Some(1024))?;
            let openings: bool = f.get("--openings", Some(false))?;
            let profile = match f.0.remove("--profile").as_deref() {
                None => None,
                Some("base") => Some(SetupProfile::Base),
                Some("competitive") => Some(SetupProfile::Competitive),
                _ => return Err("unknown arena profile".into()),
            };
            f.done()?;
            let a = arena_with_profile(
                [
                    ArenaAgent {
                        checkpoint: (direct != "-").then_some(path),
                        mode: candidate_mode,
                        simulations: sims,
                    },
                    ArenaAgent {
                        checkpoint: (baseline != "-").then_some(Path::new(baseline)),
                        mode: baseline_mode,
                        simulations: baseline_sims,
                    },
                ],
                seed,
                pairs,
                limit,
                profile,
                &stop,
            )?;
            let profile = match a.profile {
                SetupProfile::Base => "",
                SetupProfile::Competitive => " profile=competitive",
            };
            println!("runtime={} candidate={} baseline={} seed={seed} simulations={sims} baseline_simulations={baseline_sims} candidate_mode={candidate_mode:?} baseline_mode={baseline_mode:?} pairs={pairs} natural_games={} decisions={} candidate_visits={} baseline_visits={}{profile}", hex(runtime_id()?), hex(a.candidate), hex(a.baseline), a.pairs.len()*2, a.decisions,a.visits[0],a.visits[1]);
            if [candidate_mode, baseline_mode]
                .iter()
                .any(|m| matches!(m, ArenaMode::Rollout(_)))
            {
                println!(
                    "candidate_rollout_steps={} baseline_rollout_steps={}",
                    a.rollout_steps[0], a.rollout_steps[1]
                );
            }
            let mut counts = [0; 3];
            for (i, (pair, vp)) in a.pairs.iter().zip(&a.points).enumerate() {
                print!(
                    "pair={} candidate_first={:?} candidate_second={:?} candidate_first_vp={}:{} candidate_second_vp={}:{}",
                    i + 1,
                    pair[0],
                    pair[1], vp[0][0],vp[0][1],vp[1][0],vp[1][1],
                );
                if a.profile == SetupProfile::Competitive {
                    print!(" shipping_card_drawn={}", a.bonus_cards[i].contains(&9));
                }
                if openings {
                    for (seat, label) in ["first", "second"].into_iter().enumerate() {
                        print!(" {label}_faction={:?}", a.openings[i][0][seat].faction);
                        for (agent, game) in [("candidate", seat), ("baseline", 1 - seat)] {
                            let o = a.openings[i][game][seat];
                            let key = format!("{agent}_{label}");
                            print!(" {key}_temples_r2={} {key}_stronghold_round={} {key}_stronghold_legal_r2={} {key}_temple_over_stronghold_r2={}",
                                o.early_temples, o.stronghold_round.unwrap_or(0),
                                o.early_stronghold_legal, o.temple_over_stronghold);
                            print!(" {key}_towns={} {key}_river_towns={} {key}_river_town_available={}",
                                o.towns, o.river_towns, o.river_town_available);
                            if a.profile == SetupProfile::Competitive {
                                for tile in engine::game::TownTile::PLAYABLE {
                                    print!(" {key}_town_{tile:?}={}", o.town_tiles[tile as usize]);
                                }
                            }
                        }
                    }
                }
                println!();
                for outcome in pair {
                    counts[(*outcome as i8 + 1) as usize] += 1;
                }
            }
            let score = (counts[2] as f64 + 0.5 * counts[1] as f64) / (2.0 * f64::from(pairs));
            let half = (40.0_f64.ln() / (2.0 * f64::from(pairs))).sqrt();
            println!(
                "candidate_wins={} draws={} losses={} score={score:.6} paired_95=[{:.6},{:.6}]",
                counts[2],
                counts[1],
                counts[0],
                (score - half).max(0.0),
                (score + half).min(1.0)
            );
        }
        "probe" => {
            let mut f = Flags::new(rest)?;
            let cycle = f.get("--cycle", None)?;
            let i = f.get("--position", None)?;
            let sims = f.get("--simulations", None)?;
            let limits = engine::exact::Limits {
                nodes: f.get("--nodes", None)?,
                depth: f.get("--depth", None)?,
            };
            f.done()?;
            let result = probe(path, cycle, i, sims, limits)?;
            println!("diagnostic_only=true cycle={cycle} position={i} state={} owner={:?} prediction={} policy={} search={} zero_value={} nodes={} cutoffs={}", hex(result.key),result.decision,result.prediction,hex(result.policy.bytes()),hex(result.normal.bytes()),hex(result.zero_value.bytes()),result.exact.nodes,result.exact.cutoffs);
            for (action, outcome) in result.exact.actions {
                println!(
                    "action={} outcome={}",
                    hex(action.bytes()),
                    outcome.map_or("Unknown".to_owned(), |o| format!("{o:?}"))
                );
            }
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match execute(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tm_az: {e}");
            ExitCode::FAILURE
        }
    }
}
