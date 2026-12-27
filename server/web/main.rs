use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::Response,
    routing::get,
    Router,
};
use protocol::{now, table};
use serde_json::{json, Value};
use sessions::lobby::{Board, Error as LobbyError, Lobby, Options};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use table::Match;
use tm_core::maps::Map;
use tokio::sync::broadcast;

mod solo;
mod solo_log;

type Result<T> = std::result::Result<T, &'static str>;
type Shared = Arc<Mutex<Hub>>;
type Seats = HashMap<u64, String>;

struct Hub {
    solo: Arc<solo::Games>,
    lobby: Lobby,
    custom: HashMap<u64, Value>,
    games: HashMap<u64, Box<dyn Match>>,
    events: broadcast::Sender<(Option<u64>, Arc<String>)>,
}

fn message(kind: &str, payload: Value) -> String {
    json!({"type":kind,"payload":payload}).to_string()
}
fn lobby_error(err: LobbyError) -> Option<String> {
    let error = match err {
        LobbyError::Missing => "game_not_found",
        LobbyError::Started => "game_started",
        LobbyError::Full => "game_full",
        LobbyError::NotSeated => "not_in_game",
        LobbyError::AlreadySeated(id) => {
            return Some(message(
                "error",
                json!({"error":"already_in_game","gameId":id.to_string()}),
            ))
        }
        LobbyError::NotFull => "game_not_full",
        LobbyError::EmptyName | LobbyError::InvalidCapacity => "join_failed",
    };
    Some(message("error", json!({"error":error})))
}

