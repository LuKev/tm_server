# Independent AI reference data

These gzip files contain test inputs and expected outputs captured before the
reference implementations were retired. Run `bazel test //rust_engine:rules_parity_test
//rust_engine:network_parity_test --test_output=errors` from `server/`.
Preserve the independent expectations when changing the Rust engine.

## Rules and search

The reference suite at `4b45519:server/cmd/az_probe/rust_parity_test.go`
generated each input and its expected rows. The capture exported those data
before comparing them with the native engine. Each case starts with the two
decimal byte lengths separated by a space and a newline, followed by the
exact input and output bytes. Cases are sorted by input.

- `board`, `cult`, `economy`, and `score` cover map geometry, cult progression,
  resource and development rules, and scoring at three natural game ends.
- `setup` contains seven faction pairs in both seat orders, with pass sequences
  and full games. `archive` covers 19 additional games selected from cycle 1
  of the seed 44 and 55 arm A runs in `r5-budget-comparison-20261014`.
  Historical moves that violate corrected cult slot limits were excluded
  by the original archive check. The test compares choices and visible
  state at every recorded decision. Original training artifacts stay separate.
- `search` records the graph and evaluator responses for Nomads vs Giants,
  seed 734, plies 0, 2, 4, and 7, with budgets 0, 8, and 32. Only priors and
  Q values admit absolute error up to 1e-7.

## Network

The original reference at `4b45519:server/internal/az/python` used PyTorch
2.8.0 on one CPU thread with seed 44, Witches vs Engineers seed 20260810,
and a win target. Both sizes passed the original random-weight comparison.
For compact storage the 128-channel, 10-block fixture repeats the first
four output rows of each 128-row group and repeats the first four input
channels divided by six within each 128-channel hidden input. The 8-channel,
2-block fixture uses the unmodified initialization. The inputs follow the
historical reference feature layout. These tests exercise network operations
independently of the current native encoder.

All words are little-endian. Input starts with nine u32 values for height,
width, spatial, global, and action dimensions, channels, blocks, action count
and weight count. Then come f32 weights, spatial, global and action features,
two i32 cell indices per action, and u32 visits. Reverse the complete action
rows for the reversed case while keeping visits fixed. Expected output contains
the f32 value and logits followed by two pairs of full f32 gradient and updated
weight vectors. Both updates use SGD with learning rate 0.01, momentum 0.9
and weight decay 0.0005. The tests retain the original per-element tolerances.
