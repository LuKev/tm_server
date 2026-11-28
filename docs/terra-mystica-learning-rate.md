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
