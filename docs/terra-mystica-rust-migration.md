# Offline Rust engine

`//:run_az_cycles` runs assigned-faction base 1v1 in Rust: rules, encoding,
hex-CNN, PUCT, self-play, replay verification, SGD, recovery, arena and an
exact endgame diagnostic. The Go web server is separate. Go and PyTorch
remain only as differential test references; their checkpoints and replay
are not native training inputs.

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
  //cmd/az_probe:rust_parity_test //internal/az:rust_network_parity_test \
  --test_output=errors
```

The paired reference tests check PUCT visits and values, full rule traces,
all 14 faction setups and economy, and terminal scores. PyTorch compares
logits, values, gradients and two SGD steps on shared tensors at small and
main sizes. This tests math, not independent encoder correctness. The
end-to-end tests check natural completion, byte-identical interrupted recovery,
invalid runtime/replay rejection, and same-seed paired evaluation.

Bazel pins TLC 1.7.3; point `JAVA_HOME` to JDK 17 if the launcher needs it.
Nine bounded models check search, power, replay, cult, setup, rounds,
construction, checkpoint sequencing, and cult slots. The broken construction
variant must supply a counterexample. This is not a refinement proof of Rust.

To recheck the 19-game archived parity corpus without modifying it:

```sh
archive="$PWD/../artifacts/az/r5-budget-comparison-20261014"
bazel test -c opt //cmd/az_probe:rust_parity_test --test_strategy=standalone \
  --test_arg=-test.run=TestRustArchivedSelfPlay --test_arg=-test.v \
  --test_env=TM_RUST_ARCHIVE_DIRS="$archive/seed-44-arm-A/replay/cycle-1:$archive/seed-55-arm-A/replay/cycle-1"
```

The port and smoke tests do not prove playing strength. Follow the
[roadmap](terra-mystica-1v1-remediation-plan.md) and
[teacher/transfer results](terra-mystica-native-alphazero-teacher-transfer.md).
