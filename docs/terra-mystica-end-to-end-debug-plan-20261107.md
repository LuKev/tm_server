# End-to-end learning debug plan — 2026-11-07

Runtime update (2026-11-27): the results and commands below refer to the
historical Go/PyTorch lineage. Use the [Rust engine](terra-mystica-rust-migration.md)
and its `verify`, `arena`, and `probe` commands for new diagnostics. Rebuild
evidence from pure self-play in the new feature schema; carry forward the
diagnostic logic, not the legacy checkpoints or any strength claim.

November10: user authorized one hour of exact endgame checks,08:48:46–09:48:46UTC
(00:48:46–01:48:46PST). Active protocol/output:
`artifacts/az/exact-endgame-20261110/manifest.json`. Solver/tests in46965ad;
Bazel tests passed7.3s. Fixed32 roots from eight archived D1 games, offsets1/3/5/8
decisions before terminal;10k node/128 depth limits. Cutoffs and cycles remain
unknown, only fully solved subtrees cached. Use exact action WDL to compare
policy and normal/zero-value search8/32/128, reporting tied/all-equivalent roots
separately. No training/adoption. Stop and delete follow-up by the hard deadline.

First pass complete:21/32 roots solved,11 budget-exhausted. Twenty solved roots
had identical WDL for every legal action; only one distinguished better/worse
actions. Every tested policy/search mode selected an optimal action on the21
solved roots, so this is predominantly a mechanics check, not a strength result.
Automated verifier passed source/checkpoint/shard identities, budget/visit/action
alignment, cutoff status and all eight last-decision outcomes against archives.

Adaptive follow-up declared after first-pass results: retry all11 unknown roots,
and only those roots, with30k nodes and unchanged128-depth limit/checkpoint/search
configuration. Preserve original reports; new `expanded-*.json` reports are paired
retries, never independent samples. Same original hard deadline applies. Report
unpublished/interrupted expansions explicitly; never silently omit hard roots.
Queue `expand-unknown.sh`, result analysis `analyze.jq`, invariant checks `verify.sh`
are under the same artifact root. No source modification while experiments run.

November10 completion: both passes finished before the deadline; processes
exited and follow-up was deleted. Final deduplicated cohort:22/32 solved and10
unknown after30k nodes. Seed44 solved12/16; seed55 solved10/16. Only one solved
root distinguished actions by WDL; the other21 were all-action ties. Every
policy-only, normal8/32/128 and zero-value8/32/128 selection was WDL-optimal on
the22 solved roots. This does not establish playing strength or a broadly
correct ranking function: almost all solved cases lacked a meaningful choice.

The informative root (seed55,hash `c6fff28d47ecd5e0c5bc1adb128bc2a6`,ply50,
33legal actions) had exact value+1 and network root value−0.2342481. Despite
that error, all tested modes chose a winning action. Thus numerical value error
alone does not imply incorrect move ranking in this example.

Reproduction: `bash artifacts/az/exact-endgame-20261110/summarize.sh` performs
provenance/budget/action/cutoff checks and eight exact archived terminal-outcome
checks, then combines each state/checkpoint once. All checks passed. No rule,
backup or action-selection defect was detected by these bounded checks. Ten
hard roots remain unknown, not draws or excluded cases. No training/adoption.

Next justified engineering step: improve exact-solver proof efficiency using
sound WDL-extremum pruning or tested alpha-beta bounds, then revisit the same
unknown roots to gain informative coverage. Do not spend another arena sweep
or claim this mostly tied endgame sample explains weak opening play. A future
run requires renewed authorization; preserve all initial and expanded reports.

**Current status: November8 value-ablation window completed; work stopped.**
Authorized22:01:07–23:01:07 UTC (14:01:07–15:01:07 PST). Both comparisons
finished before the deadline; no experiment processes remain. Follow-up deleted.
Frozen protocol: `artifacts/az/value-ablation-20261108/manifest.json`;
queue `run.sh`, empirical verifier `verify.sh` in that directory. Two seeds,
candidate zero-value32 versus normal32,28 pairs each,112 scheduled games.
No training or adoption. User now prefers fewer adversarial reviews: use
formal/invariant and empirical checks where appropriate, with targeted review
only when evidence or ambiguity warrants it. This supersedes routine review
requirements elsewhere in this historical plan.

