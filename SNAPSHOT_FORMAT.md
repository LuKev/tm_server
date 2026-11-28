# Replay snapshots

Replay imports use a YAML-like snapshot notation. The
[writer](server/internal/replay/snapshot_generator.go) and
[parser](server/internal/replay/snapshot_parser.go) define the format.

| Section | Fields |
| --- | --- |
| Header | `Round` (0–6), `Phase`, `MapType`, `Turn`, `TurnOrder`, `PassOrder` |
| `Players` | Entries keyed by faction: `VP`, `Res`, `Keys`, `Shipping`, `Digging`, Fakir `Range`, `Cult`, structures, bridges, towns, bonus/favor tiles, stronghold action |
| `Map` | Terrain changes by axial coordinate, e.g. `4,5: Green` |
| `State` | Ordered `ScoringTiles`, bonus-card coins, favor/town counts, power-action status, `CultBoard` priest occupancies |

- Resources: `2w 1p 5c / 0/4/2` (workers, priests, coins, then power bowls).
- Cult order: Fire, Water, Earth, Air, e.g. `0/0/1/0`.
- Structures: `4,4:D, 5,-2:TP` (dwelling, trading house); other codes are
  `TE` (temple), `SH` (stronghold), `SA` (sanctuary).
- Bridge: `4,4-5,3`. Bonus and favor entries can carry `(Used)`.
  Stronghold status: `Available`, `Used`, or `None`.

These are web replay snapshots, not native Rust checkpoints. The full
historical example is recoverable with `git show b689fbd:SNAPSHOT_FORMAT.md`.
