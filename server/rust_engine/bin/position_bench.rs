//! Replay verified audit roots. No search sees the solved labels.
use engine::{
    features,
    native::{position_search, reinforce::Policy},
    position::{Move, NativePosition, Stage},
    random::Random,
    rounds::{SetupDraw, SetupProfile},
    setup::Faction,
    Player, Position,
};
use serde_json::{json, Value};
use std::{io::BufRead, path::Path, time::Instant};

fn label(moves: &[Move]) -> String {
    moves
        .iter()
        .flat_map(|m| m.bytes())
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn key(p: &NativePosition) -> String {
    p.key().iter().map(|b| format!("{b:02x}")).collect()
}

fn decode(s: &str) -> Move {
    assert_eq!(s.len(), 32);
    Move::from_bytes(std::array::from_fn(|i| {
        u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()
    }))
    .unwrap()
}

// Evaluate in the new decision owner's frame; the caller converts back to the chooser.
fn afterstate(
    policy: &Policy,
    root: &NativePosition,
    plan: &str,
    teacher_seed: Option<u64>,
) -> Result<Value, String> {
    let mut p = root.clone();
    assert!(!plan.is_empty() && plan.len() % 32 == 0);
    for i in (0..plan.len()).step_by(32) {
        let m = decode(&plan[i..i + 32]);
        assert_eq!(p.decision_owner(), root.decision_owner());
        assert!(p.legal_actions().contains(&m));
        p.apply(&m)?;
    }
    if p.outcome(Player::First).is_some() {
        let Stage::Play(g) = p.stage() else { panic!() };
        let scores = g.scores().unwrap().map(|s| s.total_vp);
        let i = root.decision_owner().index();
        return Ok(json!({"plan":plan, "terminal":scores[i]-scores[1-i]}));
    }
    let who = p.decision_owner();
    let value = policy.position_value(&p, who)?;
    if let Some(seed) = teacher_seed {
        let one = position_search::teacher(policy, &p, who, 1)?;
        let two = position_search::teacher(policy, &p, who, 2)?;
        let q = policy.search_value(&p, 32, seed)?;
        return Ok(
            json!({"plan":plan, "owner":who.index(), "raw":value.to_bits(),
            "one":one, "two":two, "q":q}),
        );
    }
    let enc = features::encode(&p, &[])?;
    let counts = enc
        .spatial
        .chunks_exact(features::CELLS)
        .skip(9)
        .take(10)
        .map(|plane| plane.iter().sum::<f32>() as i32)
        .collect::<Vec<_>>();
    let global = enc.global.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    let Stage::Play(g) = p.stage() else {
        return Err("expected a play-phase position".into());
    };
    let (scores, unpaid) = g.scoring_snapshot();
    let ledger = [who, who.other()].map(|seat| {
        let i = seat.index();
        let s = &scores[i];
        let points = i64::from(g.wallet(seat).points);
        assert_eq!(s.total_vp, points + s.area_vp + s.cult_vp + s.resource_vp);
        [
            points,
            s.largest_area as i64,
            s.area_vp,
            s.cult_vp,
            s.resource_vp,
            i64::from(unpaid[i]),
            s.total_vp + i64::from(unpaid[i]),
        ]
    });
    Ok(
        json!({"plan":plan, "owner":who.index(), "raw":value.to_bits(),
              "global":global, "buildings":counts, "ledger":ledger}),
    )
}

fn compare(policy: &Policy, p: &NativePosition, seed: u64, row: &Value) -> Result<Value, String> {
    assert_eq!(key(p), row["key"]);
    assert_eq!(
        p.decision_owner().index(),
        row["owner"].as_u64().unwrap() as usize
    );
    let start = Instant::now();
    let baseline = policy.choose_plan(p, 256, seed, &|| false)?;
    let budget = start.elapsed();
    let mut out = json!({"key":row["key"],"offset":row["offset"],"ply":row["ply"],
        "budget_ns":budget.as_nanos() as u64,"mcts":label(&baseline)});
    let mut order = [false, true];
    if seed % 2 == 1 {
        order.reverse();
    }
    for ranked in order {
        let start = Instant::now();
        let r = position_search::choose(policy, p, ranked, &|| start.elapsed() >= budget)?;
        let elapsed = start.elapsed();
        let mut check = p.clone();
        for m in &r.choice {
            assert_eq!(check.decision_owner(), p.decision_owner());
            assert!(check.legal_actions().contains(m));
            check.apply(m)?;
        }
        out[if ranked { "ordered" } else { "plain" }] = json!({
            "choice":label(&r.choice),"elapsed_ns":elapsed.as_nanos() as u64,
            "depth":r.depth,"max_atomic":r.max_atomic,"nodes":r.nodes,"hits":r.hits,
            "terminals":r.terminals,"changes":r.changes,"timeout":r.timeout,
            "horizon_free":r.horizon_free
        });
    }
    Ok(out)
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().collect();
    let finish = args.get(3).is_some_and(|arg| arg == "finish");
    let rank = args.get(3).is_some_and(|arg| arg == "rank");
    let teacher = args.get(3).is_some_and(|arg| arg == "teacher");
    if args.len() != 3 + usize::from(finish || rank || teacher) {
        return Err(
            "usage: position_bench POLICY FRAME [finish|rank|teacher] < audit.jsonl".into(),
        );
    }
    let frame = args[2].as_str();
    let policy = Policy::load_pinned(Path::new(&args[1]), frame)?;
    for line in std::io::stdin().lock().lines() {
        let game: Value = serde_json::from_str(&line.unwrap()).unwrap();
        assert_eq!(game["frame"], frame);
        let seed = game["seed"].as_u64().unwrap();
        let mut rng = Random(seed);
        let a = Faction::ALL[rng.index(Faction::ALL.len())];
        let opponents: Vec<_> = Faction::ALL
            .into_iter()
            .filter(|f| f.home() != a.home())
            .collect();
        let b = opponents[rng.index(opponents.len())];
        let mut p = NativePosition::new(
            [a, b],
            SetupDraw::sample_for(rng.next_u64(), SetupProfile::Competitive),
        )?;
        let trace = game["trace"].as_str().unwrap();
        assert_eq!(trace.len() % 32, 0);
        let mut rows = Vec::new();
        let roots = game["roots"].as_array().unwrap();
        for ply in 0..trace.len() / 32 {
            for row in roots
                .iter()
                .filter(|r| r["ply"] == ply && r["solved"] == true)
            {
                if rank || teacher {
                    assert_eq!(key(&p), row["key"]);
                    assert_eq!(
                        p.decision_owner().index(),
                        row["owner"].as_u64().unwrap() as usize
                    );
                    let teacher_seed = teacher.then_some(seed ^ ply as u64);
                    let children = row["bundled"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| afterstate(&policy, &p, x[0].as_str().unwrap(), teacher_seed))
                        .collect::<Result<Vec<_>, _>>()?;
                    rows.push(json!({"key":key(&p), "ply":ply, "children":children}));
                } else if finish {
                    assert_eq!(key(&p), row["key"]);
                    let start = Instant::now();
                    let choice = position_search::finish(&policy, &p, &|| {
                        start.elapsed().as_micros() >= 2500
                    })?;
                    let micros = start.elapsed().as_micros() as u64;
                    let selected = choice.map(|ms| label(&ms));
                    if let Some(ref mv) = selected {
                        let action = row["bundled"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|x| x[0] == *mv)
                            .unwrap();
                        assert_eq!(
                            action[2], row["best"],
                            "suboptimal plan result on draw {seed} ply {ply}"
                        );
                    }
                    rows.push(json!({"ply":ply,"selected":selected,"us":micros}));
                } else {
                    rows.push(compare(&policy, &p, seed ^ ply as u64, row)?);
                }
            }
            let m = decode(&trace[ply * 32..ply * 32 + 32]);
            assert!(p.legal_actions().contains(&m));
            p.apply(&m)?;
        }
        assert_eq!(
            rows.len(),
            roots.iter().filter(|r| r["solved"] == true).count()
        );
        assert!(p.outcome(Player::First).is_some());
        let Stage::Play(g) = p.stage() else { panic!() };
        let (board, unpaid) = g.scoring_snapshot();
        assert_eq!(unpaid, [0, 0]);
        assert_eq!(g.scores(), Some(board));
        assert_eq!(game["terminal"], key(&p));
        println!("{}", json!({"seed":seed,"frame":frame,"rows":rows}));
    }
    Ok(())
}
