# Browser and edge contracts

Paths below are relative to `client/src` unless stated otherwise. Each row
specifies a transition or constraint and the source that owns it. The
contracts describe how to interpret the UI. A server rule takes precedence
over an enabled button. Tests exercise representative traces. This inventory
makes no claim to a proof of React scheduling, remote data or browser behavior.

## Ownership and asynchronous transitions

| Source | States, events and invariants |
| --- | --- |
| `main.tsx`, `App.tsx` | One WebSocket provider surrounds the router. The base path defaults to /. Routes select lobby, import, game or replay. A change of game/replay pathname remounts its component, abandoning dialogs, drafts and request keys. Game and replay share a theme. |
| `services/WebSocketContext.tsx` | Disconnected → connecting → connected on open. Error clears connected status, close schedules reconnect in 3 seconds. Only the current socket can deliver open, error, close or message events. Connecting/open sockets suppress duplicate connects. Cleanup clears timeout and reference before closing. Generation increments once per open. Sends require OPEN, with no offline queue. HTTPS selects WSS. Test send/connection hooks require dev, close additionally requires the test flag. |
| `services/WebSocketContext.tsx`, `hooks/usePowerSpadeDraft.ts` | An action receipt is an event. Deliver each accepted/rejected frame synchronously to active listeners before the next frame can replace lastMessage. Only a matching action ID releases the draft. Other UI consumers read the latest message and can miss earlier transient feedback when React batches updates. |
| `stores/gameStore.ts` | Live owner is null. Enter replay sets a unique owner and clears the displayed board. Only an owner match can publish a snapshot or release its lease. Release clears the board. Draft updates are live-only. Persist only local identity and per-game identity. Binding updates both. Reset clears identities and board. Turn order at currentTurn is distinct from the decision owner. |
| `Lobby.tsx`, `Game.tsx` under components | Connect requests the game list. Lobby state replaces the list, partitions by started, and selects the first open membership by trimmed active name. Create needs player and table names, join needs a player name, both guard existing membership. Custom maps travel only with the custom ID. Started snapshot containing the active player binds the seat and navigates. Spectating navigates without binding. Game requests state once per consecutive (generation, game, effective player), preferring the per-game binding. A name is a seat hint, with ownership checked by the server. |
| `services/actionService.ts` | Each perform_action gets game ID, type, parameters and fresh action ID. Attach the currently stored revision, falling back to zero, except when the explicit revision override is enabled. The server must reject stale actions. A returned ID alone cannot establish delivery. The browser assumes the live stream corresponds to the requested game. |
| `components/ImportGame.tsx` | Idle/error → loading via URL or pasted text → error or success. Reject empty input, extract numeric table IDs or retain the supplied ID. Manual text can generate an ID. Both forms lock through success. Only success carries a redirect ID. Escaping preserves one URL segment. Unmount or replacement cancels the 500 ms redirect. |
| `components/Replay.tsx`, `ReplayControls.tsx` | A mounted replay serializes load, next, seek, restart and correction through run. Acquire before awaiting and release in finally. Additional requests while busy are ignored. Loading validates integer 0 ≤ cursor ≤ total and fetches the board before publishing. Next advances by exactly one on success. Previous seeks to cursor − 1. Seek requires an in-range integer and pauses playback. Restart pauses and reloads. Export reads a snapshot without modifying the cursor. |
| `components/Replay.tsx`, `MissingInfoModal.tsx` | Paused → playing schedules a single 200 ms tick only when idle and below the end. Cleanup cancels it. Pause allows an in-flight step to finish. A failed next, end or missing information pauses. Start metadata, structured 409 or legacy text can request corrections. Modal visibility follows missingInfo. Manual editing covers passes in rounds 1–5. Reject duplicate scoring tiles. The standard global bonus target is player count + 3. Submit posts info then reloads within the same operation. Close abandons the prompt. |
| `components/ReplayLog.tsx` | Setup is round zero. Round headings group original global line indices. A round change follows the current round, manual browsing may diverge. Highlight action cursor − 1 only if mapped. A clicked span seeks just past its last mapped action. Scroll only when following. |

