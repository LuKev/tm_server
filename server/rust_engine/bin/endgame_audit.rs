//! Offline round-six experiment. Never used to select live moves or train a model.
use engine::{
    exact::{self, Limits},
    game::{Action::Economic, EconomicAction::*},
    native::reinforce::Policy,
    position::{Move, NativePosition, Stage},
    random::Random,
    rounds::{SetupDraw, SetupProfile},
    setup::Faction,
    Player, Position,
};
use serde_json::{json, Value};
use std::{collections::HashMap, path::Path, time::Instant};

const INF: i64 = i64::MAX;
const DEPTH: usize = 128;

trait Ending: Position {
    fn identity(&self) -> Vec<u8>;
    fn margin(&self) -> Option<i64>;
    fn ordered(&self) -> Vec<Self::Action> {
        self.legal_actions()
    }
}

impl Ending for NativePosition {
    fn ordered(&self) -> Vec<Move> {
        // Try shorter lines first. Do not remove any conversions.
        let mut actions = self.legal_actions();
        actions.sort_by_key(|m| match m {
            Move::Play(Economic(FinishTurn | Pass(_))) => 0,
            Move::Play(Economic(Convert(..) | Burn(_))) => 2,
            _ => 1,
        });
        actions
    }
    fn identity(&self) -> Vec<u8> {
        self.canonical_state()
    }
    fn margin(&self) -> Option<i64> {
        let Stage::Play(g) = self.stage() else {
            return None;
        };
        g.scores().map(|s| s[0].total_vp - s[1].total_vp)
    }
}

// Values always belong to seat one. A response, a payment or a bonus
// action need not change the decision owner.
struct Solver {
    limit: usize,
    nodes: usize,
    hits: usize,
    exact: HashMap<Vec<u8>, i64>,
}

impl Solver {
    fn new(limit: usize) -> Self {
        Self {
            limit,
            nodes: 0,
            hits: 0,
            exact: HashMap::new(),
        }
    }

    fn visit<P: Ending>(
        &mut self,
        p: &P,
        depth: usize,
        mut alpha: i64,
        mut beta: i64,
    ) -> Result<Option<i64>, String> {
        if self.nodes >= self.limit {
            return Ok(None);
        }
        self.nodes += 1;
        if let Some(score) = p.margin() {
            return Ok(Some(score));
        }
        if depth >= DEPTH {
            return Ok(None);
        }
        let key = p.identity();
        if let Some(&v) = self.exact.get(&key) {
            self.hits += 1;
            return Ok(Some(v));
        }
        let window = alpha..beta;
        let max = p.decision_owner() == Player::First;
        let mut best = if max { -INF } else { INF };
        let moves = p.ordered();
        if moves.is_empty() {
            return Err("nonterminal without actions".into());
        }
        for mv in moves {
            let mut child = p.clone();
            child.apply(&mv)?;
            let Some(v) = self.visit(&child, depth + 1, alpha, beta)? else {
                return Ok(None);
            };
            if max {
                best = best.max(v);
                alpha = alpha.max(best);
            } else {
                best = best.min(v);
                beta = beta.min(best);
            }
            if alpha >= beta {
                break;
            }
        }
        // Only an interior result is exact; a fail-high or fail-low is a bound.
        if window.start < best && best < window.end {
            self.exact.insert(key, best);
        }
        Ok(Some(best))
    }

    fn line(&mut self, p: &NativePosition, moves: &[Move]) -> Result<Option<i64>, String> {
        let mut child = p.clone();
        for m in moves {
            if child.decision_owner() != p.decision_owner() || !child.legal_actions().contains(m) {
                return Err(format!("invalid payment plan: {moves:?}"));
            }
            child.apply(m)?;
        }
        let sign = if p.decision_owner() == Player::First {
            1
        } else {
            -1
        };
        Ok(self
            .visit(&child, moves.len(), -INF, INF)?
            .map(|x| sign * x))
    }
}

