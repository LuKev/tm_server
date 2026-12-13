# Offline AI contracts

Scope is [server/rust_engine](../../server/rust_engine/), including the native CLIs and reference tests. Source paths below are relative to that directory. The two-seat rules and encoding come from [core](../../server/core/). **Assumption** marks a condition the consumer depends on. Tests cover specific executions. The TLA+ checks at the end concern bounded abstract transitions.

## Position, search and exact decisions

| ID | Boundary | Required behavior and evidence |
| --- | --- | --- |
| AI01 | `src/lib.rs`, `src/features.rs` | The core supplies exactly two players, indexed 0 and 1. Outcomes have ordered signed values loss −1, draw 0 and win +1. Changing perspective negates a value exactly when the owner changes. Both seats must finish together with complementary outcomes. The layout takes plane, global, action and board dimensions from the same encoder used for training and inference. |
| AI02 | `Position` consumed by `src/search.rs` and `src/exact.rs` | **Assumption**. A cloned position can be mutated independently. Its 16-byte key determines ownership, legality, outcomes, future transitions and features within the search. Action keys uniquely determine moves at that position. Applying a listed move must work. Key collisions and nondeterministic evaluators can invalidate caching. |
| AI03 | `search::expand`, `Expansion` | A pending node becomes either terminal with an owner-relative outcome or a decision with one finite value and nonempty edges. Only decisions have children. Terminal nodes bypass evaluation. The list is sorted by action key, duplicates and empty nonterminal lists fail. A cache key includes the position and ordered action keys. Misses share one request per key in a batch. Separate roots retain separate trees. |
| AI04 | `Evaluator::evaluate`, `native::Model` | One finite logit per action, one value in [−1, 1] per request, both in input order. The root owner selects one model and budget for its whole tree, even when the decision owner changes. Uniform emits zeros. Zero-value replaces the prediction only. Terminal rewards bypass that override. Equal-budget graph and one-simulation opponent tests check isolation. |
| AI05 | `search_batch` initialization | Positive finite exploration, either no seed overrides or one per root. Shifted softmax normalizes legal priors. Optional root noise has weight in [0, 1] and positive finite total concentration, split across alternatives. Skip zero weight or fewer than two alternatives. Unusable gamma draws fail. Perturb only root priors, never the cached logits. |
| AI06 | Selection and backup | Each trial descends once per nonterminal root, with seeded ties. A missing child appends a clone after applying its edge. Expanded links always go forward in the arena of nodes. Back up one visit per traversed edge, using the terminal outcome for that parent or the leaf value oriented to that parent. Unvisited Q is zero. On completion the sum of root visits equals simulations for each decision, including zero simulations. Root value is the original evaluation. Cancellation is cooperative at loop boundaries. |
| AI07 | `ResultAtRoot::visit_policy` | Finite, nonnegative temperature. Empty choices give an empty policy. At zero choose maximum visits, then prior, then seeded rank. At positive temperature normalize visit powers relative to the maximum. Use priors when all counts are zero. A zero-visit action receives zero mass when another has a visit and temperature is positive. **Assumption**. Choices came from search and have not been externally mutated. |
| AI08 | `exact::solve`, `Solver::visit` | Nonterminal root, positive node limit and depth 1–256. One shared node budget across root moves. A budget miss is unknown. Within budget check terminal and proven cache before depth or repeated-ancestor cutoffs. Ancestors remain marked only on the active path. Maximize for the root owner, minimize otherwise. An extremal witness suffices even with unknown siblings. Otherwise require complete children to cache a result. Cancellation returns an error. |

`src/tests.rs` exercises same-owner and alternating-owner paths, evaluation sharing, terminal roots, legal setup combinations, small minimax comparisons, cycles, cutoffs and cancellation. These checks also cover power, leech and conversion behavior used by the AI.

## Trajectory and replay

```text
start → active → decision recorded → active
active → natural terminal → verified trajectory → packed replay → reconstructed samples
active → ply limit, cancellation or error → no accepted batch
```

