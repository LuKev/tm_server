use super::*;
use sessions::lobby::{Board, Options, Table};
use tm_core::{
    board::Hex,
    economy::{round_income, BonusCard, Building, Buildings},
    maps::Layout,
    power::Power,
};

pub struct Replay {
    pub(super) log: Log,
    pub(super) index: usize,
    pub(super) state: Value,
    initial: Value,
    board: Layout,
}
fn tile(code: &str) -> Option<Value> {
    use tm_core::rounds::ScoringTile;
    let index = code
        .strip_prefix("SCORE")?
        .parse::<usize>()
        .ok()?
        .checked_sub(1)?;
    let id = *[7, 8, 0, 5, 1, 2, 6, 3, 4].get(index)?;
    ScoringTile::PLAYABLE
        .into_iter()
        .find(|&t| t as u8 == id)
        .map(protocol::table::tile_json)
}
fn add(v: &mut Value, n: i64) {
    *v = json!(v.as_i64().unwrap_or(0).saturating_add(n))
}
fn card(s: &str) -> Option<usize> {
    BONUS.iter().position(|&c| s == c)
}
fn key(h: Hex) -> String {
    format!("{},{}", h.0, h.1)
}
fn integer(v: &Value) -> i64 {
    v.as_i64().unwrap_or_default()
}
fn initial(id: &str, log: &Log) -> Result<Value, String> {
    let table = Table {
        id: 1,
        options: Options {
            name: id.into(),
            max_players: log.players.len(),
            board: Board::BuiltIn(log.board),
            fan_factions: true,
            fire_ice_factions: true,
            fire_ice_scoring: "off".into(),
        },
        created_ms: 0,
        host: log.players.first().ok_or("missing players")?.clone(),
        players: log.players.clone(),
        started: true,
    };
    let mut game = protocol::table::start(&table, false, 0, None, None)?;
    if !log.cards.is_empty() && !log.scoring.is_empty() {
        // Archived tables can use schedules no longer available in the lobby.
        let _=game.configure(&json!({"scoringTiles":log.scoring,"bonusCards":log.cards,"turnOrderPolicy":if log.variable{"pass_order"}else{"cyclic_from_first_passer"}}));
    }
    for p in &log.players {
        game.apply(p, &json!({"type":"select_faction","params":{"faction":p}}))?;
    }
    let mut s = game.snapshot();
    if let Some(tile) = log.settings["fire_ice_final_scoring_tile"].as_str() {
        s["fireIceFinalScoringTile"] = json!(tile);
        s["fireIceFinalScoringSetting"] = json!("on")
    }
    s["id"] = json!(id);
    s["started"] = json!(true);
    s["revision"] = json!(0);
    s["passOrder"] = json!([]);
    s["cultTracks"]["bonusPositionsClaimed"] = json!({});
    s["scoringTiles"] = json!({"tiles":log.scoring.iter().filter_map(|c|tile(c)).collect::<Vec<_>>(),"priestsSent":{}});
    s["bonusCards"]["available"] = json!({});
    for c in &log.cards {
        if let Some(i) = card(c) {
            s["bonusCards"]["available"][i.to_string()] = json!(0)
        }
    }
    for p in &log.players {
        s["players"][p]["victoryPoints"] = json!(log.vp.get(p).unwrap_or(&20));
        s["players"][p]["buildings"] = json!({});
        if let Some(&terrain) = log.terrain.get(p) {
            s["players"][p]["startingTerrain"] = json!(terrain);
            if p == "Riverwalkers" {
                s["players"][p]["unlockedTerrains"][terrain.to_string()] = json!(true)
            }
            if p == "Shapeshifters" {
                s["players"][p]["homeTerrain"] = json!(terrain)
            }
        }
        if let Some(t) = log.settings["starting_cult_choices"][p].as_str() {
            if let Some(track) = t.chars().next() {
                change_cult(&mut s, p, &track.to_ascii_uppercase().to_string(), 1, false)
            }
        }
        s["cultTracks"]["playerPositions"][p] = s["players"][p]["cults"].clone();
        s["favorTiles"]["playerTiles"][p] = json!([]);
    }
    Ok(s)
}
// Bind choices to events once so jumping backward and forward is deterministic.
fn resolve_config(log: &mut Log) -> Result<(), String> {
    let board = log.board.layout();
    for key in ["river_build_hexes", "acolytes_cult_tracks"] {
        let Some(config) = log.settings.get(key) else {
            continue;
        };
        for (player, values) in config.as_object().ok_or_else(|| format!("invalid {key}"))? {
            let name = canonical(player)?;
            if !log.players.contains(&name) {
                return Err(format!("unknown player {player} in {key}"));
            }
            let mut events = log.events.iter_mut().filter(|e| e.player == name);
            for item in values
                .as_array()
                .ok_or_else(|| format!("expected {key} list"))?
            {
                let raw = item
                    .as_str()
                    .ok_or_else(|| format!("invalid {key} entry"))?
                    .trim();
                if key == "river_build_hexes" {
                    let (q, r) = raw
                        .split_once('_')
                        .ok_or("expected Q_R river coordinates")?;
                    let hex = Hex(
                        q.parse().map_err(|_| "invalid river column")?,
                        r.parse().map_err(|_| "invalid river row")?,
                    );
                    if board.terrain().get(&hex) != Some(&7) {
                        return Err(format!("expected river at {raw}"));
                    }
                    if let Some(e) = events.find(|e| e.code.starts_with("R~")) {
                        e.river = Some(hex)
                    }
                } else {
                    let track = match raw.to_ascii_uppercase().as_str() {
                        "F" | "FIRE" => 0,
                        "W" | "WATER" => 1,
                        "E" | "EARTH" => 2,
                        "A" | "AIR" => 3,
                        _ => return Err(format!("invalid cult track {raw}")),
                    };
                    if let Some(e) = events.find(|e| e.round > 0 && e.code.ends_with("-VOLCANO")) {
                        e.payment = Some(track)
                    }
                }
            }
        }
    }
    Ok(())
}
impl Replay {
    // The cursor, rendered document and resolved log are one consistent view.
    pub fn log(&self) -> &Log {
        &self.log
    }
    pub fn index(&self) -> usize {
        self.index
    }
    pub fn state(&self) -> &Value {
        &self.state
    }

