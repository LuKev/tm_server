//! Replay self-play branches to fixed-width, owner-relative little-endian rows.
//! Only the final position inputs go to the student. Headers are targets and audit data.
use engine::{
    native::{
        competitive_start,
        position_value::{inputs, Evaluator, WIDTH},
        reinforce::{Policy, ValueTower},
    },
    position::{Move, NativePosition, Stage},
    random::Random,
    Player, Position,
};
use serde_json::Value;
use std::{
    io::{self, BufRead, Write},
    path::Path,
};

fn apply(p: &mut NativePosition, seq: &Value) {
    let who = p.decision_owner();
    let moves: Vec<[u8; 16]> = serde_json::from_value(seq.clone()).unwrap();
    assert!(!moves.is_empty());
    for bytes in moves {
        assert_eq!(p.decision_owner(), who);
        let mv = Move::from_bytes(bytes).unwrap();
        assert!(p.legal_actions().contains(&mv));
        p.apply(&mv).unwrap();
    }
}

fn verify_end(p: &NativePosition, r: &Value) {
    let Stage::Play(g) = p.stage() else { panic!() };
    let vp = g.scores().unwrap().map(|s| s.total_vp);
    assert_eq!(r["end"], serde_json::json!(p.key()));
    assert_eq!(r["vp"], serde_json::json!(vp));
}

struct Trace<'a> {
    policy: &'a Policy,
    out: &'a mut dyn Write,
    rng: Random,
    extra: bool,
    draw: u64,
}
impl Trace<'_> {
    fn row(
        &mut self,
        p: &NativePosition,
        res: &Value,
        root: Player,
        phase: usize,
        branch: usize,
        teacher: Option<&Value>,
    ) {
        let who = p.decision_owner();
        let vp = res["vp"].as_array().unwrap();
        let gap = vp[who.index()].as_i64().unwrap() - vp[who.other().index()].as_i64().unwrap();
        let terminal = p.outcome(who);
        let raw = self.policy.position_value(p, who).unwrap();
        let mut q = raw;
        let mut visits = 0.;
        if let Some(b) = teacher {
            assert_eq!(b["key"], serde_json::json!(p.key()));
            assert_eq!(b["owner"], who.index());
            visits = b["visits"].as_u64().unwrap() as f32;
            if let Some(wdl) = terminal {
                assert_eq!(b["terminal"], wdl as i8);
                assert_eq!(gap.signum(), i64::from(wdl as i8));
            } else {
                assert_eq!(b["x"][0], raw.to_bits());
                q = f32::from_bits(u32::try_from(b["q"].as_u64().unwrap()).unwrap());
            }
        }
        assert!(q.abs() <= 1. && raw.abs() <= 1.);
        let x = if terminal.is_some() {
            vec![0.; WIDTH]
        } else {
            inputs(p).unwrap()
        };
        assert_eq!(x.len(), WIDTH);
        self.out.write_all(&self.draw.to_le_bytes()).unwrap();
        self.out.write_all(&p.key()).unwrap();
        for number in [
            phase as f32,
            branch as f32,
            root.index() as f32,
            who.index() as f32,
            f32::from(terminal.is_some()),
            visits,
            raw,
            q,
            gap as f32,
        ]
        .into_iter()
        .chain(x)
        {
            self.out.write_all(&number.to_le_bytes()).unwrap();
        }
    }
    fn sample(&mut self, p: &NativePosition, r: &Value) {
        if self.extra && self.rng.index(4) == 0 && p.outcome(Player::First).is_none() {
            let phase = match p.stage() {
                Stage::Setup(_) => 0,
                Stage::Play(g) => g.rounds().round() as usize,
            };
            self.row(p, r, p.decision_owner(), phase, 2, None);
        }
    }
    fn replay(&mut self, g: &Value) {
        let mut p = competitive_start(self.draw).unwrap();
        let mut sites = g["sites"].as_array().unwrap().iter().peekable();
        for (ply, seq) in g["trace"].as_array().unwrap().iter().enumerate() {
            self.sample(&p, &g["result"]);
            if sites.peek().is_some_and(|s| s["ply"] == ply) {
                let s = sites.next().unwrap();
                let root = p.decision_owner();
                assert_eq!(s["owner"], root.index());
                assert_eq!(s["key"], serde_json::json!(p.key()));
                let phase = s["round"].as_u64().unwrap() as usize;
                let rows = s["rows"].as_array().unwrap();
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0]["moves"], *seq);
                for (j, b) in rows.iter().enumerate() {
                    let mut child = p.clone();
                    apply(&mut child, &b["moves"]);
                    let line = if j == 0 { g } else { &b["line"] };
                    self.row(&child, &line["result"], root, phase, j, Some(b));
                    if j == 1 {
                        for ms in line["trace"].as_array().unwrap() {
                            apply(&mut child, ms);
                            self.sample(&child, &line["result"]);
                        }
                        verify_end(&child, &line["result"]);
                    }
                }
            }
            apply(&mut p, seq);
        }
        assert!(sites.next().is_none());
        verify_end(&p, &g["result"]);
    }
}