| ID | Boundary | Required behavior and evidence |
| --- | --- | --- |
| AI09 | `src/self_play.rs` | Starts must be nonterminal. The shared seed, valid temperature and positive ply limit apply across the batch. Public training requires positive simulations. Arena may use zero for individual owners. Each active game has its own seeded draws and advances once per iteration. Completed games stop consuming draws. Select actions using temperature, retain raw visits as the policy target. |
| AI10 | `Trajectory::verify_by_owner` | Rebuild at least one step. Every recorded state must be nonterminal, with matching owner, key, sorted unique legal keys, aligned counts, total visits equal to that owner's budget, valid selected index and matching successor. Positive budgets require a visited selection. Check final key and complementary WDL against both reconstructed and supplied terminal positions. Labels use each step's owner. |
| AI11 | `src/native/replay.rs`, `Start` | Sample two distinct home terrains from the base faction pool and a seeded scoring/card draw. Faction and scoring discriminants are part of the file format. Check recognized IDs and the schedule on decode. Construct the actual position to validate setup. Run and transfer loaders compare starts against their independently regenerated schedules. |
| AI12 | `pack`, `unpack` | Starts and games match in number and seed. Pack only verified trajectories. Each frame binds cycle, actor, simulations and positive game count. Each game has 1 through max plies steps, a terminal key and an encoded first-seat WDL. Each step binds current and next keys, owner, digest of ordered moves and chosen move. Sparse positive visits must use strictly increasing legal indices, include the selected action and sum to simulations. Reject extra bytes. |
| AI13 | `Unpacked` | Replay each move from the recorded start before accepting its successor. Verify natural termination and result. Sample includes the pre-move state and owner-oriented label. End offsets strictly increase and the final offset equals sample count. **Assumption**. The native rules emit unique action keys and the serialized 16-byte move order agrees with search. Reconstruction validates structural consistency and legality. It does not rerun PUCT to derive the visits. |

## Network and learner

| ID | Boundary | Required behavior and evidence |
| --- | --- | --- |
| AI14 | `src/network.rs`, `Layout::parameters` | Each non-block dimension is 1–4096, cells at most 4096, channels divisible by eight, blocks 0–64 and total at most 2²⁶ parameters. Seeded and imported flat tensors follow stem, blocks, shared policy and value head order, with exactly the finite parameter count. Training and inference check complete weight consumption in debug builds. **Assumption**. Supported hosts have 64-bit size arithmetic. |
| AI15 | `validate_inputs`, `forward` | Finite spatial, global and nonempty action rows of the exact layout sizes. Each of two optional gathers is absent or in bounds. **Assumption**. The first spatial plane is the board validity mask and rows are in legal move order. Missing cells contribute zeros. Use eight normalization groups, seven active kernel offsets, masked pooling with denominator at least one, shared action weights, finite logits and tanh value. |
| AI16 | `src/network/accelerate.rs` | macOS convolution at 32 or more channels uses row-major GEMM. Layout bounds ensure dimensions and strides fit C integers. Check operand lengths before the unsafe call. Inputs and mutable outputs must be contiguous and disjoint. Gather and scatter use identical clipping and offset order. Masked corner gradients vanish before decay. **Assumption**. Accelerate obeys the linked ABI. Cross-kernel floating point results may differ. |
| AI17 | `src/objective.rs` | Joint loss requires equal nonzero counts of logits and visits, finite logits, bounded value and a positive visit total. Scale targets by total visits. Shift logits before exponentiation. Policy derivative equals prediction minus target, value derivative equals twice the WDL residual. Weight decay belongs to the optimizer. Checked against central differences. |
| AI18 | `src/network/learn.rs`, `Tape` | Build rows in dependency order, reuse policy offsets for all actions, seed each head with its loss derivative, then consume the tape in reverse. Add all contributions to shared inputs and parameters before propagating. Per-row accumulation must remain finite. |
| AI19 | `Optimizer`, `History` | Fresh has zero updates and no velocity. Trained has a nonzero count and one finite velocity per parameter. Restore validates these together. Require finite positive rate, finite momentum in [0, 1), finite nonnegative decay, nonempty batch and matching size. Check mutable hyperparameters again on step. Compute the mean gradient, momentum, decay and new weights off to the side. Commit only after all rows, update count and resulting values succeed. **Assumption**. Equal-sized weights still represent the same parameter ordering. |

The optimizer regression test rejects malformed histories, changed invalid momentum and a bad second row. It checks unchanged weights, velocity and update count on rejection.

## Native journal and failure recovery

```text
empty directory → exclusive writer → manifest → deterministic weights[0]
weights[c] → Act → replay[c+1] → Learn → weights[c+1] → Act
Act interrupted before link → Act
Learn interrupted before link → Learn with the same replay
committed prefix → shared readers → verification or diagnostic report
```

