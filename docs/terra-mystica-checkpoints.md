# Checkpoint storage and restore

Active runs use local `artifacts/az/`. Back up retained checkpoints to the
private [Terra Mystica AI Drive folder](https://drive.google.com/drive/folders/1s70-PJaQogduYvCB7noQb8YAlm71QViU).
Neither Git nor `/tmp` is checkpoint storage. Run only a pinned local copy.
No native checkpoint has been promoted.

| Package | Contents | SHA-256 of joined archive |
| --- | --- | --- |
| `tm-native-pilot-20261127-seed-44.tar.gz` | Cycles 0–4, replay, runtime, protocol and reports | `6915b2e971a4e80cb8432f7d0ccec0763523dde8fcbd5727690e43ba8249d64e` |
| `tm-native-pilot-20261127-seed-55.tar.gz` | Same contents, independent lineage | `acdce10b99180e3f5a4c9d763ff34021ed5bbe404741e50cb43938fd8e504d7f` |
| `tm-native-transfer-20261127.tar.gz` | Diagnostic children, replay, manifests, runtimes and arena/fit evidence | `fecd3379401d3a31f81ca8ade6ccf432a09ea25702aef18007334d97886a0775` |

All six Drive parts matched their local SHA-256 on download. Both restored
pilot runs verified through cycle 4 (128 natural games and 400 updates each).

Download both `.part-aa` and `.part-ab` for the named archive. In a new
restore directory, join in that order, check the SHA-256 above, and extract:

```sh
archive=tm-native-pilot-20261127-seed-44.tar.gz
cat "$archive.part-aa" "$archive.part-ab" > "$archive"
shasum -a 256 "$archive"
tar -xzf "$archive"
shasum -a 256 -c runtime.sha256
./tm_az_native verify seed-44
```

For transfer reproduction, copy the pilot cycle-4 weights to
`seed-44.native` and `seed-55.native` in the transfer directory and check
`frozen.sha256` and `fit-frozen.sha256`. These diagnostic children load in
arenas but cannot advance the original training lineage.

For new results, retain the pinned binary, manifest, full committed replay
and weights including optimizer state, hashes, and paired reports.
Verify remote downloads against the local hashes before considering a
backup complete. Do not change Drive sharing or overwrite earlier packages.
