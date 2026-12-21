# Terra Mystica

The React client supports multiplayer, solo games and replays. The
[server](docs/rust-server-migration.md) and [self-play engine](docs/terra-mystica-self-play.md)
share the [Rust rules](server/core/).

The server requires private model exports in `server/web/models/`.
From `server/`, run the server and client in separate terminals:

```sh
bazel run //cmd/server:server
bazel run //:client_dependencies -- install
bazel run //:client_dependencies -- run dev
```

Open the URL Vite prints.

Terra Mystica was designed by Helge Ostertag and Jens Drögemüller and published
by Feuerland Spiele.
