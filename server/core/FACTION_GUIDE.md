# Faction rules

Define a faction’s wire ID, color, setup and resources in [setup.rs](setup.rs).
Keep the trained base-game order in `Faction::ALL` stable. Multiplayer uses
`Faction::PLAYABLE`. Share costs and income through [economy.rs](economy.rs)
and apply faction decisions in [game/variants.rs](game/variants.rs).
Register their wire parameters in [web/play.rs](../web/play.rs).

From `server/`, check setup, actions and the assigned 1v1 profile with
`bazel test //core:all //web:all //rust_engine:rules_parity_test`.
See the [rules contract](../../docs/tm-rules-contract.md).
