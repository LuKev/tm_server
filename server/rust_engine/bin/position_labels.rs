//! Offline owner-relative position labels. Sampling never changes the game RNG.
use engine::{
    economy::Building,
    features,
    game::{Action, ConstructionAction::Upgrade, RewardAction::Town, TownTile},
    native::{competitive_start, position_search::sole_plan, reinforce::Policy},
    position::{Move, NativePosition, Stage},
    random::Random,
    Player, Position,
};
use serde_json::{json, Value};
use std::{io::BufRead, path::Path};

fn key(p: &NativePosition) -> String {
    p.key().iter().map(|b| format!("{b:02x}")).collect()
}

// Count opportunities in the actual trace, not hypothetical conversion sequences.
fn behavior(saved: &Value) -> Result<Value, String> {
    let seed = saved["seed"].as_u64().unwrap();
    let mut p = competitive_start(seed)?;
    let mut sh = [0; 2];
    let mut temple = [0; 2];
    let mut legal_sh = [false; 2];
    let mut towns = vec![];
    let mut counts = [[0u8; TownTile::PLAYABLE.len()]; 2];
    for plan in saved["trace"].as_array().unwrap() {
        let owner = p.decision_owner();
        let i = owner.index();
        let moves: Vec<[u8; 16]> = serde_json::from_value(plan.clone()).unwrap();
        assert!(!moves.is_empty());
        for bytes in moves {
            let m = Move::from_bytes(bytes).unwrap();
            let legal = p.legal_actions();
            assert_eq!(p.decision_owner(), owner);
            assert!(legal.contains(&m));
            if let Stage::Play(g) = p.stage() {
                let round = g.rounds().round();
                if round <= 2 {
                    legal_sh[i] |= legal.iter().any(|a| {
                        matches!(
                            a,
                            Move::Play(Action::Construction(Upgrade {
                                building: Building::Stronghold,
                                ..
                            }))
                        )
                    });
                }
                if let Move::Play(Action::Construction(Upgrade { building, .. })) = m {
                    match building {
                        Building::Stronghold => sh[i] = round,
                        Building::Temple if temple[i] == 0 => temple[i] = round,
                        _ => {}
                    }
                }
                if let Move::Play(Action::Reward(Town { at, tile })) = m {
                    let mut offered = vec![];
                    for a in &legal {
                        if let Move::Play(Action::Reward(Town { at: site, tile: t })) = a {
                            if *site == at {
                                offered.push(format!("{t:?}"));
                            }
                        }
                    }
                    offered.sort();
                    offered.dedup();
                    counts[i][tile as usize] += 1;
                    towns.push(json!([i, round, format!("{tile:?}"), offered]));
                }
            }
            p.apply(&m)?;
        }
    }
    let Stage::Play(g) = p.stage() else { panic!() };
    assert_eq!(key(&p), saved["end"]);
    assert_eq!(
        json!(g.scores().unwrap().map(|s| s.total_vp)),
        saved["scores"]
    );
    let mut check = [[0u8; TownTile::PLAYABLE.len()]; 2];
    for (_, &(seat, tile)) in g.town_tiles() {
        check[seat.index()][tile as usize] += 1;
    }
    assert_eq!(counts, check);
    let factions = Player::ALL.map(|s| format!("{:?}", g.faction(s)));
    Ok(
        json!({"seed":seed,"factions":factions,"sh":sh,"legal_sh":legal_sh,"temple":temple,"towns":towns}),
    )
}

fn game(seed: u64, policy: Option<&Policy>, saved: &Value, ledger: bool) -> Result<Value, String> {
    let mut p = competitive_start(seed)?;
    let mut ties = Random(seed ^ 0x534541524348);
    let mut sample = Random(seed ^ 0x53414d504c45);
    let mut seen = [0; 6];
    let mut roots = [const { None }; 6];
    let mut trace = Vec::new();
    while p.outcome(Player::First).is_none() {
        let ply = trace.len();
        assert!(ply < 1024);
        let tie = ties.next_u64();
        let owner = p.decision_owner();
        let sole = sole_plan(&p);
        if let Stage::Play(g) = p.stage() {
            if sole.is_none() {
                let r = usize::from(g.rounds().round()) - 1;
                seen[r] += 1;
                if sample.index(seen[r]) == 0 {
                    roots[r] = Some((ply, tie, p.clone()));
                }
            }
        }
        let moves = if let Some(net) = policy {
            match sole {
                Some(ms) => ms,
                None => net.choose_plan(&p, 32, tie, &|| false)?,
            }
        } else {
            let raw: Vec<[u8; 16]> = serde_json::from_value(saved["trace"][ply].clone()).unwrap();
            raw.into_iter()
                .map(Move::from_bytes)
                .collect::<Option<Vec<_>>>()
                .ok_or("invalid move encoding")?
        };
        assert!(!moves.is_empty());
        for m in &moves {
            assert_eq!(p.decision_owner(), owner);
            assert!(p.legal_actions().contains(m));
            p.apply(m)?;
        }
        trace.push(moves.iter().map(|m| m.bytes()).collect::<Vec<_>>());
    }
    let Stage::Play(g) = p.stage() else { panic!() };
    let scores = g.scores().unwrap().map(|s| s.total_vp);
    let mut rows = vec![];
    for (r, root) in roots.into_iter().enumerate() {
        let Some((ply, tie, q)) = root else { continue };
        let who = q.decision_owner();
        let i = who.index();
        let margin = scores[i] - scores[1 - i];
        let enc = features::encode(&q, &[])?;
        let counts = enc
            .spatial
            .chunks_exact(features::CELLS)
            .skip(9)
            .take(10)
            .map(|plane| plane.iter().sum::<f32>() as i32)
            .collect::<Vec<_>>();
        let global = enc.global.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        let values = if let Some(net) = policy {
            [
                net.position_value(&q, who)?,
                net.search_value(&q, 32, tie)? as f32,
                net.search_value(&q, 256, tie)? as f32,
            ]
            .map(f32::to_bits)
        } else {
            serde_json::from_value(saved["rows"][rows.len()]["values"].clone()).unwrap()
        };
        assert!(values.iter().all(|&v| f32::from_bits(v).abs() <= 1.000001));
        let mut row = json!({"ply":ply,"round":r+1,"owner":i,"margin":margin,"wdl":margin.signum(),
            "key":key(&q),"values":values,"global":global,"buildings":counts});
        if ledger {
            row["ledger"] = json!(engine::native::position_search::ledger_features(&q)?);
        }
        rows.push(row);
    }
    Ok(json!({"seed":seed,"scores":scores,"end":key(&p),"seen":seen,"trace":trace,"rows":rows}))
}

