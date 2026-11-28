# Working in this repository

Follow [AGENTS.md](AGENTS.md). Use Bazel from `server/` for Go, Rust, and
client checks. Keep shared working notes in `NOTES.md`.

The [README](README.md) routes to the multiplayer, replay, and offline training
guides. The Go web rules and Rust 1v1 engine serve different scopes; use the
differential tests when changing rules that affect both.
