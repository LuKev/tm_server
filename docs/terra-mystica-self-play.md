# Direct policy learning in 1v1 Terra Mystica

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
```

For a live assigned-faction base-game `NativePosition`, load once with
`engine::native::reinforce::Policy::load(path)?`. The first element is
the actor, the second the checkpoint ID. Call
`actor.choose(&position, 32, seed, &cancelled)?` to obtain a legal move
or `None` at game end. Only the caller applies the move. This API does
not connect a bot to the multiplayer service.