Replay exclusion applies to a mounted viewer. Multiple tabs, remote clients,
a server restart or a lost response after a server mutation can still
invalidate the local cursor. Reopening requests fresh state. A request that
never settles can hold the local lock until navigation. A disconnect during
an action leaves its server outcome unknown.

## Live interaction machines

Below, each handler belongs to `components/Game.tsx` unless another file is named.

| Decision or interaction | Explicit contract |
| --- | --- |
| Phases, `types/game.types.ts` | Faction selection precedes setup even though their enum numbers are reversed. Income, action and cleanup repeat until end. A snapshot can skip intermediate phases. End renders scoring. Never infer turn rights from enum ordering. |
| Factions and auction, `FactionSelector.tsx` | Use the offered faction set and expansion options. Snellman selection, auction nomination/bid and fast matrix submission have distinct payloads. Bid fields are keyed by faction. Default missing values on prompt changes. Fast submission checks the local submitted flag. Setup dwelling requires the prompted seat. Setup bonus uses available cards. |
| `utils/pendingDecision.ts` | Local responsibility means matching playerId or membership in playerIds. Another player's free-action/confirmation window blocks interaction. Resolve explicit prompts before leech, setup and ordinary turn text. Deduplicate displayed actor IDs and use the local “You” label. A fast matrix checks submission separately. |
| Turn and timers | Initiating a main action requires the active local seat, action phase, no blocking decision and no submitting power draft. Conversion/burn also allow the local post-action window. Free-action and confirmation windows expose confirm/undo for their owner. Leech responses target offered decisions. Server snapshots choose the next owner. Option changes send a patch. A rejection sets feedback, acceptance clears it, and the 4.5-second dismissal timer is replaced on change. |
| Dialogs, `shared/Modal.tsx` | Queue confirmation or offer choices, then invoke the chosen callback or cancel. Restore focus on exit and cycle Tab among visible enabled controls. Dialog selection alone does not commit a game state. |
| Hex dispatch | Setup dwelling has priority. Check foreign confirmation, Children tokens, Halflings, Wisps, cult spades, pending spades, power targeting and special targeting before ordinary construction. An owned building selects upgrades. Empty terrain opens a build/transform draft. Close clears pending hex and mode. Pending spades with build forbidden force transform only. Acolytes can supply a payment track. |
| Power and payment, `utils/powerActionCost.ts`, `GameBoard/PowerActions.tsx` | Used or disabled actions cannot fire from the board. Estimate bridge/priest at 3, double spade at 6, others at 4, with Yetis discount 1. Chash can select coins where available. Estimate and confirmation precede server charging. |
| `hooks/usePowerSpadeDraft.ts`, `PowerSpadeControls.tsx` | Empty → editing → submitting → accepted/hidden. Rejection or disconnect returns to editing with choices and an error. Cancel while editing discards choices. Pending ID blocks double submit, replacement and edits. Second target requires a first and double spade. Version 2 sends a single claim. Empty first means explicit forfeit. Only the first target carries build/skip. |
| Bridges and targets | Power/Engineers select first then second endpoint. Architects select an existing edge for movement. Children toggle up to two river hexes and can require bowl III confirmation. Witches, Swarmlings, Mermaids and other targeted specials attach a destination according to action type. Selection and payment remain provisional through confirmation. |
| Cult and faction choices | Context determines priest placement, bonus cult, Water 2, Auren, Cultists, Djinni or Goblins steps. Riverwalkers choose priest or offered terrain. Treasurers availability changes reset input. Halflings distinguish remaining spades and dwelling follow-up. Wisps request the free dwelling. Chaos double turn has two ordered action types and JSON payloads. Conspirators swap return/new favor IDs. Djinni lamp and Goblins treasure present alternatives. |
| Bonus, favor and town | A card click distinguishes setup, owned special, pass and Archivists bonus. Final pass can omit a card. Snow Shamans can select an upgrade. Favor selection requires an offered tile. Town selection accepts mandatory or optional formations, including delayed Mermaids river anchors. Normalize legacy coordinate casing. Multiple formations require an anchor choice. Cult tops toggle a bounded subset filtered against current candidates. |

