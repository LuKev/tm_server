use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const URL: &str = "https://terra.snellman.net/app/view-game/";
fn field(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        _ => v.to_string(),
    }
}
fn ledger(rows: &[Value]) -> String {
    let mut out = String::new();
    for row in rows {
        if let Some(comment) = row.get("comment") {
            out.push_str(&field(comment));
            out.push('\n');
            continue;
        }
        let mut fields = vec![field(&row["faction"])];
        for key in ["VP", "C", "W", "P", "PW", "CULT"] {
            let d = &row[key]["delta"];
            fields.push(match d.as_i64() {
                Some(0) => String::new(),
                Some(n) => format!("{n:+}"),
                None => field(d),
            });
            let value = field(&row[key]["value"]);
            fields.push(if key == "CULT" {
                value
            } else {
                format!("{value} {key}")
            })
        }
        fields.push(
            row["leech"]
                .as_object()
                .into_iter()
                .flat_map(|o| o.values())
                .map(field)
                .collect::<Vec<_>>()
                .join(" "),
        );
        fields.push(field(&row["commands"]));
        out.push_str(&fields.join("\t"));
        out.push('\n')
    }
    out
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut output = PathBuf::from("internal/replay/testdata/snellman_batch");
    let mut seasons = vec![67, 68, 69];
    let mut first = 1u32;
    let mut last = 7u32;
    let mut args = replay::cli_args()?;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--output-dir" => output = PathBuf::from(args.next().ok_or("missing output path")?),
            "--seasons" => {
                seasons = args
                    .next()
                    .ok_or("missing seasons")?
                    .split(',')
                    .map(|s| s.trim().parse::<u32>())
                    .collect::<Result<Vec<_>, _>>()?
            }
            "--game-start" => first = args.next().ok_or("missing start")?.parse()?,
            "--game-end" => last = args.next().ok_or("missing end")?.parse()?,
            "-h" | "--help" => {
                println!("fetch_snellman_batch [--seasons 67,68,69] [--game-start 1] [--game-end 7] [--output-dir DIR]");
                return Ok(());
            }
            _ => return Err(format!("unknown option {arg}").into()),
        }
    }
    if first > last || seasons.is_empty() {
        return Err("empty game selection".into());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()?;
    fs::create_dir_all(&output)?;
    let mut games = Vec::new();
    for season in &seasons {
        for n in first..=last {
            let id = format!("4pLeague_S{season}_D1L1_G{n}");
            let file = format!("{id}.txt");
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)?
                .as_secs_f64()
                .to_string();
            let game: Value = client
                .post(URL)
                .form(&[
                    ("game", id.as_str()),
                    ("preview", ""),
                    ("preview-faction", ""),
                    ("csrf-token", "invalid"),
                    ("cache-token", &ts),
                ])
                .send()?
                .error_for_status()?
                .json()?;
            let log = ledger(game["ledger"].as_array().ok_or("no ledger")?);
            replay::Log::parse(&log, "snellman")?;
            let mut expected = json!({});
            for (name, player) in game["factions"].as_object().ok_or("no faction data")? {
                expected[name.to_ascii_lowercase()] = json!(field(&player["VP"]).parse::<i32>()?)
            }
            fs::write(output.join(&file), log)?;
            games.push(json!({"game_id":id,"log_file":file,"expected_total_vp":expected}));
        }
    }
    let manifest = json!({"source":URL,"seasons":seasons,"games":games});
    fs::write(
        output.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)? + "\n",
    )?;
    println!("Wrote {} games to {}", games.len(), output.display());
    Ok(())
}
