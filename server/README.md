# Server

From this directory:

```sh
bazel run //cmd/server:server
bazel test //internal/... //cmd/... --test_output=errors
```

The Go multiplayer server defaults to port 8080. `/api/ws` is the websocket
endpoint; `/health` is the health check. Rules live in `internal/game`;
`internal/websocket` handles sessions and actions, and `internal/notation`
and `internal/replay` handle imports.

The offline Rust engine uses `//:run_az_cycles`. See the
[training and recovery guide](../docs/terra-mystica-rust-migration.md).
