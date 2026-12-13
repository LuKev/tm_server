# Terra Mystica

The React and TypeScript client connects to a Rust server for multiplayer
Terra Mystica and replay import. The offline 1v1 engine trains by direct
policy gradients or AlphaZero and shares the [Rust rules](server/core/)
with the server.

From `server/`:

```sh
bazel run //cmd/server:server
bazel run //:client_dependencies -- install
bazel run //:client_dependencies -- run dev
```

Run the server and client in separate terminals. Open the URL Vite prints.

- [State machines, invariants and verification scope](docs/invariants/README.md)
- [Rust server and verification](docs/rust-server-migration.md)
- [Multiplayer and transport](MULTIPLAYER_TM_SPEC.md)
- [Replay notation](CONCISE_NOTATION_FORMAT.md) and [snapshots](SNAPSHOT_FORMAT.md)
- [Rust training, recovery, and verification](docs/terra-mystica-rust-migration.md)
- [Direct self-play: results, training, and move selection](docs/terra-mystica-self-play.md)
- [1v1 rules](docs/tm-rules-contract.md) and [engine roadmap](docs/terra-mystica-1v1-remediation-plan.md)
- [AlphaZero paper](paper.pdf)

Terra Mystica was designed by Helge Ostertag and Jens Drögemüller and published
by Feuerland Spiele.
