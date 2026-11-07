# End-to-end learning debug plan — 2026-11-07

## Objective and interpretation

Find the first failing boundary in the actual Terra Mystica learning loop, repair
confirmed defects, and demonstrate an improvement chain before scaling. A plan
cannot guarantee a stronger model; it can require reproducible evidence and
prevent inconclusive measurements from being called success.

The chain is: correct game/decision semantics → identical checkpoint predictions
in the actor → useful search policy → learnable targets → stronger child → better
subsequent self-play. The October fitting results do not prove this chain. This
document refines R5 of the remediation plan; R6/scaling remains gated.

## Non-negotiable controls

- Pure self-play training: ordinary legal starts, random-initialized lineages,
  original search-visit and terminal WDL targets. No expert targets, oracle
  training, reward shaping, curated actor starts or special replay balancing.
- Diagnostic fixtures, exact solutions and value substitutions are tests only.
  Their outputs must not enter replay or adopted checkpoints.
- Reuse existing commands/tests; no framework rewrite or CNN enlargement.
- Bazel only for execution/build/tests. No simultaneous GPU experiments.
- Immutable input/output manifests, checkpoint and source hashes, exact command
  arguments, separate seed results and explicit failed/incomplete reports.
- Review correctness and simplicity adversarially after each stage. Read this
  plan before advancing. Fix a failing earlier boundary before interpreting later
  results. Never overwrite or restart October queues.
- Keep the final confirmatory suite untouched. Development comparisons do not
  become independent confirmation by being rerun.

## D0 — Freeze baseline and reproduce the current system

Inputs are seed44 and seed55 arm-A cycle4 checkpoints and their cycle1 replay
under `artifacts/az/r5-budget-comparison-20261014/`. Resolve each latest reference
once and record the checkpoint's content hash/model ID. Original replay source
is `f1cf73f4983857bcc640aec6c1ba571b53b2864c`; diagnostic source is recorded
separately. Do not mislabel a newly built tool as that historical source.

Outputs go into a new `artifacts/az/end-to-end-20261107/` tree. Preserve existing
artifacts. Record active processes before launching anything. Rerun Go AZ and
Python regression tests, plus all new diagnostic tests. Success means regression
and lineage integrity, not strength.

## D1 — Verify checkpoint-to-actor numerical identity

For each seed, choose four shards uniformly without replacement from sorted
cycle1 paths using RNG1107; choose four plies uniformly per shard using the same
RNG. This is a declared hierarchical sample of16 states, not a globally uniform
position sample. Include forced decisions when sampled. Freeze references before
evaluation. Do not select by losses, actions or outcomes.

Compare the actual trained checkpoint through:

1. Direct CPU model loading, then a second fresh load of the same saved artifact.
2. Direct CPU/MPS inference with individual and ragged batches.
3. The real Go `PythonEvaluator` process, using fully replay-reconstructed game
   positions and canonical action identities, on CPU and MPS.
4. Reversed action order, changed batch composition and repeated-state batches;
   map outputs back by exact action identity before comparing.

Compare every legal logit and value, not only the chosen action. CPU tolerances:
atol=rtol=2e-5; MPS/cross-device: atol=rtol=2e-4. Require finite outputs, exact
state/action identity and matching model/checkpoint hashes. Publish maximum
errors for completed comparisons; fail fast with the first failing comparison
and explicitly incomplete coverage. Do not relax tolerances after observing a
failure; isolate device, batching, serialization or loading first. Reject source
or input drift during a run. No checkpoint is written by this diagnostic.

Gate: both seeds pass all comparisons. A failure blocks search/learning claims
until localized, repaired and rerun in a new output location.

## D2 — Verify search semantics and isolate value effects

First rerun the existing deterministic search fixtures: same-player consecutive
decisions, opponent reactions/leech, exact terminal WDL, root visit accounting,
legal action permutations, noise/tie reproducibility and known winning actions.
Use real replay reconstruction to check complete legal action lists and every
chosen transition through natural termination for D1's sampled games.

