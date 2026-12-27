# Position search and search-trained players

**Website Master: G1 Q A, epoch 3**, with a bank of 256 simulations.
It led the Dec 27, 2026 round robin. Its closest rival was statistically
indistinguishable after adjustment. The later G2 refresh did not beat G1.
Master is a level name, not a rating. Use [TM-1800-v1](terra-mystica-elo.md)
only for direct ratings at the tested settings.

## Reproduce a match

Build from `server/`. The weights are private. Verify the supplied play
exports against trusted frame IDs. Master is `web/models/1700.play`,
frame `df9ddee4c8ad7e4e99c28b273a348542ad848c3ef473674998f4775e63079a1c`.
Its file SHA-256 is `a761467b93fa63046ebf311303fb0c4d5cf0e08f3c0fe9d4f96818af39a7f69f`.

```sh
bazel build -c opt //rust_engine:plan_match //rust_engine:tree_trajectory //rust_engine:search_student
bazel-bin/rust_engine/plan_match banked web/models/1700.play \
  df9ddee4c8ad7e4e99c28b273a348542ad848c3ef473674998f4775e63079a1c \
  web/models/1600.play \
  9097695bd99dcb47de082afc51e5fcdcea7045e1189f49cd5c43229489981ce4 \
  256 314159 1
```

This smoke example gives **both** players banked search. Website Expert
normally uses fixed search. `run` caches predictions only; `uncached`
is the fixed-budget parity control. Both support swapping just the
candidate's `policy` or `value` into the control. Each setup appears
twice. `seat` indexes the candidate in `vp`; `trace` uses physical seats.
Banked rows give inherited visits, fresh visits and forced status per
decision. Reversing seats does not make two independent setups.

[Banked search](../server/rust_engine/src/native/payments/bank.rs) retains
a separate subtree per seat. A nonforced decision earns one deposit and
may spend at most two, never borrowing. Stop when no other move can tie
the leader even with every remaining visit. A burn to finish still needs
the opponent replies checked. Forced choices do not earn deposits.
Do not use early stopping to generate training labels.

## Train and validate

- Parent A/B: competitive T8 averaged actors, seeds 121201/121202.
  These inherited [direct-policy training](terra-mystica-self-play.md).
  G1 uses supervised updates from self-play, not REINFORCE.
- Generate complete games with `tree_trajectory run MODEL FRAME 2048 FIRST COUNT`.
  Replay using `tree_trajectory check MODEL FRAME 2048` on stdin.
  `sample` and `check-sample` are a distinct opening-exploration variant.
- Train on 4,096 games per source, 512 eight-game updates per epoch,
  three epochs. Shuffle seeds 41/42; reset Adam moments, rates 0.003
  scalar and 0.0003 dense. Hold out 512 validation games per source.
  Pick the earliest minimum of mean policy KL plus actual outcome MSE.
  Do not use test games for selection.
- [Student](../server/rust_engine/src/native/reinforce/dense/supervised.rs):
  cross-entropy on complete payment-plan visit distributions, squared
  error on the value. Q is the mean backed-up search value weighted by
  visits, including inherited visits, from the actual decision owner's
  perspective. Z is that owner's terminal win/draw/loss. Compare Z,
  (Q+Z)/2 and Q. The policy label precedes the final burn guard; the
  replay must follow the actual executed moves.
- `search_student MODEL FRAME SEED LR RUN_SHA SEARCH_FRACTION` reads
  `fit PATH`, `val PATH` and `save PATH` on stdin. Fraction 1 trains
  on Q. [The study driver](../scripts/search_student.py) expects a pinned
  plan and verified teacher receipts. Keep the scripts together and run
  with assertions enabled. From the repo root run
  `python3 -B -m unittest discover -s scripts -v` with NumPy, SciPy and
  PyTorch installed. The private integration test checks one actual
  update, identical predictions after reload and wrong-frame rejection.