impl Hub {
    fn new() -> Self {
        Self {
            solo: Arc::default(),
            lobby: Lobby::default(),
            custom: HashMap::new(),
            games: HashMap::new(),
            events: broadcast::channel(128).0,
        }
    }
    fn list(&self) -> String {
        let tables = self
            .lobby
            .list()
            .map(|t| {
                let options = &t.options;
                json!({
                    "id":t.id.to_string(), "name":options.name, "host":t.host,
                    "mapId":options.board.id(), "customMap":self.custom.get(&t.id),
                    "players":t.players, "maxPlayers":options.max_players,
                    "started":t.started, "createdAt":t.created_ms,
                    "enableFanFactions":options.fan_factions,
                    "enableFireIceFactions":options.fire_ice_factions,
                    "fireIceScoring":options.fire_ice_scoring
                })
            })
            .collect();
        message("lobby_state", Value::Array(tables))
    }
    fn publish(&self, id: Option<u64>, data: String) {
        let _ = self.events.send((id, Arc::new(data)));
    }
    fn handle(&mut self, seats: &mut Seats, req: &Value) -> Result<Option<String>> {
        let p = &req["payload"];
        let id = || {
            ["gameID", "gameId", "id"]
                .iter()
                .find_map(|&k| p[k].as_str()?.parse::<u64>().ok())
                .ok_or("missing game ID")
        };
        let name = |key: &str| {
            p[key]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("missing player name")
        };
        match req["type"].as_str().unwrap_or_default() {
            "list_games" => Ok(Some(self.list())),
            "create_game" => {
                let host = name("creator")?;
                let scoring = match p["fireIceScoring"].as_str().unwrap_or("").trim() {
                    "" | "off" => "off",
                    s @ ("on" | "random") => s,
                    _ => return Err("invalid scoring mode"),
                };
                let board = if p["customMap"].is_null() {
                    Board::BuiltIn(
                        Map::parse(p["mapId"].as_str().unwrap_or("")).ok_or("invalid map")?,
                    )
                } else {
                    let data = &p["customMap"];
                    let rows: Vec<Vec<u8>> =
                        serde_json::from_value(data["rows"].clone()).map_err(|_| "invalid map")?;
                    if data["rowCount"] != rows.len()
                        || data["firstRowColumns"] != rows.first().map_or(0, Vec::len)
                        || rows.len() > 128
                        || rows.first().is_some_and(|r| r.len() > 128)
                    {
                        return Err("invalid map dimensions");
                    }
                    let layout = tm_core::maps::Layout::custom(
                        &rows.iter().map(Vec::as_slice).collect::<Vec<_>>(),
                        data["firstRowLonger"] == true,
                    )?;
                    Board::Custom {
                        name: data["name"].as_str().unwrap_or("Custom").into(),
                        layout,
                    }
                };
                let options = Options {
                    name: p["name"].as_str().unwrap_or_default().into(),
                    max_players: p["maxPlayers"].as_u64().unwrap_or(5) as usize,
                    board,
                    fan_factions: p["enableFanFactions"] == true,
                    fire_ice_factions: p["enableFireIceFactions"] == true,
                    fire_ice_scoring: scoring.into(),
                };
                let id = match self.lobby.create(host, options, now()) {
                    Ok(id) => id,
                    Err(e) => return Ok(lobby_error(e)),
                };
                if !p["customMap"].is_null() {
                    self.custom.insert(id, p["customMap"].clone());
                }
                seats.insert(id, host.into());
                self.publish(None, self.list());
                Ok(Some(message(
                    "game_created",
                    json!({"gameId":id.to_string(),"playerId":host}),
                )))
            }
            "join_game" => {
                let id = id()?;
                let player = name("name")?;
                if let Err(e) = self.lobby.join(id, player) {
                    return Ok(lobby_error(e));
                }
                seats.insert(id, player.into());
                self.publish(None, self.list());
                Ok(Some(message(
                    "game_joined",
                    json!({"gameId":id.to_string(),"playerId":player}),
                )))
            }
            "leave_game" => {
                let id = id()?;
                if let Err(e) = self.lobby.leave(id, seats.get(&id).ok_or("not_in_game")?) {
                    return Ok(lobby_error(e));
                }
                seats.remove(&id);
                if self.lobby.get(id).is_none() {
                    self.custom.remove(&id);
                }
                self.publish(None, self.list());
                Ok(None)
            }
            "start_game" => {
                let id = id()?;
                let table = self.lobby.get(id).ok_or("game_not_found")?;
                if seats.get(&id) != Some(&table.host) {
                    return Err("host required");
                }
                if table.started {
                    return Err("game_started");
                }
                if table.players.len() != table.options.max_players {
                    return Err("game_not_full");
                }
                let mode = match p["setupMode"].as_str() {
                    None | Some("" | "snellman") => None,
                    Some("auction") => Some(tm_core::auction::Mode::Regular),
                    Some("fast_auction" | "fast-auction" | "fast auction") => {
                        Some(tm_core::auction::Mode::Fast)
                    }
                    _ => return Err("unsupported setup mode"),
                };
                let timer = if p["turnTimerEnabled"] == true {
                    let ms = |key: &str, default: i64| {
                        p.get(key)
                            .map_or(Some(default), Value::as_i64)
                            .and_then(|v| v.checked_mul(1000))
                            .ok_or("invalid turn timer")
                    };
                    let initial = ms("turnTimerSeconds", 1500)?;
                    let increment = ms("turnTimerIncrementSeconds", 0)?;
                    if initial <= 0 || increment < 0 {
                        return Err("invalid turn timer");
                    }
                    Some((initial, increment))
                } else {
                    None
                };
                let game = table::start(
                    table,
                    p["randomizeTurnOrder"] != false,
                    now() as u64,
                    mode,
                    timer,
                )?;
                self.lobby.start(id).map_err(|_| "game_not_found")?;
                self.games.insert(id, game);
                self.publish(Some(id), self.snapshot(id)?);
                self.publish(None, self.list());
                Ok(None)
            }
            "get_game_state" => {
                let id = id()?;
                let table = self.lobby.get(id).ok_or("game_not_found")?;
                let requested = p["playerID"]
                    .as_str()
                    .or_else(|| p["playerId"].as_str())
                    .unwrap_or("");
                if seats.get(&id).is_none_or(|s| s.is_empty()) {
                    let player = table
                        .players
                        .iter()
                        .find(|s| s.as_str() == requested)
                        .cloned()
                        .unwrap_or_default();
                    if player.is_empty() && !table.started {
                        return Err("not_in_game");
                    }
                    seats.insert(id, player);
                }
                Ok(Some(self.snapshot(id)?))
            }
            op @ ("test_apply_fixture_settings"
            | "test_apply_conversion"
            | "test_replay_actions_to_index")
                if std::env::var("TM_ENABLE_TEST_COMMANDS").as_deref() == Ok("1") =>
            {
                let id = id()?;
                let game = self.games.get_mut(&id).ok_or("game_not_found")?;
                let player = seats
                    .get(&id)
                    .filter(|s| !s.is_empty())
                    .ok_or("not seated")?;
                match op {
                    "test_apply_conversion" => {
                        if p.get("playerId")
                            .or_else(|| p.get("playerID"))
                            .is_some_and(|v| v != player)
                        {
                            return Err("wrong seat");
                        }
                        game.convert(player, p)?;
                    }
                    "test_replay_actions_to_index" => {
                        let end = p["endExclusive"].as_u64().ok_or("invalid index")? as usize;
                        let actions = p["actions"]
                            .as_array()
                            .and_then(|a| a.get(..end))
                            .ok_or("invalid actions")?;
                        for a in actions {
                            let name = a["playerId"].as_str().ok_or("missing player")?;
                            if a["type"] == "replay_conversion" {
                                game.convert(name, &a["params"])?
                            } else {
                                game.apply(name, a)?;
                            }
                        }
                    }
                    _ => game.configure(p)?,
                }
                let state = game.snapshot();
                let rev = state["revision"].clone();
                self.publish(Some(id), message("game_state_update", state));
                Ok(Some(message(
                    "test_command_applied",
                    json!({"gameID":id.to_string(),"newRevision":rev}),
                )))
            }
            "perform_action" => {
                let id = id()?;
                let player = seats
                    .get(&id)
                    .filter(|name| !name.is_empty())
                    .ok_or("not seated")?;
                let game = self.games.get_mut(&id).ok_or("game_not_found")?;
                let (revision, duplicate) = match game.apply(player, p) {
                    Err("revision mismatch") => {
                        return Ok(Some(message(
                            "action_rejected",
                            json!({
                                "actionId":p["actionId"],"error":"revision_mismatch","message":"Game state changed. Refresh before retrying.",
                                "expectedRevision":p["expectedRevision"],"currentRevision":game.snapshot()["revision"]
                            }),
                        )))
                    }
                    other => other?,
                };
                if !duplicate {
                    self.publish(Some(id), self.snapshot(id)?);
                }
                Ok(Some(message(
                    "action_accepted",
                    json!({"actionId":p["actionId"],"newRevision":revision,"duplicate":duplicate}),
                )))
            }
            _ => Err("unsupported request"),
        }
    }
    fn reply(&mut self, seats: &mut Seats, req: &Value) -> Option<String> {
        match self.handle(seats, req) {
            Ok(data) => data,
            Err(reason)
                if req["type"] == "perform_action"
                    || req["type"].as_str().is_some_and(|v| v.starts_with("test_")) =>
            {
                let code = match reason {
                    "not seated" => "unauthorized",
                    "missing game ID" => "missing_game_id",
                    "unsupported action" => "invalid_action",
                    "unsupported request" => "forbidden",
                    _ => "action_rejected",
                };
                Some(message(
                    "action_rejected",
                    json!({"actionId":req["payload"]["actionId"],"error":code,"reason":reason,"message":reason}),
                ))
            }
            Err(reason) => Some(message("error", json!({"error":reason}))),
        }
    }
    fn snapshot(&self, id: u64) -> Result<String> {
        Ok(message(
            "game_state_update",
            self.games.get(&id).ok_or("game_not_found")?.snapshot(),
        ))
    }
}

