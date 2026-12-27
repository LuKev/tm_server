//! Held-out round-six town forks. Compare all tiles at the recorded site.
//! Reaching a better score in one continuation is not a minimax proof.
use engine::{
    game::{Action::Reward, RewardAction::Town},
    native::{
        competitive_start,
        position_search::{remaining_features, sole_plan},
        reinforce::Policy,
    },
    position::{Move, NativePosition, Stage},
    random::Random,
    Player, Position,
};
use serde_json::{json, Value};
use std::{io::BufRead, path::Path};

fn key(p: &NativePosition) -> String {
    p.key().iter().map(|b| format!("{b:02x}")).collect()
}

fn decode(row: &Value) -> Result<Vec<Move>, String> {
    let bytes: Vec<[u8; 16]> = serde_json::from_value(row.clone()).map_err(|e| e.to_string())?;
    bytes
        .into_iter()
        .map(|m| Move::from_bytes(m).ok_or_else(|| "bad move".into()))
        .collect()
}

fn apply(p: &mut NativePosition, plan: &[Move]) -> Result<(), String> {
    let seat = p.decision_owner();
    assert!(!plan.is_empty());
    for m in plan {
        assert_eq!(seat, p.decision_owner());
        assert!(p.legal_actions().contains(m));
        p.apply(m)?;
    }
    Ok(())
}

fn scores(p: &NativePosition) -> [i64; 2] {
    let Stage::Play(g) = p.stage() else { panic!() };
    assert!(p.outcome(Player::First).is_some());
    g.scores().unwrap().map(|s| s.total_vp)
}

fn finish(
    mut p: NativePosition,
    policy: &Policy,
    mut rng: Random,
    saved: Option<&Value>,
) -> Result<Value, String> {
    let mut trace = Vec::new();
    while p.outcome(Player::First).is_none() {
        assert!(trace.len() < 1024);
        let tie = rng.next_u64();
        let plan = if let Some(row) = saved {
            decode(&row["trace"][trace.len()])?
        } else if let Some(ms) = sole_plan(&p) {
            ms
        } else {
            policy.choose_plan(&p, 32, tie, &|| false)?
        };
        apply(&mut p, &plan)?;
        trace.push(plan.into_iter().map(Move::bytes).collect::<Vec<_>>());
    }
    Ok(json!({"trace":trace,"end":key(&p),"scores":scores(&p)}))
}

fn forks(parent: &Value, nets: &[Policy; 2], saved: Option<&Value>) -> Result<Value, String> {
    let seed = parent["seed"].as_u64().unwrap();
    let mut p = competitive_start(seed)?;
    let mut ties = Random(seed ^ 0x534541524348);
    let mut sites = Vec::new();
    let trace = parent["trace"].as_array().unwrap();
    for (ply, row) in trace.iter().enumerate() {
        let tie = ties.next_u64();
        let plan = decode(row)?;
        if matches!(p.stage(),Stage::Play(g) if g.rounds().round()==6) {
            for m in &plan {
                let Move::Play(Reward(Town { at, tile })) = *m else {
                    continue;
                };
                assert_eq!(plan.len(), 1);
                let (chosen, choices) = nets[0].inspect_plans(&p, 32, tie)?;
                assert_eq!(chosen, plan);
                let owner = p.decision_owner();
                let mut branches = Vec::new();
                for candidate in p.legal_actions() {
                    let Move::Play(Reward(Town {
                        at: site,
                        tile: other,
                    })) = candidate
                    else {
                        continue;
                    };
                    if site != at {
                        continue;
                    }
                    let mut it = choices.iter().filter(|c| c.0 == [candidate]);
                    let (_, visits, prior) = it.next().ok_or("town missing from tree")?;
                    assert!(it.next().is_none());
                    let mut child = p.clone();
                    apply(&mut child, &[candidate])?;
                    let x = remaining_features(&child, &nets[0])?;
                    assert!(x.len() == 305 && x.iter().all(|v| v.is_finite()));
                    let mut lines = Vec::new();
                    for (i, net) in nets.iter().enumerate() {
                        let line = saved.map(|g| {
                            &g["sites"][sites.len()]["branches"][branches.len()]["lines"][i]
                        });
                        let result = finish(child.clone(), net, Random(ties.0), line)?;
                        if i == 0 && other == tile {
                            assert_eq!(result["trace"], json!(&trace[ply + 1..]));
                            assert_eq!(result["end"], parent["end"]);
                            assert_eq!(result["scores"], parent["scores"]);
                        }
                        lines.push(result);
                    }
                    branches.push(json!({"tile":format!("{other:?}"),"visits":visits,
                        "prior":prior.to_bits(),"owner":child.decision_owner().index(),
                        "x":x.into_iter().map(f32::to_bits).collect::<Vec<_>>(),"lines":lines}));
                }
                assert!(!branches.is_empty());
                sites.push(
                    json!({"ply":ply,"owner":owner.index(),"chosen":format!("{tile:?}"),
                    "key":key(&p),"branches":branches}),
                );
            }
        }
        apply(&mut p, &plan)?;
    }
    assert_eq!(parent["scores"], json!(scores(&p)));
    assert_eq!(parent["end"], key(&p));
    let out = json!({"seed":seed,"sites":sites});
    if let Some(expected) = saved {
        assert_eq!(out, *expected);
    }
    Ok(out)
}

fn load(file: &str, frame: &str) -> Result<Policy, String> {
    Policy::load_pinned(Path::new(file), frame)
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    assert_eq!(
        args.len(),
        6,
        "town_endings run|verify MODEL FRAME OTHER FRAME"
    );
    assert!(matches!(args[1].as_str(), "run" | "verify"));
    assert_ne!(args[3], args[5]);
    let nets = [load(&args[2], &args[3])?, load(&args[4], &args[5])?];
    let verify = args[1] == "verify";
    let mut n = 0;
    for line in std::io::stdin().lock().lines() {
        let input: Value = serde_json::from_str(&line.unwrap()).unwrap();
        if verify {
            forks(&input[0], &nets, Some(&input[1]))?;
        } else {
            println!("{}", forks(&input, &nets, None)?);
        }
        n += 1;
    }
    if verify {
        println!("{n}");
    }
    Ok(())
}
