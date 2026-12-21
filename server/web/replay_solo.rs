//! Replay a private solo debug log without a model or network access.
use protocol::table::Solo;
use serde_json::{json, Value};
use std::io::{self, BufRead};
use tm_core::position::Move;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut rows = Vec::new();
    let mut code = String::new();
    for line in io::stdin().lock().lines() {
        let line = line?;
        let (id, data) = line
            .split_once(' ')
            .ok_or("expected tm_solo_CODE and JSON")?;
        if !id.starts_with("tm_solo_") || !code.is_empty() && code != id {
            return Err("expected one solo debug code".into());
        }
        code = id.to_owned();
        let row: Value = serde_json::from_str(data)?;
        rows.push((row["seq"].as_u64().ok_or("missing sequence")?, row));
    }
    rows.sort_by_key(|r| r.0);
    let (_, start) = rows.first().ok_or("empty log")?;
    if start["event"] != "start" || !matches!(start["version"].as_u64(), Some(1..=4)) {
        return Err("missing setup or unsupported log version".into());
    }
    let mut options = start["options"].clone();
    options["legacyUndo"] = json!(matches!(start["version"].as_u64(), Some(1 | 2)));
    // Older journals contain the bot's explicit discard as a separate move.
    options["legacyCultSpades"] = json!(start["version"] != 4);
    if start["version"] == 1 {
        options["legacyLeech"] = json!(true);
    }
    let mut table = Solo::new(
        "local".into(),
        "Human",
        "Bot",
        start["seed"].as_str().ok_or("missing seed")?.parse()?,
        &options,
    )?;
    if !start["sealed"].is_null() {
        table.open_auction(serde_json::from_value(start["sealed"].clone())?)?;
    }
    let initial = table.snapshot();
    if start["factions"]
        != json!([
            initial["players"]["Human"]["faction"],
            initial["players"]["Bot"]["faction"]
        ])
        || start["humanFirst"] != (initial["turnOrder"][0] == "Human")
    {
        return Err("setup mismatch".into());
    }
    let mut finished = false;
    for (index, (seq, row)) in rows.iter().enumerate() {
        if *seq != index as u64 {
            return Err(format!("gap or duplicate at event {index}").into());
        }
        match row["event"].as_str() {
            Some("start") if index == 0 => (),
            Some("resume") => (),
            Some("human") if row["duplicate"] == true => (),
            Some("human") if row["error"].is_string() => {
                eprintln!("Rejected at {seq}: {} {}", row["request"], row["error"]);
            }
            Some("human") => {
                let (rev, _) = table
                    .apply(&row["request"])
                    .map_err(|e| format!("human event {seq}: {e}"))?;
                if row["revision"] != rev {
                    return Err(format!("revision mismatch at {seq}").into());
                }
            }
            Some("bot") => {
                let mv = Move::from_bytes(serde_json::from_value(row["move"].clone())?)
                    .ok_or("invalid move")?;
                table
                    .respond(mv)
                    .map_err(|e| format!("bot event {seq}: {e}"))?;
            }
            Some("engine_error") => eprintln!("Engine error at {seq}: {}", row["error"]),
            Some("finish") => {
                let state = table.snapshot();
                let scores = &state["finalScoring"];
                if state["finished"] != true
                    || row["revision"] != state["revision"]
                    || row["vp"] != json!([scores["Human"]["totalVp"], scores["Bot"]["totalVp"]])
                {
                    return Err("final score mismatch".into());
                }
                finished = true;
            }
            _ => return Err(format!("unknown event {seq}").into()),
        }
    }
    eprintln!(
        "Replayed {} events, verified finish: {finished}",
        rows.len()
    );
    println!("{}", table.snapshot());
    Ok(())
}
