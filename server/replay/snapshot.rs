//! Portable replay exports. The human-readable sections deliberately use
//! axial coordinates, since map display labels vary between editions.
use super::*;
const PHASE: [&str; 6] = [
    "Setup",
    "FactionSelection",
    "Income",
    "Action",
    "Cleanup",
    "End",
];
const CARDS: [&str; 10] = [
    "Priest Income",
    "Shipping Bonus",
    "Dwelling VP",
    "Worker & Power",
    "Free Spade",
    "Trading House VP",
    "6 Coins",
    "Cult Advance",
    "Stronghold/Sanctuary VP",
    "Shipping VP",
];
const FAVORS: [&str; 12] = [
    "Fire +3",
    "Water +3",
    "Earth +3",
    "Air +3",
    "Fire +2: Town Power",
    "Water +2: Cult Advance",
    "Earth +2: Worker Income",
    "Air +2: Power Income",
    "Fire +1: Coin Income",
    "Water +1: Trading House VP",
    "Earth +1: Dwelling VP",
    "Air +1: Trading House Pass VP",
];
const TOWNS: [&str; 8] = [
    "5 VP, 6 Coins",
    "6 VP, 8 Power",
    "7 VP, 2 Workers",
    "4 VP, Ship",
    "8 VP, Cult",
    "9 VP, Priest",
    "11 VP",
    "2 VP, 2 Cult",
];
const SCORES: [&str; 9] = [
    "Dwelling / Water",
    "Dwelling / Fire",
    "Trading House / Water",
    "Trading House / Air",
    "Temple / Priest",
    "Stronghold / Fire",
    "Stronghold / Air",
    "Spades / Earth",
    "Town / Earth",
];
const POWER: [&str; 6] = [
    "Bridge",
    "Priest",
    "2 Workers",
    "7 Coins",
    "Spade",
    "2 Spades",
];
const TERRAIN: [&str; 11] = [
    "Brown", "Black", "Blue", "Green", "Gray", "Red", "Yellow", "River", "Ice", "Volcano",
    "Variable",
];
fn id(v: &Value) -> usize {
    v.as_u64().unwrap_or(0) as usize
}
fn names(v: &Value, table: &[&str]) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| table.get(id(i)).map(|s| s.to_string()))
        .collect()
}
fn inventory(v: &Value, table: &[&str]) -> Value {
    let mut out = json!({});
    for (i, &name) in table.iter().enumerate() {
        if let Some(n) = v.get(i.to_string()) {
            out[name] = n.clone()
        }
    }
    out
}
fn coord(v: &Value) -> String {
    format!("{},{}", v["q"], v["r"])
}
pub fn generate(s: &Value) -> Result<String, String> {
    let phase = PHASE.get(id(&s["phase"])).ok_or("invalid phase")?;
    let order = strings(&s["turnOrder"]);
    let mut out = json!({"Round":s["round"]["round"],"Phase":phase,"MapType":s["mapId"],"Turn":order.get(id(&s["currentTurn"])),"TurnOrder":order,"PassOrder":s["passOrder"],"Players":{},"Map":{}});
    for name in &order {
        let p = &s["players"][name];
        let r = &p["resources"];
        let w = &r["power"];
        let res = format!(
            "{}w {}p {}c / {}/{}/{}",
            r["workers"], r["priests"], r["coins"], w["powerI"], w["powerII"], w["powerIII"]
        );
        let cult = (0..4)
            .map(|i| p["cults"][i.to_string()].to_string())
            .collect::<Vec<_>>()
            .join("/");
        let map = p["buildings"]
            .as_object()
            .into_iter()
            .flat_map(|o| o.iter())
            .map(|(h, b)| {
                let kind = STRUCTURES.get(id(&b["type"])).copied().unwrap_or("D");
                format!("{h}:{}", if kind == "TH" { "TP" } else { kind })
            })
            .collect::<Vec<_>>()
            .join(", ");
        let bridges = s["map"]["bridges"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["ownerPlayerId"] == *name)
            .map(|b| format!("{}-{}", coord(&b["fromCoord"]), coord(&b["toCoord"])))
            .collect::<Vec<_>>()
            .join(", ");
        let bonus = s["bonusCards"]["playerCards"][name]
            .as_u64()
            .and_then(|i| CARDS.get(i as usize))
            .map(|c| {
                format!(
                    "{c}{}",
                    if p["bonusCardUsed"] == true {
                        " (Used)"
                    } else {
                        ""
                    }
                )
            });
        let action = if p["strongholdActionUsed"] == true {
            "Used"
        } else if p["hasStrongholdAbility"] == true {
            "Available"
        } else {
            "None"
        };
        out["Players"][name] = json!({"VP":p["victoryPoints"],"Res":res,"Keys":id(&p["keys"]),"Shipping":p["shipping"],"Digging":p["digging"],"Cult":cult,"Map":map,"Bridges":bridges,"Towns":names(&p["townTiles"],&TOWNS),"Bonus":bonus,"Favor":names(&s["favorTiles"]["playerTiles"][name],&FAVORS),"StrongholdAction":action});
        if name == "Fakirs" {
            out["Players"][name]["Range"] = p["shipping"].clone()
        }
    }
    let layout = Map::parse(s["mapId"].as_str().unwrap_or("base"))
        .unwrap_or(Map::Base)
        .layout();
    for (&h, &original) in layout.terrain() {
        let key = format!("{},{}", h.0, h.1);
        let t = id(&s["map"]["hexes"][&key]["terrain"]);
        if t != original as usize {
            out["Map"][&key] = json!(TERRAIN.get(t))
        }
    }
    let scores = s["scoringTiles"]["tiles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| SCORES.get(id(&t["type"])).copied())
        .collect::<Vec<_>>();
    let mut global = json!({"ScoringTiles":scores,"Bonuses":inventory(&s["bonusCards"]["available"],&CARDS),"Favors":inventory(&s["favorTiles"]["available"],&FAVORS),"Towns":inventory(&s["townTiles"]["available"],&TOWNS)});
    for (i, &name) in POWER.iter().enumerate() {
        global["PowerActions"][name] =
            json!(if s["powerActions"]["UsedActions"][i.to_string()] == true {
                "Used"
            } else {
                "Available"
            })
    }
    for (i, &name) in ["Fire", "Water", "Earth", "Air"].iter().enumerate() {
        let map = &s["cultTracks"]["priestsOnTrack"][i.to_string()];
        let mut all = strings(&map["3"]);
        all.extend(strings(&map["2"]));
        global["CultBoard"][name] = json!(all);
    }
    out["State"] = global;
    // Write keys in the documented order rather than JSON map order.
    let mut result = String::new();
    for k in [
        "Round",
        "Phase",
        "MapType",
        "Turn",
        "TurnOrder",
        "PassOrder",
        "Players",
        "Map",
        "State",
    ] {
        result.push_str(&serde_yaml::to_string(&json!({k:out[k]})).map_err(|e| e.to_string())?)
    }
    Ok(result)
}
pub fn parse(text: &str) -> Result<Value, String> {
    let v: Value = serde_yaml::from_str(text).map_err(|e| e.to_string())?;
    if v["Round"].as_u64().is_none_or(|r| r > 6)
        || !v["Phase"].as_str().is_some_and(|s| PHASE.contains(&s))
    {
        return Err("invalid replay round or phase".into());
    }
    if Map::parse(v["MapType"].as_str().unwrap_or("base")).is_none() {
        return Err("invalid snapshot map".into());
    }
    let order = strings(&v["TurnOrder"]);
    if !(2..=5).contains(&order.len())
        || v["TurnOrder"].as_array().map(Vec::len) != Some(order.len())
        || v["Players"].as_object().map(|players| players.len()) != Some(order.len())
        || order
            .iter()
            .enumerate()
            .any(|(i, p)| order[..i].contains(p) || !v["Players"][p].is_object())
    {
        return Err("invalid snapshot turn order".into());
    }
    Ok(v)
}

/// Decode the exported fields into the same wire state consumed by Replay.
/// Snapshots intentionally omit the event list and pending live decisions.
pub fn restore(text: &str) -> Result<Value, String> {
    let doc = parse(text)?;
    let players = strings(&doc["TurnOrder"]);
    let board = Map::parse(doc["MapType"].as_str().unwrap_or("base")).ok_or("unknown board")?;
    let mut log = Log {
        players: players.clone(),
        board,
        ..Log::default()
    };
    let global = &doc["State"];
    for score in strings(&global["ScoringTiles"]) {
        let index = SCORES
            .iter()
            .position(|&s| s == score)
            .ok_or("invalid scoring tile")?;
        log.scoring
            .push(format!("SCORE{}", [3, 5, 6, 8, 9, 4, 7, 1, 2][index]));
    }
    let mut s = Replay::new("snapshot", log)?.state;
    let phase = PHASE
        .iter()
        .position(|&p| doc["Phase"] == p)
        .ok_or("invalid phase")?;
    s["phase"] = json!(phase);
    s["finished"] = json!(phase == 5);
    s["round"]["round"] = doc["Round"].clone();
    s["passOrder"] = doc["PassOrder"].clone();
    s["currentTurn"] = json!(players.iter().position(|p| doc["Turn"] == *p).unwrap_or(0));
    for (h, t) in doc["Map"].as_object().into_iter().flat_map(|o| o.iter()) {
        if s["map"]["hexes"][h].is_null() {
            return Err(format!("unknown hex {h}"));
        }
        let i = TERRAIN
            .iter()
            .position(|&name| t == name)
            .ok_or("invalid terrain")?;
        s["map"]["hexes"][h]["terrain"] = json!(i)
    }
    for (field, target, names) in [
        ("Bonuses", "bonusCards", &CARDS[..]),
        ("Favors", "favorTiles", &FAVORS[..]),
        ("Towns", "townTiles", &TOWNS[..]),
    ] {
        s[target]["available"] = json!({});
        for (i, &name) in names.iter().enumerate() {
            if let Some(n) = global[field][name].as_i64() {
                s[target]["available"][i.to_string()] = json!(n)
            }
        }
    }
    for (i, &name) in POWER.iter().enumerate() {
        s["powerActions"]["UsedActions"][i.to_string()] =
            json!(global["PowerActions"][name] == "Used")
    }
    for (i, &name) in ["Fire", "Water", "Earth", "Air"].iter().enumerate() {
        for (n, p) in strings(&global["CultBoard"][name]).iter().enumerate() {
            let slot = &mut s["cultTracks"]["priestsOnTrack"][i.to_string()]
                [if n == 0 { "3" } else { "2" }];
            if !slot.is_array() {
                *slot = json!([])
            }
            slot.as_array_mut().unwrap().push(json!(p))
        }
    }
    let bridge = regex::Regex::new(r"^(-?\d+),(-?\d+)-(-?\d+),(-?\d+)$").unwrap();
    let numbers = regex::Regex::new(r"-?\d+").unwrap();
    for p in players {
        let source = &doc["Players"][&p];
        let f = faction(&p)? as u8;
        let read = |field: &str| {
            numbers
                .find_iter(source[field].as_str().unwrap_or(""))
                .map(|m| num(m.as_str()))
                .collect::<Vec<_>>()
        };
        let [w, pri, c, a, b, d] = read("Res")[..] else {
            return Err(format!("invalid resources for {p}"));
        };
        let [fire, water, earth, air] = read("Cult")[..] else {
            return Err(format!("invalid cults for {p}"));
        };
        let player = &mut s["players"][&p];
        player["resources"] = json!({"coins":c,"workers":w,"priests":pri,"power":{"powerI":a,"powerII":b,"powerIII":d}});
        player["cults"] = json!({"0":fire,"1":water,"2":earth,"3":air});
        for (from, to) in [
            ("VP", "victoryPoints"),
            ("Keys", "keys"),
            ("Shipping", "shipping"),
            ("Digging", "digging"),
        ] {
            player[to] = source[from].clone()
        }
        player["hasPassed"] = json!(strings(&doc["PassOrder"]).contains(&p));
        player["hasStrongholdAbility"] = json!(source["StrongholdAction"] != "None");
        player["strongholdActionUsed"] = json!(source["StrongholdAction"] == "Used");
        let town_ids: Vec<_> = strings(&source["Towns"])
            .iter()
            .filter_map(|t| TOWNS.iter().position(|&name| name == t))
            .collect();
        player["townsFormed"] = json!(town_ids.len());
        player["townTiles"] = json!(town_ids);
        s["cultTracks"]["playerPositions"][&p] = s["players"][&p]["cults"].clone();
        if let Some(bonus) = source["Bonus"].as_str() {
            let i = CARDS
                .iter()
                .position(|&name| bonus.trim_end_matches(" (Used)") == name)
                .ok_or("invalid bonus card")?;
            s["bonusCards"]["playerHasCard"][&p] = json!(true);
            s["bonusCards"]["playerCards"][&p] = json!(i);
            s["players"][&p]["bonusCardUsed"] = json!(bonus.ends_with("(Used)"));
        }
        let favors: Vec<_> = strings(&source["Favor"])
            .iter()
            .filter_map(|t| FAVORS.iter().position(|&name| name == t))
            .collect();
        s["favorTiles"]["playerTiles"][&p] = json!(favors);
        for item in source["Map"]
            .as_str()
            .unwrap_or("")
            .split(", ")
            .filter(|x| !x.is_empty())
        {
            let (h, kind) = item.split_once(':').ok_or("invalid structure")?;
            let kind = if kind == "TP" { "TH" } else { kind };
            let i = STRUCTURES
                .iter()
                .position(|&x| x == kind)
                .ok_or("invalid structure type")?;
            if !s["map"]["hexes"][h].is_object() {
                return Err(format!("unknown hex {h}"));
            }
            let b = json!({"type":i,"ownerPlayerId":p,"faction":f});
            s["players"][&p]["buildings"][h] = b.clone();
            s["map"]["hexes"][h]["building"] = b;
        }
        for item in source["Bridges"]
            .as_str()
            .unwrap_or("")
            .split(", ")
            .filter(|x| !x.is_empty())
        {
            let c = bridge.captures(item).ok_or("invalid bridge")?;
            let b = json!({"ownerPlayerId":p,"faction":f,"fromCoord":{"q":num(&c[1]),"r":num(&c[2])},"toCoord":{"q":num(&c[3]),"r":num(&c[4])}});
            s["map"]["bridges"].as_array_mut().unwrap().push(b)
        }
    }
    Ok(s)
}