The policy objective follows AlphaZero. Search targets borrow from the
[Stockfish trainer](https://github.com/official-stockfish/nnue-pytorch/blob/986d3995137ea05f07a71d396ceb1f469db42172/model/nnue.py#L50-L83).
This is not chess alpha-beta or a pure position evaluator. Never copy
the played game's outcome onto unplayed alternatives.

## Evidence

Half credit for draws. Bootstrap whole setups, not individual games.
H denotes simultaneous Hoeffding bounds. Equal budgets are not equal time.

### Search allocation

**Bank verified 15:09 UTC.** All 256 blocks passed both audits and
independent recount, including every prefix of every game. Redistributing
unused visits gave higher scores with fewer simulations and less total
decision time than the indexed fixed-256 opponent. Same weights, both
seats on 1,024 setups per source. This is a search change, not learning.

| Source | W/D/L | Score %, paired 95% | Simultaneous % | VP gap | Mean fresh | Seconds vs control |
|---|---|---|---|---|---|---|
| A | 1037/90/921 | 52.83 [51.56,54.15] | 47.85–57.81 | +0.85 [+0.50,+1.21] | 225.3 | 908/1031 |
| B | 1048/71/929 | 52.91 [51.68,54.15] | 47.93–57.88 | +0.77 [+0.44,+1.11] | 233.1 | 890/972 |

Bank spent more than 256 fresh simulations on 35.3%/37.4% of decisions.
It retained fewer visits than fixed (268 vs 399 and 256 vs 364). So
the gain cannot be explained by running more simulations overall.

### Learning from search

**Q replication and pooled pilot verified, Dec 26 04:34 UTC.**
Recomputed W/D/L, setup-paired score intervals and VP means after the
two passes and uncached checks. Q vs original: 1,024 receipts, 16,384
games on 4,096 new setups per source. Pooled vs individual Q: 256
receipts, 4,096 games on 1,024 other setups per source. Both seats,
256 fresh simulations for each player, not time-matched. Shared draws
across sources within each experiment. Neither study yields an Elo.

| Candidate vs control | W/D/L | Score %, paired 95% | Adjusted 97.5% | Simultaneous H | VP gap [95%] |
|---|---|---|---|---|---|
| Q vs original A | 4248/212/3732 | 53.15 [52.38,53.92] | 52.28–54.05 | 50.84–55.46 | +1.52 [+1.27,+1.76] |
| Q vs original B | 4194/209/3789 | 52.47 [51.69,53.24] | 51.57–53.37 | 50.16–54.78 | +1.17 [+0.93,+1.41] |
| Pooled vs Q A | 968/45/1035 | 48.36 [46.83,49.93] | 46.58–50.15 | 43.74–52.99 | −0.49 [−0.98,+0.02] |
| Pooled vs Q B | 996/41/1011 | 49.63 [48.02,51.27] | 47.80–51.54 | 45.01–54.26 | −0.50 [−1.03,+0.03] |

The pooled pilot did not improve on the separate students. Swapping
one output at a time also fell short of the joint improvement:

| Swapped output | W/D/L | Score [95%] | Adjusted | Hoeffding | VP | vs joint |
|---|---|---|---|---|---:|---|
| A policy | 4152/217/3823 | 52.01 [51.26,52.75] | 51.06–52.94 | 49.52–54.50 | +0.62 | −1.14 [−2.07,−0.21] |
| B policy | 4075/183/3934 | 50.86 [50.11,51.61] | 49.90–51.83 | 48.37–53.35 | +0.34 | −1.61 [−2.54,−0.67] |
| A value | 3920/242/4030 | 49.33 [48.60,50.03] | 48.38–50.23 | 46.84–51.82 | −0.03 | −3.82 [−4.84,−2.81] |
| B value | 3987/203/4002 | 49.91 [49.18,50.62] | 48.99–50.83 | 47.42–52.40 | +0.23 | −2.56 [−3.55,−1.54] |

### Does it persist at higher budgets?

**Dec 26 15:13 UTC: direct Q transfer verified.** First-generation
Q vs its own original. Both players used the same bank deposit per
searched decision, retained visits and identical search kernel. Each
row uses both seats on the same 1,024 fresh setups. W/D/L is from
the Q student's perspective. Score counts a draw as half a win.

| Source, bank | W/D/L | Score % [paired 95%] | Adjusted 97.5% | Simultaneous H | VP gap [95%] |
|---|---|---|---|---|---|
| A 8192 | 1064/84/900 | 54.00 [52.44,55.59] | 52.20–55.81 | 49.38–58.63 | +1.80 [1.33,2.28] |
| B 8192 | 1011/104/933 | 51.90 [50.39,53.44] | 50.17–53.64 | 47.28–56.53 | +1.54 [1.07,2.02] |
| A 256 | 1033/56/959 | 51.81 [50.32,53.34] | 50.12–53.56 | 47.18–56.43 | +1.36 [0.90,1.84] |
| B 256 | 1011/60/977 | 50.83 [49.24,52.39] | 49.00–52.61 | 46.20–55.46 | +0.56 [0.08,1.05] |

At 8,192 both adjusted bootstrap intervals excluded 50%; neither
simultaneous Hoeffding bound did. At 256 with banking only A cleared
the adjusted bootstrap criterion.

### Generation two and final ranking

**Dec 27 04:37 UTC: final two arenas verified.** Both passed the
declared preflights, sampled regeneration, two verification passes
and independent checks of receipts, identities, seat orientation,
scores and intervals. Count receipts, not interleaved log lines.
Each table uses common draws across rows. Intervals bootstrap setup
pairs, with 99.167% adjustment over six scores per study; H is the
simultaneous 95% Hoeffding interval. No equal-time or Elo claims.

**G2 outputs vs G1.** 1,536 receipts, 24,576 games at 256 fresh per
searched decision, 2,048 setups per row. Six workers took 3,484 s
before checks (7.05 games/s). Joint means both outputs from G2;
policy/value mean just that output from G2 with the other from G1.

| G2 output | W/D/L | Score % [paired 95%] | Adjusted | H | VP gap [95%] |
|---|---|---|---|---|---|
| A joint | 1975/104/2017 | 49.49 [48.41,50.56] | 48.03–50.87 | 45.83–53.15 | −0.29 [−0.63,+0.06] |
| A policy | 1990/113/1993 | 49.96 [48.91,51.03] | 48.56–51.38 | 46.31–53.62 | −0.07 [−0.42,+0.27] |
| A value | 1967/124/2005 | 49.54 [48.54,50.54] | 48.17–50.84 | 45.88–53.19 | −0.08 [−0.37,+0.20] |
| B joint | 1952/82/2062 | 48.66 [47.55,49.79] | 47.16–50.15 | 45.00–52.32 | −0.44 [−0.79,−0.08] |
| B policy | 1973/83/2040 | 49.18 [48.08,50.32] | 47.70–50.68 | 45.52–52.84 | −0.32 [−0.67,+0.04] |
| B value | 1951/88/2057 | 48.71 [47.71,49.69] | 47.39–50.03 | 45.05–52.36 | −0.03 [−0.30,+0.25] |

Score change relative to joint on the same setups, pp [95%]: policy
+0.48 [−0.79,+1.78] A and +0.52 [−0.77,+1.82] B; value +0.05
[−1.34,+1.44] A and +0.05 [−1.42,+1.46] B. Neither swap rescued G2.
B joint and value were below half on nominal intervals but not after
adjustment. No single output is established as the cause. Retain G1.

R1 Swarmlings SH on 311 draws, G1 → challenger: A joint 196 → 207
(+3.54 pp [0,7.07]), policy 198 → 208 (+3.22 [0.32,6.43]), value
200 → 198 (−0.64 [−2.57,1.29]). Of those challenger openings,
194/196/189 also had Temple by R2 respectively. B stayed zero with
301/300/305 challenger payment opportunities. The modest A opening
shift tracks the policy more than the value in this test.

**Four-player round robin (all games 1v1).** 2,304 receipts, 18,432
games on 1,536 common draws, 256 bank deposits, all spending prefixes
and terminal replays verified. Six workers took 3,255 seconds before
checks (5.66 games/s). GA/GB are the G1 Q students; RA/RB the original
networks plus their own R6 corrections. First-listed player viewpoint.

| Pair | W/D/L | Score % [paired 95%] | Adjusted | H | VP gap [95%] | Decision s |
|---|---|---|---|---|---|---|
| GA–GB | 1639/80/1353 | 54.65 [53.14,56.14] | 52.65–56.61 | 50.43–58.88 | +1.61 [1.16,2.05] | 1456/1450 |
| GA–RA | 1518/114/1440 | 51.27 [50.05,52.51] | 49.64–52.93 | 47.05–55.49 | +1.30 [0.92,1.67] | 1490/1554 |
| GA–RB | 1565/114/1393 | 52.80 [51.27,54.28] | 50.75–54.87 | 48.58–57.02 | +1.54 [1.09,1.98] | 1474/1637 |
| GB–RA | 1360/114/1598 | 46.13 [44.63,47.61] | 44.11–48.13 | 41.90–50.35 | −0.93 [−1.37,−0.50] | 1472/1621 |
| GB–RB | 1524/88/1460 | 51.04 [49.76,52.28] | 49.32–52.80 | 46.82–55.27 | +0.58 [0.19,0.96] | 1423/1512 |
| RA–RB | 1527/130/1415 | 51.82 [50.34,53.27] | 49.79–53.76 | 47.60–56.05 | +0.80 [0.37,1.21] | 1581/1593 |

Equal-opponent averages [paired 95%], resampling each setup across all
opponents together: GA 52.91 [52.01,53.79], RA 51.48 [50.59,52.36],
RB 48.11 [47.24,49.01], GB 47.50 [46.61,48.40]%. GA leads and beat
both B players on adjusted intervals. No unique winner: GA vs RA
missed that criterion. GA is the best-supported candidate for direct
play, not a guaranteed winner. At 8,192 the earlier GA–RA result was
53.61% [52.08,55.20]. Neither result transfers the reference rating.

**Swarmlings, same 229 draws in each pairing.** R1 SH counts and game
points *while playing Swarmlings*, in table order. Last column is
the difference in Swarmlings-seat game score with descriptive paired
95% intervals; it changes both players, not just the building choice.

| Pair | R1 SH | SH plus Temple by R2 | Game points | Difference, pp |
|---|---|---|---|---|
| GA–GB | 148/0 | 143/0 | 148/107.5 | +17.69 [9.83,25.55] |
| GA–RA | 148/125 | 140/121 | 139/135 | +1.75 [−4.80,8.30] |
| GA–RB | 149/0 | 142/0 | 143/120 | +10.04 [1.75,18.56] |
| GB–RA | 0/127 | 0/124 | 117.5/150.5 | −14.41 [−22.49,−6.54] |
| GB–RB | 0/0 | 0/0 | 90/87.5 | +1.09 [−6.11,8.08] |
| RA–RB | 128/0 | 123/0 | 135.5/112 | +10.26 [1.97,18.35] |

GA built in 64.6–65.1% of games as Swarmlings across opponents,
RA in 54.6–55.9%. Both B models built none despite 200–225 actual
opportunities per matchup. GA vs GB still scored 53.92% [52.31,55.53]
on the other 1,307 setups. The gap is not confined to Swarmlings.

### Standalone evaluation

**Result: better predictions on overlooked moves, no demonstrated
improvement in choices.** The two passes verified 6,144 main games
and 43,008 paired decisions. Of those, 41,285 alternatives had zero
visits. The selected model (`compact-trajectory`) keeps each bot's
position network and adds a shared correction learned from intermediate
positions, branch outcomes and search labels. It requires no move
scoring. Both fits produced identical bytes; maximum Rust/Python
differences were 2.69e-7 signed points and 7.63e-6 VP. The test report
reproduced exactly.

Test Brier error, lower is better. Brackets give paired 95% bootstrap
intervals for new minus original. Each source has 512 held-out setups.

| Source | Nonterminal positions | Original → new | Difference [95%] |
| --- | ---: | ---: | ---: |
| A, all | 7,156 | 0.12815 → 0.12719 | −0.00096 [−0.00206, +0.00012] |
| B, all | 7,157 | 0.11875 → 0.11706 | −0.00169 [−0.00282, −0.00055] |
| A, zero visits | 3,435 | 0.13203 → 0.12994 | −0.00208 [−0.00322, −0.00094] |
| B, zero visits | 3,429 | 0.12152 → 0.11912 | −0.00240 [−0.00363, −0.00121] |

Neither improvement on the originally played moves was clear. The
512-visit evaluator still had lower overall errors (A 0.11545, B
0.10834). The new VP prediction missed by 7.46/7.66 VP on average.

| Source | Choices changed | Game points vs original (percentage points) | VP margin vs original |
| --- | ---: | ---: | ---: |
| A | 158/3,584 | +0.10 [−0.14, +0.35] | +0.095 [+0.023, +0.166] |
| B | 183/3,584 | −0.07 [−0.42, +0.27] | −0.003 [−0.079, +0.075] |

Lower error on overlooked alternatives did not establish better play.
A narrow round-six correction helped the original network, but removing
most policy capacity did not beat the full player. Keep the two tasks
separate: measuring predictions and winning games. The next comparison
is GA vs RA at equal thinking time on new setups.
