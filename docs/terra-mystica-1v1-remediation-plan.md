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
   Isolate the joint policy/value update before another full training run.
4. **Prove strength.** Test the selected child versus its own parent at
   identical search budgets on unseen seat-swapped starts. Report both
   lineages and paired uncertainty separately. Then test multiple cycles of
   continual pure self-play and replicate on fresh runs. Keep a separate
   final confirmation suite; evaluation selects experiments, not each
   self-play checkpoint.
5. **Scale after strength.** Profile complete training cycles; compare
   larger models or deeper self-play at equal training compute and common
   evaluation budgets. Keep a larger model only if it buys strength per
   compute, not just lower loss or higher throughput.

Keep [AlphaZero](../paper.pdf)'s policy targets (root visits), value targets
(natural WDL), and joint loss. No exam games, expert moves, exact-solver labels,
curated starts, or reward shaping in replay.
