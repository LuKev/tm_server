//! Replay competitive arena JSONL. Report opportunities at real search
//! decisions, never midway through an already chosen payment sequence.
use engine::{
    economy::Building,
    game::{Action::Construction, ConstructionAction::Upgrade},
    native::{competitive_game, planned_actions},
    position::{Move, Stage},
    Position,
};
use serde_json::{json, Value};
use std::io::{self, BufRead};

fn stronghold(m: Move) -> bool {
    matches!(
        m,
        Move::Play(Construction(Upgrade {
            building: Building::Stronghold,
            ..
        }))
    )
}

fn main() {
    for line in io::stdin().lock().lines() {
        let g: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let seed = g["seed"].as_u64().unwrap();
        let (mut p, _, factions) = competitive_game(seed).unwrap();
        assert_eq!(g["factions"], json!(factions.map(|f| format!("{f:?}"))));
        let swap = g["seat"].as_u64().unwrap() as usize;
        assert!(swap < 2);
        let banked = g["steps"].is_array();
        let steps = if banked { &g["steps"] } else { &g["trace"] };
        let mut direct = [false; 2];
        let mut offered = [false; 2];
        let mut sh = [0; 2];
        let mut temple = [false; 2];
        for step in steps.as_array().unwrap() {
            let seat = p.decision_owner().index();
            assert_eq!(step[0], if banked { seat ^ swap } else { seat });
            let round = match p.stage() {
                Stage::Setup(_) => 0,
                Stage::Play(game) => game.rounds().round(),
            };
            if round > 2 {
                break;
            }
            let available = round == 1 && planned_actions(&p).any(stronghold);
            if round == 1 {
                direct[seat] |= p.legal_actions().into_iter().any(stronghold);
                offered[seat] |= available;
            }
            let moves: Vec<[u8; 16]> =
                serde_json::from_value(step[if banked { 2 } else { 1 }].clone()).unwrap();
            assert!(!moves.is_empty());
            for bytes in moves {
                assert_eq!(p.decision_owner().index(), seat);
                let m = Move::from_bytes(bytes).unwrap();
                if stronghold(m) {
                    assert!(round == 2 || available);
                    assert_eq!(sh[seat], 0);
                    sh[seat] = round;
                }
                if let Move::Play(Construction(Upgrade {
                    building: Building::Temple,
                    ..
                })) = m
                {
                    temple[seat] = true;
                }
                p.apply(&m).unwrap();
            }
        }
        assert!(matches!(p.stage(), Stage::Play(game) if game.rounds().round() > 2));
        for seat in 0..2 {
            if banked {
                let side = seat ^ swap;
                let recorded = g["sh"][side].as_u64().unwrap();
                assert_eq!(
                    u64::from(sh[seat]),
                    if recorded <= 2 { recorded } else { 0 }
                );
                assert_eq!(temple[seat], g["temple"][side].as_u64().unwrap() > 0);
            }
            println!(
                "{}",
                json!([
                    seed,
                    seat,
                    seat ^ swap,
                    direct[seat],
                    offered[seat],
                    sh[seat],
                    temple[seat]
                ])
            );
        }
    }
}
