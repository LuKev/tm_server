fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut linear = false;
    let mut input = None;
    for arg in replay::cli_args()? {
        match arg.as_str() {
            "-replay" | "--replay" => linear = true,
            "-h" | "--help" => {
                println!("convert_to_concise [--replay] <input>");
                return Ok(());
            }
            _ => input = Some(arg),
        }
    }
    let text = std::fs::read_to_string(input.ok_or("expected a game log")?)?;
    let log = replay::Log::parse(&text, "auto")?;
    print!("{}", if linear { log.concise() } else { log.compact() });
    Ok(())
}
