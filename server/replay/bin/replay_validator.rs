fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = replay::cli_args()?
        .next()
        .ok_or("usage: replay_validator <game_log.txt>")?;
    let text = std::fs::read_to_string(&file)?;
    let log = replay::Log::parse(&text, "auto")?;
    log.validate()?;
    println!(
        "Validated map and {} chronological actions for {} players",
        log.len(),
        log.players.len()
    );
    let mut game = replay::Replay::new(&file, log)?;
    game.seek(game.log().len()).map_err(|e| e.to_string())?;
    for p in &game.log().players {
        println!("{} {} VP", p, game.state()["players"][p]["victoryPoints"])
    }
    Ok(())
}
