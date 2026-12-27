use super::{message, Result};
use crate::solo_log::{self, Journal};
use engine::native::{reinforce::Policy, BankedPlayer};
use protocol::table::Solo;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::Read,
    path::Path,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use tm_core::random::Random;
use tm_core::{
    position::{NativePosition, Stage},
    Player, Position,
};
use tokio::sync::Semaphore;

const IDLE_LIMIT: Duration = Duration::from_secs(24 * 60 * 60);

struct Level {
    id: u64,
    name: &'static str,
    simulations: u32,
    banked: bool,
    frame: &'static str,
}

// Play export frame IDs, not filenames supplied by the client.
const LEVELS: [Level; 5] = [
    Level {
        id: 1200,
        name: "Apprentice",
        banked: false,
        simulations: 128,
        frame: "60df2eff7270e862dcab313f00732f518da262c7a474b4a87d3317214c88fe10",
    },
    Level {
        id: 1400,
        name: "Good player",
        banked: false,
        simulations: 128,
        frame: "ff57ae02e01dfe1775f198eb27de6ea1e538cf3c6e63809f520d25457be7da37",
    },
    Level {
        id: 1500,
        name: "Strong player",
        banked: false,
        simulations: 128,
        frame: "e4dd9152ebf039e326c936ab8a87f2d4476232e2980490479bf5bdc1831150fc",
    },
    Level {
        id: 1600,
        name: "Expert",
        banked: false,
        simulations: 256,
        frame: "9097695bd99dcb47de082afc51e5fcdcea7045e1189f49cd5c43229489981ce4",
    },
    Level {
        id: 1700,
        name: "Master",
        banked: true,
        simulations: 256,
        frame: "df9ddee4c8ad7e4e99c28b273a348542ad848c3ef473674998f4775e63079a1c",
    },
];

pub fn check_models() -> Result<()> {
    for level in &LEVELS {
        model(level.id)?;
    }
    Ok(())
}

fn model(level: u64) -> Result<(&'static Level, &'static Policy)> {
    static MODELS: [OnceLock<Result<Policy>>; LEVELS.len()] =
        [const { OnceLock::new() }; LEVELS.len()];
    let i = LEVELS
        .iter()
        .position(|x| x.id == level)
        .ok_or("Unavailable engine level.")?;
    let policy = MODELS[i]
        .get_or_init(|| {
            let path = format!("web/models/{level}.play");
            Policy::load_pinned(Path::new(&path), LEVELS[i].frame).map_err(|err| {
                eprintln!("Cannot load {path}: {err}");
                "Engine checkpoint unavailable."
            })
        })
        .as_ref()
        .map_err(|&e| e)?;
    Ok((&LEVELS[i], policy))
}

// Estimate the VP handicap from this setup, before seeing either human bid.
// Lots determine seats. Four short, independent self-play games, no training.
fn auction_bids(model: &Policy, start: &NativePosition, rng: &mut Random) -> Result<[u8; 2]> {
    let mut margin = 0i64;
    for _ in 0..4 {
        let mut pos = start.clone();
        for _ in 0..1024 {
            if pos.outcome(Player::First).is_some() {
                break;
            }
            let plan = model
                .choose_plan(&pos, 4, rng.next_u64(), &|| false)
                .map_err(|_| "Auction search failed")?;
            if plan.is_empty() {
                return Err("Auction move missing");
            }
            for mv in plan {
                pos.apply(&mv).map_err(|_| "Invalid auction move")?;
            }
        }
        let Stage::Play(game) = pos.stage() else {
            return Err("Incomplete auction estimate");
        };
        let vp = game.scores().ok_or("Incomplete auction estimate")?;
        margin += vp[0].total_vp - vp[1].total_vp;
    }
    let gap = (margin as f64 / 4.).round() as i64;
    Ok([gap.clamp(0, 40) as u8, (-gap).clamp(0, 40) as u8])
}

struct Game {
    table: Solo,
    policy: &'static Policy,
    config: &'static Level,
    bank: Option<BankedPlayer<'static>>,
    rng: Random,
    log: Journal,
}

impl Game {
    fn advance(&mut self) -> Result<()> {
        while let Some(pos) = self.table.position()? {
            let budget = self.config.simulations;
            let seed = self.rng.next_u64();
            let plan = if self.config.banked {
                // Auctions assign seats after game creation.
                if self.bank.is_none() {
                    self.bank = Some(
                        BankedPlayer::new(self.policy, pos.decision_owner(), budget)
                            .map_err(|_| "Invalid search budget.")?,
                    );
                }
                self.bank
                    .as_mut()
                    .unwrap()
                    .step(&pos, seed)
                    .map(|d| d.moves)
            } else {
                self.policy.choose_plan(&pos, budget, seed, &|| false)
            }
            .map_err(|err| {
                eprintln!("Engine search failed: {err}");
                "Engine search failed."
            })?;
            if plan.is_empty() {
                return Err("Engine had no move.");
            }
            for mv in plan {
                self.table.respond(mv)?;
                self.log
                    .record(json!({"event":"bot","move":mv.bytes(),"action":format!("{mv:?}")}));
            }
        }
        Ok(())
    }
}

