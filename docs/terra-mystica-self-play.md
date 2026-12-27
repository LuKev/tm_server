# 1v1 self-play: training lineage and reproduction

For the current website Master and supervised self-play recipe see
[position search](terra-mystica-position-search.md). Use
[TM-1800-v1](terra-mystica-elo.md) for new ratings. The historical
seed ladders below are not comparable to each other or to human ratings.

## Competitive setup

Use the base map, 14 randomly
assigned factions, 20 VP each and existing round scoring schedule.
Draw five different bonus cards from ten. The shipping card gives
3 power at income and 3 VP per permanent shipping level on passing.
It appears in half of setups in expectation. Every game adds two
4 VP + shipping towns, one 11 VP town and one 2 VP + two keys +
two steps on each cult town, even if the shipping card is absent.

To reproduce the historical direct-policy run, use `branch --recipe competitive` from a full spatial checkpoint,
then `reinforce` and `reproduce` with the same recipe. This keeps
the spatial architecture, optimizer state and paired self-play rule.
The distinct checkpoint tag survives export and prevents a silent
base-profile resume. The original CNN replay format remains base only.

Specify `arena --profile competitive` for all comparisons, including
old actors as controls. Without an override either competitive actor
selects that profile for both sides. Keep these results out of the base
Elo series; use `--profile base` only for separate legacy comparisons.
Use the per-pair `shipping_card_drawn` field to compare faction results
with and without the card. This measures availability, not who took it.

## Historical 256-simulation benchmarks

The 1,134,592-update longavg models used the mean of 16 snapshots
per seed. Changing T4 to T8 divides the policy logits by eight
instead of four, without changing the value. The replication compared
the same weights and payment-plan search with negative first-play
urgency, 256 simulations each, on 4,096 new swapped pairs per seed.

**Replicated Dec 23, 02:28 PST.** All 128 block hashes, 16-snapshot
lineage, scaling and seat swaps checked. The report reproduced from
16,384 games. Both seeds passed the score and VP conditions.

| Seed | T8 W/D/L | Score [paired 95%] | Bootstrap 95% | VP gap | R2 Temple / SH / both vs T4 |
| --- | --- | --- | --- | --- | --- |
| 121201 | 4357/281/3554 | 54.90% [52.78,57.02] | [54.19,55.61] | +1.32 | 7496/1370/697 vs 7529/1347/702 |
| 121202 | 4301/289/3602 | 54.27% [52.14,56.39] | [53.56,54.97] | +1.34 | 7623/773/213 vs 7618/750/181 |

T8 vs T4 visits below 1/256 prior: negative roots 2.33% vs 2.55%
and 2.19% vs 2.27%; nonnegative roots 0.61% vs 0.79% and 0.58% vs
0.69%. The prior threshold does not identify the same actions at both
temperatures. Swarmlings early SH: 324 vs 328 of 586 (both buildings
312 vs 319), and 0 vs 0 of 575. Witches: 1 vs 1 of 615 and 7 vs 5
of 629. The strength improvement did not resolve these opening splits.

### Further training

**Verified Dec 22 17:58 PST.** 8,388,608 additional games per seed;
32,768 natural evaluation games. Both point estimates improved but the
increment did not replicate by the paired interval criterion. No further
rating tests queued. W/D/L and paired 95% score intervals:

| Seed | vs longavg | Score | VP gap | vs 708608 | Score | 32-sim Elo |
| --- | --- | --- | --- | --- | --- | --- |
| 121201 | 4131/196/3865 | 51.62% [49.50,53.75] | +0.60 | 6360/161/1671 | 78.62% | 1666 [1645,1689] |
| 121202 | 4201/196/3795 | 52.48% [50.36,54.60] | +0.90 | 6517/115/1560 | 80.26% | 1679 [1656,1703] |

Against longavg, candidate Swarmlings built SH by round two 349/619 and
1/622 times. The split persisted; frequency alone does not establish
which opening wins.

### Exploration and town choices

**Town forks, Dec 21.** In the last 8,192 longavg games per seed
the 8 VP cult town was selected 16,232/16,233 and 16,277/16,277
times available. Neither seed took coins, workers, power or shipping.