November8 value-ablation results: seed44 completed56 natural games/28 pairs,
zero-value candidate26W/0D/30L,46.43% (existing paired95% interval20.76–72.09%),
mean VP margin−0.73. Automated `verify.sh 44` passed report SHA, model/checkpoint
identity, both32-simulation budgets, all completion/failure checks, and every
candidate prediction exactly zero. The result is inconclusive; it does not
support a claim that disabling learned values helps. Seed55 completed32W/1D/23L,
58.04% (paired95% interval32.37–83.70%), margin+3.68VP. Both56-game reports
passed the full automated verifier, including exact zero candidate predictions,
correct checkpoint/content hashes and no integrity failures. All112 games and56
pairs completed naturally. No training/adoption or routine adversarial review.

The direction differs between seeds and both intervals include50%. There is no
replicated evidence for adopting zero-value search; neither equivalence nor harm
is established. Poor observed value calibration remains a hypothesis, but this
intervention has not demonstrated a reliable strength remedy. Keep learned values
and the joint loss unchanged. D4/D5 remain gated.

Report publication times (filesystem metadata, not per-arena compute telemetry):
seed44 22:19:25UTC,seed55 22:55:04UTC. The scheduled queue published both reports
within about54minutes of the authorized start. This is not an equal-compute
comparison or a device utilization measurement. Source remained `dd579bf` with
no server changes. Results preserved under the frozen artifact root above.

Recommended next diagnostic, requiring renewed authorization: bounded exact
late-game checks on archived real TM states, keeping oracle outputs out of
training. Report solved versus node-budget-exhausted positions explicitly;
compare actual winning-action sets, MCTS rankings and learned values at matched
states. This can test whether search extracts genuine decision improvement where
ground truth is available, without relying only on broad low-precision arenas.
Do not replace this recommendation with another unregistered training sweep.

Previous authorized one-hour window finished; further work stopped then. Window:
November7 15:09:37–16:09:37 PST (23:09:37–00:09:37 UTC). D0–D3 measurements
are complete; D3 did not establish stronger search teachers, so D4/D5 remain
blocked. All experiment processes exited before the deadline and absence was
verified afterward. The follow-up automation is deleted. Preserve all evidence;
the next value-ablation experiment requires renewed authorization.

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
- Reserve each D3 output directory atomically before starting; the evaluation
  command alone does not prevent a second comparison in an existing directory.
  If interrupted, inspect processes and complete/failed reports first. Resume
  only unfinished comparisons in a new explicitly linked attempt directory,
  preserving original attempts and documenting wasted compute. The arena does
  not persist every partial game, so do not claim per-game recovery or count
  interrupted unpublished games as independent evidence.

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
The existing Hoeffding interval has an unclipped half-width about25.67 percentage
points at28 pairs: this screen can certify only a large benefit. An inconclusive
result must lead to a separately preregistered precision experiment on fresh
development setups, not a posthoc narrower interval or a claim of no effect.

- If mechanics fail, return to D1/D2.
- If search reliably hurts, investigate D2's value/prior/exploration mechanisms;
  do not optimize imitation of this teacher as though it were an improvement.
- If inconclusive, report the uncertainty and predeclare the next precision or
  targeted diagnostic experiment; do not label equivalence or increase training.
- If the primary gate passes, advance to D4.

## D4 — Isolate distillation and validation (conditional on D3)

Use targets from the teacher actually tested in D3, not October cycle1 targets
from a different model. Generate32 fresh ordinary-start self-play games per seed
with the frozen cycle4 teacher,32 simulations, temperature1, root epsilon0.25,
total concentration10. Freeze exact setup/search seed ranges and all command
arguments before generation; no selection based on outcomes. Freeze this replay
before fitting. Assign24 whole games to training and8 to validation by a seeded
uniform permutation (RNG1108); bind filenames/hashes. Keep any canonical-state
overlaps visible and exclude no games based on their results. This is a pilot
validation split, not an independent strength test.

Use a bounded2×2 diagnostic: current SGD0.0001/momentum0.9 versus AdamW0.001/
betas(0.9,0.999)/epsilon1e-8, each at1 and4 expected examples drawn per eligible
training position. Both use batch32, weight decay0.0001, FP32 MPS, one thread.
Steps=ceil(exposure×eligible_positions/32). Uniform position sampling remains
unchanged; initialize each arm from the identical tested parent, with fresh
optimizer state in every arm so optimizer-package comparisons are explicit.
Record this reset; it is not a claim of equivalence to continued momentum.
Use a common RNG1109 minibatch prefix across arms. No adaptive extra arms.

