//! Seat-swapped, paired final-round continuations from one self-play prefix.
use engine::{
    native::{position_search, reinforce::Policy},
    position::{Move, NativePosition, Stage},
    random::Random,
    rounds::{SetupDraw, SetupProfile},
    setup::Faction,
    Player, Position,
};
use serde_json::{json, Value};
use std::{
    io::BufRead,
    path::Path,
    time::{Duration, Instant},
};

fn start(seed: u64) -> Result<(NativePosition, Random, [Faction; 2]), String> {
    let mut rng = Random(seed);
    let a = Faction::ALL[rng.index(Faction::ALL.len())];
    let options: Vec<_> = Faction::ALL
        .into_iter()
        .filter(|f| f.home() != a.home())
        .collect();
    let b = options[rng.index(options.len())];
    let draw = SetupDraw::sample_for(rng.next_u64(), SetupProfile::Competitive);
    Ok((NativePosition::new([a, b], draw)?, rng, [a, b]))
}
fn six(p: &NativePosition) -> bool {
    matches!(p.stage(),Stage::Play(g) if g.rounds().round()==6)
}
fn key(p: &NativePosition) -> String {
    p.key().iter().map(|b| format!("{b:02x}")).collect()
}
fn play(p: &mut NativePosition, moves: &[Move]) -> Result<Vec<[u8; 16]>, String> {
    assert!(!moves.is_empty());
    let owner = p.decision_owner();
    for m in moves {
        assert_eq!(owner, p.decision_owner());
        assert!(p.legal_actions().contains(m));
        p.apply(m)?;
    }
    Ok(moves.iter().map(|m| m.bytes()).collect())
}
fn scores(p: &NativePosition) -> [i64; 2] {
    let Stage::Play(g) = p.stage() else {
        panic!("not playing")
    };
    let s = g.scores().expect("terminal");
    [s[0].total_vp, s[1].total_vp]
}
fn pair(
    policy: &Policy,
    seed: u64,
    clock: Duration,
    hybrid: bool,
    compress: bool,
    margin: Option<position_search::Margin>,
) -> Result<Value, String> {
    let (mut p, mut rng, fac) = start(seed)?;
    let mut prefix = Vec::new();
    while !six(&p) {
        assert!(prefix.len() < 1024);
        let moves = policy.choose_plan(&p, 32, rng.next_u64(), &|| false)?;
        prefix.push(play(&mut p, &moves)?);
    }
    let root = key(&p);
    let suffix_seed = rng.next_u64();
    let mut games = Vec::new();
    for i in 0..4 {
        let seat = (i & 1) ^ (seed as usize & 1);
        let fixed = ((i >> 1) ^ ((seed as usize >> 1) & 1)) != 0;
        let mut q = p.clone();
        let mut ties = Random(suffix_seed);
        let mut steps = Vec::new();
        let (mut ledger_calls, mut ledger_ns) = (0usize, 0u64);
        let mut confirmations = 0u64;
        while q.outcome(Player::First).is_none() {
            assert!(steps.len() < 1024 && six(&q));
            let tie = ties.next_u64();
            let owner = q.decision_owner().index();
            let start = Instant::now();
            let expired = || start.elapsed() >= clock;
            let (mode, work, moves) = if let Some(ms) = position_search::sole_plan(&q) {
                ("forced", 0, ms)
            } else if owner == seat && compress {
                let (ms, n, count) = policy.compressed_plan(&q, tie, fixed, &expired)?;
                confirmations += u64::from(count);
                ("compress", n, ms)
            } else if owner == seat && hybrid {
                if let Some(ms) =
                    position_search::finish(policy, &q, &|| start.elapsed() >= clock / 8)?
                {
                    ("finish", 0, ms)
                } else {
                    let (ms, n) = policy.timed_plan(&q, tie, &expired)?;
                    ("fallback", n, ms)
                }
            } else if owner == seat {
                let choice = position_search::iterative(policy, &q, true, margin, &expired)?;
                ledger_calls += choice.ledger_calls;
                ledger_ns += choice.ledger_ns;
                (
                    if margin.is_some() { "margin" } else { "ab" },
                    choice.depth as u32,
                    choice.choice,
                )
            } else if fixed {
                ("fixed", 256, policy.choose_plan(&q, 256, tie, &|| false)?)
            } else {
                let (ms, n) = policy.timed_plan(&q, tie, &expired)?;
                ("timed", n, ms)
            };
            let ns = start.elapsed().as_nanos() as u64;
            steps.push(json!([owner, mode, work, ns, play(&mut q, &moves)?]));
        }
        let mut game =
            json!({"seat":seat,"fixed":fixed,"steps":steps,"scores":scores(&q),"end":key(&q)});
        if compress {
            game["confirmations"] = json!(confirmations);
        }
        if margin.is_some() {
            game["ledger_calls"] = json!(ledger_calls);
            game["ledger_ns"] = json!(ledger_ns);
        }
        games.push(game);
    }
    Ok(
        json!({"seed":seed,"hybrid":hybrid,"factions":fac.map(|f|format!("{f:?}")),"prefix":prefix,"root":root,"games":games}),
    )
}

