# Rules evidence

The [1v1 contract](tm-rules-contract.md) defines the supported rules and
explicitly labels two tentative interpretations. The [publisher rulebook](https://www.feuerland-spiele.de/fileadmin/game/Terra_Mystica/Terra_Mystica_rules_EN_Web.pdf)
and user-adjudicated cases supply expectations; implementation agreement is
not an independent rulebook proof.

| Check | Coverage |
| --- | --- |
| Rust engine and captured reference traces | Faction setup and income; terrain and bridge geometry; legal construction/reactions; cult top keys and priest capacity; round cleanup and final scoring |
| Boundary fixtures | Atomic power spades, leech before rewards, Chaos consecutive turns, Mermaid town anchors, simultaneous rewards, priest refusals and value-decision ownership |
| Archived play | 19 games, 1,424 decisions, all 14 factions in both seats. Historical setup and game traces include illegal passes. Only the test-only `archive_core` reproduces their former pass rules; these traces do not validate today's legal sets. |
| Bounded models | [EveryState](invariants/README.md) checks specified invariants for search, power, replay publication, cult, setup, rounds, construction and checkpoint sequencing. |

## Dec 19 review

Reviewed the 20-page English v3.0 rulebook: components and setup (1–8),
income, actions and reactions (8–14), towns, cleanup and scoring (14–16),
power actions, tiles, cards and all base factions (17–20). This is a
targeted code audit, not proof of every interaction or faction-board cost.

- Page 14: reject immediate bonus-card retakes. Round 6 scores the old
  card without taking a new one. Banked coins matter for resource VP
  (p. 16). Native tests enumerate accepted and rejected choices across
  six rounds, both profiles, including a six-coin card. Solo tests submit
  invalid choices to all three levels, then finish the same games.
  The TLA+ `LegalExchange` invariant failed in the initial state with
  retakes enabled and in round 6 with only the final-pickup bug left.
  EveryState and TLC each checked all 1,848 corrected round states.
  The model covers card choices; the Rust tests check wallet and VP effects.
- Pages 12, 18, 20: cap favor stock at one or three copies. Limit mandatory
  choices to distinct eligible tiles, including Chaos Magicians with fewer
  than two left. Test depletion with two and four players.
- Pages 14–15 and the agreed simultaneous-rewards rule: a Sanctuary can
  immediately qualify three buildings as a town. Test both orders of
  favor and town rewards, including which cult receives the sole key.
- Profile choices, not regressions: assigned factions start at 20 VP
  rather than p. 20's variable values. The optional Temple/Priest scoring
  tile is outside training; multiplayer follows the 4 VP icon, not the
  conflicting 5 VP prose on p. 18.
- Unresolved: p. 13 describes sacrificing power for immediate use; the
  engine allows a standalone burn. Page 20 describes a one-for-one
  Darkling ordination; the engine can spend workers beyond remaining
  priest capacity. Confirm competitive conventions before changing these.

Use the [validation commands](terra-mystica-rust-migration.md). No large
external 1v1/Fakirs corpus is required; more independent coverage remains
useful. The historical audit and fault injections are available at
`b689fbd:docs/terra-mystica-rules-conformance.md`.
