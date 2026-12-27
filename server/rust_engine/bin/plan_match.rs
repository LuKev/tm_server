//! Matched full-payment-plan searches with independent per-seat caches.
//! plan_match run|uncached|banked CANDIDATE FRAME CONTROL FRAME SIMS FIRST PAIRS [policy|value]
//! Optional argument swaps only that candidate output into the control.
use engine::{
    native::{competitive_game, reinforce::Policy, BankedPlayer},
    position::Stage,
    Player, Position,
};
use serde_json::json;
use std::path::Path;

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert!((9..=10).contains(&args.len()));
    assert!(matches!(args[1].as_str(), "run" | "uncached" | "banked"));
    let banked = args[1] == "banked";
    let arm = args.get(9).map(String::as_str);
    assert!(matches!(arm, None | Some("policy" | "value")));
    assert!(!banked || arm.is_none(), "split heads require fixed search");
    let policies = [2, 4].map(|i| Policy::load_pinned(Path::new(&args[i]), &args[i + 1]).unwrap());
    let sims: u32 = args[6].parse().unwrap();
    let first: u64 = args[7].parse().unwrap();
    let pairs: u64 = args[8].parse().unwrap();
    assert!((1..=4096).contains(&pairs) && (1..=4096).contains(&sims));
    for seed in first..first.checked_add(pairs).unwrap() {
        for seat in [0, 1] {
            let (mut p, mut rng, factions) = competitive_game(seed).unwrap();
            let challenger = || match arm {
                Some("policy") => policies[0].split_plan_session(&policies[1]),
                Some("value") => policies[1].split_plan_session(&policies[0]),
                _ => policies[0].plan_session(),
            };
            let mut sessions = [challenger(), policies[1].plan_session()];
            let mut banks = [Player::First, Player::Second].map(|owner| {
                BankedPlayer::new(&policies[owner.index() ^ seat], owner, sims).unwrap()
            });
            let mut usage = Vec::new();
            let mut trace = Vec::new();
            while p.outcome(Player::First).is_none() {
                assert!(trace.len() < 2048);
                let owner = p.decision_owner();
                let side = owner.index() ^ seat;
                let tie = rng.next_u64();
                let moves = if banked {
                    banks[owner.index()].step(&p, tie).map(|d| {
                        usage.push((d.inherited, d.fresh, d.forced));
                        d.moves
                    })
                } else if args[1] == "run" {
                    sessions[side].choose_plan(&p, sims, tie, &|| false)
                } else if side == 0 && arm.is_some() {
                    challenger().choose_plan(&p, sims, tie, &|| false)
                } else {
                    policies[side].choose_plan(&p, sims, tie, &|| false)
                }
                .unwrap();
                assert!(!moves.is_empty());
                trace.push((
                    owner.index(),
                    moves.iter().map(|m| m.bytes()).collect::<Vec<_>>(),
                ));
                for m in moves {
                    assert_eq!(p.decision_owner(), owner);
                    assert!(p.legal_actions().contains(&m));
                    p.apply(&m).unwrap();
                }
            }
            let Stage::Play(end) = p.stage() else {
                panic!()
            };
            let vp = end.scores().unwrap().map(|s| s.total_vp);
            let mut record = json!({"seed":seed, "seat":seat, "sims":sims, "ids":[args[3],args[5]],
                "factions":factions.map(|x| format!("{x:?}")), "vp":vp, "trace":trace, "end":p.key()});
            if let Some(part) = arm {
                record["arm"] = json!(part);
            }
            if banked {
                record["banked"] = json!(usage);
            }
            println!("{record}");
        }
    }
}