Start each condition from the identical parent checkpoint and preserve the
original joint policy/value objective and targets. Report draws per eligible
position (updates×batch/replay size), forced-action fraction, policy KL/entropy,
value calibration and saturation by decision owner/phase/faction. Report both
training and whole-game validation, with game-level uncertainty where meaningful.
Candidate gate: policy KL improves from the parent by at least20% on training
and5% on whole-game validation in both seeds; validation value MSE may not worsen
by more than5%. These are prespecified pilot screening thresholds, not universal
learning laws or statistical strength claims. If several pass, choose the lower
reuse budget first, then lower mean relative validation KL (report each seed).
Select no candidate merely for a lower training loss. Any candidate saved for
evaluation is explicitly experimental and cannot silently replace actor inputs.

Test the selected child vs parent both policy-only and at common32 search, all28
paired development cases for each seed/mode,224 games. The common-search lower
paired95% bound must exceed50% in both seeds to advance. Policy-only results are
mechanistic secondary evidence. A trained child that fits but does not improve
decisions is a failed transfer, not a successful learning iteration. Inconclusive
arenas require a separately declared precision experiment rather than promotion.

## D5 — Validate one full feedback loop, then replicate

Only after D4 identifies and validates a candidate: freeze a bounded fresh
pure-self-play protocol before execution, with two random-initialized seeds,
four cycles of32 games each, selected optimizer/reuse package,32 simulations,
unchanged main CNN/joint objective and ordinary starts. This is256 training games
total, not unrestricted autonomous scaling. Freeze exact seeds/replay window,
checkpoint evaluation schedule and baseline identities before launch. Track
parent→actor→replay→learner→child hashes at every cycle.
Confirm actual actor predictions match the child's saved weights, then measure
learning curves against fixed baselines at common search budgets. Report all
scheduled checkpoints; do not cherry-pick the best one.

Gate: replicated playing-strength improvement with declared uncertainty, no
integrity failures and acceptable compute. Only then propose a final untouched
confirmatory comparison and scaling plan. A failed gate leaves R5 open with a
specific localized failure and a new preregistered diagnostic—not an unsupported
claim that the whole system works.

## Execution ledger

- D0: Go AZ and Python regressions passed November7 (180.1s/35.8s).
  New transport Go/Python tests passed uncached (6.3s/2.0s). Diagnostic source
  pinned `47b6993c0646146e2806ebbca74fc3642def70bc`; clean tracked tree at launch.
- D1: both seeds passed all68 comparison groups,16 selected states each.
  Maximum absolute logit/value differences44=9.711815e-7,55=1.316112e-6,
  below the unchanged tolerances. Eight sampled games replayed completely with
  exact action/state/owner transitions and natural termination. Reports and
  actor provenance: `artifacts/az/end-to-end-20261107/transport-seed{44,55}/`.
  This excludes a numerical transport mismatch for the tested cases, not every
  possible state/device. No weights were written or adopted.
- D2: completed32 reports with adversarial review; all192 MCTS roots have exact
  requested visit counts. The targeted exact search tests passed2.3s. Across
  four states per seed, noise-free targets matched exactly between RNG seeds.
  Noise-on mean total-variation distances at8/32/128 simulations were
 44=.28125/.140625/.119141 and55=.53125/.179688/.185547. Learned values changed
  decisions in some states, but neither variability nor sensitivity proves
  stronger play or biased value estimates. Outputs: `search/` under the root.
- D3: launched02:06 PST November7 using `run-d3.sh`, session40971, process
  group74582. Stopped via SIGTERM at the user's request about02:07 PST; all
  queue/evaluator/inference processes confirmed exited. The first seed44/32
  comparison published an interrupted report; it is not a completed strength
  result. Preserve its directory and all reports. A future authorized model
  must inspect it and use a new linked attempt directory for this unfinished
  comparison, not rerun the whole script over existing outputs.