## Data, rendering and infrastructure

| Owner | Explicit contract |
| --- | --- |
| `types/*.ts`, `data/{constants,factions,factionBoards,favorTiles,townTiles}`, `utils/{gameUtils,colors}` | Numeric terrain, faction, cult, building and reward identifiers are wire values. Conversion tables bridge display and protocol IDs. Unknown faction is zero. Normalize legacy casing and skip missing cult data. Preserve turn order where present. Resource bowls and supply counts are projections of server state. |
| `components/CustomMapEditor.tsx`, `utils/customMapUtils.ts`, `data/{baseGameMap,mapCatalog}`, `utils/hexUtils.ts` | Import nonempty CSV, normalize known terrain aliases and reject unsupported tokens. Rows alternate first width and width ± 1. Row parity and longer side determine axial offset. Resize retains overlapping cells and fills new cells with river. Paint addresses one row/column. Failed import leaves prior board intact. Serialize current rows for copy/download. Distinguish display coordinates from axial keys. |
| `GameBoard/{GameBoard,HexGridCanvas}` | Hex keys use q,r. Draw river, bridges, land, towns, tokens, buildings and highlights in order. Edge picking precedes ordinary clicks in bridge mode. Keyboard focus falls back to the first cell after resize. Direction and Home/End navigate, activation uses the focused hex. Hover/keyboard preview is ephemeral. Coordinate markings persist when storage works, with a replay-specific default. |
| `CultTracks/CultTracks`, `GameBoard/{PlayerBoards,PlayerSummaryBar}` | Keep Fire, Water, Earth, Air distinct. Track slots and markers reflect the snapshot. Hover highlights enabled slots. Observe board size and disconnect on cleanup. Font size is bounded at 14–18 px. A one-second display interval runs if any timer is active. Server time decides outcomes. |
| `GameBoard/{PassingTiles,ScoringTiles,FavorTiles,TownTiles}`, `EndGameScoring`, `shared/{FavorTileFace,TownTileFace,ShippingDiggingDisplay,Icons,GamePrimitives,drawTownReward,iconGeometry,townTileGeometry}` | Present held, extra, available, exhausted and current-round rewards separately. Render counts, tracks and score breakdowns from props/snapshots. Shared geometry aligns canvas and SVG. Read-only replay omits live action handlers. |
| `hooks/useGameLayout.ts`, `utils/gameTheme.ts`, CSS | Layout depends on mode, breakpoint, card count and measured heights. Resizing adjusts grid rows. Lock suppresses drag/resize. Reset restores defaults. Theme and visibility changes have no rules effect. |
| `cloudflare-worker/tm-router/src/index.ts` | Strip exact /tm or /tm/ prefix and preserve query. HTML requests discard conditional validators. Rewrite only single-root script/link URLs outside /tm/. Rewritten HTML drops validators and length and uses no-store. Other content preserves validators. Foodle, Chess DB, Poker Solver and API use literal prefix matches. API upgrades pass through directly, other API requests preserve manual redirects. Remaining paths use homepage origin. |
| `client/{vite.config.ts,playwright.config.ts,pw-no-server.config.ts}`, `client/e2e` | Build base, proxy and ports must match the serving environment. Mock socket, factories and interaction helpers exercise client contracts. Real-server helpers and wsBot use server snapshots. Golden fixtures define action order and final scores. Click replay waits for revision progress and handles intervening decisions. Opt-in full replay and multi-view tests have separate enablement. Test hooks must stay out of production. |

## Checks

From `server/`, run `bazel test //:client_build_test --test_output=errors`
and `bazel test //:client_playwright_test --test_env='TM_PLAYWRIGHT_SPEC=gameplay-(modernization|replay)' --test_output=errors --nocache_test_results`.
The regression traces cover coalesced receipt/snapshot delivery, duplicate
submission, loss of connection, delayed replay responses, live updates during
replay and redirect locking. For edge routing run `npm test -- --run` from
`cloudflare-worker/tm-router/`. The UI relies on well-formed server snapshots,
stable IDs and finite browser geometry. These assumptions remain outside
the checked traces.
