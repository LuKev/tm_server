# Rust migration for the 1v1 Terra Mystica engine

The supported engine is the offline, assigned-faction, base-map 1v1 AlphaZero
engine. `//:run_az_cycles` now runs Rust end to end: rules, encoding, hex-CNN,
search, self-play, replay, training, checkpoint recovery, evaluation and exact
diagnostics. It does not depend on Go or Python. The legacy Go/PyTorch runner
is retained under `//:legacy_run_az_cycles` to reproduce historical experiments
and to act as a differential reference. The Go web server and UI are outside
this cutover.

The original source for the learning algorithm is the December 2017 preprint
[*Mastering Chess and Shogi by Self-Play with a General Reinforcement Learning
Algorithm*](../paper.pdf), arXiv:1712.01815v1. The repository copy has SHA-256
`26c43408551c22f4fdc98e47f9b4592ab2161fac1ba5df27c897f46d8b6cec7f`.
For changes to training, check the paper's AlphaZero algorithm section and
equation (1) against the implementation. Record how the change affects root
visit targets, terminal WDL labels, the joint policy and value objective,
regularization, and how the learner's weights reach self-play actors. Keep
evaluation games, exact endgame results, and diagnostic fixtures out of replay.

## Run and recover

From `server`, start a **new** directory. This is a small mechanical check,
not a strength experiment. Use the same optimized executable throughout a run.

```sh
bazel run -c opt //:run_az_cycles -- init /tmp/tm-native-smoke \
  --seed 44 --channels 8 --blocks 1 --games 2 --simulations 2 --updates 2 --batch 2
bazel run -c opt //:run_az_cycles -- run /tmp/tm-native-smoke --cycles 2
bazel run -c opt //:run_az_cycles -- verify /tmp/tm-native-smoke
bazel run -c opt //:run_az_cycles -- arena \
  /tmp/tm-native-smoke/weights-000002.native /tmp/tm-native-smoke/weights-000000.native \
  --seed 55 --pairs 2 --simulations 2
```

- `init` freezes the configuration and executable SHA-256, and writes random
  weights. Preserve a byte-identical copy of the executable separately for
  long experiments. Never resume a run with a rebuilt/different executable.
- `run --cycles N` means **through** cycle `N`, not `N` additional cycles. A
  process lock prevents two writers. After interruption, reissue the same
  command: an incomplete actor stage is regenerated, a committed replay is
  reused, and an incomplete learner stage starts from the previous committed
  weights and momentum. Files are synced and published without replacement.
  An orphaned dot-prefixed temporary file is never an input.
- `verify` replays each game under the native rules, checking owner, full legal
  action digest, sparse visits, next-state identity and naturally reached WDL.
  It verifies the SHA-256 and parent/replay chain and reports a pending replay
  separately from games already consumed by committed checkpoints.
- `arena` uses a generated development suite, holds the start and seed fixed
  within each seat-swapped pair, disables root noise, and reports per-seat
  WDL, VP, visits, and a fixed paired Hoeffding 95% interval. Policy-only,
  uniform, and zero-learned-value controls are explicit modes; search budgets
  can differ by model. It does not implement or consume the reserved Go
  confirmatory suite. `probe` compares native policy, normal search and
  zero-value search against bounded exact WDL, reporting cutoffs as unknown.
- Learners admit only this run's completed native self-play. The current
  model schema is 43 spatial planes, 288 global features and 100 features per
  legal action, with two optional spatial gathers. Neither old Go/Python
  checkpoints nor old trajectories are compatible with the native formats.
  Do not relabel or convert historical artifacts into a training seed.

## Validation evidence

- Native lockstep batched PUCT with canonical tie ranking, evaluator response
  checks, shared evaluation deduplication and optional seeded root noise.
  A differential test replays Go-generated search graphs from four Terra
  Mystica states at 0, 8 and 32 simulations. It checks action keys, visits,
  deterministic selection, priors, Q values, and root prediction. The test uses
  the Go rules to produce the test graph. Root noise has its own Rust random
  stream and is outside this deterministic parity test.
- Native bounded minimax with explicit unknown outcomes and WDL-extremum
  pruning. Tests enumerate 108 combinations of owners and terminal outcomes
  on a graph with a shared child, across seven node budgets and an unrestricted
  comparison. A second fixture covers depth limits, cycles and cancellation.
- Native terminal scoring, including permanent shipping, bridges, Dwarves,
  Fakirs, and Alchemists. A Go/Rust test compares all score components for
  both seats in three naturally completed games. The underlying game states
  come from the reference implementation.
- Native base map and faction setup through round-one income for a supplied
  bonus-card pool. Go/Rust parity covers 14 starts across all 14 factions in
  both seats. It checks the terrain, owner and complete choice set at every
  setup decision, the placed dwellings, and round-one resources, opening seat,
  cult positions, permanent shipping and coin-bearing bonus cards. Rust tests
  exercise all 168 compatible ordered faction pairs and invalid choices.
- Native seeded setup sampling selects the six distinct base scoring tiles in
  reverse round order, excluding Spades from rounds five and six, and draws
  five distinct base cards. A test checks the contract on 1,024 seeds. The
  native random stream does not reproduce the Go seed-to-draw mapping. Keep
  explicit tiles and cards with cross-engine fixtures.
- Native six-round progression with pass order, optional last-round card
  selection, card coin accrual, cult rewards and income after cult-spade
  decisions. Compare 14 pass-only traces with Go, including elevated-cult
  fixtures that force interludes and final-round card transfers.
