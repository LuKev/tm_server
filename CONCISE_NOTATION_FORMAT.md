# Concise replay notation

The header supplies `Game`, `ScoringTiles`, `BonusCards`, `StartingVPs`,
and optional `Options`. After `Round N` and `TurnOrder`, actions are
chronological rows with faction columns separated by `|`. A dot joins one
player's compound actions; leech responses stay separate. The
[Rust notation parser](server/replay/lib.rs) defines parser behavior.

| Action | Notation |
| --- | --- |
| Setup dwelling / bonus | `S-F3`, `BON-SPD` |
| Dwelling / upgrade | `C4` (transform if needed), `UP-TH-C4` (`TH`, `TE`, `SH`, `SA`) |
| Transform without building | `T-C4` (home), `T-C4-Y`; colors `Br/Bk/Bl/G/Gy/R/Y` |
| Power actions | `ACT1` bridge (e.g. `ACT1-C2-D4`), `ACT2` priest, `ACT3` workers, `ACT4` coins, `ACT5/6` one/two spades; `ACTS-C4` spends a spade |
| Stronghold actions | `ACT-SH-D-C4` Witches, `ACT-SH-W` Auren, `ACT-SH-T-C4` Nomads (append building coordinate to build), `ACT-SH-S-C4` Giants, `ACT-SH-TP-C4` Swarmlings, `ACT-SH-2X` Chaos |
| Other specials | `ACT-BR-C2-D4` Engineers, `ACT-TOWN-C4` Mermaids, `ORD-3` Darklings, `ACT-FAV-E` favor, `ACT-BON-F` bonus card |
| Town / favor | `UP-TH-G7.TW8VP`, `FAV-F1` |
| Convert / burn | `C3PW:1W`, `BURN3`; resource codes `P/W/PW/VP/C` in that order |
| Cult / development | `->E3` priest to Earth 3-step slot, `+SHIP`, `+DIG` |
| Pass / leech | `PASS-BON-SPD`, final-round `PASS`, `L` / `DL` |
| Cultists reaction | `UP-TH-E6.+E` attaches Cultists' bonus to the action that triggered accepted leech |

Town codes encode the VP: 2 (two cult steps), 4 (shipping), 5 (six coins),
6 (eight power), 7 (two workers), 8 (one cult step), 9 (priest), 11 (VP only).
These are replay codes; tolerant import is not a strict move validator.

## Conversion

Run these commands from `server/` with the desired input path.

```sh
bazel run //replay:convert_to_concise -- --replay game.txt > concise.txt
bazel run //replay:replay_validator -- concise.txt
```

Omit `--replay` to combine consecutive actions into a row when reading
left to right preserves their order. A `# observation INDEX JSON` comment
records resource totals or resource changes at a zero-based action index.
Keep these comments for exact ledger playback. Handwritten logs can omit
them, in which case the replay estimates missing quantities. Validation
checks parsing, coordinates and playback. It does not prove move legality.
