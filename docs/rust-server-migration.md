# Rust server and verification

The public Bazel target `//cmd/server:server` resolves to the Rust binary
`//web:server`. The development script, browser tests and Railway build use
that target. Railway builds [the server image](../server/Dockerfile) from `server/`.
The build stage verifies the Linux Bazel binary against a SHA-256 digest.
Update both architecture digests when changing `.bazelversion`. The final
stage runs the optimized binary as an unprivileged user. Railway checks
`/health` before switching traffic. Keep `.dockerignore` in sync with the
server target's inputs.

## Deployments

Pushing to `main` deploys the client, not the server. Keep Railway's
GitHub autodeploy disabled for the backend. A Git checkout lacks the
private play exports required by the solo integration tests and Docker
image. Building the binary alone does not require the exports.

Release the backend with a private Railway CLI upload that preserves
the `/server` root and includes the five `server/web/models/*.play`
files pinned in [solo.rs](../server/web/solo.rs). Never commit the
exports or put them in the client. For coordinated changes, deploy a
backward-compatible server first, then push the client. Check `/health`
and a solo game after replacing the server.

From `server/`, run `bazel build -c opt //cmd/server:server` and
`bazel-bin/web/server --check-models`. The image runs the same check
as its unprivileged runtime user. It fails if an export is unreadable,
corrupt or from the wrong checkpoint.

Level numbers are protocol IDs, not ratings. Apprentice, Good player
and Strong player use 128 simulations. Expert uses a fixed 256. Master
uses [G1 Q A](terra-mystica-position-search.md) with a deposit of 256
per nonforced decision and a maximum spend of 512. Each game keeps its
own search state. Undo discards that state and its saved budget. Idle
games may lose cached nodes but retain their budget.

To test the deployment image from `server/` run

```sh
docker build -t tm-server:local .
docker run --rm -p 127.0.0.1:18080:8080 tm-server:local
```

The image includes a writable, ephemeral `/app/scripts` for replay imports.
Authenticated Chrome fetches require a separate environment with Chrome and
an appropriate profile.

## Ownership

- [core](../server/core/) implements board geometry, setup, auctions, game
  decisions and scoring. Multiplayer uses the playable faction and tile
  lists. The [assigned 1v1 profile](tm-rules-contract.md) uses fixed lists
  to preserve policy indices and features.
- [sessions](../server/sessions/) owns seating, clocks, confirmation,
  undo and the committed event history. Live games are in memory. Coordinate
  restarts with players since a restart clears the lobby and active games.
- [web](../server/web/) translates browser actions and snapshots. On a
  reconnect, a player supplies their existing seat name. This is a trust
  assumption for private games. It does not authenticate account ownership.
  Keep `TM_ENABLE_TEST_COMMANDS` unset outside isolated tests.
- [replay](../server/replay/) imports Snellman ledgers, BGA logs and
  [concise notation](../server/replay/lib.rs). Recorded observations
  supply resource and score changes. Handwritten logs without observations
  may require estimates. A matching ledger score alone cannot validate
  action legality.

## Local checks

Run from `server/`. The browser checks need client packages installed and
a Chromium installation for Playwright.

```sh
bazel test //core:all //sessions:all //web:all //cmd/... //replay:all
bazel test //:multiplayer_scenarios_test
bazel test //rust_engine:engine_test //rust_engine:rules_parity_test //rust_engine:network_parity_test
bazel test //rust_engine:native_smoke_test //rust_engine:transfer_smoke_test
bazel test //rust_engine:formal_test
bazel test //:client_build_test --test_output=errors
bazel test //:client_playwright_test --test_output=errors
```

The multiplayer scenario test reuses the three recorded client action
scripts and supplies turn confirmations. It checks the live server rules
and final scores without a browser. Use `--nocache_test_results` after
editing fixtures outside the Bazel workspace. The separate WebSocket
verifier opens two connections and plays through setup.

Keep the 512 [auction cases](../server/core/auctions.txt) and the
[AI reference data](../server/rust_engine/parity/fixtures/README.md)
independent of the implementations under test. The recorded cases cover
specific decisions, network shapes and optimizer steps. They do not prove
all legal choices or every expansion interaction.

## Replay tools

Set `SCRIPTS_DIR` to a writable directory for imported logs and existing
`game_<id>_config.yaml` files. It defaults to `scripts` relative to the
server process. Use an absolute path when running through Bazel.

```sh
bazel run //cmd/replay_validator:replay_validator -- /path/to/game.txt
bazel run //cmd/convert_to_concise:convert_to_concise -- --replay /path/to/game.txt
bazel run //replay:fetch_bga_log -- --help
bazel run //replay:fetch_snellman_batch -- --help
```

BGA fetching uses Chrome. Configure `CHROME_BIN` and a dedicated signed-in
profile when access requires it. Text and HTML imports work offline.
The replay loader binds configured Selkie river coordinates and Acolyte
cult payments to individual events so rewinding preserves those choices.
The live game queues Djinni cult choices, the
Atlantean town and Riverwalker priest decisions at the start of play.

Rust packages are pinned by `Cargo.lock` and `Cargo.Bazel.lock`. After
changing crate specifications in `WORKSPACE`, run
`CARGO_BAZEL_REPIN=1 bazel query @web_crates//:axum` and review both locks.