fn label(ms: &[Move]) -> String {
    ms.iter()
        .flat_map(|m| m.bytes())
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn audit(
    policy: &Policy,
    p: &NativePosition,
    seed: u64,
    limit: usize,
    validate: bool,
) -> Result<Value, String> {
    let t = Instant::now();
    let (choice, plans) = policy.inspect_plans(p, 256, seed)?;
    let baseline_us = t.elapsed().as_micros() as u64;
    assert_eq!(choice, policy.choose_plan(p, 256, seed, &|| false)?);
    assert_eq!(plans.iter().map(|(_, visits, _)| visits).sum::<u32>(), 256);
    let index = plans.iter().position(|(ms, _, _)| *ms == choice).unwrap();
    let start = Instant::now();
    let mut values = Vec::new();
    for (ms, _, _) in &plans {
        let mut after = p.clone();
        for m in ms {
            after.apply(m)?;
        }
        let value = policy.position_value(&after, p.decision_owner())?;
        assert!((-1.0..=1.0).contains(&value));
        values.push(value);
    }
    let value_us = start.elapsed().as_micros() as u64;
    let mut legal = p.legal_actions();
    legal.sort_by_key(|m| m.bytes());
    let mut solver = Solver::new(limit);
    let timer = Instant::now();
    let mut native = Vec::new();
    for mv in &legal {
        let Some(score) = solver.line(p, &[*mv])? else {
            break;
        };
        native.push(score);
    }
    let mut bundled = Vec::new();
    if native.len() == legal.len() {
        for (ms, _, _) in &plans {
            let value = if ms.len() == 1 {
                Some(native[legal.iter().position(|m| *m == ms[0]).unwrap()])
            } else {
                solver.line(p, ms)?
            };
            let Some(v) = value else { break };
            bundled.push(v);
        }
    }
    let solved = native.len() == legal.len() && bundled.len() == plans.len();
    let mut out = json!({"key":label_key(p),"owner":p.decision_owner().index(),"legal":legal.len(),
        "plans":plans.len(),"nodes":solver.nodes,"cache_hits":solver.hits,"solved":solved,
        "search_us":baseline_us,"solve_us":timer.elapsed().as_micros() as u64,
        "value_us":value_us,"choice":label(&choice),"choice_text":format!("{choice:?}")});
    if !solved {
        return Ok(out);
    }
    let best = *native.iter().max().unwrap();
    let offered = *bundled.iter().max().unwrap();
    let picked = bundled[index];
    assert!(best >= offered && offered >= picked);
    if validate {
        let check = exact::solve(
            p,
            Limits {
                nodes: limit * 2,
                depth: DEPTH,
            },
            &|| false,
        )?;
        for (m, v) in check.actions {
            let score = native[legal.iter().position(|x| *x == m).unwrap()];
            if let Some(outcome) = v {
                assert_eq!(outcome as i64, score.signum())
            }
        }
        let mut brute_budget = limit * 2;
        let mut verified = 0;
        for (&mv, &score) in legal.iter().zip(&native) {
            let mut child = p.clone();
            child.apply(&mv)?;
            let Some(v) = brute(&child, &mut brute_budget, 1)? else {
                break;
            };
            assert_eq!(
                score,
                if p.decision_owner() == Player::First {
                    v
                } else {
                    -v
                }
            );
            verified += 1;
        }
        out["brute_checked"] = json!(verified == legal.len());
    }
    out["best"] = json!(best);
    out["worst"] = json!(native.iter().min().unwrap());
    out["offered"] = json!(offered);
    out["picked"] = json!(picked);
    out["native"] = json!(legal
        .iter()
        .zip(native)
        .map(|(&m, v)| (label(&[m]), v))
        .collect::<Vec<_>>());
    out["bundled"] = json!(plans
        .iter()
        .zip(bundled)
        .zip(values)
        .map(|(((ms, n, prior), v), value)| (label(ms), *n, v, *prior, value))
        .collect::<Vec<_>>());
    Ok(out)
}

fn label_key(p: &NativePosition) -> String {
    p.key().iter().map(|b| format!("{b:02x}")).collect()
}

// No pruning, transposition table or shared state with Solver.
fn brute<P: Ending>(p: &P, left: &mut usize, depth: usize) -> Result<Option<i64>, String> {
    if *left == 0 || depth > DEPTH {
        return Ok(None);
    }
    *left -= 1;
    if let Some(v) = p.margin() {
        return Ok(Some(v));
    }
    let mut scores = Vec::new();
    for m in p.legal_actions() {
        let mut q = p.clone();
        q.apply(&m)?;
        let Some(v) = brute(&q, left, depth + 1)? else {
            return Ok(None);
        };
        scores.push(v);
    }
    Ok(if p.decision_owner() == Player::First {
        scores.into_iter().max()
    } else {
        scores.into_iter().min()
    })
}

fn game(
    policy: &Policy,
    seed: u64,
    limit: usize,
    validate: bool,
    parent: Option<&Value>,
) -> Result<Value, String> {
    let mut rng = Random(seed);
    let a = Faction::ALL[rng.index(Faction::ALL.len())];
    let opponents: Vec<_> = Faction::ALL
        .into_iter()
        .filter(|f| f.home() != a.home())
        .collect();
    let b = opponents[rng.index(opponents.len())];
    let draw = SetupDraw::sample_for(rng.next_u64(), SetupProfile::Competitive);
    let mut p = NativePosition::new([a, b], draw)?;
    let mut candidates = Vec::new();
    let mut trace = Vec::new();
    let mut replay = p.clone();
    for _ in 0..1024 {
        if p.outcome(Player::First).is_some() {
            break;
        }
        let tie = rng.next_u64();
        let moves = if matches!(p.stage(),Stage::Play(g) if g.rounds().round()==6) {
            let (ms, plans) = policy.inspect_plans(&p, 32, tie)?;
            if plans.len() > 1 {
                candidates.push((p.clone(), tie, trace.len()))
            }
            ms
        } else {
            policy.choose_plan(&p, 32, tie, &|| false)?
        };
        let owner = p.decision_owner();
        for m in moves {
            assert_eq!(owner, p.decision_owner());
            p.apply(&m)?;
            trace.push(m);
        }
    }
    let result = p.margin().ok_or("incomplete game")?;
    let mut roots = Vec::new();
    for offset in [1, 2, 3, 5, 8] {
        if offset > candidates.len() {
            continue;
        }
        let (root, tie, ply) = &candidates[candidates.len() - offset];
        if let Some(base) = parent {
            let previous = &base["roots"][roots.len()];
            assert_eq!(previous["offset"], offset);
            assert_eq!(previous["key"], label_key(root));
            assert_eq!(previous["ply"], *ply);
            if previous["solved"].as_bool().unwrap() {
                roots.push(previous.clone());
                continue;
            }
        }
        let mut row = audit(policy, root, *tie, limit, validate)?;
        row["offset"] = json!(offset);
        row["ply"] = json!(ply);
        roots.push(row);
    }
    for (i, m) in trace.iter().enumerate() {
        for row in &roots {
            if row["ply"] == i {
                assert_eq!(row["key"], label_key(&replay))
            }
        }
        assert!(replay.legal_actions().contains(m));
        replay.apply(m)?;
    }
    assert_eq!(p.canonical_state(), replay.canonical_state());
    Ok(
        json!({"seed":seed,"factions":[format!("{a:?}"),format!("{b:?}")],"terminal":label_key(&p),
        "margin":result,"trace":label(&trace),"candidates":candidates.len(),"roots":roots}),
    )
}

// Replay one archived root, then recover an optimal unrestricted line.
fn explain(game: &Value, ply: usize) -> Result<(), String> {
    let row = game["roots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["ply"] == ply && r["solved"] == true)
        .ok_or("no solved root")?;
    let mut p = engine::native::competitive_start(game["seed"].as_u64().unwrap())?;
    let trace = game["trace"].as_str().unwrap();
    for n in 0..ply {
        let bytes = std::array::from_fn(|j| {
            let at = 32 * n + 2 * j;
            u8::from_str_radix(&trace[at..at + 2], 16).unwrap()
        });
        let m = Move::from_bytes(bytes).ok_or("bad action")?;
        assert!(p.legal_actions().contains(&m));
        p.apply(&m)?;
    }
    assert_eq!(label_key(&p), row["key"]);
    let seat = p.decision_owner();
    let target = row["best"].as_i64().unwrap();
    let mut solver = Solver::new(1_000_000);
    let mut left = 1_000_000;
    let sign = if seat == Player::First { 1 } else { -1 };
    let check = brute(&p, &mut left, 0)?.map(|x| x * sign);
    if let Some(v) = check {
        assert_eq!(v, target);
    }
    println!(
        "seed {} ply {ply} best {target} offered {} brute {check:?}",
        game["seed"], row["offered"]
    );
    for _ in 0..=DEPTH {
        if let Some(v) = p.margin() {
            assert_eq!(v * sign, target);
            return Ok(());
        }
        let who = p.decision_owner();
        let mut best = None;
        for m in p.ordered() {
            let v = solver.line(&p, &[m])?.ok_or("proof budget exhausted")?;
            if best.is_none_or(|(_, old)| v > old) {
                best = Some((m, v));
            }
        }
        let (m, v) = best.ok_or("no legal move")?;
        assert_eq!(v, if who == seat { target } else { -target });
        let Stage::Play(g) = p.stage() else { panic!() };
        println!(
            "{:?} {:?} {:?} -> {m:?}",
            g.faction(who),
            g.wallet(who),
            g.cult_positions(who)
        );
        p.apply(&m)?;
    }
    Err("line too long".into())
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 3 && args[1] == "explain" {
        let game: Value =
            serde_json::from_reader(std::io::stdin().lock()).map_err(|e| e.to_string())?;
        return explain(&game, args[2].parse().map_err(|_| "bad ply")?);
    }
    if !(7..=8).contains(&args.len()) {
        return Err(
            "usage: endgame_audit MODEL FRAME START COUNT NODE_LIMIT verify|measure [BASE_JSONL]"
                .into(),
        );
    }
    let frame = args[2].as_str();
    let policy = Policy::load_pinned(Path::new(&args[1]), frame)?;
    let start: u64 = args[3].parse().map_err(|_| "bad seed")?;
    let count: u64 = args[4].parse().map_err(|_| "bad count")?;
    let cap: usize = args[5].parse().map_err(|_| "bad limit")?;
    if count == 0 || start.checked_add(count).is_none() || !(1..=1000000).contains(&cap) {
        return Err("invalid budget".into());
    }
    let verify = match args[6].as_str() {
        "verify" => true,
        "measure" => false,
        _ => return Err("bad mode".into()),
    };
    let mut parents = Vec::new();
    if let Some(path) = args.get(7) {
        for line in std::fs::read_to_string(path)
            .map_err(|e| e.to_string())?
            .lines()
        {
            parents.push(serde_json::from_str::<Value>(line).map_err(|e| e.to_string())?);
        }
        assert_eq!(parents.len() as u64, count);
    }
    for seed in start..start + count {
        let parent = parents.get((seed - start) as usize);
        let mut row = game(&policy, seed, cap, verify, parent)?;
        row["frame"] = json!(frame);
        row["limit"] = json!(cap);
        if let Some(base) = parent {
            for field in [
                "frame",
                "seed",
                "trace",
                "terminal",
                "margin",
                "candidates",
                "factions",
            ] {
                assert_eq!(base[field], row[field]);
            }
        }
        println!("{row}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    // A small transposing game. Consecutive layers can belong to one seat.
    #[derive(Clone)]
    struct Tree {
        layer: u8,
        index: u8,
        seats: u8,
    }
    impl Position for Tree {
        type Action = u8;
        fn decision_owner(&self) -> Player {
            Player::ALL[((self.seats >> self.layer) & 1) as usize]
        }
        fn key(&self) -> [u8; 16] {
            [0; 16]
        } // Never trust a short key for a proof.
        fn action_key(a: &u8) -> Vec<u8> {
            vec![*a]
        }
        fn legal_actions(&self) -> Vec<u8> {
            if self.layer == 5 {
                vec![]
            } else {
                vec![0, 1, 2]
            }
        }
        fn apply(&mut self, m: &u8) -> Result<(), String> {
            self.layer += 1;
            self.index = (self.index * 3 + m) % 11;
            Ok(())
        }
        fn outcome(&self, _: Player) -> Option<engine::Outcome> {
            unreachable!()
        }
    }
    impl Ending for Tree {
        fn identity(&self) -> Vec<u8> {
            vec![self.layer, self.index, self.seats]
        }
        fn margin(&self) -> Option<i64> {
            (self.layer == 5).then_some(i64::from(self.index) - 5)
        }
    }
    #[test]
    fn all_turn_patterns_agree_with_unpruned_minimax() {
        for seats in 0..32 {
            let root = Tree {
                seats,
                layer: 0,
                index: 0,
            };
            let mut solver = Solver::new(3000);
            let _ = solver.visit(&root, 0, -1, 1).unwrap();
            for i in 0..11 {
                let p = Tree { index: i, ..root };
                let mut budget = 1000;
                let answer = brute(&p, &mut budget, 0).unwrap().unwrap();
                assert_eq!(solver.visit(&p, 0, -INF, INF).unwrap(), Some(answer));
            }
            assert!(solver.hits > 0);
        }
    }
    #[test]
    fn incomplete_lines_are_not_draws_or_cached_proofs() {
        let p = Tree {
            seats: 6,
            layer: 0,
            index: 0,
        };
        let mut s = Solver::new(2);
        assert_eq!(s.visit(&p, 0, -INF, INF).unwrap(), None);
        assert_eq!(s.nodes, 2);
        assert!(s.exact.is_empty());
        s.limit = 3000;
        assert_eq!(s.visit(&p, DEPTH, -INF, INF).unwrap(), None);
        assert_eq!(
            s.visit(&p, 0, -INF, INF).unwrap(),
            brute(&p, &mut 1000, 0).unwrap()
        );
    }
}
