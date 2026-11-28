# Native AlphaZero: search-teacher confirmation and transfer

This is a development experiment with the Rust 10×128 hex-CNN. The diagnostic
does not change the [AlphaZero objective](../paper.pdf), introduce an acceptance
gate into continual self-play, or use the final confirmatory suite. See the
[Rust migration guide](terra-mystica-rust-migration.md) for the normal runner.

## Search produces a stronger teacher

The first screen used 32 pairs per lineage and was inconclusive for seed 55.
This run used **128 new seat-swapped pairs per lineage**. Both sides loaded the
same cycle-4 checkpoint; the candidate used normal PUCT at 128 simulations and
the baseline used greedy raw policy. No root noise. Four single-threaded
Accelerate CPU workers ran the arenas on an Apple M5. Case seeds were
`202611290000 + 1000*lineage + block` for blocks 0–15 of eight pairs each.

| Lineage | Candidate W/D/L | Score | Paired 95% interval | Candidate visits |
| --- | ---: | ---: | ---: | ---: |
| 44 | 217/6/33 | 85.94% | 81.32–90.56% | 1,251,072 |
| 55 | 160/8/88 | 64.06% | 58.92–69.21% | 916,864 |

All 512 games finished naturally, and the 32 block reports passed the hash,
budget, terminal scoring, and completeness checks. Elapsed time was 36.0 min.
The fixed-sample interval was the mean of pair scores ± 1.98 standard errors;
the two lineages were not pooled. Both met the preregistered requirement of a
score ≥55% and an individual lower bound above 50%. These were not equal-compute
matches. They establish better play from search with frozen weights, not
stronger play from the next learner checkpoint.

## Frozen-replay transfer

From each tested parent, generate four 16-game shards with 128-simulation
self-play, temp 1, PUCT 1.5, and root Dirichlet weight .25/total concentration
10. Only natural terminal WDL labels and root visit counts enter training.
Replay seeds are `202611292000 + 1000*lineage + block` (blocks 0–3).

The diagnostic verifies digests, actor, seed schedule, legal move sets, visit
budgets and outcomes before splitting **48 training games and 16 validation
games**. It reports any canonical-state overlap between folds. The split seed
is `202611294000 + lineage`; the sample seed is `202611295000 + lineage`.
Both arms load the same parent weights and reset momentum identically. They
use SGD 0.0001, momentum .9, weight decay .0001, batch32, the same uniformly
sampled minibatch prefix, and one or four expected draws per training position.

An arm advances only if **both** lineages reduce held-out policy KL by ≥5%
relative to their parents and worsen held-out value MSE by ≤5%. If both arms
pass, select one expected draw per position. No validation positions are used
in SGD. If neither arm passes, do not run a child arena. For a passing arm,
compare each child to its parent at a common 32-simulation budget on 128 fresh
pairs per lineage (`202611296000 + 1000*lineage + block`); both lower paired
bounds must exceed 50% to establish transfer. Fitting is not itself evidence
of playing-strength gain.

### Result: no arm advanced

All 128 self-play games finished naturally and all eight replay shards passed
verification. Seed 44 had 3,084 training and 1,090 validation positions; seed
55 had 2,685 training and 1,043 validation positions. Neither lineage had a
canonical state shared between the folds.

| Lineage | Expected draws per position | SGD updates | Training policy KL reduction | Held-out policy KL reduction | Held-out value MSE change |
| --- | ---: | ---: | ---: | ---: | ---: |
| 44 | 1 | 97 | 2.77% | 3.23% | −3.28% |
| 44 | 4 | 386 | 2.98% | 3.13% | +7.40% |
| 55 | 1 | 84 | 0.84% | 0.68% | +0.18% |
| 55 | 4 | 336 | 1.57% | 0.76% | +40.61% |

No arm reached the 5% held-out KL reduction in either lineage. Four draws
also exceeded the permitted value error increase in both. The child arena
was not run, no checkpoint was promoted, and the final suite remains untouched.
This shows that search improved play, but this learner configuration did not
fit enough of the improvement to justify a strength test. It does not show
that a child would lose, or identify the model's capacity as the cause.

The next diagnostic is a bounded learning-rate comparison at one expected
draw per position, keeping the model, optimizer settings other than learning
rate, pure self-play, and evaluation budget fixed. Freeze the arms and gates
before running on a fresh whole-game split. Check per-head training and
validation curves together: the small training KL reductions make it
premature to spend more compute on replay reuse or a larger network.

### Tool and artifacts

From `server`, build and test the diagnostic with:

```sh
bazel test -c opt //rust_engine:transfer_smoke_test
bazel build -c opt //rust_engine:tm_az_transfer //rust_engine:tm_az_native
```

`tm_az_transfer replay` takes the parent checkpoint, embedded SHA-256, seed,
game count, simulation count, and output path. `tm_az_transfer fit` takes the
same parent identity, split and sample seeds, held-out game count, games per
shard, simulations, an existing output directory, then repeated
`SEED SHA256 SHARD` triples. It writes immutable `exposure-1.native` and
`exposure-4.native` checkpoint files. These load for arena evaluation only;
their lineage is not a continual run. The smoke test exercises both commands,
same-input recovery, duplicate-shard and wrong-seed rejection, and arena load.

The local run is under `artifacts/az/native-teacher-transfer-20261128/`.
`PROTOCOL.md` freezes the procedure; `frozen.sha256` and `fit-frozen.sha256`
pin executable and wrapper bytes. `TEACHER.json` links block outcomes to
checkpoint and runtime digests; `DATASET.json` records the verified replay
shards and `FIT.json` records both arms and the closed gate. Keep
checkpoint/replay artifacts out of Git.
Reopen completed work with the archived executable and leave failed attempts
preserved; never overwrite already published evidence.

SHA-256 of the local evidence:

| Artifact | SHA-256 |
| --- | --- |
| `TEACHER.json` | `0823b4550b8624a2b614652921d0e07034d24434fcd8827eed18971cf3ebb4c2` |
| `DATASET.json` | `e1c0615b1c137be200037d3b3073b426a1e312605b2a79bc3306662cf9d0c9f9` |
| `FIT.json` | `b2db856b8c059d5a6ab90c9f8c8df8e8522becb2455e12dbf2741a2ee929dac4` |
| `fit-source.tar.gz` | `e2932416049d267237e78f3a1845b8af3807f64c866ec96bd27ad2e5f25d24be` |