Main, Dec 21 23:13 PST: 128 games per seed, 357 recorded town
decisions each, 2,761 / 2,762 completed continuations. Original
R2 Temple/SH/both counts: 230/36/12 and 232/26/2 per 256 seats.
Ordinary search never chose the four resource/shipping tiles. Each
was available every time and went unvisited 88–92% of the time.

These are observations about the original actors, not proof that
a given move is best. No opening or town preference is rewarded.
The difference between training distributions and search coverage
motivated fitting complete visit distributions instead of updating
only the move played. Pooling both seeds was not enough: the earlier
DuetLearn students also lost to matched controls.

**Verified Dec 22 22:11 PST.** Both students completed 1,048,576 games;
9,164,099 / 9,165,061 searches. Segment time was 15,043 / 15,024 s,
vs 5,017 / 4,744 s for the matched controls, under variable local load.
All 12,288 evaluation games completed. Each row is a separate 1,024-pair
comparison. A = 121201, B = 121202. VP is student minus opponent.

| Student / opponent | W/D/L | Score [paired 95%] | VP | Swarmlings R2 SH student:opponent / games each |
|---|---|---|---:|---|
| A / parent A | 853/36/1159 | 42.53% [38.29,46.77] | −4.81 | 17:79 / 147 |
| A / parent B | 896/45/1107 | 44.85% [40.60,49.09] | −4.07 | 30:0 / 151 |
| A / control A | 862/34/1152 | 42.92% [38.68,47.16] | −4.38 | 21:87 / 154 |
| B / parent A | 753/47/1248 | 37.92% [33.67,42.16] | −6.28 | 5:77 / 147 |
| B / parent B | 831/50/1167 | 41.80% [37.55,46.04] | −4.91 | 4:0 / 148 |
| B / control B | 854/45/1149 | 42.80% [38.55,47.04] | −4.87 | 4:0 / 145 |

Against controls, both students built a Temple in every Swarmlings
opening, including all 21/4 with SH. Coin, power, worker or shipping
towns accounted for 0/2,532 and 12/2,579 student towns respectively.
These denominators include towns where Cult was unavailable. Reject this
recipe; this does not isolate optimizer reset, training signal or search
noise, and does not rule out position learning from both seeds.

## Competitive 1700

The old target is retired. Runs before Dec 19 allowed immediate
bonus-card retakes and round-six pickups. Corrected runs inherited
the 774,144-update margin checkpoints and optimizer states but did
not reuse old games. The 32-simulation anchors in this table are the
708,608 actors on the older internal ladders.

After 8,388,608 corrected self-play games, the 839680 T4 policies beat
their own 774144 T4 parents on both seeds. Same rules, 32 simulations
per side, 4,096 fresh mirrored pairs per row. Draws count half.

| Seed | Opponent | W/D/L | Score [paired 95%] | Elo vs fixed anchor |
| --- | --- | --- | --- | --- |
| 121201 | 774144 T4 | 4991/190/3011 | 62.08% [59.96, 64.21] | — |
| 121202 | 774144 T4 | 5249/164/2779 | 65.08% [62.95, 67.20] | — |
| 121201 | 708608 | 5556/174/2462 | 68.88% [66.76, 71.01] | 1578.1 [1561.2, 1595.6] |
| 121202 | 708608 | 5900/172/2120 | 73.07% [70.95, 75.19] | 1608.4 [1590.1, 1627.6] |

The gain also held with unscaled policy priors (T1 on both sides).
Against the corresponding 774144 T1 parents, seed 121201 scored
62.46% [60.34, 64.58] (5021/191/2980) and 121202 scored 64.09%
[61.97, 66.22] (5150/201/2841). This does not compare T1 to T4.

## Website faction comparison, Dec 20

Expert played itself at 256 simulations per decision and Strong played
itself at 128. Each played 672 complete games: 84 legal matchups × four
competitive draws × both seat orders. Each faction appeared 96 times
per level (48 setups), starting at 20 VP without auction. Draws count
half. Margin is own VP minus opposing VP, averaged across all games.
See `artifacts/az/website-factions-20261220-pp70QFYp/check.cjs`.

