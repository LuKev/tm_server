use super::*;

const CARDS: [&str; 10] = [
    "BON-SPD",
    "BON-4C",
    "BON-6C",
    "BON-SHIP",
    "BON-WP",
    "BON-BB",
    "BON-TP",
    "BON-P",
    "BON-DW",
    "BON-SHIP-VP",
];
fn numbered<'a>(code: &str, prefix: &str, table: &'a [&str]) -> Option<&'a str> {
    table
        .get(
            code.strip_prefix(prefix)?
                .parse::<usize>()
                .ok()?
                .checked_sub(1)?,
        )
        .copied()
}
fn observed(fields: &[&str]) -> Value {
    let mut value = json!({});
    for field in fields {
        let Some((n, key)) = field.split_once(' ') else {
            let cult: Vec<_> = field.split('/').map(num).collect();
            if let [f, w, e, a] = cult[..] {
                value["cults"] = json!({"0":f,"1":w,"2":e,"3":a})
            }
            continue;
        };
        match key {
            "VP" => value["victoryPoints"] = json!(num(n)),
            "C" => value["resources"]["coins"] = json!(num(n)),
            "W" => value["resources"]["workers"] = json!(num(n)),
            "P" => value["resources"]["priests"] = json!(num(n)),
            "PW" => {
                if let [a, b, c] = n.split('/').map(num).collect::<Vec<_>>()[..] {
                    value["resources"]["power"] = json!({"powerI":a,"powerII":b,"powerIII":c});
                }
            }
            _ => {}
        }
    }
    value
}
fn amount(s: &str) -> String {
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        s.into()
    } else {
        format!("1{s}")
    }
}
fn command(raw: &str, setup: bool, steps: i64, home: u8) -> String {
    let upper = raw.to_ascii_uppercase();
    let parts: Vec<Vec<_>> = upper
        .split('.')
        .map(|s| s.split_whitespace().collect())
        .collect();
    let mut tokens: Vec<String> = Vec::new();
    let mut special = "";
    for (index, part) in parts.iter().enumerate() {
        let code = match part.as_slice() {
            ["BUILD", h, ..] if setup => format!("S-{h}"),
            ["BUILD", h, ..] if special == "ACTW" => {
                special = "";
                format!("ACT-SH-D-{h}")
            }
            ["BUILD", h, ..] => h.to_string(),
            ["UPGRADE", h, "TO", b, ..] => {
                if special == "ACTS" {
                    special = "";
                    format!("ACT-SH-TP-{h}")
                } else {
                    format!("UP-{}-{h}", if *b == "TP" { "TH" } else { b })
                }
            }
            ["TRANSFORM", h, ..] if matches!(special, "ACTN" | "ACTG" | "BON1") => {
                special = "";
                continue;
            }
            ["TRANSFORM", h, "TO", color, ..] => {
                let c = match *color {
                    "BROWN" => "Br",
                    "BLACK" => "Bk",
                    "BLUE" => "Bl",
                    "GREEN" => "G",
                    "GRAY" | "GREY" => "Gy",
                    "RED" => "R",
                    "YELLOW" => "Y",
                    _ => "",
                };
                if c.is_empty()
                    || COLORS
                        .get(home as usize)
                        .is_some_and(|x| x.eq_ignore_ascii_case(c))
                {
                    format!("T-{h}")
                } else {
                    format!("T-{h}-{c}")
                }
            }
            ["PASS", card, ..] => format!(
                "{}{}",
                if setup { "" } else { "PASS-" },
                numbered(card, "BON", &CARDS).unwrap_or(card)
            ),
            ["PASS"] => "PASS".into(),
            ["LEECH", ..] => "L".into(),
            ["DECLINE", ..] => "DL".into(),
            ["BURN", n, ..] => format!("BURN{n}"),
            ["ORDAIN", n, ..] => format!("ORD-{n}"),
            ["CONVERT", a, "TO", b, ..] => format!("C{}:{}", amount(a), amount(b)),
            ["ADVANCE", track, ..] => {
                if track.starts_with("SHIP") {
                    "+SHIP".into()
                } else {
                    "+DIG".into()
                }
            }
            ["SEND", _, "TO", track, ..] => format!(
                "->{}{}",
                track.chars().next().unwrap_or('F'),
                steps.clamp(1, 3)
            ),
            ["CONNECT", h, ..] => format!("ACT-TOWN-{h}"),
            ["BRIDGE", pair, ..] => {
                if tokens.last().is_some_and(|t| t == "ACT1") {
                    tokens.pop();
                }
                format!(
                    "{}-{}",
                    if special == "ACTE" { "ACT-BR" } else { "ACT1" },
                    pair.replace(':', "-")
                )
            }
            ["DIG", n, ..] => {
                if parts
                    .get(index + 1)
                    .is_some_and(|p| matches!(p.first(), Some(&"BUILD" | &"TRANSFORM")))
                {
                    continue;
                }
                if let Some(h) = parts[index + 1..].iter().find_map(|p| match p.as_slice() {
                    ["BUILD" | "TRANSFORM", h, ..] => Some(*h),
                    _ => None,
                }) {
                    format!("DIG{n}-{h}")
                } else {
                    format!("DIG{n}")
                }
            }
            ["ACTION", action, ..] => {
                special = action;
                match *action {
                    "ACTC" => "ACT-SH-2X".into(),
                    "ACTW" | "ACTS" | "ACTE" => continue,
                    "ACTN" | "ACTG" | "BON1" => {
                        let h = parts[index + 1..]
                            .iter()
                            .find_map(|p| match p.as_slice() {
                                ["BUILD" | "TRANSFORM", h, ..] => Some(*h),
                                _ => None,
                            })
                            .unwrap_or("?");
                        format!(
                            "{}-{h}",
                            match *action {
                                "ACTN" => "ACT-SH-T",
                                "ACTG" => "ACT-SH-S",
                                _ => "ACTS",
                            }
                        )
                    }
                    "FAV6" => "ACT-FAV".into(),
                    "ACTA" => "ACT-SH".into(),
                    "BON2" => "ACT-BON".into(),
                    _ => action.to_string(),
                }
            }
            [t] if t.starts_with("+FAV") => {
                let id = num(t.trim_start_matches("+FAV")) - 1;
                if !(0..12).contains(&id) {
                    continue;
                }
                format!("FAV-{}{}", TRACKS[(id % 4) as usize], 3 - id / 4)
            }
            [t] if t.starts_with('+') && t.contains("TW") => {
                let (n, id) = t[1..].split_once("TW").unwrap();
                let Some(v) = numbered(id, "", &["5", "7", "9", "6", "8", "2", "4", "11"]) else {
                    continue;
                };
                vec![format!("TW{v}VP"); num(n).clamp(1, 8) as usize].join(".")
            }
            [t] if t.starts_with(['+', '-']) => {
                let track = t.trim_start_matches(|c: char| !c.is_ascii_alphabetic());
                let Some(letter) = track.chars().next() else {
                    continue;
                };
                if let Some(last) = tokens
                    .last_mut()
                    .filter(|s| matches!(s.as_str(), "ACT-FAV" | "ACT-SH" | "ACT-BON"))
                {
                    last.push('-');
                    last.push(letter);
                    continue;
                }
                format!("{}{letter}", &t[..1])
            }
            [n, "FOR", reason, ..] if n.ends_with("VP") => format!("{n}-{reason}"),
            ["SCORE_RESOURCES"] => "SCORE-RESOURCES".into(),
            ["OTHER_INCOME_FOR_FACTION"] => "INCOME".into(),
            ["CULT_INCOME_FOR_FACTION"] => "CULT-INCOME".into(),
            _ => continue,
        };
        tokens.push(code)
    }
    tokens.join(".")
}
pub fn parse(text: &str) -> Result<Log, String> {
    let mut log = Log::default();
    let mut round = 0;
    let mut removed = Vec::new();
    let mut last_build = BTreeMap::new();
    let mut delayed: BTreeMap<usize, Vec<Event>> = BTreeMap::new();
    let mut order = Vec::new();
    let mut passes = Vec::new();
    let mut last_player = BTreeMap::<String, usize>::new();
    let mut scoring = "";
    for line in text.lines().map(str::trim_start) {
        if let Some(reason) = line.strip_prefix("Scoring ") {
            scoring = reason.split_whitespace().next().unwrap_or("CULT");
            continue;
        }
        if line.starts_with("Converting resources") {
            scoring = "resources";
            continue;
        }
        if line.starts_with("option variable-turn-order") {
            log.variable = true;
            continue;
        }
        let line = line.strip_suffix("\tshow history").unwrap_or(line);
        let header = line.to_ascii_uppercase();
        if let Some(card) = header
            .strip_prefix("REMOVING TILE ")
            .or_else(|| header.strip_prefix("REMOVING BONUS TILE "))
        {
            if let Some(c) = numbered(card, "BON", &CARDS) {
                removed.push(c)
            }
            continue;
        }
        if let Some((_, s)) = header
            .split_once("SCORING: ")
            .or_else(|| header.split_once("SCORING TILE: "))
        {
            if let Some(code) = s
                .split([',', ' '])
                .next()
                .filter(|s| s.starts_with("SCORE"))
            {
                log.scoring.push(code.into())
            }
            continue;
        }
        if let Some(n) = line
            .strip_prefix("Round ")
            .and_then(|s| s.split([',', ' ']).next())
            .and_then(|n| n.parse::<u8>().ok())
        {
            if round != n {
                round = n;
                last_build.clear();
                if passes.len() == log.players.len() && log.variable {
                    order = std::mem::take(&mut passes)
                } else {
                    if order.is_empty() {
                        order = log.players.clone()
                    }
                    if let Some(i) = order.iter().position(|p| passes.first() == Some(p)) {
                        order.rotate_left(i)
                    }
                    passes.clear();
                }
            }
            continue;
        }
        let fields: Vec<_> = line.split('\t').map(str::trim).collect();
        if fields.len() < 2 {
            continue;
        }
        let Ok(p) = canonical(fields[0]) else {
            continue;
        };
        let raw = *fields.last().unwrap();
        let observation = observed(&fields[1..fields.len() - 1]);
        if !log.players.contains(&p) {
            log.players.push(p.clone());
            log.vp.insert(
                p.clone(),
                observation["victoryPoints"].as_i64().unwrap_or(20),
            );
        }
        if raw.eq_ignore_ascii_case("setup") {
            continue;
        }
        let delta = fields
            .iter()
            .rev()
            .find(|s| s.starts_with('+') && num(s) > 0)
            .map_or(1, |s| num(s));
        let code = if scoring == "resources" {
            "SCORE-RESOURCES".into()
        } else if !scoring.is_empty() {
            format!("{}VP-{}", fields[1], scoring.to_ascii_uppercase())
        } else {
            command(raw, round == 0, delta, faction(&p)?.home())
        };
        if code.is_empty() {
            continue;
        }
        let i = log.len();
        if round > 0 && code.split('.').any(|x| x.starts_with("PASS")) && !passes.contains(&p) {
            passes.push(p.clone())
        }
        let event = Event {
            player: p.clone(),
            round,
            code,
            observation,
            order: order.clone(),
            ..Event::default()
        };
        if matches!(event.code.as_str(), "L" | "DL") {
            let source = raw.split_whitespace().last().unwrap_or("");
            if let Some(&at) = last_build.get(&norm(source)) {
                // Moving a response across its recipient's own observed ledger would rewind their resources.
                if last_player.get(&p).is_none_or(|last| *last <= at) {
                    delayed.entry(at).or_default().push(event);
                    continue;
                }
            }
        }
        if event.code.split('.').any(|s| {
            s.starts_with("UP-")
                || s.starts_with("ACT-SH-D-")
                || s.starts_with("ACT-SH-TP-")
                || is_hex(s)
        }) {
            last_build.insert(norm(&p), i);
        }
        last_player.insert(p, i);
        log.events.push(event);
    }
    if !delayed.is_empty() {
        let mut all = Vec::new();
        for (i, e) in std::mem::take(&mut log.events).into_iter().enumerate() {
            all.push(e);
            if let Some(items) = delayed.remove(&i) {
                all.extend(items)
            }
        }
        log.events = all
    }
    if !removed.is_empty() {
        log.cards = CARDS
            .into_iter()
            .filter(|s| !removed.contains(s))
            .map(str::to_owned)
            .collect()
    }
    Ok(log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compound_actions_keep_interleaved_costs_and_choices() {
        let examples = [
            (
                "action ACTN. convert 2w to 2c. build G3",
                "ACT-SH-T-G3.C2W:2C.G3",
            ),
            (
                "convert 1PW to 1C. action ACTW. build H4",
                "C1PW:1C.ACT-SH-D-H4",
            ),
            ("action ACTG. build C5", "ACT-SH-S-C5.C5"),
            ("action ACTC. advance dig. build F2", "ACT-SH-2X.+DIG.F2"),
            ("action ACTS. upgrade C3 to TP", "ACT-SH-TP-C3"),
            ("action ACTE. bridge D6:C5", "ACT-BR-D6-C5"),
            (
                "upgrade E9 to SH. -fire. -water. -earth. +TW5",
                "UP-SH-E9.-F.-W.-E.TW8VP",
            ),
            (
                "action BON1. convert 1PW to 1C. build E8",
                "ACTS-E8.C1PW:1C.E8",
            ),
            (
                "burn 3. convert 5PW to 1P. send p to EARTH",
                "BURN3.C5PW:1P.->E3",
            ),
            (
                "upgrade E9 to SA. +FAV11. +2TW3",
                "UP-SA-E9.FAV-E1.TW9VP.TW9VP",
            ),
            ("+FIRE. pass BON10", "+F.PASS-BON-SHIP-VP"),
            ("action BON2. +EARTH. +EARTH", "ACT-BON-E.+E"),
        ];
        for (input, expected) in examples {
            assert_eq!(command(input, false, 3, 0), expected, "{input}");
        }
    }

    #[test]
    fn delayed_leech_cannot_cross_its_own_newer_resource_reading() {
        let text="cultists\t20 VP\tsetup\nwitches\t20 VP\tsetup\ndarklings\t20 VP\tsetup\nRound 1, turn 1\ncultists\t20 VP\tupgrade F7 to TP\nwitches\t20 VP\tbuild B1\ndarklings\t20 VP\tLeech 1 from cultists\nwitches\t19 VP\tLeech 2 from cultists";
        let log = parse(text).unwrap();
        let rows: Vec<_> = log
            .events
            .iter()
            .map(|e| (e.player.as_str(), e.code.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Cultists", "UP-TH-F7"),
                ("Darklings", "L"),
                ("Witches", "B1"),
                ("Witches", "L")
            ]
        );
    }
}
