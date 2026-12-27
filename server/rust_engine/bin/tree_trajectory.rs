//! run CHECKPOINT FRAME SIMULATIONS FIRST_SEED COUNT writes one JSON game per line.
//! check and extract read those games on stdin. Extract emits little-endian training rows.
//! sample / check-sample use visits to play the first 30 nonforced decisions.
use engine::{
    native::{competitive_game, reinforce::Policy, sample_visit, TeacherLabel, TreeTeacher},
    position::{Move, Stage},
    Player, Position,
};
use serde_json::{json, Value};
use std::{
    io::{BufRead, Write},
    path::Path,
};

fn game(
    seed: u64,
    depth: u32,
    policy: &Policy,
    saved: Option<&Value>,
    emit: bool,
    explore: bool,
) -> Value {
    assert!(matches!(depth, 256 | 512 | 2048));
    let (mut p, mut rng, factions) = competitive_game(seed).unwrap();
    let mut teacher = TreeTeacher::new(policy);
    let mut rows = Vec::new();
    let mut count = 0;
    let mut sampled = 0;
    let mut changed = 0;
    while p.outcome(Player::First).is_none() {
        let owner = p.decision_owner();
        let seat = owner.index();
        let tie = rng.next_u64();
        let sample = (explore && sampled < 30).then_some(tie ^ 0x30d2_6126_f20a_b45c);
        let phase = match p.stage() {
            Stage::Setup(_) => 0,
            Stage::Play(g) => g.rounds().round(),
        };
        let (moves, credit, fresh, label) = if let Some(s) = saved {
            let r = &s["rows"][rows.len()];
            let bytes: Vec<[u8; 16]> = serde_json::from_value(r[1].clone()).unwrap();
            let moves = bytes
                .into_iter()
                .map(|b| Move::from_bytes(b).unwrap())
                .collect::<Vec<_>>();
            let credit = u32::try_from(r[2].as_u64().unwrap()).unwrap();
            let fresh = u32::try_from(r[3].as_u64().unwrap()).unwrap();
            let label: Option<TeacherLabel> = serde_json::from_value(r[4].clone()).unwrap();
            (moves, credit, fresh, label)
        } else {
            teacher.step_with_sample(&p, tie, depth, sample).unwrap()
        };
        assert!(!moves.is_empty() && credit <= depth * rows.len() as u32);
        if let Some((v, best, _, edges)) = &label {
            assert_eq!(fresh, depth);
            assert!(f32::from_bits(*v).abs() <= 1.);
            assert!(edges.windows(2).all(|w| w[0].0 < w[1].0));
            assert_eq!(
                edges.iter().map(|e| u64::from(e.1)).sum::<u64>(),
                u64::from(credit) + u64::from(fresh)
            );
            let leader = edges.iter().find(|e| e.0 == *best).unwrap();
            assert!(edges.iter().all(|e| e.1 > 0
                && (e.1, e.3) <= (leader.1, leader.3)
                && f32::from_bits(e.2).abs() <= 1.
                && (0.0..=1.0).contains(&f32::from_bits(e.3))));
        } else {
            assert_eq!((credit, fresh), (0, 0));
        }
        let selected_index = label.as_ref().map(|l| {
            if let Some(draw) = sample {
                let pick = sample_visit(l, draw);
                sampled += 1;
                changed += usize::from(pick != l.1);
                pick
            } else {
                l.1
            }
        });
        if saved.is_some() {
            let x = policy.frozen_row(&p).unwrap();
            assert!(x.iter().all(|a| a.is_finite()));
            let (key, options, priors) = policy.checked_plans(&p);
            assert_eq!(options.len() == 1, label.is_none());
            assert!(options.contains(&moves));
            if let Some((v, best, expected, edges)) = &label {
                assert_eq!(x[0].to_bits(), *v);
                assert_eq!(key, *expected);
                // The burn check still applies after sampling.
                let selected = &options[selected_index.unwrap()];
                if *selected != moves {
                    assert_eq!(selected.len(), 2);
                    assert!(matches!(
                        selected[0],
                        Move::Play(engine::game::Action::Economic(
                            engine::game::EconomicAction::Burn(_)
                        ))
                    ));
                    assert_eq!(
                        moves,
                        vec![Move::Play(engine::game::Action::Economic(
                            engine::game::EconomicAction::FinishTurn
                        ))]
                    );
                    assert_eq!(selected[1], moves[0]);
                }
                // Keep the actual leader even when several plans tied on count and prior.
                let second = edges
                    .iter()
                    .filter(|e| e.0 != *best)
                    .max_by_key(|e| (e.1, e.3, std::cmp::Reverse(e.0)))
                    .map(|e| e.0);
                let mut pair = [None, None];
                for &(i, n, q, bits) in edges {
                    assert_eq!(bits, priors[i]);
                    let mut child = p.clone();
                    for a in &options[i] {
                        assert_eq!(child.decision_owner(), owner);
                        child.apply(a).unwrap();
                    }
                    if let Some(end) = child.outcome(owner) {
                        assert_eq!(f32::from_bits(q), end as i8 as f32);
                    } else if emit && (n == 1 || i == *best || Some(i) == second) {
                        let sign = if child.decision_owner() == owner {
                            1.0
                        } else {
                            -1.0
                        };
                        let y = policy.frozen_row(&child).unwrap();
                        assert!(y.iter().all(|a| a.is_finite()));
                        if n == 1 {
                            assert_eq!(sign * y[0], f32::from_bits(q));
                        } else {
                            let j = usize::from(i != *best);
                            pair[j] = Some((child.key(), sign, y));
                        }
                    }
                }
                if emit {
                    let mut data = Vec::with_capacity(778 * 4);
                    let mut push = |a: f32| data.extend_from_slice(&a.to_le_bytes());
                    for &a in x[..2].iter().chain(&x[566..]) {
                        push(a);
                    }
                    if let [Some((k, _, _)), Some((l, _, _))] = &pair {
                        if k == l {
                            pair = [None, None];
                        }
                    }
                    if let [Some(left), Some(right)] = pair {
                        for (idx, (_, sign, y)) in [(*best, left), (second.unwrap(), right)] {
                            push(sign);
                            for &a in y[..2].iter().chain(&y[566..]) {
                                push(a);
                            }
                            assert!(idx < 1 << 24);
                            push((idx + 1) as f32);
                        }
                    } else {
                        data.resize(778 * 4, 0);
                    }
                    assert_eq!(data.len(), 778 * 4);
                    std::io::stdout().lock().write_all(&data).unwrap();
                }
            }
        }
        rows.push(json!([
            seat,
            moves.iter().map(|m| m.bytes()).collect::<Vec<_>>(),
            credit,
            fresh,
            label,
            phase,
            p.key()
        ]));
        for a in moves {
            assert_eq!(p.decision_owner(), owner);
            assert!(p.legal_actions().contains(&a));
            p.apply(&a).unwrap();
            count += 1;
            assert!(count < 1024);
        }
    }
    let Stage::Play(g) = p.stage() else { panic!() };
    let vp = g.scores().unwrap().map(|s| s.total_vp);
    assert_eq!(
        p.outcome(Player::First).unwrap() as i8,
        (vp[0] - vp[1]).signum() as i8
    );
    let mut record = json!({"seed":seed,"depth":depth,"factions":factions.map(|f|format!("{f:?}")),
        "rows":rows,"end":p.key(),"vp":vp,"moves":count});
    if explore {
        record["sampled"] = json!(sampled);
        record["nonleaders"] = json!(changed);
    }
    record
}
fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    let policy = Policy::load_pinned(Path::new(&args[2]), &args[3]).unwrap();
    let depth = args[4].parse().unwrap();
    if matches!(args[1].as_str(), "run" | "sample") {
        let start = args[5].parse::<u64>().unwrap();
        for seed in start..start + args[6].parse::<u64>().unwrap() {
            println!(
                "{}",
                game(seed, depth, &policy, None, false, args[1] == "sample")
            );
        }
    } else {
        assert!(matches!(
            args[1].as_str(),
            "check" | "extract" | "check-sample"
        ));
        let mut n = 0;
        for line in std::io::stdin().lock().lines() {
            let g: Value = serde_json::from_str(&line.unwrap()).unwrap();
            assert_eq!(
                g,
                game(
                    g["seed"].as_u64().unwrap(),
                    depth,
                    &policy,
                    Some(&g),
                    args[1] == "extract",
                    args[1] == "check-sample"
                )
            );
            n += 1;
        }
        if args[1] != "extract" {
            println!("{n}");
        }
    }
}