async fn connect(State(hub): State<Shared>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(512 * 1024)
        .on_upgrade(move |socket| serve(socket, hub))
}

async fn serve(mut socket: WebSocket, hub: Shared) {
    let mut events = hub.lock().unwrap().events.subscribe();
    let solo = hub.lock().unwrap().solo.clone();
    let mut solo_seat = None;
    let maps = [
        ("archipelago", "Archipelago"),
        ("base", "Base"),
        ("custom", "Custom"),
        ("fire-and-ice", "Fire & Ice"),
        ("fjords", "Fjords"),
        ("lakes", "Lakes"),
        ("revised-base", "Revised Base"),
    ];
    let available = message(
        "available_maps",
        json!(maps.map(|(id, name)| json!({"id":id,"name":name}))),
    );
    if socket
        .send(Message::Text(available.clone().into()))
        .await
        .is_err()
    {
        return;
    }
    let mut seats = Seats::new();
    loop {
        let out = tokio::select! {
            msg=socket.recv()=>{
                let text=match msg{Some(Ok(Message::Text(v)))=>v,Some(Ok(Message::Close(_)))|None|Some(Err(_))=>break,_=>continue};
                let req=serde_json::from_str::<Value>(&text).unwrap_or(Value::Null);
                if solo::handles(&req) {
                    for data in solo.reply(req, &mut solo_seat).await {
                        if socket.send(Message::Text(data.into())).await.is_err() { return; }
                    }
                    continue;
                }
                let reply=hub.lock().unwrap().reply(&mut seats,&req);
                if req["type"]=="list_games" && socket.send(Message::Text(available.clone().into())).await.is_err(){break}
                let Some(data)=reply else{continue};
                data
            },
            event=events.recv()=>{
                let Ok((id,data))=event else{break};
                if id.is_some_and(|id|!seats.contains_key(&id)){continue}
                (*data).clone()
            }
        };
        if socket.send(Message::Text(out.into())).await.is_err() {
            break;
        }
    }
}

