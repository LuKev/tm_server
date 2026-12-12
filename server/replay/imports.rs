use scraper::{ElementRef, Html, Selector};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn clean(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn bga_line(e: ElementRef<'_>, out: &mut String) {
    let mut unit = None;
    for class in e.value().classes() {
        if let Some(terrain) = class.strip_prefix("trans_") {
            out.push_str(&format!(" {terrain} "));
            return;
        }
        if let Some(k) = class.strip_suffix("_amount") {
            unit = Some(match k {
                "spade" => "spade(s)",
                "priests" => "Priests",
                "cult_p" => "priest(s)",
                "workers" => "workers",
                "power" => "power",
                "coins" => "coins",
                "vp" => "VP",
                _ => "",
            });
        }
    }
    let start = out.len();
    for child in e.children() {
        if let Some(text) = child.value().as_text() {
            out.push_str(text)
        } else if let Some(n) = ElementRef::wrap(child) {
            bga_line(n, out)
        }
    }
    if let Some(u) = unit {
        out.push_str(&format!(" {u} "))
    } else if out[start..].trim().is_empty() {
        if let Some(title) = e.attr("title") {
            out.push_str(title)
        }
    }
}
pub fn html_text(html: &str) -> Result<String, String> {
    let doc = Html::parse_document(html);
    let mut lines = Vec::new();
    let rows = Selector::parse("#ledger tr").unwrap();
    let cells = Selector::parse("td,th").unwrap();
    for row in doc.select(&rows) {
        let fields: Vec<_> = row
            .select(&cells)
            .map(|c| clean(&c.text().collect::<String>()))
            .collect();
        if fields.iter().any(|s| s.contains("Load full log")) {
            return Err("load the complete Snellman ledger before importing".into());
        }
        if !fields.is_empty() {
            lines.push(fields.join("\t"))
        }
    }
    if lines.is_empty() {
        for e in doc.select(&Selector::parse(".gamelogreview").unwrap()) {
            let mut line = String::new();
            bga_line(e, &mut line);
            lines.push(clean(&line))
        }
    }
    if lines.is_empty() {
        return Err("no game log found in HTML".into());
    }
    Ok(lines.join("\n"))
}
pub fn default_profile() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".tm_server/chrome_profile"))
}
pub fn fetch_bga(id: &str, profile: Option<&Path>) -> Result<String, String> {
    if id.is_empty() || !id.bytes().all(|c| c.is_ascii_digit()) {
        return Err("BGA table ID must be numeric".into());
    }
    let exe = std::env::var_os("CHROME_BIN").unwrap_or_else(|| {
        if cfg!(target_os = "macos") {
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into()
        } else {
            "google-chrome".into()
        }
    });
    let mut cmd = Command::new(exe);
    if let Some(p) = profile {
        cmd.arg(format!("--user-data-dir={}", p.display()));
    }
    let output = cmd
        .args([
            "--headless",
            "--dump-dom",
            "--virtual-time-budget=15000",
            "--timeout=30000",
        ])
        .arg(format!("https://boardgamearena.com/gamereview?table={id}"))
        .output()
        .map_err(|e| {
            format!("Chrome unavailable ({e}). Import the game review HTML or text instead.")
        })?;
    if !output.status.success() {
        return Err(format!("Chrome exited with {}", output.status));
    }
    html_text(&String::from_utf8_lossy(&output.stdout)).map_err(|_|"No game log found. Sign into BGA in the selected Chrome profile or import the game review HTML.".into())
}
