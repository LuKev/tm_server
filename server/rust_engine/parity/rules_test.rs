//! Replay independent reference inputs against the engine and compare every output row.

use flate2::read::GzDecoder;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

fn search_matches(actual: &str, expected: &str) -> bool {
    let number = |s: &str| s.parse::<f32>().unwrap();
    let a: Vec<_> = actual.split_whitespace().collect();
    let e: Vec<_> = expected.split_whitespace().collect();
    match (a.as_slice(), e.as_slice()) {
        ([value], [root]) => number(value) == number(root),
        ([key, visits, prior, q, policy], [k, v, p, value, selected]) => {
            key == k
                && visits == v
                && number(policy) == number(selected)
                && (number(prior) - number(p)).abs() <= 1e-7
                && (number(q) - number(value)).abs() <= 1e-7
        }
        _ => false,
    }
}

fn check(name: &str, cases: usize) {
    let kind = if name == "archive" { "setup" } else { name };
    let file = File::open(format!("rust_engine/parity/fixtures/rules/{name}.gz")).unwrap();
    let mut data = BufReader::new(GzDecoder::new(file));
    for case in 1..=cases {
        let mut header = String::new();
        data.read_line(&mut header).unwrap();
        let (len, expected_len) = header.trim_end().split_once(' ').unwrap();
        let mut input = vec![0; len.parse().unwrap()];
        let mut expected = vec![0; expected_len.parse().unwrap()];
        data.read_exact(&mut input).unwrap();
        data.read_exact(&mut expected).unwrap();
        let mut child = Command::new(env!("SEARCH_FIXTURE"))
            .arg(kind)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(&input).unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(result.status.success(), "{name} case {case} failed");
        let actual = std::str::from_utf8(&result.stdout).unwrap();
        let expected = std::str::from_utf8(&expected).unwrap();
        if actual != expected {
            let mut rows = actual.split('\n');
            for (i, reference) in expected.split('\n').enumerate() {
                let line = rows.next().expect("missing output row");
                if line != reference && !(kind == "search" && search_matches(line, reference)) {
                    panic!(
                        "{name} case {case} row {}: expected {reference:?}, got {line:?}",
                        i + 1
                    );
                }
            }
            assert_eq!(rows.next(), None, "{name} case {case} extra output");
        }
    }
    assert!(data.fill_buf().unwrap().is_empty(), "unread {name} cases");
}

#[test]
fn economy_board_cult_and_final_scores() {
    check("economy", 1);
    check("board", 1);
    check("cult", 1);
    check("score", 3);
}

#[test]
fn all_base_factions_and_pass_sequences() {
    check("setup", 28);
}

#[test]
fn archived_self_play_games() {
    check("archive", 19);
}

#[test]
fn search_root_and_policy() {
    check("search", 12);
}