- D4/D5: not started. Later stages are conditional, not promised positive results.
- One-hour continuation: seed44/32 recovery completed56 natural games and28
  complete pairs with zero infrastructure failures. Search versus the identical
  raw-policy checkpoint scored30W/1D/25L,54.46% (paired95% interval28.80–80.13%),
  mean margin+0.75VP. This is inconclusive and does not satisfy the primary gate.
  Seed55/32 completed28W/1D/27L,50.89% (paired95% interval25.23–76.56%),
  mean margin−2.82VP; all56 games natural with zero infrastructure failures.
  Both primary results are inconclusive; the D4 gate is not satisfied.
  Seed44/8 completed31W/0D/25L,55.36% (paired95% interval29.69–81.02%),
  mean margin+0.27VP; all56 games natural. Seed55/8 completed28W/2D/26L,
  51.79% (paired95% interval26.12–77.45%), margin−2.25VP. All224 scheduled games
  completed naturally, all112 pairs complete, zero invalid actions/duplicates/
  tripwires/infrastructure failures. Each report passed independent identity,
  content-hash, settings and result review. All four intervals include50%.
  D4 remains gated: stronger search teachers have not been established. The
  recovery queue and its watchdog exited normally before the deadline. Exact
  per-arena compute is not stored in report metadata; do not invent timings.
  Outputs: `teacher/seed{44,55}-search{32,8}-vs-policy-hour-attempt1/`.

## Next diagnostic after the inconclusive D3 gate

Posthoc arena trace analysis finds predominantly negative value predictions and
on-policy value MSE worse than a constant zero estimate. Count identical
candidate/baseline predictions once and average within games before averaging
games. These mixed MCTS-versus-policy outcomes differ from the training self-play
distribution; the finding is a localization hypothesis, not a causal conclusion.

Reproduction: `bash artifacts/az/end-to-end-20261107/value-diagnosis/run.sh`.
This verifies report content hashes and emits per-report JSON; saved output is
`value-diagnosis/summary.json`. Each row below averages within each game first:

| Seed/search | Mean value | Observed WDL mean | Value MSE | Zero MSE |
| --- | ---: | ---: | ---: | ---: |
|44/32|−0.1034|+0.0367|1.00352|0.98214|
|55/32|−0.2158|+0.0348|1.02941|0.98214|
|44/8|−0.1063|+0.0315|1.02845|1.00000|
|55/8|−0.2106|+0.0505|1.01233|0.96429|

Predictions are negative in87.8–99.6% of decisions under game-equal weighting.
No position-level significance is claimed. Full JSON includes phase, ownership
transition and position-weighted results; Brier is value MSE divided by4.

Prepare a diagnostic learned-value ablation in the arena CLI, with explicit
agent identity labels and unchanged checkpoint hashes. Before any future run,
freeze normal32 versus zero-learned-value32 for both existing seed checkpoints,
all28 paired development setups,56games/seed, same priors/terminal WDL/ties,
MPS FP32/thread1/eight concurrent games. This is a comparison of search
configurations using identical weights, not training or checkpoint adoption.
Use existing paired intervals, separate seeds and full natural-completion
checks; never reinterpret an inconclusive result as equivalence. No such arena
is launched within the remaining one-hour window unless both complete runs can
finish before the deadline. Candidate-zero-value utility is the fixed direction
of the comparison. If zeroing helps reliably, investigate calibration/ownership
conditioning before retaining a change; if inconclusive, quantify uncertainty
and avoid changing the joint objective or replay sampling.

Diagnostic tooling is implemented in local commit `0bc4167`: `az_eval` accepts
`--candidate-zero-value` / `--baseline-zero-value` for MCTS only. The report's
evaluator ID adds `/zero-learned-value`, while the actual checkpoint hash remains
unchanged. Unit tests passed through Bazel (2.3s) and adversarial review passed.
An integration-only one-simulation development pair completed two natural games
with zero failures; all wrapped predictions were exactly0, normal predictions
remained nonzero, and both checkpoint hashes matched. Report source is
`0bc4167c172c914dbeb4609aa6bc60100f569480`, output `value-zero-integration-only/`.
This verifies the intervention plumbing only. No full value-ablation strength
comparison, training run or checkpoint adoption was launched. All GPU jobs have
finished. The authorized work window has ended.

Handoff: initial tooling is committed locally as `47b6993`; completed results,
reviewed value-ablation tooling and integration verification are in `0bc4167`
and `f0a9f77`, followed by this final status update. Nothing has been pushed.
No production model/learner/rules changes or new weights were adopted. Next:
after authorization, freeze a new manifest and execute the two normal32 versus
zero-value32 comparisons described above in new output directories; do not rerun
D3, pool the interrupted attempt, or start D4 before its gate is satisfied.