| Faction | Expert rank | Score | Mean VP | Margin | Strong rank | Score | Mean VP | Margin |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Darklings | 1 | 87.5% | 145.1 | +14.2 | 1 | 87.0% | 145.2 | +13.0 |
| Halflings | 2 | 82.3% | 144.1 | +13.0 | 2 | 77.6% | 148.0 | +13.3 |
| Chaos Magicians | 3 | 69.8% | 137.9 | +8.8 | 3 | 77.1% | 142.7 | +10.4 |
| Engineers | 4 | 58.9% | 140.1 | +4.0 | 6 | 49.5% | 135.9 | -1.9 |
| Witches | 5 | 56.8% | 133.0 | +0.5 | 4 | 53.1% | 133.4 | +0.4 |
| Cultists | 6 | 51.6% | 131.8 | +0.7 | 9 | 44.3% | 128.7 | -3.6 |
| Nomads | 7 | 46.4% | 129.6 | -2.4 | 10 | 40.6% | 131.4 | -3.5 |
| Giants | 8 | 42.7% | 131.1 | -3.5 | 7 | 46.4% | 132.8 | -1.3 |
| Dwarves | 9 | 41.1% | 136.2 | -0.9 | 5 | 52.1% | 136.0 | +0.4 |
| Auren | 10 | 39.6% | 126.3 | -6.3 | 13 | 30.2% | 127.1 | -9.4 |
| Swarmlings | 11 | 39.1% | 129.7 | -2.8 | 11 | 38.5% | 128.8 | -3.1 |
| Alchemists | 12 | 37.0% | 127.7 | -4.9 | 8 | 45.8% | 128.0 | -3.2 |
| Mermaids | 13 | 27.6% | 125.9 | -9.6 | 12 | 38.0% | 130.3 | -2.6 |
| Fakirs | 14 | 19.8% | 126.3 | -10.8 | 14 | 19.8% | 128.8 | -8.8 |

Expert averaged 133.21 VP (21 draws), Strong 134.08 (23 draws).
These are relative faction results in two separate self-play pools;
they do not measure a head-to-head level gap. Both levels ranked the
same three factions first and Fakirs last. Mermaids had the largest
drop in relative VP margin, Engineers the largest rise. Neither
diagnoses a cause. `abilities-20261220-9a6qsNKv` reproduced all 1,344
games, matching final states, scores, decision and atomic move counts.
Counts below are per faction-seat appearance, 96 per faction per bot.
Early means through R2. Temple and Stronghold each include both. Legal
means a Stronghold upgrade was legal at some observed atomic step, even
inside payments; it excludes counterfactual lines.

| Bot | Faction | Early Temple | Early SH | Both | Early SH legal | Ever SH |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Strong 128 | All (1,344) | 1265 | 114 | 37 | 1175 | 406 |
| Expert 256 | All (1,344) | 1243 | 126 | 25 | 1098 | 431 |
| Strong | Witches | 94 | 2 | 1 | 92 | 19 |
| Expert | Witches | 96 | 0 | 0 | 88 | 25 |
| Strong | Swarmlings | 96 | 16 | 16 | 94 | 23 |
| Expert | Swarmlings | 96 | 0 | 0 | 95 | 9 |

Both bots used the Witches and Swarmlings Stronghold actions at least
once in every game where we saw them legal (Strong 17 and 23 games;
Expert 24 and 9). Mermaids claimed river towns in all 76 and 61 games
with observed opportunities, respectively. Counting all town tiles,
Mermaids claimed 95 and 144. This rules out never using those abilities,
not poor timing or missed opportunities.

`openingprobe-20261220-MnNdhA8E` reproduced all 672 Expert games.
At 1,200 decisions in rounds 1–2, at least one payment plan could build
a Stronghold. Both 905216 T4 seeds searched those same positions at 256.
Only Expert (121202) played its moves. The other seed's choices are
hypothetical, not its own self-play frequencies.

