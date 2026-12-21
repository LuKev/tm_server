//! Offline 32-visit arena ledger. No trainer or checkpoint writes.
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::path::Path;

const SEEDS: [usize; 2] = [121201, 121202];
const CURRENT: &str = "advance-20261216";
const ANCHOR: &str = "Faction 4096";

fn elo(p: f64) -> f64 {
    400.0 * (p / (1.0 - p)).log10()
}

#[derive(Default)]
struct Match {
    ids: [String; 2],
    streams: HashSet<u64>,
    wdl: [usize; 3],
}

fn fields(line: &str) -> HashMap<&str, &str> {
    line.split_whitespace()
        .map(|s| s.split_once('=').unwrap())
        .collect()
}

impl Match {
    fn add(&mut self, raw: &str) {
        let mut lines = raw.lines();
        let h = fields(lines.next().unwrap());
        assert_eq!(h.get("profile").copied().unwrap_or("base"), "base");
        for key in ["simulations", "baseline_simulations"] {
            assert_eq!(h[key], "32");
        }
        for key in ["candidate_mode", "baseline_mode"] {
            assert_eq!(h[key], "Actor");
        }
        let ids = [h["candidate"].to_owned(), h["baseline"].to_owned()];
        assert_ne!(ids[0], ids[1]);
        if self.streams.is_empty() {
            self.ids = ids.clone();
        }
        assert_eq!(self.ids, ids);
        assert!(
            self.streams.insert(h["seed"].parse().unwrap()),
            "duplicate arena stream"
        );
        let n: usize = h["pairs"].parse().unwrap();
        assert_eq!(h["natural_games"].parse::<usize>().unwrap(), 2 * n);
        let mut counts = [0; 3];
        for i in 1..=n {
            let row = fields(lines.next().unwrap());
            assert_eq!(row["pair"].parse::<usize>().unwrap(), i);
            for seat in ["candidate_first", "candidate_second"] {
                let (a, b) = row[format!("{seat}_vp").as_str()].split_once(':').unwrap();
                let (a, b) = (a.parse::<i64>().unwrap(), b.parse::<i64>().unwrap());
                let k = if a > b {
                    0
                } else if a == b {
                    1
                } else {
                    2
                };
                assert_eq!(row[seat], ["Win", "Draw", "Loss"][k]);
                counts[k] += 1;
            }
        }
        let footer = fields(lines.next().unwrap());
        assert!(lines.next().is_none());
        for (i, key) in ["candidate_wins", "draws", "losses"].iter().enumerate() {
            assert_eq!(counts[i], footer[key].parse::<usize>().unwrap());
            self.wdl[i] += counts[i];
        }
    }

    fn pairs(&self) -> usize {
        self.wdl.iter().sum::<usize>() / 2
    }

    fn delta(&self) -> (f64, String) {
        let [w, d, l] = self.wdl;
        let n = self.pairs() as f64;
        let p = (w as f64 + 0.5 * d as f64) / (2. * n);
        assert!(p > 0. && p < 1., "no finite Elo estimate for a sweep");
        let half = (40_f64.ln() / (2. * n)).sqrt();
        let (v, lo, hi) = (elo(p), elo((p - half).max(0.)), elo((p + half).min(1.)));
        (v, format!("{v:+.0} [{lo:+.0}, {hi:+.0}] · {w}/{d}/{l}"))
    }
}

fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}
fn report(p: &Path) -> Value {
    serde_json::from_str(&read(p)).unwrap()
}

// Early campaigns wrote raw blocks; later campaigns wrap the same text in JSON.
fn legacy(root: &Path, pattern: &str, blocks: usize, pairs: usize) -> [Match; 2] {
    [0, 1].map(|i| {
        let mut m = Match::default();
        for j in 0..blocks {
            let path = pattern
                .replace("{i}", &i.to_string())
                .replace("{s}", &SEEDS[i].to_string())
                .replace("{j}", &j.to_string());
            m.add(&read(&root.join(path)));
        }
        assert_eq!(m.pairs(), pairs);
        m
    })
}