fn replay(p: &mut NativePosition, raw: &Value) -> Result<(), String> {
    let moves: Vec<Move> = raw
        .as_array()
        .unwrap()
        .iter()
        .map(|v| Move::from_bytes(serde_json::from_value(v.clone()).unwrap()).unwrap())
        .collect();
    assert_eq!(json!(play(p, &moves)?), *raw);
    Ok(())
}
fn verify(row: &Value) -> Result<(), String> {
    let (mut p, _, fac) = start(row["seed"].as_u64().unwrap())?;
    assert_eq!(row["factions"], json!(fac.map(|f| format!("{f:?}"))));
    for raw in row["prefix"].as_array().unwrap() {
        assert!(!six(&p));
        replay(&mut p, raw)?;
    }
    assert!(six(&p) && row["root"] == key(&p));
    let mut seen = [false; 4];
    for g in row["games"].as_array().unwrap() {
        let mut q = p.clone();
        let seat = g["seat"].as_u64().unwrap() as usize;
        let fixed = g["fixed"].as_bool().unwrap();
        assert!(seat < 2);
        let index = seat + 2 * usize::from(fixed);
        assert!(!seen[index]);
        seen[index] = true;
        for s in g["steps"].as_array().unwrap() {
            let owner = q.decision_owner().index();
            assert!(six(&q) && s[0] == owner);
            let mode = if let Some(ms) = position_search::sole_plan(&q) {
                assert_eq!(
                    s[4],
                    json!(ms.iter().map(|m| m.bytes()).collect::<Vec<_>>())
                );
                "forced"
            } else if owner == seat && row["compress"] == true {
                let visits = s[2].as_u64().unwrap();
                assert!(if fixed { visits == 256 } else { visits <= 4096 });
                "compress"
            } else if owner == seat && row["hybrid"] == true {
                if s[1] == "finish" {
                    assert_eq!(s[2], 0);
                    "finish"
                } else {
                    "fallback"
                }
            } else if owner == seat {
                assert!(s[2].as_u64().is_some_and(|n| n <= 32));
                if row["margin"] == true {
                    "margin"
                } else {
                    "ab"
                }
            } else if fixed {
                "fixed"
            } else {
                "timed"
            };
            assert_eq!(s[1], mode);
            replay(&mut q, &s[4])?;
        }
        assert!(q.outcome(Player::First).is_some());
        assert_eq!(g["scores"], json!(scores(&q)));
        assert_eq!(g["end"], key(&q));
    }
    assert!(seen.into_iter().all(|v| v));
    Ok(())
}
fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 2 && args[1] == "verify" {
        let mut n = 0;
        for line in std::io::stdin().lock().lines() {
            let row: Value = serde_json::from_str(&line.unwrap()).unwrap();
            verify(&row)?;
            n += 1;
        }
        println!("{n}");
        return Ok(());
    }
    let hybrid = args.get(6).is_some_and(|arg| arg == "hybrid");
    let compress = args.get(6).is_some_and(|arg| arg == "compress");
    let ledger = args.get(6).is_some_and(|arg| arg == "margin");
    if args.len() != 6 + usize::from(hybrid || compress) + 2 * usize::from(ledger) {
        return Err(
            "usage: round_six MODEL FRAME FIRST COUNT MS [hybrid|compress|margin FIT] | verify"
                .into(),
        );
    }
    let margin = if ledger {
        let data: Value =
            serde_json::from_slice(&std::fs::read(&args[7]).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let fit = &data["models"]["components_margin"];
        assert_eq!(fit["mode"], "margin");
        assert_eq!(fit["columns"], json!([0, 1, 2, 3, 4, 5, 6, 7]));
        let weights: [f64; 8] =
            serde_json::from_value(fit["weights"].clone()).map_err(|e| e.to_string())?;
        assert!(weights.iter().all(|w| w.is_finite()));
        Some(position_search::Margin(weights))
    } else {
        None
    };
    let frame = args[2].as_str();
    let policy = Policy::load_pinned(Path::new(&args[1]), frame)?;
    let first = args[3].parse::<u64>().unwrap();
    let count = args[4].parse::<u64>().unwrap();
    let ms = args[5].parse::<u64>().unwrap();
    assert!(ms > 0 && count > 0);
    for seed in first..first + count {
        let mut row = pair(
            &policy,
            seed,
            Duration::from_millis(ms),
            hybrid,
            compress,
            margin,
        )?;
        if compress {
            row["compress"] = json!(true);
        }
        if ledger {
            row["margin"] = json!(true);
        }
        row["frame"] = json!(frame);
        row["ms"] = json!(ms);
        verify(&row)?;
        println!("{row}");
    }
    Ok(())
}