| Faction | Seed | Decisions with no SH visits | Mean SH prior | Mean SH visits | Games with a visit / choice / opportunity |
| --- | --- | --- | --- | --- | --- |
| Witches | 121202 | 59/92 | 0.00000652 | 0.36 | 30/0/88 |
| Witches | 121201 | 58/92 | 0.00000096 | 0.37 | 32/0/88 |
| Swarmlings | 121202 | 49/96 | 0.00000368 | 0.50 | 46/0/95 |
| Swarmlings | 121201 | 37/96 | 0.1327 | 34.60 | 58/15/95 |
| Giants | 121202 | 0/96 | 0.9982 | 235.59 | 96/96/96 |
| Giants | 121201 | 0/96 | 0.9685 | 222.46 | 96/94/96 |

Expert spent at most one simulation on the Witches Stronghold at any
eligible decision and at most two on the Swarmlings Stronghold. It rarely
looked far enough to see the next decision after the upgrade. That does
not show that upgrading wins. The other seed sometimes chose it for
Swarmlings on the same board. Every observed decision with a directly
legal Stronghold had at least one Stronghold plan.

`openingcontrast-20261220-QtRa1A9G` reproduced all games and 1,200
eligible decision records. The alternatives used the same seed (121202)
and tie breaks as Expert. T8 raised the mean prior for Stronghold by
over 100× for both Witches and Swarmlings, but neither alternative chose
it once for either faction. Each cell below uses exactly 256 simulations.

| Faction | Model | Decisions with 0 / 1 SH visits | Mean SH prior | Mean SH visits | Games with a visit / choice / opportunity |
| --- | --- | --- | --- | --- | --- |
| Witches | 905216 T8 | 59/30 of 92 | 0.000798 | 0.39 | 30/0/88 |
| Witches | 937984 T4 | 54/34 of 92 | 0.0000327 | 0.46 | 35/0/88 |
| Swarmlings | 905216 T8 | 47/49 of 96 | 0.000735 | 0.51 | 48/0/95 |
| Swarmlings | 937984 T4 | 48/48 of 96 | 0.0000109 | 0.50 | 47/0/95 |
| Giants | 905216 T8 | 0/0 of 96 | 0.9867 | 234.40 | 96/95/96 |
| Giants | 937984 T4 | 0/0 of 96 | 0.9996 | 242.76 | 96/96/96 |

`shcontrast-20261220-oNuGM22D` changed one decision: take the first
available Stronghold through R2 for one seat, then let Expert play both
sides as usual at 256. All controls reproduced. The table includes all
48 paired setups per faction, including 8 Witches and 1 Swarmlings
appearances without an opportunity. Intervals resample whole setups
20,000 times. Changes are alternative minus original.

| Faction | W/D/L before → after | Score change, pp [95%] | VP margin change [95%] | R2 Temple / SH / both before → after |
| --- | --- | --- | --- | --- |
| Witches | 53/3/40 → 22/5/69 | −31.25 [−43.23,−20.31] | −14.23 [−18.41,−10.25] | 96/0/0 → 37/88/29 |
| Swarmlings | 36/3/57 → 20/4/72 | −16.15 [−27.08,−4.69] | −9.11 [−12.43,−5.74] | 96/0/0 → 95/95/94 |

Among changed games only, the VP margin fell by 15.52 and 9.21.
Swarmlings still built both in 94 of 95 changed games. Missing an early
Temple cannot explain that entire result. This tests the first available
upgrade under Expert's own subsequent play, not the best timing or
strategy. Nothing from this diagnostic goes into training or ratings.

`shfollow-20261220-w8LXz6bp` reproduced both lines and switched the
focal player to 905216 seed 121201 **after** the decision in both.
The opponent stayed Expert. These are the same 48 setups per faction,
not an independent replication. Each arrow goes from the original
decision to the early Stronghold on the same boards.

| Faction, 121201 continuation | W/D/L | R2 Temple / SH / both | Special uses | Score change, pp [95%] | VP margin change [95%] |
| --- | --- | --- | --- | --- | --- |
| Witches | 48/3/45 → 19/3/74 | 96/0/0 → 29/88/21 | 22 → 487 | −30.21 [−42.71,−17.71] | −15.51 [−20.23,−11.09] |
| Swarmlings | 15/0/81 → 11/4/81 | 96/0/0 → 95/95/94 | 13 → 398 | −2.08 [−10.42,6.25] | −1.26 [−4.78,2.28] |

