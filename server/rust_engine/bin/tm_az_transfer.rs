use engine::native::transfer::{self, FitArm, FitConfig, FoldMetrics, ReplayBudget, Shard};
use std::{
    env,
    path::{Path, PathBuf},
    process::ExitCode,
    str::FromStr,
};

fn hex(bytes: [u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn digest(value: &str) -> Result<[u8; 32], String> {
    if value.len() != 64 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("expected SHA-256".into());
    }
    let mut out = [0; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&value[i * 2..i * 2 + 2], 16).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

fn number<T: FromStr>(value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("invalid integer: {value}"))
}

fn metrics(f: FoldMetrics) -> String {
    format!(
        r#"{{"positions":{},"nonforced":{},"policy_kl":{},"value_mse":{}}}"#,
        f.positions, f.nonforced, f.policy_kl, f.value_mse
    )
}

fn arm(a: FitArm) -> String {
    format!(
        r#"{{"learning_rate":{},"updates":{},"sha256":"{}","training":{},"validation":{}}}"#,
        a.learning_rate,
        a.updates,
        hex(a.digest),
        metrics(a.train),
        metrics(a.validation)
    )
}

fn replay(args: &[String]) -> Result<(), String> {
    let [parent, sha, seed, games, sims, output] = args else {
        return Err("expected replay PARENT SHA SEED GAMES SIMS OUTPUT".into());
    };
    let parent_id = digest(sha)?;
    let seed = number(seed)?;
    let budget = ReplayBudget {
        games: number(games)?,
        simulations: number(sims)?,
    };
    let r = transfer::generate(
        Path::new(parent),
        parent_id,
        seed,
        budget,
        Path::new(output),
    )?;
    println!(
        r#"{{"parent":"{}","sha256":"{}","seed":{},"games":{},"simulations":{},"positions":{}}}"#,
        hex(parent_id),
        hex(r.digest),
        seed,
        budget.games,
        budget.simulations,
        r.positions
    );
    Ok(())
}

fn fit(args: &[String]) -> Result<(), String> {
    let [parent, sha, split, sample, validation, games, sims, rates, output, entries @ ..] = args
    else {
        return Err("expected fit PARENT SHA SPLIT_SEED SAMPLE_SEED VALIDATION_GAMES GAMES_PER_SHARD SIMS LR[,LR...] OUTPUT_DIR [SEED SHA SHARD]...".into());
    };
    if entries.is_empty() || !entries.len().is_multiple_of(3) {
        return Err("fit requires one or more SEED SHA SHARD triples".into());
    }
    let parent_id = digest(sha)?;
    let config = FitConfig {
        budget: ReplayBudget {
            games: number(games)?,
            simulations: number(sims)?,
        },
        split_seed: number(split)?,
        sample_seed: number(sample)?,
        validation_games: number(validation)?,
        learning_rates: rates
            .split(',')
            .map(|r| {
                r.parse::<f32>()
                    .map_err(|_| format!("invalid learning rate: {r}"))
            })
            .collect::<Result<Vec<_>, _>>()?,
    };
    let shards = entries
        .chunks_exact(3)
        .map(|e| {
            Ok(Shard {
                seed: number(&e[0])?,
                digest: digest(&e[1])?,
                path: PathBuf::from(&e[2]),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let r = transfer::fit(
        Path::new(parent),
        parent_id,
        &shards,
        &config,
        Path::new(output),
    )?;
    let arms = r.arms.into_iter().map(arm).collect::<Vec<_>>().join(",");
    println!(
        concat!(
            r#"{{"parent":"{}","dataset":"{}","training_games":{:?},"validation_games":{:?},"#,
            r#""overlapping_validation_positions":{},"parent_training":{},"parent_validation":{},"arms":[{}]}}"#
        ),
        hex(parent_id),
        hex(r.dataset),
        r.training_games,
        r.validation_games,
        r.overlapping_validation_positions,
        metrics(r.parent_train),
        metrics(r.parent_validation),
        arms
    );
    Ok(())
}

fn score(args: &[String]) -> Result<(), String> {
    let [teacher, sha, seed, games, sims, replay, replay_sha, model] = args else {
        return Err("expected score TEACHER SHA SEED GAMES SIMS SHARD SHARD_SHA MODEL".into());
    };
    let teacher_id = digest(sha)?;
    let budget = ReplayBudget {
        games: number(games)?,
        simulations: number(sims)?,
    };
    let shard = Shard {
        seed: number(seed)?,
        digest: digest(replay_sha)?,
        path: PathBuf::from(replay),
    };
    let (model_id, report) = transfer::score(
        Path::new(teacher),
        teacher_id,
        budget,
        &shard,
        Path::new(model),
    )?;
    println!(
        r#"{{"model":"{}","teacher":"{}","replay":"{}","metrics":{}}}"#,
        hex(model_id),
        hex(teacher_id),
        hex(shard.digest),
        metrics(report)
    );
    Ok(())
}

fn execute(args: &[String]) -> Result<(), String> {
    match args {
        [cmd, rest @ ..] if cmd == "replay" => replay(rest),
        [cmd, rest @ ..] if cmd == "fit" => fit(rest),
        [cmd, rest @ ..] if cmd == "score" => score(rest),
        _ => Err("expected replay, fit or score".into()),
    }
}

fn main() -> ExitCode {
    match execute(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tm_az_transfer: {e}");
            ExitCode::FAILURE
        }
    }
}
