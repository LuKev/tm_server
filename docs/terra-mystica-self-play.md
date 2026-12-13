# Direct policy learning in 1v1 Terra Mystica

**Use the 4,096-update inventory actor.** The
[additional training-length check](#additional-training-length-check)
found repeated gains with and without search. Load
`inventory-121201-4096.play` or `inventory-121202-4096.play` from the
[results archive](terra-mystica-checkpoints.md#dec-12-on-policy-actors).
Use 32 simulations to match the strength tests. The two exports are
alternatives: 121201 scored 54.1% at 32 visits, 52.5% at 128 and 53.1%
at rollout width two against 121202. None excluded a tie.

## Learning rule

We want more chances to learn from **completed games** on a single Mac.
The Rust runner supports a second algorithm alongside AlphaZero. It starts
uniformly and learns a softmax distribution over legal moves from terminal
win/draw/loss. No move receives a bonus, penalty or opening preference.

[REINFORCE](https://web.stanford.edu/class/psych209/Readings/SuttonBartoRL.pdf#page=288)
uses the log probability of the sampled action. For each game, sum the
gradients for the first seat and subtract the gradients for the second.
Multiply by the first seat's result (+1/0/−1). This gives each player
credit for its own actions even when the decision owner repeats. Divide
by twice the game count, then apply one [Adam](https://arxiv.org/abs/1412.6980)
ascent update. Each batch uses only the immediately preceding actor.
There is no search target or reused replay. This is **not** AlphaZero.

The first actor uses categorical action fields, first location, round,
scoring tile and home terrain (6,812 weights). Its compact representation
doesn't distinguish all legal choices. It has no value head. With positive
search budget, it supplies priors to PUCT, with zero nonterminal leaf values
and exact WDL on reaching terminal nodes. At budget zero it plays its
highest-probability move with seeded ties. Training instead samples moves.

The second actor adds a [state baseline](https://web.stanford.edu/class/psych209/Readings/SuttonBartoRL.pdf#page=290)
to reduce gradient variance. It learns a shared and a round-specific
linear function of the observer-relative seat inputs, building counts and
phase flags. With logit difference 2h the predicted result is tanh(h).
Train it on terminal WDL by binary cross-entropy (half credit for a draw).
The actor multiplier is the owner's result minus that frozen prediction.
This changes no rewards. Search uses the same prediction for leaf values.

The third recipe (`local`) also learns weights for the first action argument
by round and scoring tile. For both locations it observes the terrain and
owner-relative building at the center and in the six surrounding cells,
sharing parameters across directions. It has no programmed move scores.

`inventory` adds the acting player's coins, workers, priests and three
power bowls to `local`. It learns independent weights for each move tag and
first argument crossed with each resource count (0–6 or 7+). The four
models have 6,812, 7,524, 16,832 and 38,048 parameters respectively.

## Development protocol, Dec 12

- Train seeds 121201 and 121202 separately. Batch 64 games, Adam .01, 2,048
  updates per seed. These are local engineering settings, not published
  thresholds. No checkpoint gates or hand-built strategy.
- Inspect greedy policy strength on 256 paired development setups per
  comparison. Compare step 64 to uniform, 256 to 64, 512 to 256 and 2,048
  to 256 and 1,024. This is exploratory, including interim comparisons.
- Compare step 512 to the frozen [Nov 29](terra-mystica-continual-strength.md)
  candidate C4, matching the two training runs in order. Use 64 fresh pairs
  per seed, both sides at 32 simulations, and no noise. Same simulation
  count is not equal wall time, training games or training compute.
- Both model assignments per setup, draw = half. Use the setup mean as
  one sample. Report each seed separately with two-sided 95% [Hoeffding](https://doi.org/10.1080/01621459.1963.10500830)
  bounds on the mean (half-width sqrt(log(40)/(2×pairs))). No early
  stopping within matches. The reserved final suite remains unused.

## Independent replication plan

Fixed before generating these weights or playing these matches. The test is
whether repeated gains survive with search on **new training seeds**.
Use the simplest recipe, `linear`, chosen for the absence of a value
estimator and its development learning curve. This does not test whether
that recipe is optimal. Pin binary SHA-256
`d86b75636e057a26618f1239a955161b1d73672842849de34b9070c38cbd550f`.

- Start seeds 82501 and 82502 uniformly. Use 64 games/update and Adam .01
  as before. Publish at 64, 256 and 1024 updates (segments 64, 192, 768).
- Compare 256 vs 64, then 1024 vs 256 separately per seed. Both use
  `actor`, 32 simulations, 128 seat-swapped pairs per contrast. For each
  seed and contrast, eight blocks of 16 pairs use the arena seed
  `202612130000 + 100*(seed−82501) + 10*contrast + block` (zero-based).
  No outcome-dependent stopping or replacement. No reserved-suite use.
- Use both seats' mean score per pair and two-sided simultaneous 95%
  intervals for four contrasts via the union bound and Hoeffding:
  half-width sqrt(log(160)/256) = 14.08 percentage points. This fixed
  budget targets the large gains observed in development; smaller gains
  may remain unresolved. Claim replication only if **all four** lower
  endpoints exceed the equal-score null of 50%. Report even if they don't.

## Results: repeated improvement

The independent test passed all four contrasts. These are **simultaneous**
95% intervals (wins + half draws, percentages). Each row contains 256
games on 128 new setups. Both players used 32 simulations, no root noise.

| Seed | Later vs earlier | W/D/L | Score | Interval |
| --- | --- | --- | ---: | --- |
| 82501 | 256 vs 64 | 240/2/14 | 94.1 | 80.1–100 |
| 82502 | 256 vs 64 | 229/3/24 | 90.0 | 76.0–100 |
| 82501 | 1024 vs 256 | 234/3/19 | 92.0 | 77.9–100 |
| 82502 | 1024 vs 256 | 236/3/17 | 92.8 | 78.7–100 |

This establishes repeated gains on these seeds and base-game starts.
It does not establish a win rate against experienced humans, superiority
to AlphaZero at equal training compute or monotonic learning at all scales.
See [checkpoint storage](terra-mystica-checkpoints.md) to reproduce.

The pinned binary regenerated all 131,072 training games (16,559,333
decisions), move tapes, weights and optimizer states exactly. In an
exploratory breakdown by faction played, the later checkpoint had more
wins than losses on 13 of 14 factions per seed in the first comparison,
and 14 of 14 per seed in the second. The first exception was Alchemists
(7/0/7 and 6/0/14). These small subgroups aren't independent tests.

## Development comparisons

At 32 simulations per decision, the linear actor at update 512 beat the
November candidate C4 on 128/0/0 games for seed 121201 vs 1741 and
126/0/2 for 121202 vs 1742. Scores were 100% [83.0, 100] and 98.4%
[81.5, 100]. Both searches used their own frozen model throughout.
The actor had 32,768 training games vs the CNN's 64; this comparison
doesn't separate the effects of throughput, training data and algorithm.

Without search the same linear recipe also improved repeatedly. Each cell
is a score percentage against the previous column's checkpoint (256 new
paired setups per cell, individual 95% half-width 8.49 points).

| Seed | 64 vs uniform | 256 | 512 | 1,024 | 2,048 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 121201 | 89.5 | 87.2 | 81.4 | 66.0 | 65.9 |
| 121202 | 90.8 | 79.6 | 76.0 | 87.3 | 58.8 |

The baseline actor improved from 1,024 to 2,048 even under 32-simulation
search (67.4% and 71.9%). With identical 2,048 weights on both sides,
enabling learned leaf values scored 60.9% and 53.7% against disabling
them. Neither interval excludes a tie. Doubling baseline training again
scored 65.8% and 56.4% with search and 67.8% and 60.1% without it.
Search comparisons here and below use 128 new pairs per cell (individual
95% half-width 12.00 points). Only the replication above uses simultaneous
intervals.

| Change | Greedy 121201 / 121202 | 32 simulations 121201 / 121202 |
| --- | --- | --- |
| Local vs baseline, step 2,048 | 69.9 / 68.3 | 63.9 / 60.7 |
| Inventory vs local, step 2,048 | 69.5 / 63.8 | 66.6 / 57.2 |
| Local 2,048 vs 512 | 86.1 / 85.1 | 82.4 / 82.0 |
| Inventory 2,048 vs 512 | 90.6 / 88.2 | 85.7 / 89.6 |

Inputs help the raw policy on both seeds. With 32 simulations, neither
individual feature change clears 50% on both lower bounds. The larger
within-recipe training gains do. These contrasts are exploratory.

## Fixed follow-up for the resource-aware actor

Specified before the 4,096 inventory checkpoints or any matches in this
series. Use both development training seeds, not new training lineages;
new starts, 256 pairs each, identical 32-simulation budgets. Test:

1. `inventory` vs `linear` at 2,048 updates (combined changes).
2. `inventory` 4,096 vs its own 2,048 (more training).
3. `inventory` vs `local` at 4,096 (resource inputs).

For each seed and contrast, arena seed is
`202612230000 + 100*(seed−121201) + zero_based_contrast`. All six
intervals use simultaneous 95% Hoeffding bounds (half-width
sqrt(log(240)/512)). This doubles the exploratory pair count to improve
precision. Judge each claim separately; call it repeated only if both
lower endpoints exceed 50%. Do not use these results to train either
model or stop a match early.

| Contrast | 121201 W/D/L, score [interval] | 121202 W/D/L, score [interval] |
| --- | --- | --- |
| Inventory vs linear, 2,048 | 436/11/65, 86.2 [75.9, 96.6] | 421/9/82, 83.1 [72.8, 93.5] |
| Inventory 4,096 vs 2,048 | 282/12/218, 56.3 [45.9, 66.6] | 303/10/199, 60.2 [49.8, 70.5] |
| Inventory vs local, 4,096 | 330/7/175, 65.1 [54.8, 75.5] | 293/11/208, 58.3 [48.0, 68.6] |

Only the combined changes cleared the paired criterion on both seeds.
The two smaller effects were unresolved under this protocol.

### Additional training-length check

After seeing seed 121202 score 60.16% (simultaneous lower endpoint
49.81%) at 4,096 vs 2,048, freeze a separate development check. Keep
the six original intervals unchanged. Use 1,024 **new** paired starts
per seed at 32 visits, and 1,024 more per seed without search to isolate
policy improvement. Quadrupling the pair count halves a fixed-family
Hoeffding half-width. Use simultaneous 95% bounds for these four new
scores, sqrt(log(160)/2048); report every row without combining it with
earlier matches. Require both lower bounds above 50% for a repeated gain
at that budget. These are the same two training seeds, not another
independent training replication.

Each row has four blocks of 256 pairs. Arena seed:
`202612280000 + 100*(seed−121201) + 10*(visits==32) + block`, blocks
0 through 3. No checkpoint selection or early stopping.

| Visits | Seed | W/D/L for 4,096 vs 2,048 | Score % [simultaneous 95%] |
| ---: | --- | --- | --- |
| 0 | 121201 | 1243/51/754 | 61.9 [57.0, 66.9] |
| 0 | 121202 | 1267/52/729 | 63.1 [58.2, 68.1] |
| 32 | 121201 | 1182/37/829 | 58.6 [53.6, 63.6] |
| 32 | 121202 | 1260/56/732 | 62.9 [57.9, 67.9] |

All four lower bounds exceeded 50%. The raw policies improved and the
improvement survived search. Each later checkpoint learned from 262,144
games vs 131,072 earlier. These 8,192 evaluation games were not reused
in training.

## Playing strength at inference

We also compared the two highest-logit moves by playing both seats
greedily to a terminal outcome, with the root player's frozen policy
and canonical ties throughout. Take the second choice only if it
improves W/D/L for the original decision owner. A win permits early
exit. This is deterministic policy rollout, related to
[Tesauro and Galperin](https://research.ibm.com/publications/on-line-policy-improvement-using-monte-carlo-search),
not minimax or training. It uses no manually scored positions.

Each cell is the rollout score in percent, seeds 121201 / 121202, on
separate 128-pair development sets. The opponent uses the same 2,048
checkpoint with PUCT. The comparisons are **not equal work**. Rollouts
count simulated decisions; tree search counts visits.

| Actor | vs 32 visits | vs 128 visits |
| --- | --- | --- |
| Local | 72.9 / 73.6 | 59.2 / 55.3 |
| Inventory | 69.9 / 62.7 | 60.2 / 55.3 |

All four scores against 32 visits have individual 95% lower endpoints
above 50%. None against 128 does. Widening the local actor's own PUCT
from 32 to 128 scored 53.9% / 57.8%, also inconclusive.

Two further 32-visit experiments on the 2,048 actors did not show
consistent gains. [Averaging weights](https://proceedings.mlr.press/v162/wortsman22a)
across seeds scored 51.8 / 46.9 against the two local parents and
48.4 / 55.3 against the two inventory parents. Dividing policy logits by
1.36 ([a Leela Chess Zero search setting](https://lczero.org/play/configuration/flags/),
not an assumed optimum for this game) scored 52.1 / 47.3 and 51.6 / 51.2.

At 2,048, comparing four continuation choices to two scored 59.6 / 54.3
on local and 56.1 / 54.5 on inventory. None of the four lower bounds
exceeds 50%. For inventory, four choices against the **other seed's**
128-visit PUCT scored 69.5 / 49.0. This does not show a repeatable
advantage against a differently trained opponent.

There is one limited guarantee. Against the identical deterministic
greedy policy, the continuation of its top action is always among the
rollout choices. Thus the acting player's projected greedy outcome never
decreases on its own decisions. On the opponent's decisions the projection
is unchanged. This holds through repeated decisions by the same player.
On natural completion the actual outcome is no worse than the starting
projection. `rollout_check.py` checked both seats of 16 starts per seed
at widths 1, 2 and 4 (192 games). The guarantee does **not** apply
against seeded ties, other opponents or other search widths.

### Cost on Apple M5

`latency.py` uses the 121201 inventory export at 2,048 updates for
both seats. After a warm-up pair per mode it rotated five methods
over five matched blocks (eight pairs per block). Numbers below are
median [min, max] milliseconds per decision for the **whole arena process**,
including startup and verification. Each method plays its own games;
the same starts do not imply the same positions. One process at a time
while other training jobs ran. These 400 timed games are not strength data.

| Mode | ms/decision |
| --- | ---: |
| Greedy | 0.075 [0.071, 0.087] |
| PUCT 32 | 1.11 [0.98, 1.17] |
| PUCT 128 | 3.91 [3.70, 4.08] |
| Rollout 2 | 4.17 [3.22, 4.79] |
| Rollout 4 | 5.34 [4.78, 6.18] |

The closer cost comparison is two rollouts vs PUCT 128, not vs 32.
These are throughput measurements, not latency guarantees for a server.

## Run from server/

Use a new path and keep the binary with the files. A segment consumes only
its parent and fresh games. It saves both an actor with Adam state and
an adjacent `.tape`. Give `reproduce` the same arguments to recompute the
entire segment and compare bytes without publishing. Verify each link in
order. Choose `--recipe linear` (default), `--recipe baseline`,
`--recipe local` or `--recipe inventory` for all segments. The frozen
second experimental binary
uses `--advantage true` for baseline instead. Arena mode `actor-zero`
turns off the value estimate but leaves exact terminal outcomes alone.

```sh
bazel build -c opt //rust_engine:tm_az_native
bin=bazel-bin/rust_engine/tm_az_native
"$bin" reinforce a --seed 121201 --games 64 --updates 64 --learning-rate .01
"$bin" reproduce a --seed 121201 --games 64 --updates 64 --learning-rate .01
"$bin" reinforce b --parent a --seed 121201 --games 64 --updates 192 --learning-rate .01
"$bin" arena b a --candidate-mode actor --baseline-mode actor --seed 1324 --pairs 256 --simulations 0
"$bin" export b.play --source b
"$bin" arena b.play b --candidate-mode rollout:2 --baseline-mode actor --baseline-simulations 32 --seed 1325 --pairs 16
```

For a live assigned-faction base-game `NativePosition`, load once with
`engine::native::reinforce::Policy::load(path)?`. The first element is
the actor, the second the checkpoint ID. Call
`actor.choose(&position, 32, seed, &cancelled)?` to obtain a legal move
or `None` at game end. For a terminal rollout call
`actor.choose_rollout(&position, 2, &cancelled)?`; it returns the move
and number of simulated decisions. Only the caller applies the move.
Neither API connects a bot to the multiplayer service.

The `export` command writes a play-only actor, without optimizer state.
Use it in either API or in the arena. It cannot be a training parent.
Optional `--average PATH` takes the arithmetic mean of same-schema weights;
`--temperature T` divides policy logits, not the value estimate, by T.
