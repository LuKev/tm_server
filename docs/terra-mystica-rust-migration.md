# Offline Rust engine

For the lightweight, on-policy learner and current strength tests see
[direct self-play](terra-mystica-self-play.md). The CNN workflow below
remains available as a separate baseline, with incompatible checkpoints.

`//:run_az_cycles` runs assigned-faction base 1v1 in Rust: rules, encoding,
hex-CNN, PUCT, self-play, replay verification, SGD, recovery, arena and an
exact endgame diagnostic. The web server and the offline engine use the
same Rust rules core. The offline engine uses its own versioned native
checkpoints and replay files.

The implementation follows [AlphaZero, arXiv:1712.01815v1](../paper.pdf),
especially its algorithm and equation (1): one policy/value network, root
visit distribution and natural terminal WDL targets, joint loss, and
continuous latest-checkpoint self-play. The native input has 43 spatial
planes, 288 global features and 100 features per legal action, with up to
two spatial gathers. The baseline is a 10-block, 128-channel residual
hex-CNN. macOS uses Accelerate CPU, not GPU; other systems use Rust kernels.

## Run and recover

From `server/`, use a new directory. The small configuration below tests
plumbing, not strength.

```sh
bazel run -c opt //:run_az_cycles -- init /tmp/tm-native-smoke \
  --seed 44 --channels 8 --blocks 1 --games 2 --simulations 2 --updates 2 --batch 2
bazel run -c opt //:run_az_cycles -- run /tmp/tm-native-smoke --cycles 2
bazel run -c opt //:run_az_cycles -- verify /tmp/tm-native-smoke
bazel run -c opt //:run_az_cycles -- arena \
  /tmp/tm-native-smoke/weights-000002.native /tmp/tm-native-smoke/weights-000000.native \
  --seed 55 --pairs 2 --simulations 2
```

- `init` pins the config and executable hash. Keep a byte-identical
  executable with long runs. A rebuild cannot resume an existing run.
- `run --cycles N` means through cycle N. A writer lock prevents concurrent
  writers. Restart with the same binary and command: incomplete actor/learner
  work retries, while committed replay or weights are reused. Frames are
  synced and published without replacement.
- `verify` independently replays natural games, checking owner, legal
  actions, visits, successor, WDL, and checkpoint lineage. Pending replay is
  not counted as consumed.
- `arena` uses noise-free, seat-swapped development starts. Report pair-level
  intervals and evaluation budgets. Raw policy, uniform, and zero-value
  modes are explicit. The historical reserved suite is not used here.
- `probe` compares policies/search against bounded exact action WDL.
  Unknown cutoffs do not score or become training inputs.

Keep resumable packages in [durable storage](terra-mystica-checkpoints.md),
including executable, run manifest, replay, weights/optimizer state, reports
and hashes. Scratch files and evaluation artifacts never enter self-play.

## Validate

```sh
bazel test -c opt //rust_engine:engine_test //rust_engine:formal_test \
  //:az_loop_smoke_test //rust_engine:main_model_smoke_test \
  //rust_engine:main_budget_acceptance_test //rust_engine:transfer_smoke_test \
  //rust_engine:rules_parity_test //rust_engine:network_parity_test \
  --test_output=errors
```

The [reference fixtures](../server/rust_engine/parity/fixtures/README.md)
preserve independent expected results. The Rust rules test compares PUCT
visits and values, full rule traces, setup and economy for all 14 base
factions, and terminal scores. This includes 19 archived games covering
each faction in both seats. Run just that corpus with
`bazel test //rust_engine:rules_parity_test --test_arg=archived_self_play_games`.

The network test compares logits, values, gradients and two SGD updates to
PyTorch outputs at both model sizes. It exercises the network math on shared
input tensors. The native encoder has a separate feature schema.
The end-to-end tests check natural completion, byte-identical interrupted
recovery, invalid runtime/replay rejection and same-seed paired evaluation.

Bazel pins EveryState for the bounded models and keeps TLC as a manual
cross-check. See the [contract register](invariants/README.md) for the
model bounds, expected counterexamples and implementation assumptions.

The port and smoke tests do not prove playing strength. Follow the
[roadmap](terra-mystica-1v1-remediation-plan.md) and
[teacher/transfer results](terra-mystica-native-alphazero-teacher-transfer.md).
