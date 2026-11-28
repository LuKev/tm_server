# Native search and frozen-replay transfer

Development experiments on two 10×128 Rust hex-CNN lineages. No final
confirmation, model promotion, or change to the [AlphaZero objective](../paper.pdf).

## Search versus raw policy

Same cycle-4 weights on both sides; greedy play without root noise. Use 128
new seat-swapped pairs/lineage (512 natural games total), 128 simulations
against policy-only. Case seed per eight-pair block:
`202611290000 + 1000*lineage + block` for blocks 0–15.

| Lineage | W/D/L | Score | Paired 95% interval | Search visits |
| --- | ---: | ---: | ---: | ---: |
| 44 | 217/6/33 | 85.94% | 81.32–90.56% | 1,251,072 |
| 55 | 160/8/88 | 64.06% | 58.92–69.21% | 916,864 |

The 32 blocks passed digest, budget and terminal checks. Four single-thread
Accelerate workers on Apple M5 took 36 min. Mean pair score ±1.98 standard
errors; lineages were not pooled. Each passed ≥55% and lower bound >50%.
This compares playing budgets, not equal compute or the next checkpoint.

## Fit on frozen self-play

Per parent, four 16-game shards at 128 simulations, PUCT 1.5, temperature 1,
root noise weight .25/concentration 10. Train on visits and WDL only. Seeds:
`202611292000 + 1000*lineage + block`; split `202611294000 + lineage`;
sampling `202611295000 + lineage`. Split 48/16 whole games; no canonical
train/validation overlap. Seed 44 had 3,084/1,090 positions; seed 55 had
2,685/1,043. All eight shards verified.

Use batch 32, SGD 0.0001, momentum .9, weight decay .0001, reset momentum,
and match the minibatch prefix. Compare one and four expected draws/position.

| Seed | Draws | Updates | Training KL reduction | Held-out KL reduction | Held-out MSE change |
| --- | ---: | ---: | ---: | ---: | ---: |
| 44 | 1 | 97 | 2.77% | 3.23% | −3.28% |
| 44 | 4 | 386 | 2.98% | 3.13% | +7.40% |
| 55 | 1 | 84 | 0.84% | 0.68% | +0.18% |
| 55 | 4 | 336 | 1.57% | 0.76% | +40.61% |

Neither arm reduced held-out policy KL by 5% in both lineages; 4× reuse also
exceeded the 5% value MSE allowance. No child arena ran. This is a failed
transfer gate, not proof a child would lose or the model needs more capacity.
Test learning rates at one exposure on fresh whole-game folds next; only
arena-test a passing child at a common 32 simulations.

## Reproduce

Build `//rust_engine:tm_az_transfer` with Bazel. It verifies frozen inputs
and publishes immutable diagnostic weights, not a continual run. Historical
CLI and protocol: `b689fbd:docs/terra-mystica-native-alphazero-teacher-transfer.md`.
Full reports, pinned executables and scripts are in the
[Drive archive](terra-mystica-checkpoints.md), locally
`artifacts/az/native-teacher-transfer-20261128/` (UTC artifact date).

| Report | SHA-256 |
| --- | --- |
| `TEACHER.json` | `0823b4550b8624a2b614652921d0e07034d24434fcd8827eed18971cf3ebb4c2` |
| `DATASET.json` | `e1c0615b1c137be200037d3b3073b426a1e312605b2a79bc3306662cf9d0c9f9` |
| `FIT.json` | `b2db856b8c059d5a6ab90c9f8c8df8e8522becb2455e12dbf2741a2ee929dac4` |
| `fit-source.tar.gz` | `e2932416049d267237e78f3a1845b8af3807f64c866ec96bd27ad2e5f25d24be` |
