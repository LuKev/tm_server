# Rules evidence

The [1v1 contract](tm-rules-contract.md) defines the supported rules and
explicitly labels two tentative interpretations. The [publisher rulebook](https://www.feuerland-spiele.de/fileadmin/game/Terra_Mystica/Terra_Mystica_rules_EN_Web.pdf)
and user-adjudicated cases supply expectations; implementation agreement is
not an independent rulebook proof.

| Check | Coverage |
| --- | --- |
| Rust engine and captured reference traces | Faction setup and income; terrain and bridge geometry; legal construction/reactions; cult top keys and priest capacity; round cleanup and final scoring |
| Boundary fixtures | Atomic power spades, leech before rewards, Chaos consecutive turns, Mermaid town anchors, simultaneous rewards, priest refusals and value-decision ownership |
| Archived play | 19 natural games, 1,424 decisions, all 14 factions in both seats; compare the replayed positions and actions. Archive support means accepting recorded legal moves, not proving the complete legal set. |
| Bounded models | [EveryState](invariants/README.md) checks specified invariants for search, power, replay publication, cult, setup, rounds, construction and checkpoint sequencing. |

Use the [validation commands](terra-mystica-rust-migration.md). No large
external 1v1/Fakirs corpus is required; more independent coverage remains
useful. The historical audit and fault injections are available at
`b689fbd:docs/terra-mystica-rules-conformance.md`.