async fn cors(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    use axum::http::{header::*, HeaderValue, Method};
    use axum::response::IntoResponse;
    let mut response = if req.method() == Method::OPTIONS {
        ().into_response()
    } else {
        next.run(req).await
    };
    let headers = response.headers_mut();
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(
        ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS"),
    );
    headers.insert(
        ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type, Authorization"),
    );
    response
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--check-models") {
        return solo::check_models().map_err(std::io::Error::other);
    }
    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
    let addr = if let Some(number) = port.strip_prefix(':').filter(|s| !s.contains(':')) {
        format!("0.0.0.0:{number}")
    } else if port.contains(':') {
        port
    } else {
        format!("0.0.0.0:{port}")
    };
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    eprintln!("Terra Mystica server on {}", listener.local_addr()?);
    let router = Router::new()
        .route("/health", get(|| async { "OK" }))
        .route("/api/ws", get(connect))
        .with_state(Arc::new(Mutex::new(Hub::new())))
        .merge(replay::router())
        .layer(axum::middleware::from_fn(cors));
    axum::serve(listener, router).await
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup(mode: &str) -> (Hub, [Seats; 3]) {
        let mut hub = Hub::new();
        let mut clients = std::array::from_fn(|_| Seats::new());
        hub.handle(
            &mut clients[0],
            &json!({"type":"create_game","payload":{"creator":"A","maxPlayers":3}}),
        )
        .unwrap();
        for (i, name) in [(1, "B"), (2, "C")] {
            hub.handle(
                &mut clients[i],
                &json!({"type":"join_game","payload":{"name":name,"id":"1"}}),
            )
            .unwrap();
        }
        hub.handle(&mut clients[0],&json!({"type":"start_game","payload":{"gameID":"1","turnTimerEnabled":true,"setupMode":mode,"randomizeTurnOrder":false}})).unwrap();
        (hub, clients)
    }
    fn act(hub: &mut Hub, client: &mut Seats, kind: &str, params: Value) {
        let rev = hub.games[&1].snapshot()["revision"].as_u64().unwrap();
        let msg = json!({"type":"perform_action","payload":{"gameID":"1","type":kind,"params":params,"actionId":rev.to_string(),"expectedRevision":rev}});
        hub.handle(client, &msg).unwrap();
        let retry = hub.handle(client, &msg).unwrap().unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&retry).unwrap()["payload"]["duplicate"],
            true
        );
        assert_eq!(hub.games[&1].snapshot()["revision"], rev + 1);
    }

    // Enumerate the histories in Delivery.tla using real option commands.
    // Each prefix is rebuilt so failed requests cannot contaminate other paths.
    #[test]
    fn delivery_histories() {
        let mut pending = vec![Vec::<usize>::new()];
        let mut visited = 0;
        while let Some(prefix) = pending.pop() {
            visited += 1;
            let (mut hub, _) = setup("snellman");
            let game = hub.games.get_mut(&1).unwrap();
            let option = |id: usize, expected: usize| {
                json!({
                    "type":"set_player_options", "params":{"showIncomePreview":true},
                    "actionId": if id == 0 { String::new() } else { id.to_string() },
                    "expectedRevision":expected
                })
            };
            for (rev, &id) in prefix.iter().enumerate() {
                assert_eq!(
                    game.apply("A", &option(id, rev)),
                    Ok((rev as u64 + 1, false))
                );
            }
            let revision = prefix.len() as u64;
            for id in 0..=3 {
                let seen = id != 0 && prefix.contains(&id);
                let result = game.apply("A", &option(id, 99));
                if seen {
                    assert_eq!(result, Ok((revision, true)));
                } else {
                    assert_eq!(result, Err("revision mismatch"));
                    let mut invalid = option(id, prefix.len());
                    invalid["params"]["confirmActions"] = json!("bad");
                    assert!(game.apply("A", &invalid).is_err());
                    if prefix.len() < 3 {
                        let mut path = prefix.clone();
                        path.push(id);
                        pending.push(path);
                    }
                }
            }
            assert_eq!(game.snapshot()["revision"], revision);
        }
        assert_eq!(visited, 52);
    }

    #[test]
    fn reconnect_spectator_and_stale_action() {
        let (mut hub, mut clients) = setup("snellman");
        let read =
            |name: &str| json!({"type":"get_game_state","payload":{"gameID":"1","playerID":name}});
        let mut spectator = Seats::new();
        hub.handle(&mut spectator, &read("watcher")).unwrap();
        let request = json!({"type":"perform_action","payload":{"gameID":"1","type":"select_faction","params":{"faction":"Giants"},"actionId":"a","expectedRevision":0}});
        let response = |h: &mut Hub, c: &mut Seats| {
            serde_json::from_str::<Value>(&h.reply(c, &request).unwrap()).unwrap()
        };
        assert_eq!(
            response(&mut hub, &mut spectator)["payload"]["error"],
            "unauthorized"
        );
        let mut reconnected = Seats::new();
        hub.handle(&mut reconnected, &read("A")).unwrap();
        act(
            &mut hub,
            &mut reconnected,
            "select_faction",
            json!({"faction":"Witches"}),
        );
        let stale = response(&mut hub, &mut clients[1]);
        assert_eq!(stale["payload"]["error"], "revision_mismatch");
        assert_eq!(stale["payload"]["currentRevision"], 1);
        assert_eq!(hub.games[&1].snapshot()["players"]["B"]["faction"], 0);
    }

    #[test]
    fn auctions_set_starting_points_and_order() {
        for mode in ["auction", "fast_auction"] {
            let (mut hub, mut clients) = setup(mode);
            let names = ["Nomads", "Giants", "Witches"];
            for (i, name) in names.iter().enumerate() {
                act(
                    &mut hub,
                    &mut clients[i],
                    "auction_nominate",
                    json!({"faction":name}),
                );
            }
            if mode == "auction" {
                for (i, lot) in [1, 2, 0].into_iter().enumerate() {
                    act(
                        &mut hub,
                        &mut clients[i],
                        "auction_bid",
                        json!({"faction":names[lot],"vpReduction":i+10}),
                    );
                }
            } else {
                for i in [2, 0, 1] {
                    let mut bids = json!({"Nomads":0,"Giants":0,"Witches":0});
                    bids[names[(i + 1) % 3]] = json!(10 + i);
                    act(
                        &mut hub,
                        &mut clients[i],
                        "fast_auction_submit_bids",
                        json!({"bids":bids}),
                    );
                }
            }
            let state = hub.games[&1].snapshot();
            assert_eq!(state["turnTimer"]["activePlayerIds"], json!(["C"]));
            assert_eq!(state["turnOrder"], json!(["C", "A", "B"]));
            assert_eq!(state["players"]["C"]["victoryPoints"], 28);
            assert_eq!(state["players"]["A"]["victoryPoints"], 30);
            assert_eq!(state["players"]["B"]["victoryPoints"], 29);
        }
    }

    #[test]
    fn hub_reaches_scoring_through_six_rounds() {
        let (mut hub, mut clients) = setup("snellman");
        for (i, f) in ["Witches", "Dwarves", "Mermaids"].iter().enumerate() {
            act(
                &mut hub,
                &mut clients[i],
                "select_faction",
                json!({"faction":f}),
            );
        }
        for _ in 0..64 {
            let state = hub.games[&1].snapshot();
            if state["finished"] == true {
                assert_eq!(state["round"]["round"], 6);
                return;
            }
            let i = state["currentTurn"].as_u64().unwrap() as usize;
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
            if state["phase"] == 0 {
                if state["setupSubphase"] == "dwellings" {
                    let h = state["map"]["hexes"]
                        .as_object()
                        .unwrap()
                        .values()
                        .find(|v| v["terrain"] == [3, 4, 2][i] && v["building"].is_null())
                        .unwrap();
                    act(
                        &mut hub,
                        &mut clients[i],
                        "setup_dwelling",
                        json!({"hex":h["coord"]}),
                    );
                } else {
                    act(
                        &mut hub,
                        &mut clients[i],
                        "setup_bonus_card",
                        json!({"bonusCard":card()}),
                    );
                }
            } else if state["pendingTurnConfirmationPlayerId"] != "" {
                let actor = state["pendingTurnConfirmationPlayerId"].as_str().unwrap();
                let seat = ["A", "B", "C"]
                    .iter()
                    .position(|&name| name == actor)
                    .unwrap();
                act(&mut hub, &mut clients[seat], "confirm_turn", json!({}));
            } else {
                act(
                    &mut hub,
                    &mut clients[i],
                    "pass",
                    if state["round"]["round"] == 6 {
                        json!({})
                    } else {
                        json!({"bonusCard":card()})
                    },
                );
            }
        }
        panic!("game did not end");
    }
}
