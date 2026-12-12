//! Historical logs are observations, not requests to make moves. Preserve their order,
//! including out-of-turn reactions, and keep resource observations attached to each row.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use tm_core::{maps::Map, setup::Faction};

mod bga;
mod http;
mod imports;
pub mod snapshot;
mod snellman;
mod state;
pub use http::router;
pub use imports::{default_profile, fetch_bga, html_text};
pub use state::Replay;

const BONUS: [&str; 10] = [
    "BON-P",
    "BON-SHIP",
    "BON-DW",
    "BON-WP",
    "BON-SPD",
    "BON-TP",
    "BON-6C",
    "BON-4C",
    "BON-BB",
    "BON-SHIP-VP",
];
const TRACKS: [&str; 4] = ["F", "W", "E", "A"];
const COLORS: [&str; 10] = [
    "BR", "BK", "BL", "G", "GY", "R", "Y", "RIVER", "ICE", "VOLCANO",
];
const STRUCTURES: [&str; 5] = ["D", "TH", "TE", "SA", "SH"];
fn norm(s: &str) -> String {
    s.replace([' ', '-', '_'], "").to_ascii_lowercase()
}
fn faction(name: &str) -> Result<Faction, String> {
    let code = norm(name).replace("travellers", "travelers");
    Faction::PLAYABLE
        .into_iter()
        .find(|f| format!("{f:?}").to_ascii_lowercase() == code)
        .ok_or_else(|| format!("unknown faction {name}"))
}
fn canonical(name: &str) -> Result<String, String> {
    let f = faction(name)?;
    let mut s = String::new();
    for c in format!("{f:?}").chars() {
        if !s.is_empty() && c.is_uppercase() {
            s.push(' ')
        }
        s.push(c)
    }
    Ok(s)
}
fn csv(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}
fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}
fn num(s: &str) -> i64 {
    s.split_whitespace()
        .next()
        .unwrap_or("")
        .parse()
        .unwrap_or(0)
}
#[derive(Clone, Debug, Default)]
struct Event {
    player: String,
    code: String,
    round: u8,
    observation: Value,
    order: Vec<String>,
    river: Option<tm_core::board::Hex>,
    payment: Option<usize>,
}
#[derive(Clone, Debug)]
pub struct Log {
    pub players: Vec<String>,
    pub cards: Vec<String>,
    pub scoring: Vec<String>,
    vp: BTreeMap<String, i64>,
    board: Map,
    variable: bool,
    terrain: BTreeMap<String, usize>,
    settings: Value,
    events: Vec<Event>,
}
impl Default for Log {
    fn default() -> Self {
        Self {
            players: Vec::new(),
            cards: Vec::new(),
            scoring: Vec::new(),
            vp: BTreeMap::new(),
            board: Map::Base,
            variable: false,
            terrain: BTreeMap::new(),
            settings: Value::Null,
            events: Vec::new(),
        }
    }
}
impl Log {
    pub fn parse(text: &str, format: &str) -> Result<Self, String> {
        let text = text.trim_start_matches('\u{feff}');
        let format = match format.trim().to_ascii_lowercase().as_str() {
            "" | "auto"
                if text.lines().any(|l| {
                    l.contains("Round 1 scoring:") || l.contains("\tsetup") || l.contains(" VP\t")
                }) =>
            {
                "snellman"
            }
            "" | "auto"
                if text
                    .lines()
                    .any(|l| l.contains('|') || l.starts_with("StartingVPs:")) =>
            {
                "concise"
            }
            "" | "auto" | "bga" => "bga",
            "snellman" => "snellman",
            "concise" => "concise",
            _ => return Err("unsupported replay format".into()),
        };
        let log = match format {
            "snellman" => snellman::parse(text)?,
            "bga" => bga::parse(text)?,
            _ => concise(text)?,
        };
        if !(2..=5).contains(&log.players.len()) || log.events.is_empty() {
            return Err("expected a replay with 2 to 5 players and actions".into());
        }
        if log
            .players
            .iter()
            .enumerate()
            .any(|(i, p)| log.players[..i].contains(p))
        {
            return Err("duplicate faction".into());
        }
        Ok(log)
    }
    pub fn len(&self) -> usize {
        self.events.len()
    }
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
    fn push(&mut self, p: &str, round: u8, code: String, observation: Value) {
        self.events.push(Event {
            player: p.into(),
            round,
            code,
            observation,
            ..Event::default()
        })
    }
    pub fn provide(&mut self, v: &Value) {
        if let Some(config) = v.as_object() {
            for (k, value) in config {
                if !value.is_null() {
                    self.settings[k] = value.clone()
                }
            }
        }
        for (target, key, alias) in [
            (&mut self.cards, "bonusCards", "bonus_cards"),
            (&mut self.scoring, "scoringTiles", "scoring_tiles"),
        ] {
            let a = strings(v.get(key).unwrap_or(&v[alias]));
            if !a.is_empty() {
                *target = a
            }
        }
        let selections = v
            .get("bonusCardSelections")
            .unwrap_or(&v["bonus_card_selections"]);
        for e in &mut self.events {
            if (e.code == "BON-?" || e.code == "PASS") && e.round < 6 {
                if let Some(c) = selections[e.round.to_string()]
                    .as_object()
                    .and_then(|row| {
                        row.iter()
                            .find(|(name, _)| canonical(name).as_deref() == Ok(e.player.as_str()))
                    })
                    .and_then(|(_, card)| card.as_str())
                    .filter(|c| BONUS.contains(c))
                {
                    e.code = if e.round == 0 {
                        c.into()
                    } else {
                        format!("PASS-{c}")
                    };
                }
            }
        }
    }
    pub fn concise(&self) -> String {
        self.export(self.render().0)
    }
    // The ledger may contain amounts (particularly leech and final scoring)
    // that cannot be recovered from a terse action code alone. Store those in
    // comments so a plain notation reader can still consume the action table.
    fn export(&self, mut lines: Vec<String>) -> String {
        for (index, e) in self.events.iter().enumerate() {
            if !e.observation.is_null() {
                lines.push(format!("# observation {index} {}", e.observation))
            }
        }
        lines.join("\n") + "\n"
    }
    fn render(&self) -> (Vec<String>, Vec<Value>) {
        let mut lines = vec![
            format!(
                "Game: {}",
                if self.board == Map::Base {
                    "Base"
                } else {
                    self.board.id()
                }
            ),
            format!("ScoringTiles: {}", self.scoring.join(", ")),
            format!("BonusCards: {}", self.cards.join(", ")),
            format!(
                "StartingVPs: {}",
                self.players
                    .iter()
                    .map(|p| format!("{p}:{}", self.vp.get(p).unwrap_or(&20)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ];
        if self.variable {
            lines.push("Options: variable-turn-order".into())
        }
        let mut loc = Vec::new();
        let mut round = None;
        let mut order = &self.players;
        for e in &self.events {
            if round != Some(e.round) {
                round = Some(e.round);
                if !e.order.is_empty() {
                    order = &e.order
                }
                if e.round > 0 {
                    lines.push(format!("Round {}", e.round));
                    lines.push(format!("TurnOrder: {}", order.join(", ")));
                }
                lines.push(order.join(" | "));
                lines.push("-".repeat(60));
            }
            let col = order
                .iter()
                .position(|s| s == &e.player)
                .unwrap_or_default();
            loc.push(json!({"lineIndex":lines.len(),"columnIndex":col}));
            let mut row = vec![""; order.len()];
            row[col] = &e.code;
            lines.push(row.join(" | "));
        }
        (lines, loc)
    }
}
fn observation(encoded: &str) -> Result<Value, String> {
    let value: Value = serde_json::from_str(encoded).map_err(|e| e.to_string())?;
    fn check(v: &Value, allowed: &[&str]) -> bool {
        v.as_object().is_some_and(|o| {
            o.iter().all(|(k, n)| {
                allowed.contains(&k.as_str())
                    && n.as_i64().is_some_and(|n| (-100000..=100000).contains(&n))
            })
        })
    }
    let fields = value.as_object().ok_or("expected an observation object")?;
    for (key, v) in fields {
        let valid = match key.as_str() {
            "victoryPoints" => v.as_i64().is_some_and(|n| (-100000..=100000).contains(&n)),
            "cults" => check(v, &["0", "1", "2", "3"]),
            "resources" => v.as_object().is_some_and(|o| {
                o.iter().all(|(k, n)| match k.as_str() {
                    "power" => check(n, &["powerI", "powerII", "powerIII"]),
                    "coins" | "workers" | "priests" => n.as_u64().is_some_and(|x| x <= 100000),
                    _ => false,
                })
            }),
            "delta" => v.as_array().is_some_and(|items| {
                items.iter().all(|pair| {
                    pair[0].is_string()
                        && pair[1]
                            .as_i64()
                            .is_some_and(|n| (-100000..=100000).contains(&n))
                })
            }),
            _ => false,
        };
        if !valid {
            return Err(format!("invalid observation {key}"));
        }
    }
    Ok(value)
}
fn valid_token(token: &str) -> bool {
    use std::sync::LazyLock;
    static PATTERN: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"^(?:([ST]-|UP-(TH|TP|TE|SA|SH)-)?[A-Z]{1,2}[0-9]{1,2}(-[A-Z]+)?",
            r"|ACT([1-6]|S)?(-[A-Z0-9_~?-]+)?|FAV-[FWEA][1-3]|TW[0-9]+VP",
            r"|BURN[0-9]+|C([0-9]+(PW|VP|[CPW]))+:([0-9]+(PW|VP|[CPW]))+",
            r"|[+-][FWEA]|\+(SHIP|DIG)|->[FWEA][1-3]|ORD-[0-9]+|DIG[0-9]+(-[A-Z][0-9]+)?",
            r"|PASS|L|DL|INCOME|CULT-INCOME|SCORE-RESOURCES|[+-]?[0-9]+VP-[A-Z]+",
            r"|SAFE|SHIFT-[A-Z]+|UNLOCK-[A-Z]+|\+INCOME|BON-\?)$"
        ))
        .unwrap()
    });
    PATTERN.is_match(token) || BONUS.contains(&token.strip_prefix("PASS-").unwrap_or(token))
}
fn concise(text: &str) -> Result<Log, String> {
    let mut log = Log::default();
    let mut order = Vec::new();
    let mut round = 0;
    for (line_number, line) in text.lines().map(str::trim).enumerate() {
        if let Some(comment) = line.strip_prefix("# observation ") {
            let (index, encoded) = comment.split_once(' ').ok_or("invalid observation")?;
            let index = index
                .parse::<usize>()
                .map_err(|_| "invalid observation index")?;
            let e = log
                .events
                .get_mut(index)
                .ok_or("observation without action")?;
            e.observation = observation(encoded)?;
            continue;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with("---") {
            continue;
        }
        if let Some(n) = line.strip_prefix("Round ") {
            round = n
                .trim_end_matches(':')
                .parse()
                .map_err(|_| format!("invalid {line}"))?;
            continue;
        }
        if !line.contains('|') {
            if let Some((key, v)) = line.split_once(':') {
                match key {
                    "Game" | "Map" | "MapType" => log.board = Map::parse(v).unwrap_or(Map::Base),
                    "ScoringTiles" => log.scoring = csv(v),
                    "BonusCards" => log.cards = csv(v),
                    "Options" => log.variable = v.contains("variable-turn-order"),
                    "TurnOrder" => {
                        order = csv(v)
                            .iter()
                            .map(|x| canonical(x))
                            .collect::<Result<_, _>>()?
                    }
                    "StartingVPs" => {
                        for pair in csv(v) {
                            if let Some((p, n)) = pair.split_once(':') {
                                log.vp.insert(canonical(p)?, num(n));
                            }
                        }
                    }
                    _ => {}
                }
            }
            continue;
        }
        let cells: Vec<_> = line.split('|').map(str::trim).collect();
        if let Ok(names) = cells
            .iter()
            .map(|x| canonical(x))
            .collect::<Result<Vec<_>, _>>()
        {
            if names.len() > 5 {
                return Err("too many players".into());
            }
            if log.players.is_empty() {
                log.players = names.clone()
            }
            order = names;
            continue;
        }
        if order.is_empty() || order.len() > 5 {
            return Err("invalid faction header".into());
        }
        for (i, s) in cells.iter().enumerate() {
            if s.is_empty() || *s == "-" {
                continue;
            }
            let p = order
                .get(i)
                .ok_or_else(|| format!("too many columns in {line}"))?;
            if !log.players.contains(p) {
                return Err(format!("unknown player {p}"));
            }
            let action = s.to_ascii_uppercase();
            for token in action.split('.') {
                if !valid_token(token) {
                    return Err(format!(
                        "invalid action {token} at line {}, column {}",
                        line_number + 1,
                        i + 1
                    ));
                }
            }
            log.push(p, round, action, Value::Null);
            log.events.last_mut().unwrap().order = order.clone();
        }
    }
    Ok(log)
}
fn is_hex(s: &str) -> bool {
    matches!(s.as_bytes().first(), Some(b'A'..=b'Z')) && s[1..].parse::<u8>().is_ok()
}

#[cfg(test)]
mod tests;

/// Bazel launches binaries in their runfiles tree. Interpret CLI paths relative
/// to the caller just as the standalone executables do.
pub fn cli_args() -> std::io::Result<std::iter::Skip<std::env::Args>> {
    if let Some(dir) = std::env::var_os("BUILD_WORKING_DIRECTORY") {
        std::env::set_current_dir(dir)?;
    }
    Ok(std::env::args().skip(1))
}
impl Log {
    pub fn validate(&self) -> Result<(), String> {
        let layout = self.board.layout();
        for &hex in layout.terrain().keys() {
            if let Some(label) = layout.display(hex) {
                if layout.hex(&label) != Some(hex) {
                    return Err(format!("inconsistent map coordinate {label}"));
                }
            }
        }
        let mut round = 0;
        for (i, e) in self.events.iter().enumerate() {
            if e.round < round || e.round > 6 {
                return Err(format!("invalid round {} at action {}", e.round, i + 1));
            }
            round = e.round;
            for code in e.code.split('.') {
                let parts: Vec<_> = code.split('-').collect();
                let labels = match parts.as_slice() {
                    ["UP", _, h]
                    | ["S", h]
                    | ["T" | "ACTS", h, ..]
                    | ["ACT", "SH", "S" | "D" | "T" | "TP", h, ..] => vec![*h],
                    ["ACT1", a, b] | ["ACT", "BR", a, b] => vec![*a, *b],
                    _ if is_hex(code) => vec![code],
                    _ => vec![],
                };
                for h in labels {
                    if layout.hex(h).is_none() {
                        return Err(format!("invalid coordinate {h} at action {}", i + 1));
                    }
                }
            }
        }
        Ok(())
    }
    pub fn compact(&self) -> String {
        let mut rows = Vec::new();
        let mut last_col = None;
        for line in self.render().0 {
            if line.contains('|') {
                let cells: Vec<_> = line.split('|').map(str::trim).collect();
                let mut occupied = cells.iter().enumerate().filter(|(_, s)| !s.is_empty());
                if let Some((col, token)) = occupied.next() {
                    if occupied.next().is_none() && !matches!(*token, "L" | "DL") {
                        if last_col.is_some_and(|c| c < col) {
                            let prior: String = rows.pop().unwrap();
                            let mut merged: Vec<_> = prior.split('|').map(str::trim).collect();
                            merged[col] = token;
                            rows.push(merged.join(" | "));
                            last_col = Some(col);
                            continue;
                        }
                        last_col = Some(col);
                        rows.push(line);
                        continue;
                    }
                }
            }
            last_col = None;
            rows.push(line)
        }
        self.export(rows)
    }
}
