use serde_json::{json, Value};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = replay::cli_args()?;
    let mut config = json!({});
    let mut flags = json!({});
    let mut file = None;
    let mut id = None;
    let mut verbose = false;
    while let Some(arg) = args.next() {
        let key = arg.trim_start_matches('-');
        match key {
            "h" | "help" => {
                println!("bga_test (-file log.txt | -url table_id) [-config game.yaml] [-scoring CSV] [-bonus CSV] [-v]");
                return Ok(());
            }
            "v" => verbose = true,
            "file" => file = Some(args.next().ok_or("missing file")?),
            "url" => {
                let url = args.next().ok_or("missing URL")?;
                id = Some(
                    url.split("table=")
                        .last()
                        .unwrap_or("")
                        .split('&')
                        .next()
                        .unwrap_or("")
                        .trim_end_matches('/')
                        .rsplit('/')
                        .next()
                        .unwrap_or("")
                        .to_string(),
                );
            }
            "config" => {
                config = serde_yaml::from_str::<Value>(&std::fs::read_to_string(
                    args.next().ok_or("missing config file")?,
                )?)?
            }
            "scoring" | "bonus" => {
                flags[if key == "scoring" {
                    "scoringTiles"
                } else {
                    "bonusCards"
                }] = json!(args
                    .next()
                    .ok_or("missing CSV")?
                    .split(',')
                    .map(str::trim)
                    .collect::<Vec<_>>())
            }
            _ => return Err(format!("unknown flag {arg}").into()),
        }
    }
    let text = if let Some(path) = file {
        std::fs::read_to_string(path)?
    } else {
        replay::fetch_bga(
            id.as_deref().ok_or("missing -url or -file")?,
            replay::default_profile().as_deref(),
        )?
    };
    let text = if text.trim_start().starts_with('<') {
        replay::html_text(&text)?
    } else {
        text
    };
    let mut log = replay::Log::parse(&text, "auto")?;
    log.provide(&config);
    log.provide(&flags);
    if verbose {
        println!("{}", log.concise())
    }
    let mut game = replay::Replay::new("bga", log)?;
    game.seek(game.log().len()).map_err(|e| e.to_string())?;
    println!("Replayed {} actions", game.index());
    for p in &game.log().players {
        println!("{} {} VP", p, game.state()["players"][p]["victoryPoints"])
    }
    Ok(())
}
