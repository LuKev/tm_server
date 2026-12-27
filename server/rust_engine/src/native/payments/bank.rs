//! Play only, not training. A locked move can still have incomplete visit targets.
use super::*;
use crate::search::retained::{Carry, Mode, Tree};

/// One fixed policy and one seat for a single game. Each nonforced choice
/// earns one deposit and can spend up to two deposits, without borrowing.
pub struct BankedPlayer<'a> {
    policy: &'a Policy,
    seat: Player,
    tree: Tree<SearchPosition<'static>>,
    deposit: u32,
    balance: u64,
}

pub struct BankedDecision {
    pub moves: Vec<Move>,
    pub inherited: u32,
    pub fresh: u32,
    pub forced: bool,
}

fn stable(plan: &Plan) -> bool {
    // A burn before finishing depends on replies, not just the root winner.
    plan.burn == 0 || plan.action != Move::Play(Economic(FinishTurn))
}

impl<'a> BankedPlayer<'a> {
    pub fn new(policy: &'a Policy, seat: Player, deposit: u32) -> Result<Self, String> {
        if !(1..=4096).contains(&deposit) {
            return Err("invalid simulation deposit".into());
        }
        Ok(Self {
            policy,
            seat,
            tree: Tree::default(),
            deposit,
            balance: 0,
        })
    }

    /// Evict search nodes from an idle game without losing its earned budget.
    pub fn clear_tree(&mut self) {
        self.tree = Tree::default();
    }

    /// Call exactly once per played decision, with its own tie-breaking seed.
    pub fn step(&mut self, p: &NativePosition, seed: u64) -> Result<BankedDecision, String> {
        if p.outcome(self.seat).is_some() || p.decision_owner() != self.seat {
            return Err("no decision for this seat".into());
        }
        let options = plans(p);
        if let [only] = options.as_slice() {
            return Ok(BankedDecision {
                moves: only.moves().collect(),
                inherited: 0,
                fresh: 0,
                forced: true,
            });
        }
        let limit = self.deposit + self.balance.min(u64::from(self.deposit)) as u32;
        let mut fresh = 0;
        let mut actor = Actor::new(self.policy);
        let result = search::run_search(
            &[SearchPosition(p.clone(), None, None)],
            super::super::run::config(limit, false),
            &[seed],
            &mut actor,
            &|| false,
            &|| false,
            Some(Carry {
                tree: &mut self.tree,
                mode: Mode::Play {
                    stable,
                    fresh: &mut fresh,
                },
            }),
        )?
        .pop()
        .unwrap();
        let inherited = result.choices.iter().map(|c| c.visits).sum::<u32>() - fresh;
        let moves = best_plan(p, result)?;
        self.balance += u64::from(self.deposit);
        self.balance -= u64::from(fresh);
        Ok(BankedDecision {
            moves,
            inherited,
            fresh,
            forced: false,
        })
    }
}

#[test]
fn only_burning_to_finish_requires_all_replies() {
    let mut plan = Plan::plain(Move::Play(Economic(FinishTurn)));
    assert!(stable(&plan));
    plan.burn = 1;
    assert!(!stable(&plan));
}

#[test]
fn bank_is_per_seat_and_never_borrows() {
    let policy = Policy::test_dense();
    let (mut forced, mut banked, mut extra) = (false, false, false);
    assert!(BankedPlayer::new(&policy, Player::First, 0).is_err());
    assert!(BankedPlayer::new(&policy, Player::First, 4097).is_err());
    const N: u64 = 256;
    for draw in 261264500000..261264500004 {
        let (mut p, mut rng, _) = crate::native::competitive_game(draw).unwrap();
        let mut players = [Player::First, Player::Second]
            .map(|s| BankedPlayer::new(&policy, s, N as u32).unwrap());
        let mut saved = [0u64; 2];
        while p.outcome(Player::First).is_none() {
            let owner = p.decision_owner();
            let i = owner.index();
            let seed = rng.next_u64();
            assert!(players[1 - i].step(&p, seed).is_err());
            let decision = players[i].step(&p, seed).unwrap();
            assert_eq!(decision.forced, plans(&p).len() == 1);
            if decision.forced {
                forced = true;
                assert_eq!((decision.inherited, decision.fresh), (0, 0));
            } else {
                let fresh = u64::from(decision.fresh);
                assert!(fresh <= N + saved[i].min(N));
                saved[i] += N;
                saved[i] -= fresh;
                banked |= fresh < N;
                extra |= fresh > N;
            }
            assert_eq!(players[i].balance, saved[i]);
            assert!(!decision.moves.is_empty());
            for mv in decision.moves {
                assert_eq!(p.decision_owner(), owner);
                p.apply(&mv).unwrap();
            }
        }
        assert!(players[0].step(&p, 0).is_err());
    }
    assert!(
        forced && banked && extra,
        "forced={forced} banked={banked} extra={extra}"
    );
}
