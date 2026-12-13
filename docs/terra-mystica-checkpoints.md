# Checkpoint storage and restore

Active runs use local `artifacts/az/`. Back up retained checkpoints to the
private Terra Mystica AI Drive folder.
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

## Dec 12 on-policy actors

For play, obtain the results archive from private storage.
It contains the two `inventory-SEED-4096.play` files (304,510 bytes
each), executable `width` for Apple Silicon, raw reports and `RESULTS.json`.
See [move selection](terra-mystica-self-play.md#run-from-server) for
building from source or playing a match. Local directory:
`artifacts/az/iterative-20261212/`. No game server change is required.

Each pg1–pg4 archive includes both seeds (121201, 121202), weights, Adam moments,
complete move tapes, the pinned Apple Silicon executable and runner.
Extract each into its own directory. All segments through 2,048 updates
are included. To verify from uniform play, run `python3 train.py verify`
for the linear actor
or `python3 advantage.py verify` for the baseline actor.
These commands replay training, not just a hash scan. Use the included
binary for reproduction; a newer native runner can load a model for play.

Downloaded SHA-256, `tm-policy-20261212-*.tar.gz`:

| Suffix | Hash |
| --- | --- |
| results | `a22ecafc48943cabe2670b0eb07e6cc1f18d1ce67e3b3e9327b93125bd566bf5` |
| pg1 | `b03fb58f3e9b7fd41238b6b10acde27210b1bd9157200f16b7366b833bb9ace7` |
| pg2 | `96c71249d61ae24f059839afb45ab8d95a582cca4a7c91072983cc65cd25d26e` |
| extended | `8ec725247c080122d41a879a65f07c56c0ad14f394366c9a930b146996866c0d` |
| pg3 | `9c145f9914b52238a572845cac7b0dd699a3a6b41b0ecea57e3c78318c934636` |
| pg4 | `e9603bdca11997d40e3db55154affa86a90ee390dc2e5fc3948e655aa9bbd34b` |
| scale | `dc4022c8cf418025a4b973aca3b9fa7ac2f74471b0a887f0ea8373a79256cdf9` |
| deep | `e2832344f89cc7ead3cd002b479f7f6bf485bb1ce13978a23b8249dd0f79f8ef` |
| replication | `f432c884046795b543bf6ecf7eef214a42c5df6f3aa147a2cf03418218b7152a` |

The `extended` archive continues pg2 through 4,096. Restore its two
`long-*` directories and `verify_extension.py` beside pg2, then run
`python3 verify_extension.py` after checking the parent segments.
Use `python3 local.py verify` for pg3 and `python3 inventory.py verify`
for pg4. Their checkpoints are in `pg3-SEED/STEP` and `pg4-SEED/STEP`.
Place `scale-*` and `scale.py` next to pg3 and `deep-*` and `deep.py`
next to pg4. Check their 3,072 and 4,096 segments with
`python3 scale.py 121201 verify` or `python3 deep.py 121201 verify`;
repeat with 121202. These scripts check existing snapshots; omitting
`verify` requests new training.

The replication archive is separate: `python3 replicate.py verify`
regenerates both fresh seeds (82501/82502) through update 1,024. Run
`python3 replicate.py score` for the fixed 32-simulation comparisons.
With no reports in the directory, score runs all 1,024 matches.

Audit summary: 66 published segments, 1,966,080 training games,
242,941,994 decisions; 234 arena blocks, 152 comparisons, 63,232 natural
evaluation games. The 31,616 evaluation start seeds were distinct from
the 655,360 unique training start seeds (recipes share streams). This
checks seeds, not uniqueness of every game state. No final suite use.
The replications regenerated training byte-for-byte. Other lineages
passed frame, parent, tape, terminal-record and optimizer checks.

For `python3 results.py verify` restore the evidence directory including
all move tapes from the training packs. Keep the November 29 candidate
folders in the sibling `continual-strength-20261129/` for CNN IDs.
Use the scripts from results, not older copies in training archives.
The summary SHA-256 is
`2221587d6fb4db89e79d06ab32790333a6c9d963f8d558484d220f1b0cd2fa43`.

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
The results archive includes
that receipt and all arena stdout, metrics and audits (verified SHA-256:
`069e44fce2aedb9ed6a77306cf34600bb115b9c4a983341f18496645da799533`).

Extract the runtime and both archives for a lineage into a fresh directory.
Run the archived binary with `run SEED_ARM_DIR --cycles 4` to recreate the
local lease and verify the already complete history, then
`verify SEED_ARM_DIR` for the game and update counts.
