# Go faction implementations

Use the [faction factory](registry.go) and [BaseFaction](faction.go). Define
home terrain, starting resources, building costs and income with the faction;
implement state-changing abilities in the game actions that validate and apply
them. Avoid copying default costs into each faction.

Check costs, income, resource limits and ability timing with
`bazel test //internal/game/...` from `server/`. For shared base rules, also run
`//cmd/az_probe:rust_parity_test`. The separate Rust 1v1 competition is defined
in the [rules contract](../../../../docs/tm-rules-contract.md).
