# Client

React, TypeScript, Vite, and Zustand. The Rust server owns live game state and
validates actions. `GameBoard/` and `CultTracks/` render the board and cult
positions; `WebSocketContext.tsx` handles transport.

Routes: `/` (lobby), `/import` (Snellman/BGA/concise import), `/game/:gameId`
(live play or spectator), `/replay/:gameId` (replay). Deployment can set
`VITE_BASE_PATH`; Vite's local backend proxy defaults to port 8080.

From `server/`:

```sh
bazel run //:client_dependencies -- install
bazel run //:client_dependencies -- run dev
bazel test //:client_build_test --test_output=errors --nocache_test_results
bazel test //:client_production_ui_test --test_output=errors --nocache_test_results
```

Browser targets read the live client tree, so bypass the test cache after
edits. Review changed visual baselines; don't bulk-accept them.