fn arena(dir: &Path, test: usize, rows: &Value) -> [Match; 2] {
    assert_eq!(rows.as_array().unwrap().len(), 2);
    [0, 1].map(|i| {
        let r = &rows[i];
        let seed = SEEDS[i];
        assert_eq!(r["seed"], seed);
        assert_eq!(r["opponent_seed"], seed);
        assert_eq!(r["sims"], json!([32, 32]));
        assert_eq!(r["a"], rows[0]["a"]);
        assert_eq!(r["b"], rows[0]["b"]);
        assert_eq!(r["pairs"], rows[0]["pairs"]);
        let n = r["pairs"].as_u64().unwrap();
        assert!(n > 0 && n % 64 == 0);
        let mut m = Match::default();
        for j in 0..n / 64 {
            let b = report(&dir.join(format!("games/{test}/{seed}-{j}.json")));
            m.add(b["raw"].as_str().unwrap());
        }
        assert_eq!(m.pairs() as u64, n);
        assert_eq!(json!(m.ids), r["ids"]);
        assert_eq!(json!(m.wdl), r["wdl"]);
        m
    })
}

#[derive(Default)]
struct Ladder {
    ratings: HashMap<String, ([String; 2], [f64; 2])>,
    details: String,
}

impl Ladder {
    fn record(&mut self, name: &str, opponent: &str, mut games: [Match; 2], reverse: bool) {
        if reverse {
            for m in &mut games {
                m.ids.swap(0, 1);
                m.wdl.swap(0, 2);
            }
        }
        let ids = |side: usize| [0, 1].map(|i| games[i].ids[side].clone());
        if self.ratings.is_empty() {
            self.ratings.insert(ANCHOR.into(), (ids(1), [1000.; 2]));
        }
        let (expected, base) = &self.ratings[opponent];
        assert_eq!(&ids(1), expected, "wrong opponent for {name}");
        let [(a, first), (b, second)] = games.each_ref().map(Match::delta);
        let rating = [base[0] + a, base[1] + b];
        assert!(self.ratings.insert(name.into(), (ids(0), rating)).is_none());
        writeln!(self.details, "| {name} | {opponent} | {first} | {second} |").unwrap();
    }

    fn table(&self, names: &[String]) -> String {
        let mut out = String::from("| Checkpoint (updates) | 121201 | 121202 |\n|---|---:|---:|\n");
        for name in names {
            let [a, b] = self.ratings[name].1;
            writeln!(out, "| {name} | {a:.0} | {b:.0} |").unwrap();
        }
        out
    }
}

// Dec 12 arenas used the training file. Dec 13 used its play-only export.
fn entropy_export(root: &Path, seed: usize, expected: &str) -> String {
    use engine::native::reinforce::Policy;
    let path = root.join(format!("scale-20261212/entropy-{seed}/114688"));
    let export = path.with_extension("play");
    let hex = |id: [u8; 32]| id.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let (_, source) = Policy::load(&path).unwrap();
    assert_eq!(hex(source), expected);
    let (_, id) = Policy::load(&export).unwrap();
    let train = fs::read(path).unwrap();
    let play = fs::read(export).unwrap();
    assert_eq!(play[14..22], train[..8]);
    assert_eq!(play[22..54], source);
    assert_eq!(play[54..86], [0; 32]);
    assert_eq!(play[86..94], 1f64.to_le_bytes());
    let weights = &play[94..play.len() - 32];
    assert_eq!(weights, &train[134..134 + weights.len()]);
    hex(id)
}

