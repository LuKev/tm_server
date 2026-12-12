# Multiplayer contract

The Rust server owns state, action validation and scoring. The browser sends
intents, displays pending decisions, and renders server updates. The Rust AI
has a narrower [1v1 rules profile](docs/tm-rules-contract.md).

## Transport

- Subscribe to a game room for its state updates; lobby updates are global.
  Reconnect by restoring the seat and reading current state. Spectators are
  read-only.
- Send `perform_action` with the game, action type and parameters. The action
  ID supports idempotency; `expectedRevision` prevents a stale intent from
  changing newer state. The server validates the connection's seat and the
  current decision owner. A claimed player name alone is not authority.
- Handle acceptance, structured rejection, and `game_state_update`.
  Resync on stale revisions. Preserve local preview/cancel before sending
  irreversible actions; there is no post-acceptance undo.
- See the [WebSocket handler](server/web/main.rs), [action decoder](server/web/actions.rs)
  and [TypeScript action service](client/src/services/actionService.ts).

## Gameplay

- The host selects setup mode. Snellman picks start at 20 VP; standard and fast
  auction start at 40 minus the winning bid. Fast auction submits one matrix
  per player and resolves the assignment deterministically.
- Setup validates empty home-terrain hexes and faction-specific dwelling
  order. Nomads place three; Chaos Magicians place one. Bonus cards are unique.
- Each unpassed player takes a main action with legal free actions. Resolve
  leech before builder rewards or handoff. Only the owner may act on a blocking
  pending decision: leech, favor, town/cult-top, spades, and faction rewards.
- Show legal terrain, upgrade and cult-slot choices with costs and rejection
  context. Bridges target edges. Submit one atomic version-2 request for both
  power-spade destinations; permit one dwelling and an unused spade.
- Engineers' bridge counts as a main action; a legal Mermaid river-town claim
  does not. They are not once-per-round limits. Conversions validate costs
  and ratio and are legal when the rules give the player a free-action window.
- Draw from the available bonus cards on pass when required. Show ownership
  and pending optional actions; do not let confirmation bypass a mandatory
  response.

## Verification

Use the [client checks](client/README.md) and Rust tests under `//core/...` and `//web/...`. Browser tests
exercise both auctions, rejected corrections, reconnects, real setup and play,
and complete recorded Snellman games with checked final VP. Replay tolerance
does not define what is legal in live play. The original design and deferred
ideas are in Git at `b689fbd:MULTIPLAYER_TM_SPEC.md` and
`b689fbd:MULTIPLAYER_TODO_LATER.md`.
