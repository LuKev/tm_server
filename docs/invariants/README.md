# State machines and invariants

Use this register when changing a state transition. Each section identifies
which code owns the state, which actions are legal, what must be preserved
and which assumptions remain with the caller.

- [Rules and player decisions](rules.md) covers setup, auctions, geometry, resources, interrupts, factions, scoring and encoding.
- [Multiplayer and replay](server.md) covers table membership, clocks, message delivery, rollback, import and navigation.
- [Browser and edge](frontend.md) covers socket and snapshot ownership, action drafts, map editing, rendering, replay and routing.
- [Offline AI](ai.md) covers search, training, replay publication, model files, evaluation and recovery.
- [Source inventory](sources.md) maps individual files to these registers. The inventory check compares filenames, including unstaged additions. It cannot discover a new constraint in an existing file.

An explicit contract can be a type, a checked precondition, a transition
rule or a documented caller obligation. Assertions compiled only in debug
mode are diagnostics. Example tests establish specific traces. Model checks
exhaust the finite abstractions below. No automatic refinement map connects
production state to the TLA+ variables. In particular, arbitrary network
schedules, fairness, termination, operating system failures, numeric precision
and completeness of the game rules are outside any general proof here.

## Reproduce

From `server/` run the inventory, executable tests and model checks.

```sh
bazel run //:check_invariants
bazel test //rust_engine:formal_test --test_output=all
bazel test //core:all //sessions:all //web:all //replay:all //cmd/... \
  //:multiplayer_scenarios_test //rust_engine:all --test_output=errors
bazel test //:client_build_test --test_output=errors --nocache_test_results
```

The [harness](../../server/rust_engine/formal/check.sh) uses the pinned
EveryState 0.4.11 binary for x64 or arm64 on Linux and macOS. Every module
needs a matching configuration. Negative controls must report the expected
invariant by name. The manual comparison target is
`bazel test //rust_engine:formal_tlc_test --java_runtime_version=remotejdk_21 --test_output=all`.
State counts below are distinct states per ordinary configuration. Their
sum counts independent graphs and does not measure whole-system coverage.

## Bounded checks

| Model | Abstraction and contract | States |
|---|---|---:|
| [Checkpoint](../../server/rust_engine/formal/Checkpoint.tla) | Three training cycles. A lease protects work. Replay and weight generations alternate with at most one pending learner. | 23 |
| [Confirmation](../../server/rust_engine/formal/Confirmation.tla) | Two players, up to six history entries, at most one response per window. Closing belongs to the owner. Published events are a prefix that cannot shrink. Abstracts away conversions, automatic finish and chains of responses. | 405 |
| [Construction](../../server/rust_engine/formal/Construction.tla) | Two build targets, one payment, one reaction, zero to two favors and one optional town. Commit is atomic and reaction precedes reward. | 67 |
| [CultContract](../../server/rust_engine/formal/CultContract.tla) | Two seats, two tracks, steps of one to three. Positions stay in 0–10 with one top occupant and conserved key credit. | 28,400 |
| [CultSlots](../../server/rust_engine/formal/CultSlots.tla) | Two players with four priests each. Shared slots are bounded and placements consume supply. | 9,195 |
| [Delivery](../../server/rust_engine/formal/Delivery.tla) | Three named IDs plus anonymous requests, at most three commits. At most one commit per named ID. Seen set and revision match history. Rejected and duplicate attempts stutter. | 52 |
| [Navigation](../../server/rust_engine/formal/Navigation.tla) | Three alternative three-event logs, one possible unresolved event, targets 0–4. Accepted corrections and seeks yield exactly the readable prefix. Rendering is represented by event IDs. | 10 |
| [PowerContract](../../server/rust_engine/formal/PowerContract.tla) | Twelve tokens. Gain, spend and burn preserve nonnegative balances and the total including sacrificed tokens. | 454 |
| [ReplayContract](../../server/rust_engine/formal/ReplayContract.tla) | Two players, four plies. Publish only finished games with labels in the actor's perspective. | 242 |
| [RoundContract](../../server/rust_engine/formal/RoundContract.tla) | Two players, six rounds, five cards and up to two spades per player. Card partition, legal exchanges, pass order and income timing. | 1,848 |
| [SearchContracts](../../server/rust_engine/formal/SearchContracts.tla) | Depth three, two trials, three children. Visit accounting, owner-relative values and pruning of inferior children. | 7,141 |
| [Seating](../../server/rust_engine/formal/Seating.tla) | Three names and two two-seat tables. An empty table represents a free slot. Membership and the reverse index agree, started tables stay full. | 76 |
| [SetupContract](../../server/rust_engine/formal/SetupContract.tla) | Two seats, three placement profiles, four sites each and five cards. Unique sites and cards, home terrain and handoff. | 26,819 |
| [Viewer](../../server/rust_engine/formal/Viewer.tla) | Live socket and two replay mounts, at most one outstanding request per mount. Only the active owner can supply the visible board. Models delayed deliveries and stale cleanup within one store. | 42 |

The shortest observed counterexamples in the deliberately broken configurations are:

- Construction, `ReactionBeforeReward` — Init → Apply(TRUE,TRUE,TRUE,TRUE,1,FALSE) → Favor. A favor is taken before the pending leech.
- Delivery, `AtMostOnce` — Init → Receive(1,0,TRUE) → Receive(1,1,TRUE). A retry with an updated revision commits the same ID twice.
- Viewer, `SnapshotOwner` — Init → Mount(1) → Deliver(0). A live socket overwrites a replay board.

## Operational contracts

| Code | State transitions and obligations |
|---|---|
| scripts/dev.sh and format.sh | Development starts Bazel and Vite, tracks both child PIDs and cleans up on shell exit. Formatting runs lint fixes and type checks before Rust formatting and Clippy. A failed step stops the sequence and can leave earlier edits in place. |
| server/tools | Dependency commands forward arguments to the corresponding package. Browser and build checks resolve the checkout or explicit root, require installed packages and isolate temporary outputs. Development and preview use different ports. Scenario scripts consume external client fixtures, so force a fresh test after changing them. The inventory tool compares on-disk tracked and nonignored files in its listed source extensions to the register. Generated outputs, archived experiments, vendored dependencies, configuration data and prose are outside this comparison. |
| scripts/bga_tm_arena_faction_stats_browser.js | The browser supplies a session token and date range. Paginate player records, merge by table ID, limit concurrent table fetches, then filter, derive ranks, aggregate and export. Midranks handle ties. Missing metrics skip their own denominator. Report failed lookups and excluded games separately. Remote response order and completeness are external assumptions. |
| skills/reduce-tech-debt/scripts | Source scans respect file extension and directory exclusions. Duplicate detection groups normalized windows by hash. Export detection infers use from references. Both results are review candidates and cannot establish safe deletion, especially for dynamic references. |
| Bazel and launch configuration | Build from server. The public server alias selects the Rust binary. Railway copies the optimized binary after successful build. Live memory is per process. The browser client and edge package have separate build and deployment environments. The model runner uses a pinned archive and rejects missing model/config pairs. |