- Native faction economy checks 10,080 building-supply scenarios for income,
  building prices, and shipping and digging steps. In 14 full-rule traces
  from ordinary starts, Rust and Go agree on semantic legal choices, decision
  owners/windows, board, wallets, rewards and final score breakdowns. The
  diagnostic driver exercises construction, shared power, faction actions,
  leech, cult priests and town claims. Targeted Rust tests cover split-spade
  rollback and both Mermaid town anchors before and after a main action.
- A separate comparison replayed 19 unmodified archived self-play games,
  1,424 decisions, covering all 14 factions in both seats. It verifies the
  original Go hashes, then compares complete projected positions and choices
  while applying each recorded move in Rust. The legacy Go validator did not
  enforce cult priest occupancy; the comparison removes its over-capacity
  choices and excludes any game that actually used one. None of the selected
  archive candidates had to be excluded. An available permanent priest slot
  remains legal even at nine without a key or when advancement is otherwise
  zero.
- Native adjacency, shipping reachability, bridge geometry and terraforming
  routes. The test checks all 12,769 ordered base-map hex pairs with a bridge
  present, six shipping values, and 4,096 terrain-route inputs. Native cult
  advancement matches Go on 6,237 cases including blocked tops, temporary
  key borrowing and exhausted power bowls.
- Native base-profile resource and power primitives, pending decision priority,
  in-memory self-play and replay verification, and the differentiable joint
  data loss. Tests cover failed payments, owner-relative labels, truncation,
  token accounting and numerical gradient checks.
- Native hex-CNN forward and backward match the PyTorch numerical reference
  on real setup inputs, in canonical and reversed action order. Tests compare
  every logit, value, gradient and parameter after each of two SGD updates,
  including momentum and weight decay, for the small and 10×128 models. The
  large model uses Accelerate CPU matrix multiplication on macOS; other
  platforms fall back to portable Rust. This is independent of the native
  feature schema: the fixture supplies the same tensors to both frameworks.
- Native smoke tests use the real CLI, starting from random weights. Each
  shape completes two cycles and four natural training games, makes four
  learner updates, reloads the committed weights, and plays paired arenas
  with normal search, zero-value search, raw policy and uniform controls.
  They also run a read-only bounded exact probe and refuse truncated games.
  An interruption test independently reproduces every replay and checkpoint
  byte after cancelling before replay publication and during the learner;
  wrong-run replay, corrupt bytes, and wrong executable hashes are rejected.
- A separate acceptance run completed two natural 10×128 self-play games at
  32 simulations per decision and then made two batch-32 optimizer updates.
  This is a mechanical budget check, not a speed or strength comparison.

## Formal verification

Bazel fetches the official TLC 1.7.3 release with a pinned SHA-256. Run the
following from `server` using a Java 17 installation. On macOS, set `JAVA_HOME`
if the system Java launcher does not resolve a JDK.

```sh
bazel test -c opt //rust_engine:engine_test //rust_engine:formal_test \
  //:az_loop_smoke_test //rust_engine:main_model_smoke_test \
  //rust_engine:main_budget_acceptance_test \
  //cmd/az_probe:az_probe_test //internal/az:rust_network_parity_test \
  --test_output=errors
```

TLC found no violations in the following bounded models:

| Model | Distinct states | Checked |
| --- | ---: | --- |
| Search | 7,141 | Owner-relative backup, visit counts, sound WDL extremum pruning with unknown children |
| Power | 454 | Nonnegative bowls and conservation including sacrificed tokens |
| Replay | 242 | Publication only after natural completion, with owner-relative labels |
| Cult | 28,400 | Exclusive cult tops, nonnegative available-key balances, and conservation across borrowing and town claims |
| Setup | 26,819 | Home-terrain choice, unique dwellings and bonus cards, and correct handoff counts with standard, Nomads and Chaos dwelling orders |
| Rounds | 1,984 | Unique bonus-card ownership, pass order, and income only after cult-spade obligations |
| Construction | 67 | Atomic split-spade changes, reaction before rewards and handoff |
| Checkpoint | 23 | Three cycles with retry/stop, replay before learner, prior weights own next replay |
| Cult slots | 9,195 | Shared 2-/3-step capacity and priest conservation even at zero advancement on one track |

The deliberately broken construction model must produce an ordering
counterexample. TLC failure alone is not accepted by the negative test.

These are checks of finite specifications. Rust tests and differential tests
exercise the implementation; there is no full-engine refinement proof.

The optional archive check reads, but does not change, these historical files:

```sh
archive="$PWD/../artifacts/az/r5-budget-comparison-20261014"
bazel test -c opt //cmd/az_probe:az_probe_test --test_strategy=standalone \
  --test_arg=-test.run=TestRustArchivedSelfPlay --test_arg=-test.v \
  --test_env=TM_RUST_ARCHIVE_DIRS="$archive/seed-44-arm-A/replay/cycle-1:$archive/seed-55-arm-A/replay/cycle-1"
```

## What this does not establish

The checks establish the offline cutover, not exhaustive rulebook conformance
or improving playing strength. The Mac backend used here is CPU, not Metal/MPS
GPU training. No production checkpoint has been adopted and the reserved
confirmatory suite is untouched. Measure end-to-end throughput at the real
32-simulation budget before deciding which part to accelerate; compare actual
paired strength only after the native learning diagnostics pass.

The follow-up [teacher and transfer experiment](terra-mystica-native-alphazero-teacher-transfer.md)
records the first replicated same-checkpoint search advantage and separates it
from the learner's ability to produce a stronger checkpoint.
