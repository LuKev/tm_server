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
   replicated gains twice on fresh linear seeds. The inventory actor
   improved from 2,048 to 4,096 updates on both development seeds with
   and without search. Use the 4,096 actors as comparison opponents.
   Use losses as diagnostics, not gates. Keep the final suite separate.
4. **Scale after strength.** Profile complete training cycles; compare
   larger models or deeper self-play at equal training compute and common
   evaluation budgets. Keep a larger model only if it buys strength per
   compute, not just lower loss or higher throughput.

Next isolate model capacity from training length. At a matched CPU
budget compare continued inventory training against a small nonlinear
actor trained from scratch with the same terminal-WDL objective. Measure
both against the frozen inventory actors and each other at 0 and 32
visits. Fix the training seeds, resource accounting, paired starts and
uncertainty calculation before running. This is a proposal, not a job.

Keep the [AlphaZero](../paper.pdf) visit-target CNN as a separate baseline.
Both approaches learn only from iterative self-play. No exam games, expert
moves, exact-solver labels, curated starts or hand-scored move preferences.
