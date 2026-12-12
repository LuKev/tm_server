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

## Run from server/

Use a new path and keep the binary with the files. A segment consumes only
its parent and fresh games. It saves both an actor with Adam state and
an adjacent `.tape`. Give `reproduce` the same arguments to recompute the
entire segment and compare bytes without publishing. Verify each link in
order. Choose `--recipe linear` (default), `--recipe baseline` or
`--recipe local` for all segments. The frozen second experimental binary
uses `--advantage true` for baseline instead. Arena mode `actor-zero`
turns off the value estimate but leaves exact terminal outcomes alone.

```sh
bazel build -c opt //rust_engine:tm_az_native
bin=bazel-bin/rust_engine/tm_az_native
"$bin" reinforce a --seed 121201 --games 64 --updates 64 --learning-rate .01
"$bin" reproduce a --seed 121201 --games 64 --updates 64 --learning-rate .01
"$bin" reinforce b --parent a --seed 121201 --games 64 --updates 192 --learning-rate .01
"$bin" arena b a --candidate-mode actor --baseline-mode actor --seed 1324 --pairs 256 --simulations 0
```

For a live assigned-faction base-game `NativePosition`, load once with
`engine::native::reinforce::Policy::load(path)?`. The first element is
the actor, the second the checkpoint ID. Call
`actor.choose(&position, 32, seed, &cancelled)?` to obtain a legal move
or `None` at game end. Only the caller applies the move. This API does
not connect a bot to the multiplayer service.
