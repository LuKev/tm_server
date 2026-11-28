# Terra Mystica

A React/TypeScript app and Go server for multiplayer Terra Mystica and replay
import. The offline, assigned-faction 1v1 AlphaZero engine is separate and runs
in Rust.

From `server/`:

```sh
bazel run //cmd/server:server
bazel run //:client_dependencies -- install
bazel run //:client_dependencies -- run dev
```

Run the server and client in separate terminals. Open the URL Vite prints.

- [Multiplayer and transport](MULTIPLAYER_TM_SPEC.md)
- [Replay notation](CONCISE_NOTATION_FORMAT.md) and [snapshots](SNAPSHOT_FORMAT.md)
- [Rust training, recovery, and verification](docs/terra-mystica-rust-migration.md)
- [1v1 rules](docs/tm-rules-contract.md) and [engine roadmap](docs/terra-mystica-1v1-remediation-plan.md)
- [AlphaZero paper](paper.pdf)

Terra Mystica was designed by Helge Ostertag and Jens Drögemüller and published
by Feuerland Spiele.