// Private capability URLs never enter public lobby broadcasts. An idle game
// can be resumed by refreshing the page, until expiry or a server restart.
type SharedGame = Arc<Mutex<Game>>;

#[derive(Default)]
pub struct Games {
    entries: Mutex<HashMap<String, (Instant, SharedGame)>>,
}

fn game_id(p: &Value) -> &str {
    p["gameID"]
        .as_str()
        .or_else(|| p["gameId"].as_str())
        .unwrap_or("")
}

pub fn handles(req: &Value) -> bool {
    req["type"] == "create_solo" || game_id(&req["payload"]).starts_with("solo-")
}

impl Games {
    fn create(&self, p: &Value) -> Result<(String, SharedGame)> {
        let level = p["level"].as_u64().ok_or("Choose an engine level.")?;
        let (config, policy) = model(level)?;
        let name = config.name;
        let mut bytes = [0; 30];
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut bytes))
            .map_err(|_| "Could not create private game.")?;
        let id = format!(
            "solo-{:032x}",
            u128::from_le_bytes(bytes[..16].try_into().unwrap())
        );
        let mut rng = Random(u64::from_le_bytes(bytes[16..24].try_into().unwrap()));
        let code = bytes[24..].iter().map(|b| format!("{b:02x}")).collect();
        let human = p["creator"].as_str().unwrap_or("").trim();
        let seed = rng.next_u64();
        let mut options = p.clone();
        options["legacyLeech"] = json!(false);
        options["legacyUndo"] = json!(false);
        options["legacyCultSpades"] = json!(false);
        if p["fastAuction"] == true {
            options["first"] = json!("human");
        }
        let mut table = Solo::new(id.clone(), human, name, seed, &options)?;
        let sealed = if p["fastAuction"] == true {
            let bids = auction_bids(policy, table.initial_position(), &mut rng)?;
            table.open_auction(bids)?;
            Some(bids)
        } else {
            None
        };
        let mut entries = self.entries.lock().unwrap();
        entries.retain(|_, (last, game)| {
            let idle = last.elapsed();
            if idle > Duration::from_secs(300) {
                if let Ok(mut g) = game.try_lock() {
                    if let Some(bank) = &mut g.bank {
                        bank.clear_tree();
                    }
                }
            }
            idle < IDLE_LIMIT
        });
        if entries.len() >= 512 {
            return Err("Solo games are full. Please try again later.");
        }
        let mut log = Journal::new(code);
        let initial = table.snapshot();
        log.record(json!({"event":"start","version":4,"seed":seed.to_string(),
            "options":table.replay_setup(&options),"bot":name,"simulations":config.simulations,
            "frame":config.frame,"banked":config.banked,"sealed":sealed,
            "humanFirst":initial["turnOrder"][0]==human,
            "factions":[initial["players"][human]["faction"],initial["players"][name]["faction"]]}));
        let game = Arc::new(Mutex::new(Game {
            table,
            policy,
            config,
            bank: None,
            rng,
            log,
        }));
        entries.insert(id.clone(), (Instant::now(), game.clone()));
        Ok((id, game))
    }

    fn handle(&self, req: &Value, seat: Option<&str>) -> Result<(String, Vec<String>)> {
        let p = &req["payload"];
        let (id, game) = if req["type"] == "create_solo" {
            self.create(p)?
        } else {
            let id = game_id(p);
            let mut entries = self.entries.lock().unwrap();
            let (last, game) = entries.get_mut(id).ok_or("game_not_found")?;
            if last.elapsed() >= IDLE_LIMIT {
                return Err("game_not_found");
            }
            *last = Instant::now();
            (id.to_owned(), game.clone())
        };
        let mut game = game.lock().map_err(|_| "Engine game unavailable.")?;
        let mut out = vec![];
        match req["type"].as_str() {
            Some("create_solo") => (),
            Some("get_game_state") if p["playerID"] == game.table.human() => {
                game.log.record(json!({"event":"resume"}));
            }
            Some("perform_action") if seat == Some(&id) => {
                let result = game.table.apply(p);
                let mut row = json!({"event":"human","request":solo_log::request(p)});
                match result {
                    Ok((revision, duplicate)) => {
                        if !duplicate
                            && matches!(p["type"].as_str(), Some("solo_undo" | "undo_turn"))
                        {
                            game.bank = None;
                        }
                        row["revision"] = json!(revision);
                        row["duplicate"] = json!(duplicate);
                    }
                    Err(e) => row["error"] = json!(e),
                }
                game.log.record(row);
                match result {
                    Ok((revision, duplicate)) => out.push(message("action_accepted",
                        json!({"actionId":p["actionId"],"newRevision":revision,"duplicate":duplicate}))),
                    Err("revision mismatch") => out.push(message("action_rejected",
                        json!({"actionId":p["actionId"],"error":"revision_mismatch",
                            "currentRevision":game.table.snapshot()["revision"],"message":"Game state changed."}))),
                    Err(e) => return Err(e),
                }
            }
            _ => return Err("not seated"),
        }
        let result = game.advance();
        let mut snapshot = game.table.snapshot();
        snapshot["botSimulations"] = json!(game.config.simulations);
        snapshot["botBanked"] = json!(game.config.banked);
        snapshot["soloDebugCode"] = json!(game.log.code);
        if snapshot["finished"] == true && !game.log.finished {
            game.bank = None;
            let human = game.table.human();
            let vp = |n: &str| &snapshot["finalScoring"][n]["totalVp"];
            let bot = game.table.bot();
            let row =
                json!({"event":"finish","revision":snapshot["revision"],"vp":[vp(human),vp(bot)]});
            game.log.record(row);
            game.log.finished = true;
        }
        out.push(message("game_state_update", snapshot));
        if let Err(err) = result {
            game.log.record(json!({"event":"engine_error","error":err}));
            out.push(message("error", json!(err)));
        }
        Ok((id, out))
    }

    pub async fn reply(self: &Arc<Self>, req: Value, seat: &mut Option<String>) -> Vec<String> {
        static WORKERS: Semaphore = Semaphore::const_new(2);
        let permit = WORKERS.acquire().await.unwrap();
        let games = self.clone();
        let current = seat.clone();
        let action = req["type"] == "perform_action";
        let action_id = req["payload"]["actionId"].clone();
        let result = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            games.handle(&req, current.as_deref())
        })
        .await
        .unwrap_or(Err("Engine unavailable."));
        match result {
            Ok((id, out)) => {
                *seat = Some(id);
                out
            }
            Err(err) if action => vec![message(
                "action_rejected",
                json!({"actionId":action_id,"error":"action_rejected","message":err}),
            )],
            Err(err) => vec![message(
                "error",
                json!(match err {
                    "game_not_found" => "This solo game expired or the server restarted.",
                    "not seated" => "Open this solo game in the browser you started it in.",
                    other => other,
                }),
            )],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tm_core::setup::Faction;

    #[test]
    fn only_the_human_can_reconnect_and_retry() {
        let games = Games::default();
        for level in [1601, 1800, 0] {
            assert!(model(level).is_err());
        }
        let (id, _) = games
            .handle(
                &json!({"type":"create_solo","payload":{"creator":"A","level":1200}}),
                None,
            )
            .unwrap();
        let reconnect =
            |name: &str| json!({"type":"get_game_state","payload":{"gameID":id,"playerID":name}});
        assert!(games.handle(&reconnect("Apprentice"), None).is_err());
        let (_, messages) = games.handle(&reconnect("A"), None).unwrap();
        let state: Value = serde_json::from_str(&messages[0]).unwrap();
        assert_eq!(state["payload"]["botSimulations"], 128);
        let mut action = json!({"type":"perform_action","payload":{"gameID":id,"type":"set_player_options",
            "actionId":"retry","params":{"showIncomePreview":true}}});
        assert!(games.handle(&action, None).is_err());
        for duplicate in [false, true] {
            let (_, frames) = games.handle(&action, Some(&id)).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&frames[0]).unwrap()["payload"]["duplicate"],
                duplicate
            );
        }
        action["payload"]["actionId"] = json!("stale");
        action["payload"]["expectedRevision"] = json!(0);
        let (_, frames) = games.handle(&action, Some(&id)).unwrap();
        assert!(frames[0].contains("revision_mismatch"));
        assert!(frames[1].contains("game_state_update"));
    }

    #[test]
    fn solo_settings_follow_the_player_not_the_seat() {
        let create =
            |options: Value| Solo::new("solo-test".into(), "A", "Apprentice", 17, &options);
        for first in ["human", "bot"] {
            let game =
                create(json!({"first":first,"humanFaction":"Darklings","botFaction":"Witches"}))
                    .unwrap();
            let state = game.snapshot();
            assert_eq!(
                state["turnOrder"][0],
                if first == "human" { "A" } else { "Apprentice" }
            );
            assert_eq!(state["players"]["A"]["faction"], Faction::Darklings as u8);
            assert_eq!(
                state["players"]["Apprentice"]["faction"],
                Faction::Witches as u8
            );
            assert_eq!(game.position().unwrap().is_some(), first == "bot");
        }
        for bad in [
            json!({"first":"invalid"}),
            json!({"botFaction":"Yetis"}),
            json!({"humanFaction":"Witches","botFaction":"Auren"}),
            json!({"humanFaction":3}),
        ] {
            assert!(create(bad).is_err());
        }
    }

    #[test]
    fn master_undo_only_resets_search_on_a_committed_takeback() {
        let games = Games::default();
        let (id, _) = games.handle(&json!({"type":"create_solo","payload":{
            "creator":"A","level":1700,"first":"human","humanFaction":"Darklings","botFaction":"Giants"
        }}), None).unwrap();
        let game = games.entries.lock().unwrap()[&id].1.clone();
        let play = |kind, revision| {
            games
                .handle(
                    &json!({"type":"perform_action","payload":{
                        "gameID":id,"type":kind,"expectedRevision":revision,
                        "params":{"hex":{"q":7,"r":0}}
                    }}),
                    Some(&id),
                )
                .unwrap()
        };
        play("setup_dwelling", 0);
        assert!(game.lock().unwrap().bank.is_some());
        let (_, frames) = play("solo_undo", 2);
        assert!(frames[0].contains("revision_mismatch"));
        assert!(game.lock().unwrap().bank.is_some());
        let (_, frames) = play("solo_undo", 3);
        assert!(frames[0].contains("action_accepted"));
        assert!(game.lock().unwrap().bank.is_none());
    }

    #[test]
    fn every_level_plays_from_setup_to_final_scoring() {
        for (level, budget) in [
            (1200, 128),
            (1400, 128),
            (1500, 128),
            (1600, 256),
            (1700, 256),
        ] {
            let (config, policy) = model(level).unwrap();
            assert_eq!(config.simulations, budget);
            let mut game = Game {
                table: Solo::new("solo-test".into(), "A", config.name, level, &Value::Null)
                    .unwrap(),
                policy,
                config,
                bank: None,
                rng: Random(42),
                log: Journal::new("test".into()),
            };
            for _ in 0..100 {
                game.advance().unwrap();
                let state = game.table.snapshot();
                if state["finished"] == true {
                    break;
                }
                let card = || {
                    state["bonusCards"]["available"]
                        .as_object()
                        .unwrap()
                        .keys()
                        .next()
                        .unwrap()
                        .parse::<u8>()
                        .unwrap()
                };
                let (kind, params) = if state["setupSubphase"] == "dwellings" {
                    let home = Faction::ALL
                        .into_iter()
                        .find(|&f| state["players"]["A"]["faction"] == f as u8)
                        .unwrap()
                        .home();
                    let hex = state["map"]["hexes"]
                        .as_object()
                        .unwrap()
                        .values()
                        .find(|v| v["terrain"] == home && v["building"].is_null())
                        .unwrap();
                    ("setup_dwelling", json!({"hex":hex["coord"]}))
                } else if state["setupSubphase"] == "bonus_cards" {
                    ("setup_bonus_card", json!({"bonusCard":card()}))
                } else if state["pendingDecision"]["type"] == "leech_offer" {
                    ("decline_leech", json!({}))
                } else if state["pendingTurnConfirmationPlayerId"] == "A" {
                    ("confirm_turn", json!({}))
                } else if state["round"]["round"] == 6 {
                    ("pass", json!({}))
                } else {
                    ("pass", json!({"bonusCard":card()}))
                };
                if kind == "pass" {
                    let illegal = if state["round"]["round"] == 6 {
                        json!(card())
                    } else {
                        state["bonusCards"]["playerCards"]["A"].clone()
                    };
                    assert!(illegal.is_number());
                    assert!(game
                        .table
                        .apply(&json!({
                            "type":"pass", "params":{"bonusCard":illegal},
                            "expectedRevision":state["revision"]
                        }))
                        .is_err());
                    assert_eq!(game.table.snapshot(), state);
                }
                game.table
                    .apply(
                        &json!({"type":kind,"params":params,"expectedRevision":state["revision"]}),
                    )
                    .unwrap_or_else(|e| {
                        panic!("{level} {kind}: {e}, pending {}", state["pendingDecision"])
                    });
            }
            let state = game.table.snapshot();
            assert_eq!(state["round"]["round"], 6);
            assert_eq!(game.bank.is_some(), level == 1700);
            assert_eq!(state["finished"], true);
        }
    }
}
