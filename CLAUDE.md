# Working in this repository

Follow [AGENTS.md](AGENTS.md). Use Bazel from `server/` for Rust and client
checks. Keep shared working notes in `NOTES.md`.

The [README](README.md) routes to the multiplayer, replay, and offline training
guides. The web server and offline 1v1 engine share the Rust rules core. Run
the [reference tests](docs/terra-mystica-rust-migration.md#validate) when
changing shared rules.
