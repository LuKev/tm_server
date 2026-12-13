# Continual self-play: checkpoint strength

**Correction, Dec 12:** the archived cross-checkpoint search results below
are historical, not valid independent-agent tests. The arena selected a
network by leaf owner inside each search, so a tree could mix opponents'
predictions. Commit `8ab582b` binds the model to the root owner. Same-network
self-play, stored weights and read-only loss metrics are unaffected.
See the [corrected matches](terra-mystica-self-play.md).

Frozen before play on 2026-11-29. This is a fixed-budget development
experiment, not a test of a final engine against humans.

## Training

[AlphaZero, Eq. 1](https://arxiv.org/pdf/1712.01815) supplies the policy target
(MCTS visits), value target (natural WDL) and joint loss. Each arm plays with
its latest weights. No arena gate, warm start, reward shaping or outside
data. [OpenSpiel](https://github.com/google-deepmind/open_spiel/blob/master/open_spiel/python/algorithms/alpha_zero/alpha_zero.py)
likewise evaluates separately. The local synchronous cadence is comparable to
[KataGo's single-machine example](https://github.com/lightvector/KataGo/blob/master/SelfplayTraining.md);
its settings are not imported.

- Two fresh training seeds, 1741 and 1742. Within each seed, control SGD
  0.0001 and candidate 0.0003 start with identical random parameters and
  matching start and sampling streams; momentum .9 and decay .0001.
  0.0003 is the nearest higher rate from the [previous sweep](terra-mystica-learning-rate.md);
  that screen found no strength evidence and did not select it for play.
- Keep the native 10×128 model and 100 batch-32 updates/cycle. Four cycles,
  16 new games/cycle and a rolling window of four cycles. Use 128 simulations
  in self-play, the budget whose [search beat raw policy](terra-mystica-native-alphazero-teacher-transfer.md).
  This does not assume 128 is better for learning than 32. The 16-game block
  keeps actor work within four local workers at the previously measured shard
  size. 256 natural training games and 1,600 updates total.
- Track policy KL (policy cross-entropy minus frozen target entropy) and
  WDL MSE at cycles 0–4 on two fixed, disjoint-from-training 16-game shards:
  block 0 of each older LR lineage. Score against each shard separately.
  These are diagnostics, not a measure of strength or a selection gate.

## Evaluation

Use the fixed-budget checkpoint comparisons of [ELF OpenGo §4](https://proceedings.mlr.press/v97/tian19a/tian19a.pdf)
and the [Fishtest paired scoring unit](https://official-stockfish.github.io/docs/fishtest-wiki/Fishtest-Mathematics.html).
Both seats receive 32 simulations, the earlier native pilot's evaluation
budget. Play both model assignments on each base setup with no root noise.
Count a draw as half a point. One setup, not a game, is one observation.

- Primary, separately per seed: candidate C2 vs C0 and C4 vs C2 (64 pairs
  each). Evidence of repeated improvement requires all four point estimates
  and lower interval limits above equal score (50%). This is a conjunction,
  not a search for any favorable result.
- Descriptive, separately per seed: control C2 vs C0, C4 vs C2 and C4 vs C0,
  and candidate C4 vs control C4 (32 pairs each). The control comparisons
  separate learning from evidence specifically for the rate change.
- Compare with fixed samples, no early stopping or retuning, no pooling of
  seeds. Use the standard approximate [95% Student-t interval](https://www.itl.nist.gov/div898/handbook/eda/section3/eda352.htm)
  on mean pair score, using pair standard deviation, plus distribution-free
  Hoeffding intervals as a sensitivity check. All primary comparisons have
  64 pairs; historical 32-simulation pilot pair SDs .239–.305 imply about
  8.5–10.8 percentage points detectable per comparison at 80% power by the
  normal planning approximation. Smaller gains or a null result may be
  inconclusive, especially for the four-way replication claim.
- For each seed, use seed `202611290000 + 1000*seed + 100*contrast + block`
  for eight-pair blocks. Contrast IDs in the order above are 0–5. The native
  reserved suite remains untouched. Arena/source/teacher digests, results
  by setup, wall time, visits and natural-completion audits are preserved.

Total: 1,024 arena games in 512 independent setup draws, four workers. All
matches are scheduled independently of KL. No promotion from this run.
Use the same pinned binaries and runner to resume; do not replace artifacts.

## Dec 12 correction: no replicated CNN gains

The corrected executable (SHA-256
`85997a3465e7d2dcb41bb1abe3fbfef7f821775b797bc050a3cde14cc56c5634`)
replayed the four primary comparisons with the same checkpoints, seeds,
seat swaps and budgets. All 512 games finished naturally. The winner or
draw changed in 187 games. Below are paired 95% Student-t intervals
as planned; the conservative Hoeffding intervals all include 50%.

| Seed | Later vs earlier | W/D/L | Score [interval] | Changed outcomes |
| --- | --- | --- | --- | ---: |
| 1741 | C2 vs C0 | 76/3/49 | 60.5% [53.4, 67.7] | 40 |
| 1742 | C2 vs C0 | 54/2/72 | 43.0% [35.4, 50.6] | 43 |
| 1741 | C4 vs C2 | 71/3/54 | 56.6% [49.9, 63.4] | 42 |
| 1742 | C4 vs C2 | 78/5/45 | 62.9% [55.9, 69.9] | 62 |

The old 32.8% regression claim is withdrawn. Neither interval of training
shows a clear gain on both seeds. Only primary matches were rerun; the
old secondary contrasts are invalid. See `correction_analysis.py` in
`artifacts/az/iterative-20261212/`.

## Superseded arena results (historical only)

All 16 training cycles and 1,024 natural arena games completed. The audit
verified 17,801 train positions, 1,600 SGD updates, exact actor/checkpoint
ancestry, and no canonical-state overlap with either diagnostic shard.
The arena used 91,393 decisions and 2,924,576 total search visits. Total
wall time was 73.9 minutes on the four CPU workers.

Scores are win plus half draw, with paired 95% Student-t intervals.

| Comparison | Pairs per seed | Seed 1741 | Seed 1742 |
| --- | ---: | ---: | ---: |
| Candidate C2 vs C0 | 64 | 46.9% [39.8, 54.0] | 53.1% [45.3, 61.0] |
| Candidate C4 vs C2 | 64 | 56.3% [48.8, 63.7] | 32.8% [25.4, 40.2] |
| Control C2 vs C0 | 32 | 47.7% [37.8, 57.5] | 71.1% [60.3, 81.9] |
| Control C4 vs C2 | 32 | 34.4% [24.7, 44.0] | 51.6% [41.6, 61.5] |
| Control C4 vs C0 | 32 | 38.3% [26.0, 50.6] | 58.6% [48.2, 69.0] |
| Candidate vs control at C4 | 32 | 63.3% [53.0, 73.5] | 50.8% [37.3, 64.2] |

For candidate 1742, C2→C4 policy KL rose from
0.1650 to 0.1739 on the seed-44 shard but fell from 0.3971 to 0.3681 on
the seed-55 shard. Value MSE fell on **both** shards (1.0682→0.8728 and
1.0846→0.6715). All 40 checkpoint/shard scores were
reported, never used to select matches or training checkpoints.

Read-only replay inspection found that this lineage's cycle-3 replay
(generated by C2) had 38.75 decisions/game vs 68.88 in cycle 1, and four ordinary
transform-and-build moves vs 16 in the same 16-game count. The control
1741 replay also shortened in cycle 4. These are behavioral clues, not
a causal test.

Full W/D/L, per-pair VP, confidence sensitivity, source/weights IDs, replay
audit, and the complete KL/MSE curves are in
`artifacts/az/continual-strength-20261129/SUMMARY.json` (SHA-256
`2140cbc06fd58f991925a5d0ed5df2d423601707736cd33a2abcab4af34e6927`).
Packs and restore instructions: [checkpoint storage](terra-mystica-checkpoints.md).
The reserved suite was not used, and neither rate was promoted.
