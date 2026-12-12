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

## Learning-rate sweep

The [sweep](terra-mystica-learning-rate.md) saved twelve diagnostic weights.
Extract the evidence and six weight archives into the same new directory;
these archives do not need joining. Copy the two pilot cycle-4 files in as
`seed-44.native` and `seed-55.native`. Run `python3 audit_fit.py` to verify
weight, replay and outcome coverage without training. All seven downloaded
archives matched their SHA-256, and a local restore reproduced the audit.

Each filename begins with `tm-native-lr-20261127-` and ends in `.tar.gz`.
Low contains rates .0001/.0003, medium .001/.003, high .01/.03.

| Archive suffix | SHA-256 |
| --- | --- |
| `evidence` | `7e8d3cacf698677c790d8707b05006d0226261731c5092ca75cc08f133e9811c` |
| `seed-44-low` | `cc58f2fc5f38d247c21771349a113bdd5817b42ddd4cf5d6e9d17b9a6f5837ba` |
| `seed-44-medium` | `30414f0a0372ace48feda2411e95e5355dbea389a97fcf267869b56231d02f99` |
| `seed-44-high` | `5ab1258f189aab3aeb01ac250fda7a7c17a3b9d609f4889fc9de73440d960fec` |
| `seed-55-low` | `51940ccec5dd739f8bfdafd117ce18a204c54be1949cdbf16cdc45105faa5395` |
| `seed-55-medium` | `c33ddbcf50bd3f2a7d196c70f9dfc7660889ce5895c037d14ab5cf51f59aea29` |
| `seed-55-high` | `c95294c5e16131ba5daf1861e4e4b8b3a64dc0367c3ac22916b0870f5c034db6` |

## Continual-strength experiment

The Drive folder holds `tm-continual-20261129-runtime.tar.gz` and two
checkpoint archives per arm (`c0-c2`, `c3-c4`). The pinned binary and all
eight checkpoint archives matched SHA-256 on download; all four local
restores passed native verification through cycle 4. Read the experiment's
`DRIVE-CHECKPOINTS.json` for exact package names, digests and file links.
The [results archive](https://drive.google.com/file/d/15P_4RPq2kIjDwQmHuwRCftChLN4gA5yG/view?usp=drivesdk) includes
that receipt and all arena stdout, metrics and audits (verified SHA-256:
`069e44fce2aedb9ed6a77306cf34600bb115b9c4a983341f18496645da799533`).

Extract the runtime and both archives for a lineage into a fresh directory.
Run the archived binary with `run SEED_ARM_DIR --cycles 4` to recreate the
local lease and verify the already complete history, then
`verify SEED_ARM_DIR` for the game and update counts.