// Only states reached on this trace can inherit its final score.
fn final_round(saved: &Value, policy: &Policy) -> Result<Value, String> {
    let seed = saved["seed"].as_u64().unwrap();
    let mut p = competitive_start(seed)?;
    let mut rows = Vec::new();
    let picked = &saved["rows"][5];
    let mut matched = false;
    for (ply, raw) in saved["trace"].as_array().unwrap().iter().enumerate() {
        let owner = p.decision_owner();
        if matches!(p.stage(), Stage::Play(g) if g.rounds().round() == 6) {
            let x = engine::native::position_search::remaining_features(&p, policy)?;
            assert_eq!(x.len(), 305);
            assert!(x.iter().all(|v| v.is_finite()));
            if picked["ply"] == ply {
                assert_eq!(picked["key"], key(&p));
                assert_eq!(picked["owner"], owner.index());
                assert_eq!(picked["values"][0], x[0].to_bits());
                assert_eq!(
                    picked["global"],
                    json!(x[7..295].iter().map(|v| v.to_bits()).collect::<Vec<_>>())
                );
                assert_eq!(
                    picked["buildings"],
                    json!(x[295..].iter().map(|&v| v as i32).collect::<Vec<_>>())
                );
                matched = true;
            }
            rows.push(json!([ply, owner.index(), sole_plan(&p).is_some(), x]));
        }
        let plan: Vec<[u8; 16]> = serde_json::from_value(raw.clone()).unwrap();
        assert!(!plan.is_empty());
        for bytes in plan {
            let m = Move::from_bytes(bytes).ok_or("bad trace")?;
            assert_eq!(p.decision_owner(), owner);
            assert!(p.legal_actions().contains(&m));
            p.apply(&m)?;
        }
    }
    let Stage::Play(g) = p.stage() else { panic!() };
    assert!(matched && p.outcome(Player::First).is_some());
    let scores = g.scores().unwrap().map(|s| s.total_vp);
    assert_eq!(saved["end"], key(&p));
    assert_eq!(saved["scores"], json!(scores));
    Ok(json!({"seed":seed,"scores":scores,"rows":rows}))
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 4 && args[1] == "final-round" {
        let policy = Policy::load_pinned(Path::new(&args[2]), &args[3])?;
        for line in std::io::stdin().lock().lines() {
            let row = serde_json::from_str(&line.unwrap()).unwrap();
            println!("{}", final_round(&row, &policy)?);
        }
        return Ok(());
    }
    if args.len() == 2 && args[1] == "behavior" {
        for line in std::io::stdin().lock().lines() {
            let row: Value = serde_json::from_str(&line.unwrap()).unwrap();
            println!("{}", behavior(&row)?);
        }
        return Ok(());
    }
    if args.len() == 2 && matches!(args[1].as_str(), "verify" | "ledger") {
        let ledger = args[1] == "ledger";
        let mut n = 0;
        for line in std::io::stdin().lock().lines() {
            let row: Value = serde_json::from_str(&line.unwrap()).unwrap();
            let mut replay = game(row["seed"].as_u64().unwrap(), None, &row, ledger)?;
            if ledger {
                let components: Vec<_> = replay["rows"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .map(|r| r.as_object_mut().unwrap().remove("ledger").unwrap())
                    .collect();
                assert_eq!(replay, row);
                println!("{}", json!({"seed":row["seed"],"ledger":components}));
            } else {
                assert_eq!(replay, row);
            }
            n += 1;
        }
        if !ledger {
            println!("{n}");
        }
        return Ok(());
    }
    assert_eq!(args.len(), 5);
    let policy = Policy::load_pinned(Path::new(&args[1]), &args[2])?;
    let first = args[3].parse::<u64>().unwrap();
    let n = args[4].parse::<u64>().unwrap();
    for seed in first..first + n {
        println!("{}", game(seed, Some(&policy), &Value::Null, false)?);
    }
    Ok(())
}