Switching continuations changed the Witches penalty by −1.28 VP
[−6.81,4.04] and the Swarmlings penalty by +7.85 [3.46,12.16].
The latter shrank because **ordinary play got worse**: the original
decision's margin fell from −2.76 to −13.15, while the Stronghold
line fell from −11.88 to −14.41. It was not a better Stronghold line.
Expert used Ride 52 → 488 times and free upgrades 12 → 417 times;
neither model simply ignored the unlocked ability. Do not infer that
all early builds are bad or mix the two policies based on this replay.

## December 16–18: paired policy update experiment (complete)

**Spatial at 708,608 updates beat 446,464 on both seeds.** The main
gain came from continuing single-pass paired REINFORCE, not from the
two-pass PPO variant. The model learned from self-play without search
during training. All matches here used the original base rules, not
the competitive profile above.

The selection rule chose +262,144 updates (16,777,216 additional games
per seed) out of 16 development checkpoints on reused draws. Training
reached 721,920, but that last checkpoint was not the selection. Test
300 compared the frozen selection with its parent on 4,096 fresh
seat-swapped pairs per seed, 32 simulations per move for both actors.
Draws count half; intervals use the paired 95% Hoeffding bound.

| Seed | W/D/L | Score [95%] | Mean VP, new vs old | Internal Elo change |
|---|---:|---:|---:|---:|
| 121201 | 4,556/248/3,388 | 57.13% [55.01, 59.25] | 141.85 vs 138.72 | +50 [35, 65] |
| 121202 | 4,753/251/3,188 | 59.55% [57.43, 61.67] | 140.39 vs 136.20 | +67 [52, 83] |

### Matched architecture check

Both models continued from the same 315,392-update parent for 81,920
updates (5,242,880 games per model per seed). We chose this offset after
seeing spatial development scores, so treat the follow-up as exploratory.
On 4,096 **fresh** swapped pairs per seed at 32 simulations per side,
spatial scored 52.23% [50.11%, 54.35%] and 53.73% [51.61%, 55.85%]
against compact paired (`control-20261216/result-1.json`).

On the same 2,048 additional pairs per seed against the 315,392 parent,
compact scored 52.92% [49.92%, 55.92%] and 50.28% [47.28%, 53.28%].
Spatial scored 53.42% [50.42%, 56.42%] and 55.55% [52.55%, 58.56%].
Tests 2 and 3 share draws, so don't count them as independent tests.

This suggests a benefit at equal game count, not necessarily equal cost.
Across the last 65,536 updates per seed, both seeds running concurrently,
spatial took 5.75 training hours versus 5.00 for compact (405 vs 466
games/s, including verification). Training ran at different times.
Compare fixed wall-time budgets before scaling again.

### Openings through round two

Test 300, previous incumbent → selected spatial, by seed. Each player
can build both types. These are observations, not training signals.

| Event | 121201 | 121202 |
|---|---:|---:|
| Temple, any faction | 94.9% → 94.8% | 98.4% → 94.0% |
| Stronghold, any faction | 9.1% → 8.8% | 3.4% → 7.7% |
| Giants Stronghold | 89.2% → 89.4% | 23.6% → 71.8% |
| Swarmlings Stronghold | 28.0% → 26.2% | 14.9% → 16.5% |

An early Stronghold was legal for the spatial Swarmlings at least
once in 536/561 and 602/611 games. Its low frequency mostly reflects
other moves being chosen. These games cannot establish whether
building the Stronghold instead would have won more often.

**December 15 incumbent: paired at 315,392 updates.** Against board at
212,992 it scored 61.83% [59.71%, 63.95%] and 62.12% [59.99%, 64.24%]
at 32 simulations each (4,096 seat-swapped setups per seed). Under
`artifacts/az/improve-20261214`, use `challenger-SEED.play` for play or
`paired-SEED/102400` for training. Seeds: 121201 and 121202. The suffix
is the offset from 212,992. This was a development comparison.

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
The direct recipe uses no search target or reused replay. This is
**not** AlphaZero.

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

`faction` keeps the inventory model's 38,048 weight slots and adds one
learned term per decision owner's faction × move tag × first argument.
For example, two factions with the same home terrain can now learn
different Temple vs Stronghold preferences. It packs unused argument
slots for actions with only one or two possible arguments. All wallet
bins remain intact. The new layout has its own checkpoint format
(`TMPOL005`); don't resume it from an inventory checkpoint.

