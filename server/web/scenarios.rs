use serde_json::{json, Value};
use sessions::lobby::{Board, Options, Table};
use tm_core::maps::Map;
fn test(path: &str) -> Result<(), String> {
    let fixture: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let players: Vec<String> = serde_json::from_value(fixture["playerIds"].clone()).unwrap();
    let table = Table {
        id: 1,
        created_ms: 0,
        started: true,
        host: players[0].clone(),
        options: Options {
            name: "fixture".into(),
            max_players: players.len(),
            board: Board::BuiltIn(Map::Base),
            fan_factions: false,
            fire_ice_factions: false,
            fire_ice_scoring: "off".into(),
        },
        players,
    };
    let mut game = protocol::table::start(&table, false, 0, None, None)?;
    game.configure(&fixture)?;
    for (index, action) in fixture["actions"].as_array().unwrap().iter().enumerate() {
        let actor = action["playerId"].as_str().unwrap();
        let state = game.snapshot();
        let decision = &state["pendingDecision"];
        let kind = decision["type"].as_str().unwrap_or_default();
        // The recorded scripts omit confirmations between players.
        if kind == "turn_confirmation"
            || kind == "post_action_free_actions"
                && (decision["playerId"] != actor
                    || !matches!(
                        action["type"].as_str(),
                        Some(
                            "conversion" | "burn_power" | "replay_conversion" | "select_town_tile"
                        )
                    ))
        {
            game.apply(
                decision["playerId"].as_str().unwrap(),
                &json!({"type":"confirm_turn"}),
            )
            .map_err(|e| format!("{index} confirmation {e}"))?;
        }
        if action["type"] == "replay_conversion" {
            game.convert(actor, &action["params"])?;
            continue;
        }
        game.apply(actor, action).map_err(|e| {
            format!(
                "{index} {action}: {e}, pending {decision}, resources {}",
                state["players"][actor]["resources"]
            )
        })?;
    }
    let result = game.snapshot();
    if result["finished"] != true {
        return Err("game did not end".to_owned());
    }
    for (player, score) in fixture["expectedFinalScores"].as_object().unwrap() {
        if result["finalScoring"][player]["totalVp"] != *score {
            return Err(format!(
                "expected {} got {}",
                fixture["expectedFinalScores"], result["finalScoring"]
            ));
        }
    }
    Ok(())
}
fn main() {
    assert!(std::env::args().len() > 1, "missing fixtures");
    let mut failed = false;
    for path in std::env::args().skip(1) {
        if let Err(e) = test(&path) {
            eprintln!("Mismatch {path} {e}");
            failed = true
        }
    }
    assert!(!failed);
}
