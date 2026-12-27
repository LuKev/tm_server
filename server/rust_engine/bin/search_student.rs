//! Offline self-play replay: search_student MODEL|- FRAME|- SEED LR RUN_SHA [SEARCH_FRACTION]
//! stdin: "fit SHARD", "val SHARD" or "save PLAY_FILE". One update per
//! verified fit shard. Shards must come from checked tree_trajectory games.
use engine::{
    native::{
        competitive_game,
        reinforce::{Policy, SearchStudent, StudentMetrics},
        TeacherLabel,
    },
    position::{Move, Stage},
    Outcome, Player, Position,
};
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
};

fn hex(bytes: [u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn game(student: &mut SearchStudent, g: Value, train: bool) -> Value {
    let seed = g["seed"].as_u64().unwrap();
    let (mut p, _, factions) = competitive_game(seed).unwrap();
    assert_eq!(g["factions"], json!(factions.map(|x| format!("{x:?}"))));
    let depth = u32::try_from(g["depth"].as_u64().unwrap()).unwrap();
    assert!(matches!(depth, 256 | 512 | 2048));
    let vp: [i64; 2] = serde_json::from_value(g["vp"].clone()).unwrap();
    let mut stats = StudentMetrics::default();
    let mut count = 0;
    for r in g["rows"].as_array().unwrap() {
        let seat = p.decision_owner();
        assert_eq!(r[0], seat.index());
        assert_eq!(r[6], json!(p.key()));
        let credit: u32 = serde_json::from_value(r[2].clone()).unwrap();
        let fresh: u32 = serde_json::from_value(r[3].clone()).unwrap();
        if let Some(label) = serde_json::from_value::<Option<TeacherLabel>>(r[4].clone()).unwrap() {
            assert_eq!(fresh, depth);
            let result = match vp[seat.index()].cmp(&vp[seat.other().index()]) {
                std::cmp::Ordering::Greater => Outcome::Win,
                std::cmp::Ordering::Less => Outcome::Loss,
                std::cmp::Ordering::Equal => Outcome::Draw,
            };
            student
                .observe(
                    &p,
                    &label,
                    credit.checked_add(fresh).unwrap(),
                    result,
                    train,
                    &mut stats,
                )
                .unwrap();
        } else {
            assert_eq!((credit, fresh), (0, 0));
            assert!(student.forced(&p));
        }
        let seq: Vec<[u8; 16]> = serde_json::from_value(r[1].clone()).unwrap();
        assert!(!seq.is_empty());
        for b in seq {
            assert_eq!(p.decision_owner(), seat);
            p.apply(&Move::from_bytes(b).unwrap()).unwrap();
            count += 1;
        }
    }
    assert_eq!(g["moves"], count);
    assert_eq!(g["end"], json!(p.key()));
    assert!(p.outcome(Player::First).is_some());
    let Stage::Play(end) = p.stage() else {
        panic!()
    };
    assert_eq!(vp, end.scores().unwrap().map(|s| s.total_vp));
    assert!(stats.roots > 0 && stats.kl.is_finite() && stats.mse.is_finite());
    json!([seed, stats.roots, stats.kl, stats.mse, stats.agree])
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert!((6..=7).contains(&args.len()));
    let parent = if args[1] == "-" {
        assert_eq!(args[2], "-");
        None
    } else {
        let m = Policy::load(Path::new(&args[1])).unwrap();
        assert_eq!(hex(m.1), args[2]);
        Some(m)
    };
    assert!(args[5].len() == 64 && args[5].is_ascii());
    let run = std::array::from_fn(|i| u8::from_str_radix(&args[5][2 * i..2 * i + 2], 16).unwrap());
    let fraction = args.get(6).map_or(0., |arg| arg.parse().unwrap());
    let mut student =
        SearchStudent::new(parent, args[3].parse().unwrap(), args[4].parse().unwrap())
            .unwrap()
            .with_search_fraction(fraction)
            .unwrap();
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let (kind, path) = line.split_once(' ').unwrap();
        if kind == "save" {
            println!("{}", hex(student.save(Path::new(path), run).unwrap()));
        } else {
            assert!(matches!(kind, "fit" | "val"));
            let rows = BufReader::new(File::open(path).unwrap())
                .lines()
                .map(|line| {
                    game(
                        &mut student,
                        serde_json::from_str(&line.unwrap()).unwrap(),
                        kind == "fit",
                    )
                })
                .collect::<Vec<_>>();
            assert!(!rows.is_empty());
            if kind == "fit" {
                student.update().unwrap();
            }
            println!("{}", json!(rows));
        }
    }
}
