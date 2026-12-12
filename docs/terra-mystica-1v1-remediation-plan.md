# 1v1 engine roadmap

The [Rust engine](terra-mystica-rust-migration.md) is the active offline runner.
The [rules contract](tm-rules-contract.md) limits it to the assigned-faction
base game. The former Go/PyTorch runs are historical; their checkpoints cannot
seed Rust runs. See [the archive index](terra-mystica-experiment-history.md).

1. **Protect correctness.** Keep native rule tests, cross-engine replay and
   numerical parity, bounded exact search, and TLA+ checks green. Unknown
   cutoffs and failed games are not draws. Reverify checkpoints and replay
   before reuse.
2. **Confirm a usable teacher.** Both existing Rust lineages improved when
   playing 128-simulation PUCT versus their raw policy. This demonstrates
   teacher strength in those starts, not learning.
3. **Fit the teacher.** The [frozen-replay result](terra-mystica-native-alphazero-teacher-transfer.md)
   failed at 0.0001 with one and four expected exposures. Compare learning
   rates at one exposure, same model and self-play, splits by whole game.
   The [six-rate screen](terra-mystica-learning-rate.md) also failed:
   a larger step alone barely moved policy KL and high rates damaged value.
   Plot KL and value error to help diagnose the learner, without using a
   fixed loss cutoff to decide whether to measure strength.
4. **Prove strength.** The [continual checkpoint experiment](terra-mystica-continual-strength.md)
   finished 1,024 seat-swapped arena games at identical search budgets. The
   learning gain did not replicate; one candidate regressed despite lower
   value MSE. Isolate policy versus value effects on the frozen regressions
   before spending on another large run.
   Keep a separate final confirmation suite; evaluation measures progress,
   it does not gate the checkpoints used for self-play.
5. **Scale after strength.** Profile complete training cycles; compare
   larger models or deeper self-play at equal training compute and common
   evaluation budgets. Keep a larger model only if it buys strength per
   compute, not just lower loss or higher throughput.

Keep [AlphaZero](../paper.pdf)'s policy targets (root visits), value targets
(natural WDL), and joint loss. No exam games, expert moves, exact-solver labels,
curated starts, or reward shaping in replay.
