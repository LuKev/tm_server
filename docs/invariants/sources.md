# Source ownership

Run `bazel run //:check_invariants` from `server/` to compare this inventory
to the checkout. On a change, review the relevant transitions and constraints
before adding filenames. Keep one entry per file. Each register groups
related files by behavior. Generated worker type declarations are listed as
external platform contracts. Test files exercise the contract of their group.

| Directory | Register | Files |
|---|---|---|
| `client/e2e/fixtures` | [frontend](frontend.md) | golden_scenarios.ts |
| `client/e2e` | [frontend](frontend.md) | gameplay-modernization.spec.ts gameplay-real-server.spec.ts gameplay-replay.spec.ts gameplay-ui-audit.spec.ts gameplay-visual.spec.ts pending-decision-status.spec.ts ui-action-contract.spec.ts ui-auction-setup-click-driven.spec.ts ui-full-game-click-driven.spec.ts ui-full-game-completion.spec.ts ui-full-game-multi-pov.spec.ts ui-illegal-action-real-server.spec.ts |
| `client/e2e/support` | [frontend](frontend.md) | gameStateFactory.ts mockWebSocket.ts realServerConfig.ts realServerPage.ts uiInteractions.ts wsBot.ts |
| `client` | [frontend](frontend.md) | eslint.config.js index.html playwright.config.ts pw-no-server.config.ts vite.config.ts |
| `client/src` | [frontend](frontend.md) | App.css App.tsx index.css main.tsx |
| `client/src/components/CultTracks` | [frontend](frontend.md) | CultTracks.tsx |
| `client/src/components` | [frontend](frontend.md) | Conversions.tsx CustomMapEditor.css CustomMapEditor.tsx EndGameScoring.tsx FactionSelector.tsx Game.css Game.tsx ImportGame.css ImportGame.tsx Lobby.css Lobby.tsx MissingInfoModal.tsx PowerSpadeControls.tsx Replay.tsx ReplayControls.tsx ReplayLog.tsx TerrainWheel.tsx |
| `client/src/components/GameBoard` | [frontend](frontend.md) | FavorTiles.css FavorTiles.tsx GameBoard.tsx HexGridCanvas.tsx PassingTiles.css PassingTiles.tsx PlayerBoards.css PlayerBoards.tsx PlayerSummaryBar.tsx PowerActions.css PowerActions.tsx ScoringTiles.css ScoringTiles.tsx TownTiles.css TownTiles.tsx |
| `client/src/components/shared` | [frontend](frontend.md) | FavorTileFace.tsx GamePrimitives.tsx Icons.tsx Modal.css Modal.tsx ShippingDiggingDisplay.tsx TownTileFace.tsx drawTownReward.ts iconGeometry.ts townTileGeometry.ts |
| `client/src/data` | [frontend](frontend.md) | baseGameMap.ts constants.ts factionBoards.ts factions.ts favorTiles.tsx mapCatalog.ts townTiles.ts |
| `client/src/hooks` | [frontend](frontend.md) | useGameLayout.ts usePowerSpadeDraft.ts |
| `client/src/services` | [frontend](frontend.md) | WebSocketContext.tsx actionService.ts |
| `client/src/stores` | [frontend](frontend.md) | gameStore.ts |
| `client/src/styles` | [frontend](frontend.md) | game-theme.css |
| `client/src/types` | [frontend](frontend.md) | game.types.ts map.types.ts |
| `client/src/utils` | [frontend](frontend.md) | colors.ts customMapUtils.ts gameTheme.ts gameUtils.ts hexUtils.ts pendingDecision.ts powerActionCost.ts |
| `cloudflare-worker/tm-router/public` | [frontend](frontend.md) | index.html |
| `cloudflare-worker/tm-router/src` | [frontend](frontend.md) | index.ts |
| `cloudflare-worker/tm-router/test` | [frontend](frontend.md) | env.d.ts index.spec.ts |
| `cloudflare-worker/tm-router` | [frontend](frontend.md) | vitest.config.mts worker-configuration.d.ts |
| `scripts` | [operations and models](README.md) | bga_tm_arena_faction_stats_browser.js dev.sh format.sh |
| `server/cmd/verify_faction` | [server](server.md) | main.rs |
| `server/core` | [rules](rules.md) | auction.rs board.rs cult.rs economy.rs features.rs game.rs leech.rs lib.rs maps.rs multiplayer_tests.rs position.rs power.rs random.rs resources.rs rounds.rs scoring.rs setup.rs |
| `server/core/game` | [rules](rules.md) | construction.rs decision.rs encode.rs expansion_scoring.rs identity.rs power_moves.rs rewards.rs specials.rs variant_tests.rs variants.rs |
| `server/replay` | [server](server.md) | bga.rs http.rs imports.rs lib.rs snapshot.rs snellman.rs state.rs tests.rs |
| `server/replay/bin` | [server](server.md) | bga_test.rs convert_to_concise.rs fetch_bga_log.rs fetch_snellman_batch.rs replay_validator.rs |
| `server/rust_engine/bin` | [ai](ai.md) | checkpoint_elo.rs tm_az.rs tm_az_transfer.rs |
| `server/rust_engine/formal` | [operations and models](README.md) | Checkpoint.tla Confirmation.tla Construction.tla CultContract.tla CultSlots.tla Delivery.tla Navigation.tla PowerContract.tla ReplayContract.tla RoundContract.tla SearchContracts.tla Seating.tla SetupContract.tla Viewer.tla check.sh |
| `server/rust_engine/parity` | [ai](ai.md) | native_smoke.sh network_fixture.rs rules_test.rs search_fixture.rs transfer_smoke.sh |
| `server/rust_engine/src` | [ai](ai.md) | exact.rs features.rs lib.rs native.rs network.rs objective.rs search.rs self_play.rs tests.rs |
| `server/rust_engine/src/native` | [ai](ai.md) | artifact.rs eval.rs payments.rs reinforce.rs replay.rs rollout.rs run.rs transfer.rs |
| `server/rust_engine/src/native/reinforce` | [ai](ai.md) | dense.rs |
| `server/rust_engine/src/native/reinforce/dense` | [ai](ai.md) | links.rs |
| `server/rust_engine/src/network` | [ai](ai.md) | accelerate.rs learn.rs |
| `server/sessions` | [server](server.md) | clock.rs lib.rs lobby.rs play.rs |
| `server/tools` | [operations and models](README.md) | check_invariants.sh client_build_test.sh client_dependencies.sh client_playwright_test.sh scenarios.sh tm_router_dependencies.sh |
| `server/web` | [server](server.md) | actions.rs history.rs lib.rs main.rs play.rs replay_solo.rs scenarios.rs solo.rs solo_log.rs table.rs |
