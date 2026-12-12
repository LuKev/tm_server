# Multiplayer service and replay contracts

Rows describe implementation behavior and obligations. TLA+ names refer to the
[bounded models](README.md). Inputs from the test harness are trusted where
specified. These contracts concern state in one server process.

## From a socket to a live decision

```text
connect → map list → lobby → open seat → started roster
                   ↘ requested existing name or spectator → snapshot
started roster → selection ──────────────┐
               ↘ nomination → auction ──┴→ setup → play → scoring
play → main action → reactions / rewards → free actions → finish → play
     ↘ pass → round rewards → confirmation if enabled → play or scoring
pending checkpoint → undo → saved state (accepted leech moves this boundary)
disconnect → subscription dropped (roster and game survive)
```

| ID | Owner | Invariant and transitions |
|---|---|---|
| S01 | sessions/lobby.rs, Lobby | A fresh ID increases within the process. Capacity is 2–5. Names are trimmed and case sensitive. Creating without a host is possible internally, while the socket requires a host. Join rejects blank names, full or started tables and seats in other open games. Rejoining one's own open seat is idempotent. |
| S02 | Lobby::consistent, leave, start | Open seats and the reverse name index agree. Removing the host promotes the first remaining player. Last leave removes the table. Start requires a full roster and releases the index exactly once. Starting again cannot free a seat at a different table. Started rosters are immutable. Seating models the index, independent of host order. |
| S03 | web/main.rs, Hub | A lobby table exists before a live match. Only the host can start. Construct the match before publishing the started flag. Custom map metadata is keyed by table ID and removed on last leave. An invalid map, mode, capacity or clock rejects creation or start. A process restart loses in-memory tables. |
| S04 | Hub::handle, serve | One socket has at most one name per game ID. No entry means unsubscribed, empty string means spectator and a nonempty string is a claimed name. Reconnect by name assumes a trusted lobby. This is not authentication. A spectator may read a started game. Membership is checked before actions. Leaving a table and dropping a socket have different effects. Test commands require the explicit environment switch and a seat. |
| S05 | serve, Hub::publish, reply | One mutex serializes hub mutations. The socket awaits sends outside the lock. The bounded broadcast stream carries global lobby or game-specific snapshots. Ignore unrelated games. Lag, failure or close ends the subscription. Reconnect needs a fresh snapshot. An acknowledgement and its broadcast need not arrive in the same order. The WebSocket size bound is 512 KiB. |
| S06 | web/table.rs, start, Live::new | A full roster of 2–5 distinct nonblank names selects the matching const generic size. The optional shuffle precedes clock binding. Draw distinct cards, a scoring schedule and optional final tile once. Test configuration is limited to selection or auction, validates six tiles and N+3 distinct cards and sets the turn-order policy. |
| S07 | Live::transition | Selection claims one permitted home color per seat. Auction validates lot identity, bid arity and pending bidders. A completed auction applies the same permutation to names, options and clock indices. Setup accepts only dwelling and card actions. The final choice constructs a rules game before switching stages. Only Play holds a session. Scoring remains in Play with scores present. |
| S08 | Live::apply, Delivery | Nonempty IDs are unique across the whole match. Check duplicates before stale revisions. A duplicate returns the current revision without another broadcast. Anonymous actions have no retry protection. Expected revision is optional and only unsigned JSON integers trigger the comparison. Clients must reuse an ID only for the same command. Only success records an ID, advances the outer revision once and synchronizes clocks. Test configuration and conversion use separate entry points. |
| S09 | web/actions.rs, web/play.rs | Parse bounded numeric IDs, two-coordinate hexes, card choices, conversions, bridge ends and faction action parameters before use. A variant must match a legal choice including its inputs. Optional town anchors are normalized. Dwarves and Fakirs infer skip travel for otherwise unreachable destinations. An unsupported action fails. Web parsing does not establish legal play on its own. |
| S10 | play::execute, automatic | Snow shipping, overflow and spending precede pass as one transaction. Auto-leech stops when disabled, outside thresholds or facing Cultists or Shapeshifters. Saturation can decline. Each response consumes an offer. Auto-finish needs an unblocked main action, no checkpoint and confirmation disabled. Option changes accept only supported booleans and modes. A failed automatic continuation discards the staged session and options. |
| S11 | sessions/play.rs, Session::execute | A session has its own action history, revision, retry set and optional timers. The socket uses the outer retry set and revision. The pending owner is distinct from the immediate decision owner. The rules owner resolves interrupts. During a passed checkpoint, cult spades and required faction choices precede the return to the passer. Reject wrong-seat commands. |
| S12 | Confirmation, committed_len | No checkpoint exposes all history. A main action opens a checkpoint when confirmation is enabled. Main confirmation appends FinishTurn. Passing has already advanced play and must not finish twice. A pending checkpoint hides the suffix. Accepting maximum leech advances the rollback boundary. Undo restores the saved game and truncates to that boundary. Request IDs, elapsed time and revisions never rewind. The visible prefix cannot shrink. |
| S13 | sessions/play.rs, Replay | Cursor zero is the post-setup initial game. A committed replay contains rule commands and explicit conversions. A backward jump folds from the initial game. A forward jump folds the suffix. Failed application leaves the old cursor and state intact. Direct fixture conversions require a valid seat and positive amount and bypass ordinary turn scheduling. |
| S14 | sessions/clock.rs, web/lib.rs, Live::sync_clock | Nonpositive initial time disables the clock internally. The web layer requires a positive enabled clock, nonnegative increment and checked conversion to milliseconds. The active set is all pending auction seats or the current owner. A running clock subtracts elapsed time, clamps backward samples to the last start and receives one increment on stopping. Signed saturating arithmetic permits overtime. Reading a snapshot is side-effect free. The wall clock is not guaranteed monotonic across restarts. |
| S15 | Live::pending, snapshot | Wire phases distinguish selection/auction, setup, active play and scoring. Pending choices come from the immediate owner and executable rewards, faction decisions, cult spades and the turn window. Optional Mermaids river towns remain selectable without overriding a mandatory decision. The confirmation ID can belong to a different player. Players, clocks, buildings and order are projected by stable names. |
| S16 | web/scenarios.rs, cmd/verify_faction/main.rs | The scenario runner consumes recorded actor/action order and inserts missing confirmations. It checks expected scores. The setup verifier waits for matching messages over two sockets and cleans up its child server. These are finite traces. Test-only replay of a batch commits each step separately and is not an atomic user command. |

