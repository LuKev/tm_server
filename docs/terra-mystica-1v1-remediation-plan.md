# 1v1 engine roadmap

The [Rust engine](terra-mystica-rust-migration.md) is the active offline runner.
The [rules contract](tm-rules-contract.md) limits it to the assigned-faction
base game. The former Go/PyTorch runs are historical; their checkpoints cannot
seed Rust runs. See [the archive index](terra-mystica-experiment-history.md).

1. **Protect correctness.** Keep native rule tests, cross-engine replay and
   numerical parity, bounded exact search, and TLA+ checks green. Unknown
   cutoffs and failed games are not draws. Reverify checkpoints and replay
   before reuse.
2. **Separate model and search.** [128-simulation search](terra-mystica-native-alphazero-teacher-transfer.md)
   beat raw policy on two frozen CNNs, but the [learning-rate screen](terra-mystica-learning-rate.md)
   did not establish transfer. Do not interpret the old [mixed-model arenas](terra-mystica-continual-strength.md)
   as matches between independent agents. Bind one evaluator per tree.
3. **Measure self-play gains.** [Direct policy learning](terra-mystica-self-play.md)
   is now the active experiment. Compare successive versions at a common
   search budget, on fresh seat-swapped setups across training seeds.
   Use losses as diagnostics, not gates. Keep the final suite separate.
4. **Scale after strength.** Profile complete training cycles; compare
   larger models or deeper self-play at equal training compute and common
   evaluation budgets. Keep a larger model only if it buys strength per
   compute, not just lower loss or higher throughput.

Keep the [AlphaZero](../paper.pdf) visit-target CNN as a separate baseline.
Both approaches learn only from iterative self-play. No exam games, expert
moves, exact-solver labels, curated starts or hand-scored move preferences.