| ID | Boundary | Required behavior and evidence |
| --- | --- | --- |
| AI20 | `src/native/artifact.rs` | Eight magic bytes, six schema bytes, payload and SHA-256 of the preceding bytes. Reader advances in little-endian typed increments, rejects truncation and trailing data. File size must stay equal to the initial length and fit 768 MiB. Writer enforces the same cap before publishing. Hashes detect corruption. **Assumption**. The trusted run manifest and expected digests come from the intended source. |
| AI21 | `publish` | Create an exclusive temporary file beside the target, write, sync, link without replacement, sync directory, remove temporary. An existing identical file permits a retry. Different bytes fail. A failure after linking can leave a committed file. Recovery reopens and validates it. **Assumption**. The filesystem supports these operations, enforces the file locks and has no uncooperative writers. |
| AI22 | `Checkpoint::bytes/load` | Frame records cycle, run, parent, replay, layout, optimizer configuration, count, weights and optional velocity. Weight-only at zero updates, exactly two equally sized arrays thereafter. Reject wrong length or nonfinite tensors. Standalone loads validate the frame. Run lineage is checked separately. |
| AI23 | `src/native/run.rs`, `RunConfig` | Require channels 8–256 in multiples of eight, at most 24 blocks, 1–256 games, 1–4096 simulations, 1–100000 updates, 1–4096 batch size, 1–16 replay cycles and 1–10000 plies, plus valid SGD settings. Manifest embeds the executable digest. Loading requires the same runtime. Keep the original executable to resume a previous run. |
| AI24 | `Run::open/open_reader` | A fresh directory permits only the lock and abandoned manifest temporaries. Initialize weights zero only before any later stage. The writer holds an exclusive file lease. Shared reader handles have no advance method. A mutex excludes nested or concurrent advancement through the same writer. Dropping the handle releases its lease. A panic while advancing poisons that handle. Reopen to recover. |
| AI25 | `highest/load_chain` | Canonical stage names with six-digit minimum padding. Cycles ≤ 1000000. No replay zero or replay beyond the next checkpoint. Recreate the initial checkpoint exactly. For every cycle require all prior files, correct cycle, run, parent, replay digest, layout and hyperparameters, and update count equal to cycle times configured updates. Reconstruct every consumed replay using its own parent and deterministic starts. |
| AI26 | `next_stage/ensure_actor` | No next replay means Act. A present next replay must validate before Learn. A corrupt file fails without replacement. Actor uses the last committed network for both owners, seeded starts, chunks of at most eight concurrent trees, temperature 1, exploration 1.5 and root noise weight 0.25 with total concentration 10. Pack only natural completions. Reopen published bytes before learning. |
| AI27 | `advance/train` | Target counts all cycles. At or beyond target, validate the committed prefix and return. Otherwise sample with replacement from newest replay plus the configured previous window, starting at cycle one or later. Each cycle reseeds its sampler, runs exactly the configured batches, updates lineage, publishes, reloads and then emits progress. A cancellation observed before publication discards in-memory work. The pending replay remains reusable. |
| AI28 | `verify` | Read only. Check the committed prefix and any pending replay separately. Count accepted games as committed cycles times games per cycle. Report pending positions separately. This checks artifact links and rules, without replaying every optimizer update or proving reproducibility across platforms. |

`run::tests` checks exclusion including callback reentry, interruption before replay or weights, byte-identical recovery against an uninterrupted run, idempotent targets, corruption, foreign actors and executable mismatch. `artifact::tests` checks SHA-256 known vectors.

## Evaluation and experiments

| ID | Boundary | Required behavior and evidence |
| --- | --- | --- |
| AI29 | `src/native/eval.rs`, `load_agent/arena` | Search and zero-value require a checkpoint and 1–4096 simulations. Raw policy requires a checkpoint and zero simulations. Uniform requires neither weights nor visits. Arena admits 1–4096 pairs and 1–10000 plies, excluding seeds 930000001 through 930000256. For each start play candidate first and second with assignments and budgets swapped together, no root noise and zero temperature. Verify both games and report candidate-relative results, scores and visits. Budget equality across agents is an experiment choice. |
| AI30 | `probe` | A shared reader validates the committed chain. Require nonzero committed cycle, valid replay index and 1–4096 simulations. Apply that cycle's learned weights to the recorded position. Report policy, search, zero-value and bounded exact results. Cutoffs remain unknown. There is no oracle-to-learner transition. |
| AI31 | `src/native/transfer.rs`, `generate/read_shard/score` | Frozen parent digest and next cycle, seeded starts, 1–64 games, 1–512 simulations and at most 1024 plies per game. Generate a missing shard or validate an existing one. Scoring validates shard digest and matching teacher/model layout and only reads files. |
| AI32 | `fit/split/flatten` | Accept 1–8 shards with distinct seeds, IDs and game seeds, and 1–8 finite distinct positive learning rates. Bind dataset ID to split seed, held-out game count and ordered shard digests. Seeded permutation partitions whole games into two nonempty folds. Shared positions may recur across folds and are counted. |
| AI33 | `FitTrial::one/metrics` | Each arm starts from the same parent weights with new SGD history, momentum 0.9, decay 0.0001 and the same seeded draws. Run ceiling(training positions / 32) batches of 32 with replacement. Reuse requires matching experiment ID, parent, dataset, cycle, layout, hyperparameters and update count. Report average nonnegative policy KL and value MSE over all positions including forced moves. Nonforced count is separate. No promotion step follows. **Assumption**. The caller selects separate output paths for diagnostics. |
| AI34 | `bin/tm_az.rs`, `bin/tm_az_transfer.rs` | Native CLI consumes paired unique named flags and checks unused options. Transfer commands use positional schemas, triples for shards, numeric parsing and 64 hex digits per digest. Errors produce failing process status. Arena score counts half a point per draw, uses paired starts as the interval sample size and clips to [0, 1]. Statistical interpretation assumes independent starts. |