Then reuse `az_probe` on the first sampled ply of each of D1's four shards per
seed. Freeze this choice before inspecting results. Run budgets8/32/128 with
search seeds1107 and2207, noise off and on (epsilon0.25,total concentration10).
The existing normal and zero-learned-value modes are diagnostic interventions;
terminal outcomes stay exact. Record priors, visits, Q, selected action and all
one-step child values/decision owners. Do not interpret simulations as depth.

Measure root action coverage, target divergence across search seeds, policy vs
search action changes, and selection changes after zeroing learned values.
Group child predictions by whether decision ownership stays or changes. These
groups are different states, so differences are sensitivity evidence, not proof
of bias or correct action rankings. Archived outcomes calibrate on-policy values;
they are not counterfactual ground truth for unplayed children.

If a semantic test fails, repair it and rerun. If value effects dominate, inspect
tractable late-game continuations and decision-owner calibration before changing
training. An exact solver must have an explicit node bound and report unsolved
states rather than treating a cutoff as a draw. No solver is required if existing
exact fixtures already isolate the failure; do not build one speculatively.

Gate: search mechanics pass; sensitivity results are fully reported. This gate
does not assert that the teacher is stronger.

## D3 — Establish whether the teacher improves its own policy

For each frozen seed44/55 cycle4 checkpoint, compare noise-free MCTS against
raw-policy play using that identical checkpoint on both sides. Primary budget32,
secondary budget8, each on all28 paired development setups with swapped seats:
four reports,224 naturally completed games. Use eight concurrent games, MPS FP32,
one Torch thread, existing fixed tie semantics and no exploration noise.

Freeze all four comparisons before play. No optional stopping for favorable
results. Report per seed and budget: W/D/L, score rate, existing paired95% CI,
VP margin, natural completion/failure counts, actual compute and identities.
Do not pool seeds or call equal-game budgets equal compute. The primary gate
requires a lower paired95% score bound above50% for both seeds at32 simulations.
This is a conservative development gate, not a claim about all factions/setups.

- If mechanics fail, return to D1/D2.
- If search reliably hurts, investigate D2's value/prior/exploration mechanisms;
  do not optimize imitation of this teacher as though it were an improvement.
- If inconclusive, report the uncertainty and predeclare the next precision or
  targeted diagnostic experiment; do not label equivalence or increase training.
- If the primary gate passes, advance to D4.

## D4 — Isolate distillation and validation (conditional on D3)

Before launching, freeze a small optimizer/reuse protocol with exact budgets in
this document, informed by D2/D3 rather than an open-ended sweep. Use the full
frozen self-play replay and a deterministic whole-game development split. Keep
state overlaps across splits visible; do not reuse final evaluation games.

Start each condition from the identical parent checkpoint and preserve the
original joint policy/value objective and targets. Report draws per eligible
position (updates×batch/replay size), forced-action fraction, policy KL/entropy,
value calibration and saturation by decision owner/phase/faction. Report both
training and whole-game validation, with game-level uncertainty where meaningful.
Select no candidate merely for a lower training loss. Any candidate saved for
evaluation is explicitly experimental and cannot silently replace actor inputs.

Test child vs parent both policy-only and at common search budget; reuse paired
development evaluation and separate seeds. A trained child that fits but does not
improve decisions is a failed transfer, not a successful learning iteration.

## D5 — Validate one full feedback loop, then replicate

Only after D4 identifies a candidate: freeze a bounded fresh pure-self-play
protocol before execution, with two random-initialized seeds and unchanged
ordinary starts. Track parent→actor→replay→learner→child hashes at every cycle.
Confirm actual actor predictions match the child's saved weights, then measure
learning curves against fixed baselines at common search budgets. Report all
scheduled checkpoints; do not cherry-pick the best one.

Gate: replicated playing-strength improvement with declared uncertainty, no
integrity failures and acceptable compute. Only then propose a final untouched
confirmatory comparison and scaling plan. A failed gate leaves R5 open with a
specific localized failure and a new preregistered diagnostic—not an unsupported
claim that the whole system works.

## Execution ledger

- D0: Go AZ and Python regressions passed on November7 before this plan;
  checkpoint/source freezing and new-tool verification pending.
- D1: transport diagnostic implementation in progress; no diagnostic runs yet.
- D2–D5: not started. Later stages are conditional, not promised positive results.
