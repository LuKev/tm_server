# Native learning-rate screen

Run after the [teacher and transfer diagnostic](terra-mystica-native-alphazero-teacher-transfer.md).
Test whether a larger SGD step learns a stronger policy without degrading
the value head. Keep the 10×128 model and [AlphaZero targets](../paper.pdf).

- Parents: cycle 4 from seeds 44 and 55. Pin both checkpoints, executables,
  source commit and protocol. Run Accelerate CPU with one thread per worker.
- Generate fresh self-play: four 16-game shards/parent, 128 simulations,
  PUCT 1.5, temperature 1, Dirichlet .25/total concentration 10. Use
  `202611305000 + 1000*lineage + block` for blocks 0–3. No expert data or
  curated starts. Verify all 128 games and replay hashes.
- Split 48/16 whole games (`202611306000 + lineage`); reject shared canonical
  states. One expected draw per training position, batch 32, same minibatch
  stream (`202611307000 + lineage`), reset momentum, joint policy/WDL loss.
  SGD momentum .9, weight decay .0001. Rates: .0001, .0003, .001, .003, .01,
  .03. Larger rates also multiply the SGD decay step; no optimizer changes.
- Pick the **smallest** rate that reduces held-out policy KL by at least 5%
  and increases value MSE by at most 5%, both relative to the parent in
  both lineages. Report training and validation separately. No passing arm
  means no arena or rate adoption.
- If a rate passes, compare its child to its own parent at 32 simulations
  on both sides: 128 fresh seat-swapped pairs/lineage, eight pairs per block,
  `202611308000 + 1000*lineage + block` for blocks 0–15. Greedy, no root
  noise. Require normal termination, matching IDs and visit budgets, and
  a separate lower paired 95% bound above 50% in each lineage
  (mean pair score ±1.98 standard errors). Do not pool.

Even a passing arena proves one frozen learner step, not a sustained
learning curve. Next test the selected setting across multiple continual
cycles and fresh lineages before scaling the model. Keep the reserved
confirmation suite untouched.

Use Bazel to build `//rust_engine:tm_az_transfer` and `//:run_az_cycles`.
`tm_az_transfer fit` takes the fixed parent, split/sample seeds, whole-game
validation count, shard budgets, comma-separated rates, output directory and
repeated `SEED SHA SHARD` triples. It writes arena-only `lr-RATE.native`
checkpoints; it cannot advance a continual run.

## Result: no rate advanced

The sweep used 7,735 positions from 128 natural games in 19.4 minutes
(replay plus fitting, four single-threaded Accelerate replay workers and two
learner workers). Seed 44: 3,089 training / 1,079 validation positions,
97 updates per rate. Seed 55: 2,667 / 900, 84 updates per rate. No canonical
state crossed the folds. All twelve children had finite, distinct learned
weights and verified parents, optimizer settings and replay digests.

| SGD rate | 44 train KL reduction | 44 held-out KL reduction | 44 held-out value MSE change | 55 train KL reduction | 55 held-out KL reduction | 55 held-out value MSE change |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| .0001 | 3.95% | 0.94% | −8.33% | 0.30% | 0.71% | −0.29% |
| .0003 | 3.87% | 1.44% | −6.30% | 0.46% | 0.67% | +0.73% |
| .001 | 3.82% | 1.05% | −13.41% | 0.37% | 1.25% | +5.18% |
| .003 | 3.72% | 1.14% | +11.99% | −0.51% | 1.08% | +19.06% |
| .01 | 3.39% | 1.01% | +113.65% | 0.04% | 1.62% | +146.61% |
| .03 | 3.08% | 0.82% | +113.65% | −0.18% | 1.53% | +139.05% |

Larger steps did not materially improve even training policy fit. At .01
and .03, held-out value errors matched constant ±1 predictors to reporting
precision, consistent with saturation. No rate cleared the fit gate; no
child arena ran, no checkpoint was promoted, and no strength gain was shown.
These are descriptive fold metrics, not independent match results.

Next: measure policy/value gradient norms and alignment through the shared
trunk on fixed native minibatches. On the same pure self-play targets, use
a small policy-only fitting control to check whether the policy path can
learn without value gradients. Keep it diagnostic; do not change the joint
training objective or scale width on its result. A revised joint learner
still needs held-out transfer, an equal-budget arena, and then replicated
continual-cycle gains.

The [Drive archive](terra-mystica-checkpoints.md) retains the pinned run and
all arms. Local reports: `artifacts/az/native-lr-screen-20261128/`.
`FIT.json` SHA-256: `fd5edd211732056189c63fd98b8581545ff6c72fe47669fdb86eccd77a8fdc5c`.