## Evidence and limits

- AI38. `native/reinforce.rs` is a separate on-policy learner. Both seats
  sample the same actor until natural termination, then the signed score
  gradients receive the first seat's terminal result. A complete batch
  precedes each Adam update. The tape encodes sorted legal indices, a
  sentinel, terminal state key and result per game. The actor frame binds
  runtime, parent, tape hash, seed, step, batch, rate, weights and moments.
  Reproduce each segment from its parent to check the entire training
  computation on the same platform. Arena mode `actor` permits 0–4096
  simulations. Version 1 has zero nonterminal value; version 2 learns
  owner-relative value on the same self-play games. Version 3 adds local
  board observations; version 4 adds the decision owner's resource counts.
  Both retain the baseline. An explicit return
  calculation checks the online trace. `actor-zero` suppresses only the
  nonterminal evaluation during search.
- AI39. `TMPLAY01` export stores finite inference weights, their recipe,
  source frame IDs and a positive temperature. Average only matching
  layouts. Divide policy weights but not value weights by temperature.
  Play exports have no optimizer state and cannot resume training. A
  digest detects corruption; reproducing an export needs its source files.
- AI40. `native/rollout.rs` uses no PUCT visits. Rank by the frozen
  actor's logits with canonical move bytes for ties. Compare up to N
  moves by greedy continuations of that actor for both seats. Score each
  terminal from the original decision owner, keep the first tied move and
  stop at a win. Width one just plays the top choice. A cancelled or
  incomplete simulation is an error. Count simulated moves separately
  from tree visits and actual game decisions. This isn't minimax.

- AI35. `parity/rules_test.rs` runs `parity/search_fixture.rs` over independent framed reference cases. Require successful execution, expected rows and complete consumption. Search allows 1e−7 absolute tolerance for prior and Q, with exact visits, keys and chosen policy. The setup, economy, cult, board, game and rounds drivers include checks for rejection without mutation, stable action encoding and duplicate keys. Fixture input is trusted.
- AI36. `parity/network_fixture.rs` exercises both network sizes, recorded action orders, prediction, gradients and two optimizer steps against saved tensors. Comparison uses separate absolute and relative tolerances and checks end of each stream. This exercises the tensor math on recorded inputs.
- AI37. `parity/native_smoke.sh` checks recovery, paired evaluation, mode budgets, unknown exact outcomes and truncation rejection. `parity/transfer_smoke.sh` checks repeatable shard generation and fitting, digest identity, split structure, equal update counts and invalid input rejection. Larger model and budget smoke targets are manual.
- [SearchContracts](../../server/rust_engine/formal/SearchContracts.tla) abstracts AI06 and AI08 with path depth 3, two trials and three children, discrete WDL samples and all observed child subsets. [ReplayContract](../../server/rust_engine/formal/ReplayContract.tla) abstracts AI09–10 up to four decisions. [Checkpoint](../../server/rust_engine/formal/Checkpoint.tla) abstracts AI24–28 through three cycles with one boolean lease and atomic publication. These models omit floating point, file contents, native locks, runtime failures inside a link, and actual rules. They establish no implementation refinement or playing strength.

Run the implementation checks from `server/` with Bazel.

```sh
bazel test //rust_engine:engine_test //rust_engine:rules_parity_test \
  //rust_engine:network_parity_test //rust_engine:native_smoke_test \
  //rust_engine:transfer_smoke_test --test_output=errors
```