    pub fn new(id: &str, mut log: Log) -> Result<Self, String> {
        resolve_config(&mut log)?;
        let initial = initial(id, &log)?;
        Ok(Self {
            state: initial.clone(),
            initial,
            board: log.board.layout(),
            log,
            index: 0,
        })
    }
    pub fn provide(&mut self, v: &Value) -> Result<(), String> {
        let mut log = self.log.clone();
        log.provide(v);
        let mut next = Self::new(self.state["id"].as_str().unwrap_or(""), log)?;
        next.seek(self.index).map_err(|e| e.to_string())?;
        *self = next;
        Ok(())
    }
    pub fn metadata(&self) -> Value {
        let (lines, loc) = self.log.render();
        let cards = self.log.cards.is_empty();
        let scores = self.log.scoring.len() != 6;
        let missing = if cards || scores {
            json!({"GlobalBonusCards":cards,"GlobalScoringTiles":scores,"BonusCardSelections":{},"PlayerFactions":{}})
        } else {
            Value::Null
        };
        json!({"gameId":self.state["id"],"missingInfo":missing,"players":self.log.players,"currentIndex":self.index,"totalActions":self.log.len(),"logStrings":lines,"logLocations":loc})
    }
    pub fn seek(&mut self, index: usize) -> Result<(), Value> {
        if index > self.log.len() {
            return Err(json!({"error":"action index out of range"}));
        }
        let missing = |e: &&Event| e.code == "BON-?" || (e.round < 6 && e.code == "PASS");
        if let Some(e) = self.log.events[..index].iter().find(missing) {
            let mut all = BTreeMap::<u8, Vec<&str>>::new();
            for event in self.log.events.iter().filter(missing) {
                all.entry(event.round).or_default().push(&event.player)
            }
            return Err(
                json!({"error":"missing bonus card selections","type":if e.round==0{"initial_bonus_card"}else{"pass_bonus_card"},"players":all[&e.round],"round":e.round,"allMissingPasses":all}),
            );
        }
        // All fallible checks must precede this point, including on rewind.
        if index < self.index {
            self.state = self.initial.clone();
            self.index = 0
        }
        while self.index < index {
            let e = &self.log.events[self.index];
            apply(&mut self.state, &self.board, e, self.log.variable);
            self.index += 1;
            self.state["revision"] = json!(self.index);
            if let Some(next) = self.log.events.get(self.index) {
                self.state["currentTurn"] = json!(strings(&self.state["turnOrder"])
                    .iter()
                    .position(|p| p == &next.player)
                    .unwrap_or(0));
            } else if e.round == 6 {
                finish(&mut self.state, &self.board, e.observation.is_null());
            }
        }
        debug_assert_eq!(self.index, index);
        debug_assert_eq!(self.state["revision"], index);
        Ok(())
    }
}
fn adjust(p: &mut Value, unit: &str, n: i64) {
    if n == 0 {
        return;
    }
    let r = &mut p["resources"];
    match unit {
        "C" => add(&mut r["coins"], n),
        "P" => add(&mut r["priests"], n),
        "W" => add(&mut r["workers"], n),
        "VP" => add(&mut p["victoryPoints"], n),
        "PW" | "burn" => {
            let pw = &mut r["power"];
            let mut power = Power {
                one: integer(&pw["powerI"]) as u32,
                two: integer(&pw["powerII"]) as u32,
                three: integer(&pw["powerIII"]) as u32,
            };
            let n = n.clamp(-1000000, 1000000);
            if unit == "burn" {
                let _ = power.burn(n as u32);
            } else if n < 0 {
                let _ = power.spend((-n) as u32);
            } else {
                let _ = power.gain(n as u32);
            }
            *pw = json!({"powerI":power.one,"powerII":power.two,"powerIII":power.three})
        }
        _ => {}
    }
}
fn counts(player: &Value) -> Buildings {
    let mut counts = [0u8; 5];
    for b in player["buildings"]
        .as_object()
        .into_iter()
        .flat_map(|o| o.values())
    {
        if let Some(n) = counts.get_mut(integer(&b["type"]) as usize) {
            *n = n.saturating_add(1)
        }
    }
    Buildings::new(counts).unwrap_or_else(|_| Buildings::new([0; 5]).unwrap())
}
fn favors(s: &Value, p: &str) -> [bool; 12] {
    std::array::from_fn(|i| {
        s["favorTiles"]["playerTiles"][p]
            .as_array()
            .is_some_and(|a| a.contains(&json!(i)))
    })
}
fn begin_round(s: &mut Value, e: &Event, variable: bool) {
    let passes = strings(&s["passOrder"]);
    let mut order = strings(&s["turnOrder"]);
    if !e.order.is_empty() {
        order = e.order.clone()
    } else if variable && passes.len() == order.len() {
        order = passes
    } else if let Some(i) = order.iter().position(|p| Some(p) == passes.first()) {
        order.rotate_left(i)
    }
    s["turnOrder"] = json!(order);
    s["passOrder"] = json!([]);
    s["round"]["round"] = json!(e.round);
    s["phase"] = json!(3);
    s["powerActions"]["UsedActions"] = json!({});
    s["scoringTiles"]["priestsSent"] = json!({});
    for coins in s["bonusCards"]["available"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        add(coins, 1)
    }
    for name in &order {
        s["players"][name]["hasPassed"] = json!(false);
        s["players"][name]["strongholdActionUsed"] = json!(false);
        s["players"][name]["bonusCardUsed"] = json!(false);
        if e.observation.is_null() {
            if let Some(id) = s["bonusCards"]["playerCards"][name].as_u64() {
                let Ok(card) = BonusCard::from_id(id as u8) else {
                    continue;
                };
                let Ok(f) = faction(name) else { continue };
                let income = round_income(f, counts(&s["players"][name]), card, favors(s, name));
                let p = &mut s["players"][name];
                for (unit, n) in [
                    ("C", income.coins),
                    ("P", income.priests),
                    ("W", income.workers),
                    ("PW", income.power),
                ] {
                    adjust(p, unit, n.into())
                }
            }
        }
    }
}
fn apply(s: &mut Value, board: &Layout, e: &Event, variable: bool) {
    let p = &e.player;
    let old_vp = integer(&s["players"][p]["victoryPoints"]);
    if e.round as i64 != integer(&s["round"]["round"]) {
        begin_round(s, e, variable)
    }
    let f = faction(p).unwrap();
    if let Some(hex) = e.river {
        let k = key(hex);
        let dwelling = json!({"ownerPlayerId":p,"type":Building::Dwelling as u8,"faction":f as u8});
        s["map"]["hexes"][&k]["building"] = dwelling.clone();
        s["players"][p]["buildings"][k] = dwelling;
    }
    if let Some(track) = e.payment {
        if let Some(at) = e
            .code
            .strip_suffix("-VOLCANO")
            .and_then(|t| t.rsplit('-').next())
            .and_then(|label| board.hex(label))
        {
            let old = &s["map"]["hexes"][key(at)]["terrain"];
            let opponent = s["players"]
                .as_object()
                .unwrap()
                .iter()
                .any(|(other, player)| {
                    if other == p || other == "Riverwalkers" {
                        return false;
                    }
                    player["homeTerrain"]
                        .as_u64()
                        .or_else(|| player["startingTerrain"].as_u64())
                        .or_else(|| faction(other).ok().map(|f| f.home() as u64))
                        == old.as_u64()
                });
            if s["players"][p]["cults"][track.to_string()] == 10 {
                s["cultTracks"]["position10Occupied"]
                    .as_object_mut()
                    .unwrap()
                    .remove(&track.to_string());
                add(&mut s["players"][p]["keys"], 1);
            }
            change_cult(s, p, TRACKS[track], -3 - i64::from(opponent), false);
        }
    }
    for code in e.code.split('.') {
        action(s, board, p, f, code, e.observation.is_null())
    }
    if let Some(delta) = e.observation["delta"].as_array() {
        for pair in delta {
            let unit = pair[0].as_str().unwrap_or("");
            let amount = integer(&pair[1]);
            if e.code == "SAFE" && amount > 0 && matches!(unit, "C" | "P" | "W") {
                let field = match unit {
                    "C" => "treasuryCoins",
                    "P" => "treasuryPriests",
                    _ => "treasuryWorkers",
                };
                add(&mut s["players"][p][field], amount);
            } else {
                adjust(&mut s["players"][p], unit, amount)
            }
        }
    } else if let Some(row) = e.observation.as_object() {
        for (k, v) in row {
            if k == "resources" {
                for (key, value) in v.as_object().unwrap() {
                    s["players"][p][k][key] = value.clone()
                }
            } else {
                s["players"][p][k] = v.clone()
            }
        }
    }
    if e.round == 6 && (e.code.contains("VP-") || e.code == "SCORE-RESOURCES") {
        let field = if e.code.ends_with("NETWORK") {
            "areaVp"
        } else if e.code.ends_with("RESOURCES") {
            "resourceVp"
        } else {
            "cultVp"
        };
        let delta = integer(&s["players"][p]["victoryPoints"]) - old_vp;
        add(&mut s["finalScoring"][p][field], delta);
    }
    s["cultTracks"]["playerPositions"][p] = s["players"][p]["cults"].clone();
    for i in 0..4 {
        let t = i.to_string();
        if s["players"][p]["cults"][&t] == 10 {
            s["cultTracks"]["position10Occupied"][t] = json!(p)
        }
    }
}
fn award(s: &mut Value, p: &str, what: i64) {
    let round = integer(&s["round"]["round"]);
    if round < 1 {
        return;
    }
    let tile = &s["scoringTiles"]["tiles"][round as usize - 1];
    if tile["actionType"] == what {
        let vp = integer(&tile["actionVP"]);
        adjust(&mut s["players"][p], "VP", vp)
    }
}
fn change_cult(s: &mut Value, p: &str, track: &str, n: i64, power: bool) {
    let Some(i) = TRACKS.iter().position(|&t| t == track) else {
        return;
    };
    let slot = i.to_string();
    let old = integer(&s["players"][p]["cults"][&slot]);
    let new = old.saturating_add(n).clamp(0, 10);
    s["players"][p]["cults"][slot] = json!(new);
    if power {
        for (level, amount) in [(3, 1), (5, 2), (7, 2), (10, 3)] {
            if old < level && new >= level {
                adjust(&mut s["players"][p], "PW", amount)
            }
        }
    }
}
fn build(
    s: &mut Value,
    p: &str,
    f: Faction,
    at: Option<Hex>,
    b: Building,
    estimate: bool,
    free: bool,
) {
    let Some(h) = at else { return };
    let k = key(h);
    let piece = json!({"ownerPlayerId":p,"type":b as u8,"faction":f as u8});
    if f != Faction::Riverwalkers {
        let terrain = s["players"][p]["homeTerrain"]
            .as_u64()
            .unwrap_or(f.home() as u64);
        s["map"]["hexes"][&k]["terrain"] = json!(terrain);
    }
    s["map"]["hexes"][&k]["building"] = piece.clone();
    s["players"][p]["buildings"][&k] = piece;
    if b == Building::Stronghold {
        s["players"][p]["hasStrongholdAbility"] = json!(true)
    }
    if s["round"]["round"] == 0 {
        add(&mut s["setupDwellingIndex"], 1);
        return;
    }
    if estimate {
        if !free {
            let adjacent = h.neighbors().any(|n| {
                s["map"]["hexes"][key(n)]["building"]["ownerPlayerId"]
                    .as_str()
                    .is_some_and(|owner| owner != p)
            });
            let cost = b.cost(f, adjacent);
            for (u, n) in [("C", cost.coins), ("W", cost.workers), ("P", cost.priests)] {
                adjust(&mut s["players"][p], u, -i64::from(n))
            }
        }
        award(
            s,
            p,
            match b {
                Building::Dwelling => 0,
                Building::TradingHouse => 1,
                Building::Temple => 3,
                _ => 2,
            },
        );
        let fav = favors(s, p);
        if b == Building::Dwelling && fav[10] {
            adjust(&mut s["players"][p], "VP", 2)
        }
        if b == Building::TradingHouse && fav[9] {
            adjust(&mut s["players"][p], "VP", 3)
        }
    }
}
fn select_card(s: &mut Value, p: &str, code: &str, estimate: bool) {
    let pass = code.starts_with("PASS");
    if pass {
        s["players"][p]["hasPassed"] = json!(true);
        s["passOrder"].as_array_mut().unwrap().push(json!(p));
        if let Some(old) = s["bonusCards"]["playerCards"][p].as_u64() {
            if estimate {
                let b = counts(&s["players"][p]);
                let card = BonusCard::from_id(old as u8).unwrap();
                let mut points = i64::from(card.pass_points(b));
                if old == 9 {
                    points += 3 * integer(&s["players"][p]["shipping"])
                }
                points += i64::from(tm_core::economy::air_favor_pass_points(b, favors(s, p)[11]));
                adjust(&mut s["players"][p], "VP", points);
            }
            s["bonusCards"]["available"][old.to_string()] = json!(0)
        }
        s["bonusCards"]["playerCards"]
            .as_object_mut()
            .unwrap()
            .remove(p);
        s["bonusCards"]["playerHasCard"][p] = json!(false);
    } else {
        add(&mut s["setupBonusIndex"], 1);
        s["setupSubphase"] = json!("bonus_cards");
    }
    if let Some(id) = card(code.strip_prefix("PASS-").unwrap_or(code)) {
        let coins = s["bonusCards"]["available"]
            .as_object_mut()
            .unwrap()
            .remove(&id.to_string())
            .unwrap_or_default();
        s["bonusCards"]["playerCards"][p] = json!(id);
        s["bonusCards"]["playerHasCard"][p] = json!(true);
        if estimate {
            adjust(&mut s["players"][p], "C", integer(&coins))
        }
    }
}
fn convert(s: &mut Value, code: &str) {
    let Some((spent, gained)) = code.split_once(':') else {
        return;
    };
    for (mut part, sign) in [(spent, -1), (gained, 1)] {
        while !part.is_empty() {
            let rest = part.trim_start_matches(|c: char| c.is_ascii_digit());
            let n = part[..part.len() - rest.len()].parse::<i32>().unwrap_or(1);
            let Some(unit) = ["PW", "VP", "W", "P", "C"]
                .into_iter()
                .find(|u| rest.starts_with(u))
            else {
                break;
            };
            adjust(s, unit, sign * i64::from(n));
            part = &rest[unit.len()..]
        }
    }
}
fn action(s: &mut Value, board: &Layout, p: &str, f: Faction, code: &str, estimate: bool) {
    let parts: Vec<_> = code.split('-').collect();
    if code.starts_with("ACT-SH-") {
        s["players"][p]["strongholdActionUsed"] = json!(true)
    }
    if code.starts_with("ACT-BON-") || code.starts_with("ACTS-") {
        s["players"][p]["bonusCardUsed"] = json!(true)
    }
    if let Some(n) = code
        .strip_prefix("ACT")
        .and_then(|s| s.split('-').next())
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|n| (1..=6).contains(n))
    {
        s["powerActions"]["UsedActions"][(n - 1).to_string()] = json!(true);
        if estimate {
            let (power, unit, amount) = [
                (3, "", 0),
                (3, "P", 1),
                (4, "W", 2),
                (4, "C", 7),
                (4, "", 0),
                (6, "", 0),
            ][n - 1];
            adjust(&mut s["players"][p], "PW", -power);
            adjust(&mut s["players"][p], unit, amount);
        }
    }
    match parts.as_slice() {
        ["S", h] if f == Faction::Atlanteans => {
            build(s, p, f, board.hex(h), Building::Stronghold, estimate, true)
        }
        ["S", h] | ["ACT", "SH", "D", h] => {
            build(s, p, f, board.hex(h), Building::Dwelling, estimate, true)
        }
        ["UP", b, h] | ["ACT", "SH", b @ "TP", h] => {
            if let Some(i) = STRUCTURES
                .iter()
                .position(|&x| x == if *b == "TP" { "TH" } else { b })
            {
                build(
                    s,
                    p,
                    f,
                    board.hex(h),
                    Building::ALL[i],
                    estimate,
                    code.starts_with("ACT-"),
                )
            }
        }
        ["T" | "ACTS", h, rest @ ..] | ["ACT", "SH", "T" | "S", h, rest @ ..] => {
            if let Some(hex) = board.hex(h) {
                let t = rest
                    .first()
                    .and_then(|c| COLORS.iter().position(|x| x.eq_ignore_ascii_case(c)))
                    .unwrap_or(f.home() as usize);
                s["map"]["hexes"][key(hex)]["terrain"] = json!(t);
                if estimate {
                    award(s, p, 4)
                }
            }
        }
        ["ACT1", a, b] | ["ACT", "BR", a, b] => {
            if let (Some(a), Some(b)) = (board.hex(a), board.hex(b)) {
                let bridge = json!({"ownerPlayerId":p,"faction":f as u8,"fromCoord":{"q":a.0,"r":a.1},"toCoord":{"q":b.0,"r":b.1}});
                s["map"]["bridges"].as_array_mut().unwrap().push(bridge);
                if estimate && code.starts_with("ACT-BR") {
                    adjust(&mut s["players"][p], "W", -2)
                }
            }
        }
        ["SHIFT", color] => {
            if let Some(i) = COLORS.iter().position(|c| c == color) {
                s["players"][p]["homeTerrain"] = json!(i)
            }
        }
        ["UNLOCK", color] => {
            if let Some(i) = COLORS.iter().position(|c| c == color) {
                s["players"][p]["unlockedTerrains"][i.to_string()] = json!(true)
            }
        }
        ["+INCOME"] => add(&mut s["players"][p]["chashIncomeTrackLevel"], 1),
        ["ACT", "TOWN", h] => s["players"][p]["riverTown"] = json!(h),
        ["ACT", action @ ("BON" | "FAV" | "SH"), t] => {
            change_cult(s, p, t, if *action == "SH" { 2 } else { 1 }, estimate)
        }
        ["FAV", token] if token.is_ascii() && token.len() == 2 => {
            let n = num(&token[1..]);
            let t = &token[..1];
            if let Some(i) = TRACKS
                .iter()
                .position(|&x| x == t)
                .filter(|_| (1..=3).contains(&n))
            {
                let id = (3 - n) * 4 + i as i64;
                add(&mut s["favorTiles"]["available"][id.to_string()], -1);
                s["favorTiles"]["playerTiles"][p]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(id));
                change_cult(s, p, t, n, estimate)
            }
        }
        ["ORD", n] if estimate => {
            let n = num(n).clamp(0, 3);
            adjust(&mut s["players"][p], "W", -n);
            adjust(&mut s["players"][p], "P", n)
        }
        _ if code.starts_with("PASS") || code.starts_with("BON-") => {
            select_card(s, p, code, estimate)
        }
        _ if code.starts_with("TW") => {
            let n = num(code[2..].trim_end_matches("VP"));
            if let Some(id) = [5, 6, 7, 4, 8, 9, 11, 2].iter().position(|&x| x == n) {
                add(&mut s["townTiles"]["available"][id.to_string()], -1);
                add(&mut s["players"][p]["townsFormed"], 1);
                add(&mut s["players"][p]["keys"], if n == 2 { 2 } else { 1 });
                let towns = &mut s["players"][p]["townTiles"];
                if !towns.is_array() {
                    *towns = json!([])
                }
                towns.as_array_mut().unwrap().push(json!(id));
                if estimate {
                    award(s, p, 5);
                    adjust(
                        &mut s["players"][p],
                        "VP",
                        n + if f == Faction::Witches { 5 } else { 0 },
                    );
                    match n {
                        5 => adjust(&mut s["players"][p], "C", 6),
                        6 => adjust(&mut s["players"][p], "PW", 8),
                        7 => adjust(&mut s["players"][p], "W", 2),
                        9 => adjust(&mut s["players"][p], "P", 1),
                        4 => add(&mut s["players"][p]["shipping"], 1),
                        2 | 8 => {
                            for t in TRACKS {
                                change_cult(s, p, t, if n == 2 { 2 } else { 1 }, true)
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        _ if code == "+SHIP" || code == "+DIG" => {
            let ship = code == "+SHIP";
            let field = if ship { "shipping" } else { "digging" };
            let player = &mut s["players"][p];
            add(&mut player[field], 1);
            if estimate {
                adjust(player, "P", -1);
                adjust(
                    player,
                    "C",
                    if ship {
                        -4
                    } else if f == Faction::Halflings {
                        -1
                    } else {
                        -5
                    },
                );
                if !ship {
                    adjust(player, "W", -2)
                }
                let vp = if ship {
                    integer(&player[field]) + i64::from(f != Faction::Mermaids)
                } else {
                    6
                };
                adjust(player, "VP", vp)
            }
        }
        _ if code.starts_with("->") && code.is_ascii() && code.len() == 4 => {
            let t = &code[2..3];
            let n = num(&code[3..]).clamp(1, 3);
            if let Some(i) = TRACKS.iter().position(|&x| x == t) {
                add(&mut s["scoringTiles"]["priestsSent"][p], 1);
                if n > 1 {
                    if estimate {
                        adjust(&mut s["players"][p], "P", -1)
                    }
                    let slots =
                        &mut s["cultTracks"]["priestsOnTrack"][i.to_string()][n.to_string()];
                    if !slots.is_array() {
                        *slots = json!([])
                    }
                    slots.as_array_mut().unwrap().push(json!(p));
                    add(
                        &mut s["cultTracks"]["priestsOnActionSpaces"][p][i.to_string()],
                        1,
                    );
                }
                change_cult(s, p, t, n, estimate);
            }
        }
        _ if code.len() == 2 && code.starts_with(['+', '-']) => change_cult(
            s,
            p,
            &code[1..],
            if code.starts_with('+') { 1 } else { -1 },
            estimate,
        ),
        _ if code.starts_with("BURN") && estimate => {
            adjust(&mut s["players"][p], "burn", num(&code[4..]))
        }
        _ if code.starts_with('C') && code.contains(':') && estimate => {
            convert(&mut s["players"][p], &code[1..])
        }
        _ if code == "L" && estimate => adjust(&mut s["players"][p], "PW", 1),
        _ if is_hex(code) => build(
            s,
            p,
            f,
            board.hex(code),
            Building::Dwelling,
            estimate,
            false,
        ),
        _ => {}
    }
}
fn finish(s: &mut Value, board: &Layout, estimate: bool) {
    s["phase"] = json!(5);
    s["finished"] = json!(true);
    let order = strings(&s["turnOrder"]);
    if !estimate {
        for p in order {
            let total = integer(&s["players"][&p]["victoryPoints"]);
            let result = &s["finalScoring"][&p];
            let area = integer(&result["areaVp"]);
            let cult = integer(&result["cultVp"]);
            let resource = integer(&result["resourceVp"]);
            s["finalScoring"][&p] = json!({"playerId":p,"playerName":p,"totalVp":total,"areaVp":area,"cultVp":cult,"resourceVp":resource,"baseVp":total-area-cult-resource});
        }
        return;
    }
    match order.len() {
        2 => score::<2>(s, board, &order),
        3 => score::<3>(s, board, &order),
        4 => score::<4>(s, board, &order),
        5 => score::<5>(s, board, &order),
        _ => {}
    }
}
fn score<const N: usize>(s: &mut Value, layout: &Layout, order: &[String]) {
    use tm_core::scoring::{score, Connection, PlayerScoreInput};
    let coords = |c: &Value| Hex(integer(&c["q"]) as i16, integer(&c["r"]) as i16);
    let bridges: Vec<_> = s["map"]["bridges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (coords(&b["fromCoord"]), coords(&b["toCoord"])))
        .collect();
    let river = layout
        .terrain()
        .iter()
        .filter_map(|(&h, &t)| (t == 7).then_some(h))
        .collect();
    let board = tm_core::board::Board {
        river: &river,
        bridges: &bridges,
    };
    let buildings: [Vec<_>; N] = std::array::from_fn(|i| {
        layout
            .terrain()
            .keys()
            .copied()
            .filter(|&h| s["map"]["hexes"][key(h)]["building"]["ownerPlayerId"] == order[i])
            .collect()
    });
    let result = score::<N>(
        &board,
        std::array::from_fn(|i| {
            let p = &s["players"][&order[i]];
            let r = &p["resources"];
            let connection = match order[i].as_str() {
                "Dwarves" => Connection::Dwarves,
                "Fakirs" => Connection::Fakirs { flight_range: 1 },
                _ => Connection::Shipping(integer(&p["shipping"]) as u8),
            };
            PlayerScoreInput {
                buildings: &buildings[i],
                connection,
                cult: std::array::from_fn(|j| integer(&p["cults"][j.to_string()]) as u8),
                vp: integer(&p["victoryPoints"]) as i32,
                coins: integer(&r["coins"]).max(0) as u32,
                workers: integer(&r["workers"]).max(0) as u32,
                priests: integer(&r["priests"]).max(0) as u32,
                bowl_two: integer(&r["power"]["powerII"]) as u32,
                bowl_three: integer(&r["power"]["powerIII"]) as u32,
                alchemist: order[i] == "Alchemists",
            }
        }),
    );
    for (p, r) in order.iter().zip(result) {
        s["finalScoring"][p] = json!({"playerId":p,"playerName":p,"baseVp":s["players"][p]["victoryPoints"],"areaVp":r.area_vp,"cultVp":r.cult_vp,"resourceVp":r.resource_vp,"totalVp":r.total_vp,"largestAreaSize":r.largest_area,"totalResourceValue":r.resource_coins});
        s["players"][p]["victoryPoints"] = json!(r.total_vp)
    }
}