## Imported games

```text
absent → imported or loaded → cursor zero ⇄ readable prefix ⇄ end
                                     ↘ missing selection → provide → retry
candidate parse, correction or seek fails → keep previous published state
```

| ID | Owner | Invariant and transitions |
|---|---|---|
| R01 | replay/http.rs | IDs are bounded ASCII filenames, excluding dot and dot-dot. One map lock finds or creates a slot. A per-ID lock serializes load, import, seek and snapshot. Blocking work runs off the async executor. Only start/import create slots. Failed empty slots can be removed if no other borrower exists. Process-local locks assume no independent writer for the same file. |
| R02 | with_session, write_log | Parse and initialize before replacing the text file by rename and publishing the new session. A first start reads the file or fetches it if missing and applies an optional YAML sidecar. Repeat start preserves the cursor unless restart is requested. Corrections are in memory. A restart of the process rebuilds from disk. Rename provides no guarantee of crash durability. |
| R03 | replay/imports.rs, lib.rs | HTML extraction distinguishes BGA rows from ledger tables. Chrome fetch depends on an existing accessible profile. Explicit or detected format chooses one parser. Canonical faction names, 2–5 unique players and a nonempty event stream are required. Log::validate separately checks coordinate round trips, action labels and nondecreasing rounds through six. Parsing alone makes weaker guarantees. |
| R04 | concise, observation, render, compact | Headers map columns to known players. A round marker changes context. Empty cells are skipped. Dotted tokens preserve order. Indexed observations attach only to existing events with permitted fields. Compact rows merge only when column order is preserved and leech rows stay separate. Rendered line locations and action indices use different coordinate systems. |
| R05 | replay/bga.rs | First collect faction aliases, map, terrain and initial VP. Then follow setup, income and action markers. Prefer the longest matching player name. Remember a priest for its cult row. Associate pending resource deltas with the player's event. A cancellation arms a possible truncation to the previous turn for that owner, excluding Chaos Magicians. Only a matching replacement pattern triggers truncation. Unrecognized prose may be ignored. |
| R06 | replay/snellman.rs | Track scoring mode, round, pass order, removed cards, last builds and last player observations. Compound actions preserve interleaved payments and choices. Move a delayed response next to its source only if doing so would not cross the recipient's newer resource observation. Ledger observations carry authoritative totals. |
| R07 | replay/state.rs, resolve_config, provide | Bind river coordinates and cult payments to matching events before traversal. Validate player, terrain and track data. Provide fills missing cards and merges settings into a candidate log, rebuilds and seeks to the former cursor before replacing the current replay. The log, document and index are exposed read-only outside the crate. |
| R08 | Replay::seek, Navigation | Target is an event count in 0..=len. Reject unresolved bonus selections in the prefix before mutating state. A final pass needs no replacement card. Rewind starts at the initial snapshot. Revision equals cursor and the next actor determines the turn. HTTP missing information yields conflict, invalid index yields bad request, absent session yields not found. |
| R09 | begin_round, apply, action, finish | A change of round chooses recorded order, full variable pass order or rotation from first passer. Clear round-local flags and pass order, accrue available-card coins, and estimate income only without observations. Apply board changes and then ledger totals or deltas. Keep player cult positions and board ownership projections aligned. Final scoring runs at the end of a round-six log. Estimates for incomplete records do not guarantee live legality or exact scores. |
| R10 | replay/snapshot.rs | YAML needs a known map, valid round and phase and a one-to-one roster and turn order. Restore validates terrain and coordinates. This projection omits action history and live decision queues. It cannot resume a live transaction. |
| R11 | replay/bin | bga_test consumes local or fetched text with supplied settings. fetch_bga_log uses a browser profile. fetch_snellman_batch checks the selected range and parses ledgers before writing game records and a manifest. A partial batch may leave files. convert_to_concise normalizes logs. replay_validator validates then seeks and reports VP. Network freshness, remote formats and credentials are environmental assumptions. |

Implementation checks include `delivery_histories` (52 prefixes),
`navigation_prefixes_and_rejected_corrections_are_atomic` (10 readable
prefixes, five destinations), clock rollback, retries, seating, pass income,
WebSocket setup, the three scenario scripts, 70 archived ledgers and snapshot
round trips. The prefix tests check selected concrete commands and cards.
They do not establish equivalence for every command payload.
