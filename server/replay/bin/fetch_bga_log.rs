use std::path::PathBuf;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = replay::cli_args()?;
    let mut id = None;
    let mut out = "bga_log.txt".to_string();
    let mut profile = replay::default_profile();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-o" | "--output" => out = args.next().ok_or("missing output path")?,
            "--user-data-dir" => {
                profile = Some(PathBuf::from(args.next().ok_or("missing profile path")?))
            }
            "--no-profile" => profile = None,
            "-h" | "--help" => {
                println!(
                    "fetch_bga_log <table-id> [-o path] [--user-data-dir path | --no-profile]"
                );
                return Ok(());
            }
            _ => id = Some(arg),
        }
    }
    let log = replay::fetch_bga(&id.ok_or("missing table ID")?, profile.as_deref())?;
    std::fs::write(&out, log)?;
    println!("Wrote {out}");
    Ok(())
}
