use super::*;
use regex::Regex;

fn terrain(s: &str) -> Option<usize> {
    [
        "plains",
        "swamp",
        "lakes",
        "forest",
        "mountains",
        "wasteland",
        "desert",
        "river",
        "ice",
        "volcano",
    ]
    .iter()
    .position(|t| t.eq_ignore_ascii_case(s))
}
fn unit(s: &str) -> &'static str {
    match s {
        "workers" => "W",
        "power" => "PW",
        "priests" => "P",
        "vp" => "VP",
        "coins" => "C",
        _ => "",
    }
}
// BGA records paid and received quantities separately, sometimes on a line
// after the action. Keep both in order (especially when charging power).
fn changes(line: &str, re: &Regex) -> Vec<(String, i64)> {
    if line.starts_with("sacrificed") {
        return vec![("burn".into(), num(line.trim_start_matches("sacrificed ")))];
    }
    if line.contains("is capped") || line.starts_with("declines") {
        return vec![];
    }
    let mut changes = Vec::new();
    for cap in re.captures_iter(line) {
        let prefix = &line[..cap.get(0).unwrap().start()];
        let gain = [
            "gets ",
            "gains ",
            "earns ",
            "scores ",
            "collects:",
            "to collect ",
            "to get ",
            "into ",
        ]
        .iter()
        .filter_map(|s| prefix.rfind(s))
        .max();
        let cost = ["pays ", "spends ", "spent:", " for ", "converts "]
            .iter()
            .filter_map(|s| prefix.rfind(s))
            .max();
        let sign = if cost > gain { -1 } else { 1 };
        let n = num(&cap[1]) * sign;
        if n != 0 {
            changes.push((unit(&cap[2]).to_string(), n))
        }
    }
    if line.starts_with("sends a priest") && !line.contains("reclaims") {
        changes.push(("P".into(), -1))
    }
    changes
}
fn code(line: &str, round: u8, delta: &[(String, i64)], priest: bool) -> Option<String> {
    let h = line
        .rsplit_once('[')
        .and_then(|(_, s)| s.split_once(']'))
        .map_or("", |(s, _)| s)
        .to_ascii_uppercase();
    let n = num(line.split_once(' ').map_or("", |(_, s)| s));
    if line.contains("into their safe") {
        return Some("SAFE".into());
    }
    if line.contains("to unlock") {
        let i = terrain(line.split_once(" from ")?.1.split_whitespace().next()?)?;
        return Some(format!("UNLOCK-{}", COLORS[i]));
    }
    if line.contains("home terrain to") {
        let i = terrain(
            line.split_once("home terrain to ")?
                .1
                .split_whitespace()
                .next()?,
        )?;
        return Some(format!("SHIFT-{}", COLORS[i]));
    }
    if line.contains("advances on the income track") {
        return Some("+INCOME".into());
    }
    if line.starts_with("places a dwelling")
        || line.starts_with("places a stronghold")
        || line.starts_with("places a faction stronghold")
    {
        return Some(format!("S-{h}"));
    }
    if line.starts_with("chooses") && line.contains("bonus card") {
        return (round == 0).then(|| "BON-?".into());
    }
    if line.starts_with("passes") {
        return Some("PASS".into());
    }
    if line.contains("power via structures") {
        return (!line.contains("is capped")).then(|| {
            if line.starts_with("declines") {
                "DL".into()
            } else {
                "L".into()
            }
        });
    }
    if line.starts_with("upgrades") {
        let target = line.split_once(" to ")?.1.split(" for ").next()?;
        let b = if target.contains("stronghold") {
            "SH"
        } else if target.contains("sanctuary") {
            "SA"
        } else if target.contains("temple") {
            "TE"
        } else {
            "TH"
        };
        return Some(if line.contains("swarmlings") {
            format!("ACT-SH-TP-{h}")
        } else {
            format!("UP-{b}-{h}")
        });
    }
    if line.starts_with("builds a dwelling") {
        return Some(if line.contains("witches") {
            format!("ACT-SH-D-{h}")
        } else {
            h
        });
    }
    if line.starts_with("transforms") {
        let c = match line
            .split_once('→')
            .and_then(|(_, s)| s.split_whitespace().next())
        {
            Some("ice") => "-ICE",
            Some("volcano") => "-VOLCANO",
            Some("plains") => "-BR",
            Some("swamp") => "-BK",
            Some("lakes") => "-BL",
            Some("forest") => "-G",
            Some("mountains") => "-GY",
            Some("wasteland") => "-R",
            Some("desert") => "-Y",
            _ => "",
        };
        let action = if line.contains("bonus card") {
            "ACTS"
        } else if line.contains("sandstorm") {
            "ACT-SH-T"
        } else if line.contains("giants") {
            "ACT-SH-S"
        } else {
            "T"
        };
        return Some(format!("{action}-{h}{c}"));
    }
    if line.contains("build a bridge") {
        return Some(format!(
            "{}-{h}",
            if line.contains("engineers")
                || line.contains("atlanteans")
                || line.contains("riverwalkers")
            {
                "ACT-BR"
            } else {
                "ACT1"
            }
        ));
    }
    if line.contains("power action") {
        return Some(
            match () {
                _ if line.contains("priests") => "ACT2",
                _ if line.contains("workers") => "ACT3",
                _ if line.contains("coins") => "ACT4",
                _ if line.contains("2 spade") => "ACT6",
                _ => "ACT5",
            }
            .into(),
        );
    }
    if line.starts_with("sacrificed") {
        return Some(format!("BURN{n}"));
    }
    if line.starts_with("advances on the") {
        return Some(if line.contains("shipping") {
            "+SHIP".into()
        } else {
            "+DIG".into()
        });
    }
    if line.contains("conversions (") || line.starts_with("converts") {
        let (mut spent, mut gained) = (Vec::new(), Vec::new());
        for (unit, n) in delta {
            if *n < 0 {
                spent.push(format!("{}{unit}", -n))
            } else {
                gained.push(format!("{n}{unit}"))
            }
        }
        return Some(format!("C{}:{}", spent.join(""), gained.join("")));
    }
    if line.starts_with("gains") && line.contains("on the cult of") {
        let t = line
            .split_once("cult of ")?
            .1
            .chars()
            .next()?
            .to_ascii_uppercase();
        return Some(if line.contains("(favor tile)") {
            format!("FAV-{t}{n}")
        } else if line.contains("bonus card action") {
            format!("ACT-BON-{t}")
        } else if line.contains("favor tile action") {
            format!("ACT-FAV-{t}")
        } else if line.contains("auren") {
            format!("ACT-SH-{t}")
        } else if priest {
            format!("->{t}{n}")
        } else {
            format!("+{t}")
                .repeat(n.clamp(1, 3) as usize)
                .replace(&format!("{t}+"), &format!("{t}.+"))
        });
    }
    if line.contains("mermaids ability") && line.contains("river") {
        return Some(format!("ACT-TOWN-{h}"));
    }
    if line.starts_with("gets")
        && (line.contains("town bonus") || line.contains("on each of the 4 cult tracks"))
    {
        return Some(format!("TW{n}VP"));
    }
    if line.contains("(income)") {
        return Some("INCOME".into());
    }
    if line.contains("(cult bonus)") {
        return Some("CULT-INCOME".into());
    }
    if line.starts_with("scores") {
        return Some(format!(
            "+{n}VP-{}",
            if line.contains("area scoring") {
                "NETWORK"
            } else if line.contains("resource scoring") {
                "RESOURCES"
            } else {
                "CULT"
            }
        ));
    }
    if line.contains("2 actions") || line.contains("double turn") {
        return Some("ACT-SH-2X".into());
    }
    None
}
pub fn parse(text: &str) -> Result<Log, String> {
    let mut log = Log::default();
    let mut seated = BTreeMap::new();
    let play = Regex::new(r"^(.+?) is playing the (.+?) Faction(?: \(with ([0-9]+))?").unwrap();
    let select =
        Regex::new(r"^(.+?) selected the faction (.+?) on (\S+) .*position #([0-9]+)").unwrap();
    let bid = Regex::new(r"^(.+?) bids on the (.+?) with ([0-9]+)").unwrap();
    let resource = Regex::new(r"([0-9]+) (workers|priests|coins|power|vp)\b").unwrap();
    for line in text.lines().map(str::trim) {
        if let Some(board) = line.strip_prefix("Game board: ") {
            log.board = Map::parse(board).unwrap_or(Map::Base)
        }
        if let Some(c) = select.captures(line) {
            let p = canonical(&c[2])?;
            if !log.players.contains(&p) {
                log.players.push(p.clone())
            }
            if let Some(t) = terrain(&c[3]) {
                log.terrain.insert(p.clone(), t);
            }
            seated.insert(p.clone(), c[1].to_string());
            log.vp.insert(p, 20);
        } else if let Some(c) = play.captures(line).or_else(|| bid.captures(line)) {
            let p = canonical(&c[2])?;
            if !log.players.contains(&p) {
                log.players.push(p.clone())
            }
            seated.insert(p.clone(), c[1].to_string());
            if let Some(n) = c.get(3) {
                log.vp.insert(p, num(n.as_str()));
            }
        }
    }
    let mut round = 0u8;
    let mut cancel = None;
    let mut last_turn: Option<(String, usize)> = None;
    let mut priests = BTreeMap::new();
    let mut pending: BTreeMap<String, Vec<(String, i64)>> = BTreeMap::new();
    for line in text.lines().map(str::trim) {
        if line.contains("~ Income phase") {
            round = round.saturating_add(1);
            last_turn = None;
            continue;
        }
        if line.contains("~ Action phase") && round == 0 {
            round = 1;
            continue;
        }
        let Some((p, rest)) = seated
            .iter()
            .filter_map(|(p, name)| line.strip_prefix(name)?.strip_prefix(' ').map(|s| (p, s)))
            .min_by_key(|(_, s)| s.len())
        else {
            continue;
        };
        let rest = rest.to_ascii_lowercase();
        if rest.contains("starting vp") || rest.contains("bids on") || rest.contains("is playing") {
            continue;
        }
        if rest.starts_with("cancels their move") {
            if let Some((owner, index)) = &last_turn {
                if owner == p && p != "Chaos Magicians" {
                    cancel = Some((owner.clone(), *index))
                }
            }
            continue;
        }
        if let Some((owner, index)) = cancel.take() {
            if owner == *p
                && [
                    "upgrades ",
                    "builds ",
                    "transforms ",
                    "spends ",
                    "advances ",
                    "sends ",
                    "does some conversions",
                ]
                .iter()
                .any(|prefix| rest.starts_with(prefix))
            {
                log.events.truncate(index);
                last_turn = None;
            }
        }
        let mut delta = changes(&rest, &resource);
        if rest.contains("to unlock") {
            delta.retain(|(u, _)| u != "P")
        }
        if rest.contains("into their safe") {
            for (_, n) in &mut delta {
                *n = (*n).abs()
            }
        }
        if rest.starts_with("sends a priest") {
            priests.insert(p, true);
            pending.entry(p.clone()).or_default().append(&mut delta);
            continue;
        }
        let sent = rest.contains("on the cult of") && priests.remove(p).is_some();
        if let Some(action) = code(&rest, round, &delta, sent) {
            if !action.starts_with("UNLOCK-")
                && !matches!(
                    action.as_str(),
                    "L" | "DL" | "INCOME" | "CULT-INCOME" | "SAFE"
                )
                && last_turn.as_ref().is_none_or(|(owner, _)| owner != p)
            {
                last_turn = Some((p.clone(), log.len()))
            }
            let mut all = pending.remove(p).unwrap_or_default();
            all.append(&mut delta);
            log.push(p, round, action, json!({"delta":all}));
        } else if !delta.is_empty() {
            if let Some(e) = log
                .events
                .iter_mut()
                .rev()
                .find(|e| &e.player == p && e.round == round)
            {
                e.observation["delta"]
                    .as_array_mut()
                    .unwrap()
                    .extend(delta.into_iter().map(|d| json!(d)))
            } else {
                pending.entry(p.clone()).or_default().append(&mut delta)
            }
        }
    }
    Ok(log)
}
