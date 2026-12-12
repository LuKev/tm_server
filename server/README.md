# Rust server

Run these commands from `server/` with Bazelisk.

```sh
bazel run //cmd/server:server
bazel test //core:all //sessions:all //web:all //replay:all //cmd/... //:multiplayer_scenarios_test --test_output=errors
```

The server listens on port 8080 by default. Set `PORT` to a port or a
host and port. The health check is `/health`, the WebSocket endpoint is
`/api/ws`, and replay routes are under `/api/replay`.

The [server guide](../docs/rust-server-migration.md) describes the shared
rules, live sessions, replay tools and regression tests. For offline
self-play, use `//:run_az_cycles` and the
[training and recovery guide](../docs/terra-mystica-rust-migration.md).