fn score(args: &[String]) {
    let model = (args[1] == "predict")
        .then(|| Evaluator::decode(&std::fs::read(&args[2]).unwrap()).unwrap());
    let towers: Vec<_> = if model.is_none() {
        assert_eq!(args.len(), 4);
        args[2..]
            .iter()
            .map(|p| {
                let buf = std::fs::read(p).unwrap();
                assert_eq!(buf.len(), 4 * ValueTower::LEN);
                ValueTower::new(
                    buf.chunks_exact(4)
                        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
                        .collect(),
                )
                .unwrap()
            })
            .collect()
    } else {
        vec![]
    };
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let g: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let mut p = competitive_start(g["seed"].as_u64().unwrap()).unwrap();
        let mut next = 0;
        for site in g["sites"].as_array().unwrap() {
            let ply = site["ply"].as_u64().unwrap() as usize;
            for seq in &g["trace"].as_array().unwrap()[next..ply] {
                apply(&mut p, seq);
            }
            next = ply;
            assert_eq!(site["key"], serde_json::json!(p.key()));
            for row in site["rows"].as_array().unwrap() {
                let mut child = p.clone();
                apply(&mut child, &row["moves"]);
                let key = child.key();
                assert_eq!(row["key"], serde_json::json!(key));
                let y = if let Some(net) = &model {
                    net.evaluate(&child).unwrap()
                } else if child.outcome(Player::First).is_some() {
                    [0.; 2]
                } else {
                    [
                        towers[0].logit(&child).unwrap(),
                        towers[1].logit(&child).unwrap(),
                    ]
                };
                out.write_all(&key).unwrap();
                for v in y {
                    out.write_all(&v.to_le_bytes()).unwrap();
                }
            }
        }
    }
    out.flush().unwrap();
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if matches!(args[1].as_str(), "predict" | "logits") {
        return score(&args);
    }
    let policy = Policy::load_pinned(Path::new(&args[1]), &args[2]).unwrap();
    if args[3] == "tower" {
        let tower = policy.value_tower().unwrap();
        let mut out = io::BufWriter::new(io::stdout().lock());
        for v in tower.parameters() {
            out.write_all(&v.to_le_bytes()).unwrap();
        }
        out.flush().unwrap();
        return;
    }
    assert!(matches!(args[3].as_str(), "fit" | "pairs"));
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let g: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let draw = g["seed"].as_u64().unwrap();
        Trace {
            policy: &policy,
            out: &mut out,
            draw,
            rng: Random(draw ^ 0x7265706c6179),
            extra: args[3] == "fit",
        }
        .replay(&g);
    }
    out.flush().unwrap();
}