fn history(root: &Path) -> String {
    let mut ladder = Ladder::default();
    // Legacy source, block count, pair count and whether our checkpoint played as baseline.
    #[rustfmt::skip]
    let early = [
        ("Inventory 4096",ANCHOR,"faction-20261212/match-4096-{i}-32-{j}",4,1024,true),
        ("Inventory 2048","Inventory 4096","iterative-20261212/length-{i}-1-{j}",4,1024,true),
        ("Linear 2048","Inventory 2048","iterative-20261212/followup-{i}-0",1,256,true),
        ("Local 2048","Inventory 2048","iterative-20261212/inventory-{i}-4",1,128,true),
        ("Baseline 2048","Local 2048","iterative-20261212/compare-{i}-0",1,128,true),
        ("Local 4096","Inventory 4096","iterative-20261212/followup-{i}-2",1,256,true),
        ("Faction 7168",ANCHOR,"scale-20261212/m14-{s}-32-{j}",8,1024,false),
        ("Entropy 32768",ANCHOR,"scale-20261212/m200-{s}-32-{j}",8,1024,false),
        ("Entropy 114688",ANCHOR,"scale-20261212/m501-{s}-32-{j}",8,1024,false),
        ("Entropy 49152","Entropy 114688","scale-20261212/m500-{s}-32-{j}",8,1024,true),
        ("Faction 16384","Entropy 114688","scale-20261212/m502-{s}-32-{j}",8,1024,true),
        ("Faction 32768","Entropy 32768","scale-20261212/m301-{s}-32-{j}",8,1024,true),
        ("Faction 49152","Entropy 49152","scale-20261212/m311-{s}-32-{j}",8,1024,true),
    ];
    for (name, opponent, path, blocks, n, reverse) in early {
        ladder.record(name, opponent, legacy(root, path, blocks, n), reverse);
    }
    let mut names = [
        "Linear 2048",
        "Baseline 2048",
        "Local 2048",
        "Inventory 2048",
        "Local 4096",
        "Inventory 4096",
        ANCHOR,
        "Faction 7168",
        "Faction 16384",
        "Faction 32768",
        "Faction 49152",
        "Entropy 32768",
        "Entropy 49152",
        "Entropy 114688",
    ]
    .map(String::from)
    .to_vec();
    let entropy = &mut ladder.ratings.get_mut("Entropy 114688").unwrap().0;
    for (id, seed) in entropy.iter_mut().zip(SEEDS) {
        *id = entropy_export(root, seed, id);
    }
    let mut development = vec![];
    for (campaign, base, tests) in [
        ("scale-20261213", 0, vec![]),
        (
            "improve-20261214",
            212992,
            vec![
                20, 21, 22, 30, 31, 32, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49,
            ],
        ),
        (
            "next-20261215",
            315392,
            vec![10, 11, 12, 104, 106, 108, 110, 112, 114, 116],
        ),
        (CURRENT, 446464, (100..200).collect()),
    ] {
        let dir = root.join(campaign);
        let opponent = names.last().unwrap().clone();
        let primary = dir.join("result-300.json");
        let frozen = (campaign != CURRENT || primary.exists()).then(|| report(&primary));
        for test in tests.into_iter().chain(frozen.as_ref().map(|_| 300)) {
            let path = dir.join(format!("result-{test}.json"));
            if campaign == CURRENT && !path.exists() {
                continue;
            }
            let rows = report(&path);
            let a = &rows[0]["a"];
            let name = format!(
                "{} {}",
                a[0].as_str().unwrap(),
                base + a[1].as_u64().unwrap()
            );
            if test != 300 && frozen.as_ref().is_some_and(|r| r[0]["a"] == *a) {
                for i in 0..2 {
                    assert_eq!(rows[i]["ids"], frozen.as_ref().unwrap()[i]["ids"]);
                }
                continue;
            }
            let games = arena(&dir, test, &rows);
            if test == 300 {
                let n = if base == 0 { 2048 } else { 4096 };
                assert_eq!(games[0].pairs(), n);
                names.push(name.clone());
            } else {
                development.push(name.clone());
            }
            ladder.record(&name, &opponent, games, false);
        }
    }

    let mut out=String::from("# 1v1 Terra Mystica: checkpoint Elo\n\nEach seed has its own scale anchored at Faction 4096 = 1000. Compare **within a column**, not across seeds or to human ratings. Each match uses 32 simulations per decision, both seats, draws worth half.\n\n");
    out += &ladder.table(&names);
    out+="\nRows are grouped by model family. Each rating uses the named opponent below, not necessarily the previous row. Early matches are exploratory. Board 212992 onward in this table use fresh test 300 draws after selection.\n\n## Development only\n\nThese snapshots reuse setups within campaigns. Do not add their gains together or treat them as independent confirmations. A completed test 300 replaces the corresponding development estimate.\n\n";
    out += &ladder.table(&development);
    out+="\n## Match ledger\n\nCells show Elo **difference** [individual paired 95% interval] and W/D/L, oriented toward the first column. For score p, add 400 × log10(p / (1 − p)) to the reference rating before rounding. Transform the endpoints of p ± √(ln(40)/(2 × setup pairs)) the same way. These intervals cover a single match, not uncertainty inherited through earlier opponents. Chained ratings are estimates; a direct rematch can disagree.\n\n| Checkpoint | Reference | 121201 | 121202 |\n|---|---|---:|---:|\n";
    out += &ladder.details;
    out+="\n## Side experiments: direct differences only\n\n| Candidate | Reference | 121201 | 121202 |\n|---|---|---:|---:|\n";
    for (run, test, label, control) in [
        (CURRENT, 3, "PPO +32768", "spatial +32768"),
        (CURRENT, 4, "PPO +24576", "spatial +32768"),
        ("links-20261217", 1, "links +16384", "spatial +16384"),
        ("links-20261217", 2, "links +32768", "spatial +32768"),
    ] {
        let dir = root.join(run);
        if run != CURRENT && !dir.join(format!("check-{test}.json")).exists() {
            continue;
        }
        let games = arena(
            &dir,
            test,
            &report(&dir.join(format!("result-{test}.json"))),
        );
        assert_eq!(games[0].pairs(), 4096);
        writeln!(
            out,
            "| {label} | {control} | {} | {} |",
            games[0].delta().1,
            games[1].delta().1
        )
        .unwrap();
    }
    out+="\nOffsets are additional self-play batches after 446464. PPO used two optimizer steps per batch. Rebuild from the repository root with `server/bazel-bin/rust_engine/checkpoint_elo artifacts/az` after building `//rust_engine:checkpoint_elo` from `server/`.\n";
    out
}