Training starts uniformly. The first faction is random among the 14 base
factions, the second random among the 12 with a different home terrain.
Neither actor chooses. For batches of four or more games the faction
runner splits the same sequence of starts into up to four parallel groups
and combines gradients in a fixed order before one Adam update.

## Faction results

Two fresh runs, same training seeds and random starts as inventory, 4,096
updates × 64 games, Adam .01. The comparison changes the policy and
floating-point reduction order, not the game count or model size. No
expert data, opening rewards, or faction selection. Local checkpoints:
`artifacts/az/faction-20261212/faction-{121201,121202}-4096.play`. Use
the pinned `faction` executable and full `SEED/4096` for continuation.

Faction vs inventory at step 4,096. Each row uses 1,024 development pairs,
swapping models within each setup. Score counts draws as half. Brackets
are per-comparison 95% Hoeffding bounds on pair means. Both budgets reuse
the same setups; seeds and budgets aren't pooled for strength.

| Training seed | Simulations each | W/D/L | Score % |
| --- | ---: | --- | --- |
| 121201 | 32 | 1187/36/825 | 58.8 [54.6, 63.1] |
| 121202 | 32 | 1216/35/797 | 60.2 [56.0, 64.5] |
| 121201 | 0 | 1178/36/834 | 58.4 [54.2, 62.6] |
| 121202 | 0 | 1198/37/813 | 59.4 [55.2, 63.6] |

At 32 simulations both models built an early Temple in all 4,096 games.
Only the new model built an early Stronghold, once (Engineers). Its
Stronghold was immediately legal by round two in 3,788 games. At least
one Temple was chosen over a legal Stronghold on the same hex in all
3,788. Later Strongholds rose from 383 to 568. Engineers built multiple
early Temples in 124/272 games vs 61/272 previously. These are observed
preferences, not evidence that an opening caused the strength gain.
See `openings-4096-32.csv` in the local results directory for all factions.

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

## Run from server/

On macOS the dense trainer uses Accelerate. Linux defaults to scalar Rust.
For a Linux CPU benchmark install LP64 OpenBLAS (not ILP64), build with
`--define=tm_openblas=1` and confirm the binary links to OpenBLAS with
`ldd`. Keep `OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1` for training and
pass both via `--test_env` for Bazel tests. Record the library version
separately; the executable hash does not identify shared libraries.
Check local reproduction before timing. Compare natural games and
decisions per second, including checkpoint verification, at identical
batch size and seed concurrency. Mac tests do not validate Linux.

Use a new path and keep the binary with the files. A segment consumes only
its parent and fresh games. It saves both an actor with Adam state and
an adjacent `.tape`. Give `reproduce` the same arguments to recompute the
entire segment and compare bytes without publishing. Verify each link in
order. Choose `--recipe linear` (default), `--recipe baseline`,
`--recipe local`, `--recipe inventory`, `--recipe faction`, `--recipe dense`,
`--recipe entropy`, `--recipe slow`, `--recipe board`, `--recipe guided`,
`--recipe paired`, `--recipe ranked` or `--recipe spatial` for all segments. The frozen
second experimental binary
uses `--advantage true` for baseline instead. Arena mode `actor-zero`
turns off the value estimate but leaves exact terminal outcomes alone.

Add `--openings true` to `arena` to see each faction's opening in both
seat assignments. For example, `baseline_first` describes the baseline
playing the first seat in the second game. `temples_r2` counts Temple
upgrades through round two, even if later upgraded to a Sanctuary.
`stronghold_round` is zero if never built. `stronghold_legal_r2` means
immediately legal at least once in rounds 1–2. `temple_over_stronghold_r2`
means a Temple was built with a legal Stronghold alternative on that
hex at least once in those rounds. These are diagnostics, not rewards.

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

The private [website release](rust-server-migration.md) uses
`choose_plan` for the first four levels and `BankedPlayer` for Master.
No website games enter training.

The `export` command produces a play-only actor without optimizer
state. It cannot resume direct policy training. A supervised student
can initialize from compatible play weights with fresh moments.