fn main() {
    let root = std::env::args_os()
        .nth(1)
        .expect("expected path to artifacts/az");
    print!("{}", history(Path::new(&root)));
}

#[cfg(test)]
mod tests {
    use super::*;
    const BLOCK:&str="candidate=a baseline=b simulations=32 baseline_simulations=32 candidate_mode=Actor baseline_mode=Actor seed=1 pairs=1 natural_games=2\npair=1 candidate_first=Win candidate_second=Draw candidate_first_vp=120:110 candidate_second_vp=99:99\ncandidate_wins=1 draws=1 losses=0";
    #[test]
    fn draws_are_half_and_reversing_negates_delta() {
        let mut m = Match::default();
        m.add(BLOCK);
        assert!((m.delta().0 - 190.8485).abs() < 0.001);
        m.wdl.swap(0, 2);
        assert!((m.delta().0 + 190.8485).abs() < 0.001);
        assert_eq!(elo(0.5), 0.);
    }
    #[test]
    fn changing_reference_uses_its_rating_not_the_last_row() {
        let fixture = || {
            let mut m = Match::default();
            m.add(BLOCK);
            m
        };
        let mut ladder = Ladder::default();
        ladder.record("first", ANCHOR, [fixture(), fixture()], false);
        let mut other = fixture();
        other.ids[0] = "c".into();
        other.wdl = [1, 0, 1];
        ladder.record("second", ANCHOR, [other, fixture()], false);
        assert_eq!(ladder.ratings["second"].1[0], 1000.);
    }
    #[test]
    #[should_panic(expected = "wrong opponent")]
    fn unrelated_opponent_cannot_extend_chain() {
        let mut ladder = Ladder::default();
        for name in ["first", "second"] {
            let matches = SEEDS.map(|_| {
                let mut m = Match::default();
                m.add(BLOCK);
                m
            });
            ladder.record(
                name,
                if name == "first" { ANCHOR } else { "first" },
                matches,
                false,
            );
        }
    }
    #[test]
    #[should_panic]
    fn mixed_budgets_fail() {
        Match::default().add(&BLOCK.replace("baseline_simulations=32", "baseline_simulations=8"));
    }
    #[test]
    #[should_panic]
    fn competitive_setups_cannot_enter_the_base_ladder() {
        Match::default().add(&format!("profile=competitive {BLOCK}"));
    }
    #[test]
    #[should_panic]
    fn duplicate_stream_fails() {
        let mut m = Match::default();
        m.add(BLOCK);
        m.add(BLOCK);
    }
    #[test]
    #[should_panic]
    fn incomplete_fails() {
        Match::default().add(BLOCK.lines().next().unwrap());
    }
}
