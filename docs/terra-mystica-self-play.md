# Direct policy learning in 1v1 Terra Mystica

[Checkpoint Elo history](terra-mystica-elo.md) tracks the two training
seeds separately, with direct match results and uncertainty. It is an
internal comparison at 32 simulations, not a rating against people.

## Master 1850 at 256 simulations

Dec 20: the user reduced the Master budget from 512 to 256. This is now
the primary goal. Keep the 32-vs-32 ladder as a training diagnostic.
Use the website's payment plans at exactly 256 simulations per decision against
the same 708608 reference Actors at 32, fixed 1440/1435 by seed. Random
competitive setups, no auction, swap controllers on each draw, half
credit for draws. Apply the formula below directly. 1850 corresponds to
91.374% and 91.598% (use unrounded thresholds). This combines model and
search quality. Do not add an inferred search bonus or credit the ladder.

First 256 development screen: 905216 T4, 256 competitive pairs per seed,
`artifacts/az/master256-20261220-igOMNvp3/plan.json`. All 1,024 games
finished naturally. Scores include half draws. Intervals use the paired
95% Hoeffding bound. Openings count Temple / Stronghold / both by R2.

| Seed | W/D/L | Score (95%) | Internal Elo (95%) | Mean VP gap | Candidate vs reference openings |
| --- | --- | --- | --- | --- | --- |
| 121201 | 395/8/109 | 77.93% [69.44,86.42] | 1659 [1583,1761] | +10.58 | 478/58/25 vs 484/54/27 |
| 121202 | 409/6/97 | 80.47% [71.98,88.96] | 1681 [1599,1797] | +12.40 | 482/37/8 vs 486/23/1 |

These estimates supersede adding an assumed search bonus to the ladder.
On the same setups and checkpoints, 512 minus 256 against the reference
was +2.73 percentage points [0.00,5.57] and +1.86 [−0.59,4.39], with
VP margins up 1.06 and 0.86. Both descriptive 95% intervals include zero
(20,000 whole-setup bootstrap samples, `compare.cjs`). This is not a
head-to-head test. Neither 512 result can qualify Master.

After the learning-rate comparison, `masterhalf-20261220-rLR4fn4H`
tested the selected 937984 T4 pair on 256 **new** paired setups per seed.
The 1,024 games ended naturally. Both point estimates rose, but the
intervals overlap the previous estimates. Neither qualifies for Master.

| Seed | W/D/L | Score (95%) | Internal Elo (95%) | Mean VP gap | R2 Temple / SH / both vs reference |
| --- | --- | --- | --- | --- | --- |
| 121201 | 411/9/92 | 81.15% [72.66,89.64] | 1694 [1610,1815] | +12.83 | 466/77/31 vs 480/52/23 |
| 121202 | 419/11/82 | 82.91% [74.42,91.40] | 1709 [1621,1846] | +12.78 | 475/52/15 vs 478/31/3 |

Dec 20, 16:11 PST: `mastert8-20261220-rAz9Da8Q` finished the anchor
test with the same 937984 weights, now T8. All 1,024 games finished
naturally. The 256 new seat-swapped setups per seed differ from T4's.
The first estimate rose and the second fell; neither change establishes
a temperature effect. Use the separate head-to-head test for that.
Neither seed clears the Master threshold.

| Seed | W/D/L | Score (paired 95%) | Internal Elo (95%) | Mean VP gap | R2 Temple / SH / both vs reference |
| --- | --- | --- | --- | --- | --- |
| 121201 | 424/12/76 | 83.98% [75.50,92.47] | 1728 [1635,1876] | +13.62 | 472/68/29 vs 488/52/28 |
| 121202 | 401/10/101 | 79.30% [70.81,87.79] | 1668 [1589,1778] | +13.43 | 473/45/8 vs 485/26/3 |

The T8 models built both early as Swarmlings in 14/42 and 0/30 games.
Witches never built early Strongholds (0/42 and 0/44); Giants always
did (38/38 and 34/34). These are small descriptive samples.

The Expert cross-check finished at 18:21 PST. All 1,024 games ended
naturally on fresh setups. Both sides used 256 simulations. Only the
first seed's paired 95% interval excludes 50%. This compares 937984 T8
to 905216 T4 seed 121202, so it cannot isolate the effect of T8 or
replace the fixed-reference rating.

| Seed | W/D/L | Score [paired 95%] | VP gap | R2 Temple / SH / both vs Expert |
| --- | --- | --- | --- | --- |
| 121201 | 291/21/200 | 58.89% [50.40,67.37] | +3.50 | 486/62/36 vs 482/39/9 |
| 121202 | 286/12/214 | 57.03% [48.54,65.52] | +1.95 | 476/42/6 vs 474/45/7 |

Swarmlings built both early in 18/41 and 0/44 appearances; Expert
did so in neither sample. Neither side built early Witches Strongholds.

**Swarmlings vs Expert, 937984 at 256.** In the completed masterhalf
and mastert8 games, each setup contributes only the game where the
candidate played Swarmlings. Every early Stronghold was built in R1
and accompanied by a Temple by R2. Win rates below exclude draws from
the numerator, not the denominator.

| Prior | Seed | W/D/L | Wins | VP gap | R2 Temple / SH / both | W/D/L with R1 SH |
| --- | --- | --- | --- | --- | --- | --- |
| T4 | 121201 | 32/7/15 | 59.3% | +5.48 | 54/23/23 | 14/4/5 |
| T4 | 121202 | 15/3/26 | 34.1% | −1.30 | 43/0/0 | — |
| T8 | 121201 | 23/0/18 | 56.1% | +2.90 | 41/18/18 | 12/0/6 |
| T8 | 121202 | 19/3/22 | 43.2% | +1.00 | 44/0/0 | — |

The seeds played different setups against the same opponent. These
post hoc results do not isolate the upgrade: even without the R1
Stronghold, 121201 won 18/31 at T4 and 11/23 at T8. See shcontrast
and shfollow below for the separate forced-upgrade tests.

Dec 20, 23:21 PST: the averaged T4 checkpoints in
`masterswa-20261220-mU38eWBH` completed all 1,024 games against
the fixed references (256 vs 32). Each seed had 256 fresh mirrored
setups. Both estimates exceed the earlier 937984 T4 estimates, but
these are different draws, not a head-to-head gain. Neither seed
reached the 1850 point threshold. No confirmation attempt.

| Seed | W/D/L | Score [paired 95%] | Internal Elo [95%] | Mean VP gap | R2 Temple / SH / both vs reference |
| --- | --- | --- | --- | --- | --- |
| 121201 | 426/11/75 | 84.28% [75.79,92.77] | 1732 [1638,1883] | +14.88 | 459/84/32 vs 485/53/26 |
| 121202 | 428/10/74 | 84.57% [76.08,93.06] | 1731 [1636,1886] | +16.01 | 480/46/15 vs 489/22/1 |

As Swarmlings these candidates built early Strongholds in 12/32 and
0/38 games, both buildings in 11/32 and 0/38. As Witches they built
early Strongholds in 0/38 and 0/29.

Dec 21, 02:09 PST: the same averaged T4 checkpoints finished 1,024
natural games against Expert, both sides at 256. Both scored above
50%, but only 121201 cleared 50% at the paired lower bound. This
checks play against a stronger opponent, not the fixed-reference rating.

| Seed | W/D/L | Score [paired 95%] | Mean VP gap | R2 Temple / SH / both vs Expert |
| --- | --- | --- | --- | --- |
| 121201 | 295/20/197 | 59.57% [51.08,68.06] | +4.18 | 465/85/38 vs 476/40/5 |
| 121202 | 288/17/207 | 57.91% [49.42,66.40] | +2.89 | 476/44/8 vs 475/44/7 |

As Swarmlings, 121201 went 23/2/13 and built a Stronghold in R1 in
20/38 games (19 also had a Temple by R2). Seed 121202 went 16/2/18
with no early Strongholds. Neither built an early Witches Stronghold.
As with 937984, different draws and policies prevent a causal reading.

The next development screen, `masterswa8-20261221-ciccmUcv`, tests
whether combining the averaged model with the broader policy prior
that helped 905216 can close the remaining gap. Reproduce the same
16-snapshot mean within each seed and verify that only policy scaling
changes from T4 to T8. Use 256 fresh mirrored setups per seed against
each of 708608 at 32 and Expert at 256. The candidate always uses 256.
This measures the combination, not a direct temperature effect. It
cannot change the control in t8transfer or count as a Master attempt.

Dec 21, 03:52 PST: both averaged T8 candidates finished with identical
W/D/L on distinct draws in 1,024 natural games. The five-point rating
gap comes from the two fixed references. Neither estimate is near the
required score of over 91%, and neither establishes a gain over T4.

| Seed | W/D/L | Score [paired 95%] | Internal Elo [95%] | Mean VP gap | R2 Temple / SH / both vs reference |
| --- | --- | --- | --- | --- | --- |
| 121201 | 429/7/76 | 84.47% [75.98,92.96] | 1734 [1640,1888] | +15.15 | 467/66/22 vs 485/43/17 |
| 121202 | 429/7/76 | 84.47% [75.98,92.96] | 1729 [1635,1883] | +17.03 | 482/44/16 vs 488/23/2 |

The candidates built both by R2 in 9/25 and 0/31 Swarmlings games
and 1/42 and 0/41 Witches games. All early Strongholds for these
factions were accompanied by a Temple.

Dec 21, 05:59 PST: the averaged T8 candidates beat Expert across both
seeds at 256 simulations each. All 1,024 games finished naturally.
Both paired lower bounds exceed 50%. This establishes an advantage
over Expert on these draws, not an Elo rating or a T8-over-T4 effect.

| Seed | W/D/L | Score [paired 95%] | Mean VP gap | R2 Temple / SH / both vs Expert |
| --- | --- | --- | --- | --- |
| 121201 | 309/15/188 | 61.82% [53.33,70.30] | +4.88 | 456/77/22 vs 471/45/6 |
| 121202 | 306/11/195 | 60.84% [52.35,69.33] | +4.39 | 476/53/19 vs 472/47/9 |

As Swarmlings, 121201 won 21/31 (67.7%, one draw), including 10/12
when it built an R1 Stronghold. Eleven of those 12 also had a Temple
by R2. Seed 121202 won 22/41 (53.7%, no draws) without an early
Stronghold. These small samples use different setups and do not
isolate the benefit of a Stronghold. Neither built an early Witches
Stronghold.

Dec 21, 05:30 PST: `masterfpu-20261221-SxmR4C7t` tests the replicated
search change from fpurep below. Keep 937984 T4 and use min(0, node
value) for unvisited moves on the candidate only. Compare 256 website
payment-plan simulations against the fixed 708608 Actors at 32, then
against Expert at 256. Each test uses 256 new paired setups per seed.
The unchanged-search replay matched all eight archived masterhalf
games used for parity; exclude them. This measures transfer, not
independent confirmation. Do not add the head-to-head gain to Elo.

Dec 21, 07:06 PST: all 1,024 reference games ended naturally. The
937984 T4 estimates with negative first-play urgency are below 1850.
They do not establish a gain against the reference over unchanged
search: masterhalf used different draws. The direct improvement in
fpurep was against the same network at 256, not this opponent.

| Seed | W/D/L | Score [paired 95%] | Internal Elo [95%] | Mean VP gap | R2 Temple / SH / both vs reference |
| --- | --- | --- | --- | --- | --- |
| 121201 | 414/9/89 | 81.74% [73.25,90.23] | 1700 [1615,1826] | +12.88 | 475/63/26 vs 486/48/23 |
| 121202 | 427/11/74 | 84.47% [75.98,92.96] | 1729 [1635,1883] | +14.71 | 476/45/9 vs 481/28/3 |

Swarmlings built both by R2 in 12/41 and 0/37 appearances. Neither
candidate built an early Witches Stronghold.

Dec 21, 09:18 PST: all 1,024 games against Expert finished naturally
at 256 on both sides. Only 121201 cleared 50% at the paired lower
bound. This comparison does not change the reference ratings.

| Seed | W/D/L | Score [paired 95%] | Mean VP gap | R2 Temple / SH / both vs Expert |
| --- | --- | --- | --- | --- |
| 121201 | 307/16/189 | 61.52% [53.04,70.01] | +4.07 | 468/67/25 vs 476/51/16 |
| 121202 | 293/12/207 | 58.40% [49.91,66.89] | +3.46 | 483/42/13 vs 479/40/7 |

As Swarmlings, 121201 won 22/31 (two draws), including 8/10 with an
R1 Stronghold. Seed 121202 won 26/44 (no draws) without one. Both
always built a Temple by R2 as Swarmlings. Neither built an early
Witches Stronghold. Different setups preclude a causal comparison.

The next development test, `masterswafpu-20261221-100Nda0x`, combines
the paydecay 16-snapshot average at T4 with negative first-play urgency.
The average beat 937984 at 32 and the search change beat standard search
on 937984 at 256. Neither result shows that the combination is stronger.
Measure it directly on 256 fresh paired setups per seed against fixed
708608 Actors at 32, then 256 different pairs against Expert at 256.
Only the candidate uses the changed search. Exclude the eight parity
games. Do not infer the effect of either component from differences
across these independent draws.

Dec 21, 07:35 PST: all 1,024 reference games ended naturally. The
T4 average with negative first-play urgency has the highest 256
development estimates so far for each seed. Both fall about five
score percentage points short of the 1850 thresholds. The intervals
overlap earlier results, so this is not a demonstrated rating gain.

| Seed | W/D/L | Score [paired 95%] | Internal Elo [95%] | Mean VP gap | R2 Temple / SH / both vs reference |
| --- | --- | --- | --- | --- | --- |
| 121201 | 439/6/67 | 86.33% [77.84,94.82] | 1760 [1658,1945] | +14.74 | 463/79/34 vs 481/61/33 |
| 121202 | 441/6/65 | 86.72% [78.23,95.21] | 1761 [1657,1954] | +16.99 | 478/47/14 vs 487/26/1 |

As Swarmlings, 121201 won 40/45 games (one draw), including 15/17
with an R1 Stronghold and 25/28 without. Seed 121202 won 31/40 (two
draws) without an early Stronghold. Both always built a Temple by R2
as Swarmlings. Neither built an early Witches Stronghold. These are
descriptive counts against the 32-simulation references, not Expert.

Dec 21, 09:38 PST: all 1,024 Expert games ended naturally. Both
averaged T4 candidates with negative first-play urgency beat Expert
at 256 simulations each. This cross-check gives no Elo credit.

| Seed | W/D/L | Score [paired 95%] | Mean VP gap | R2 Temple / SH / both vs Expert |
| --- | --- | --- | --- | --- |
| 121201 | 317/19/176 | 63.77% [55.28,72.26] | +5.87 | 454/95/38 vs 464/61/13 |
| 121202 | 294/24/194 | 59.77% [51.28,68.25] | +4.61 | 479/39/6 vs 482/39/9 |

As Swarmlings, 121201 won 24/35 (68.6%, one draw) against Expert.
With an R1 Stronghold it went 12/1/0, including 12 games with a Temple
by R2. Without that opening it went 12/0/10. Seed 121202 went 11/2/18
(35.5% wins) without any early Strongholds. Neither side built an
early Witches Stronghold. These post hoc splits use different setups;
they do not show that forcing the upgrade would improve results.

Dec 21, 10:00 PST: `mastert8fpu-20261221-q60rHBpS` tests whether
the two search changes that separately beat standard T4 at 937984
also work together. Use the unaveraged 937984 T8 exports and set
unvisited Q to min(0, node value) only for the candidate at 256.
Per seed, use 256 fresh paired setups vs 708608 Actor 32, then 256
other pairs vs Expert 256. Exclude eight parity games. This is a
development estimate, not a test of additivity or Master qualification.
The separate averaged T8 replication must still pass on its own.

Dec 20: all 1,024 games at 512 ended naturally. Each row uses 256
seat-swapped setups and two-sided paired 95% Hoeffding intervals. The
last column counts games with Temple / Stronghold / both through R2;
the first two counts include both. Reusable evaluations are exact
matches to the preceding decision by that policy, not measured speedup.

| Seed | W/D/L | Score (95%) | Internal Elo (95%) | Mean VP gap | Reusable | Candidate vs reference openings |
| --- | --- | --- | --- | --- | --- | --- |
| 121201 | 409/8/95 | 80.66% [72.18,89.15] | 1688 [1606,1806] | +11.64 | 65.30% | 478/61/27 vs 484/56/29 |
| 121202 | 419/5/88 | 82.32% [73.84,90.81] | 1702 [1615,1833] | +13.26 | 62.62% | 480/37/7 vs 486/22/0 |

The direct 512-vs-Expert-256 test (`master-expert-20261220-B0MZ9syF`)
also finished all 1,024 games. Only the second row holds the network
fixed. Its paired Hoeffding interval includes 50%, though the narrower
descriptive paired bootstrap suggests a benefit. Neither row estimates
256 strength against the fixed 708608 references.

| 512 seed | W/D/L | Score [paired 95%] | Bootstrap 95% | VP gap | R2 Temple / SH / both vs Expert |
| --- | --- | --- | --- | --- | --- |
| 121201 | 294/18/200 | 59.18% [50.69,67.67] | [55.66,62.79] | +2.45 | 480/62/32 vs 471/45/5 |
| 121202 | 267/24/221 | 54.49% [46.00,62.98] | [51.56,57.52] | +0.51 | 483/39/11 vs 487/35/10 |

Evaluate each newly selected pair at 256 against the fixed references.
Prioritize candidates that improve both seeds, not just a favorable draw.
Check against Expert 256 separately
to detect a candidate that only beats weak opponents. For independent
Master confirmation freeze both models, search implementation, budgets
and sample size before fresh setups. Keep a separate attempt count
(none yet). Apply the same paired one-sided bounds and error allocation
as the 1700 test below, requiring both lower bounds above 1850 at 256.
Do not unlock or deploy on a development estimate.

[Stockfish probes prior positions](https://github.com/official-stockfish/Stockfish/blob/master/src/search.cpp).
Our narrower experiment reuses only neural evaluations from the previous
decision of the same policy in the same game, never visits, values backed
up through the tree or search cutoffs. Match the position key and ordered
action bytes. First measure overlap without changing search. Then compare
uncached and cached decisions on identical games, reversing run order
across seats. See `artifacts/az/master-reuse-20261220-UxZMKMHh/plan.json`.
The timing sample reuses games and is not independent strength evidence.

Dec 20: all 64 runs matched the original per-move state digest, terminal
scores, counts and expected overlap. Each seed used eight distinct games
with two repetitions per variant. These are 512-simulation decision
times on a shared training host, not website latency or training speed.

| Seed | Reusable evaluations | Original → cached seconds | Faster games | Per-game cached/original range |
| --- | --- | --- | --- | --- |
| 121201 | 382768 / 592072 | 267.14 → 227.86 | 7/8 | 0.68–1.07 |
| 121202 | 361202 / 587264 | 185.14 → 142.75 | 8/8 | 0.69–0.85 |

Follow-up: `artifacts/az/planreuse-20261220-nXt9x4NG/plan.json` tests
reusing both the legal plans and the evaluation versus uncached search.
Require matching canonical state and owner, same game and model. Compare
both searches at every decision, alternating order and reversing on
repeat. Require matching plans, visits, prior and value bits, choice and
replayed action/state digest. Exclude one warmup per seed. Only pursue
if total candidate time falls on both seeds. This does not isolate the
incremental effect of plan reuse versus evaluation reuse alone.

Both seeds passed. The 32 measured games include two runs each of 16
distinct games. All 2,662 paired 512-simulation decisions matched across
138,158 root choices. The cached search was faster in each measured run.

| Seed | Reused plans and evaluations | Original → cached seconds | Per-run cached/original range |
| --- | --- | --- | --- |
| 121201 | 377472 / 558618 | 289.68 → 202.05 | 0.61–0.81 |
| 121202 | 302954 / 499538 | 216.85 → 152.24 | 0.60–0.83 |

The opt-in engine API now binds a session to an immutable policy. It
keeps just the previous completed decision and discards partial work on
error. The existing single-decision interface remains uncached.
`artifacts/az/planapi-20261220-Vtkz5BRS/plan.json` tests exact move
agreement and timing with the real API at 128, 256 and 512, reusing
the prior 512 game traces as a regression test. These optimizations
target playing and evaluation, not search-free training updates.

The API passed all 98 runs including two warmups. Each row below
excludes warmups and measures eight games twice in opposite timing
orders. All 8,284 paired decisions matched; the 512 runs also reproduced
the previous action and state digests. Every timed game was faster with
reuse on this shared host. Values below are cached / uncached wall time.

| Seed | Simulations | Decisions | Total ratio | Per-run range |
| --- | ---: | ---: | ---: | --- |
| 121201 | 128 | 1538 | 0.649 | 0.550–0.752 |
| 121202 | 128 | 1274 | 0.662 | 0.559–0.766 |
| 121201 | 256 | 1542 | 0.685 | 0.568–0.845 |
| 121202 | 256 | 1268 | 0.683 | 0.533–0.808 |
| 121201 | 512 | 1426 | 0.707 | 0.622–0.834 |
| 121202 | 512 | 1236 | 0.694 | 0.611–0.851 |

The separate `master-expert-20261220-B0MZ9syF` cross-check uses one
validated session per seat per game. Both 905216 T4 candidates at 512
face the website Expert (121202 T4 at 256). Only the 121202 comparison
isolates the search budget. Use 256 fresh competitive pairs per seed;
report half-draw score, paired Hoeffding bounds and a descriptive
whole-pair bootstrap interval, VP margin and early buildings. This is
not a rating test and cannot replace the 708608 anchors.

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

## Competitive 1700

**Dec 19 rules change.** Results before `legalmargin-20261219` allowed
immediate bonus-card retakes and round-six card pickups. They are historical
only. The new run inherits both 774144 margin checkpoints and optimizer
states, never old game records. Test 0 remeasures those T4 policies against
the same 708608 anchors. After 65,536 new batches of 64 games per seed,
compare final T4 directly to parent T4 and to the anchors, plus T1 to
parent T1. Use 4,096 fresh pairs per comparison per seed. Do not interpret
a change across rulesets as learning or count these as target attempts.

Corrected test 0: 774144 T4 vs 708608, 4,096 pairs per seed at 32
simulations per side. The intervals below use paired 95% Hoeffding bounds.

| Seed | W/D/L | Score | Internal Elo | Shipping VP drawn / absent |
| --- | --- | --- | --- | --- |
| 121201 | 4757/204/3231 | 59.31% | 1505.5 [1490.3, 1520.9] | 63.41% / 55.18% |
| 121202 | 4760/148/3284 | 59.01% | 1498.3 [1483.2, 1513.7] | 62.60% / 55.40% |

The shipping split is descriptive. These matches measure the warm start,
not the effect of the new training updates.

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

The direct parent advantage also held without shipping VP (63.35% and
66.37%). The replicated gain justifies continuing unchanged before
altering the reward or learning rate. After legalmargin's final audit,
`legalextend-20261219` continues both optimizer states to 905216 with
the same three comparisons on new setups. No target attempt yet.

At 905216, another 8,388,608 self-play games improved the score against
the parent again, but by much less. Independent raw-block checks passed
for all three tests (4,096 pairs per seed per row, 32 simulations per side).

| Seed | Opponent | W/D/L | Score [paired 95%] | Elo vs fixed anchor |
| --- | --- | --- | --- | --- |
| 121201 | 839680 T4 | 4203/204/3785 | 52.55% [50.43, 54.67] | — |
| 121202 | 839680 T4 | 4357/205/3630 | 54.44% [52.32, 56.56] | — |
| 121201 | 708608 | 5751/200/2241 | 71.42% [69.30, 73.55] | 1599.1 [1581.4, 1617.6] |
| 121202 | 708608 | 6039/142/2011 | 74.58% [72.46, 76.71] | 1622.0 [1603.1, 1642.0] |
| 121201 | 839680 T1 (both T1) | 4150/203/3839 | 51.90% [49.78, 54.02] | — |
| 121202 | 839680 T1 (both T1) | 4342/228/3622 | 54.39% [52.27, 56.52] | — |

Both primary T4 comparisons cleared 50% at the lower bound. The secondary
T1 result for 121201 did not. These are within-temperature comparisons,
not evidence that T4 itself outperforms T1.

Against 839680, the new T4 actors built both Temple and Stronghold by
round two as Swarmlings in 201/589 and 1/587 appearances. The seeds
still disagree despite both improving overall. This is not a causal
test of either opening. T1 also showed the split: 188/540 and 0/583
Swarmlings built both by round two.

`legalrate-20261219` tested whether smaller updates help at this
stage. After the T1 audit, both 905216 optimizers branched twice, holding
everything but Adam's learning rate fixed (0.0025 vs 0.00125). Train
32,768 updates × 64 games per branch per seed. No auction. Evaluate T4
on 4,096 fresh pairs per seed per contrast at 32 simulations per side.
Use half rate only if its paired 95% lower bounds exceed 50% against
both the constant rate and 905216 on both seeds. Otherwise keep constant
if it beats 905216 by the same criterion, else retain 905216. Rate each
arm against the original anchors separately. No target attempt.

Dec 20: half rate beat fixed and its 905216 parent on both seeds.
Fixed did not show a clear gain over 905216. This meets the half-rate
selection rule. Neither anchor test affects selection.

| Seed | Test | W/D/L | Score [paired 95%] | Mean VP gap |
| --- | --- | --- | --- | --- |
| 121201 | Half vs fixed | 4274/204/3714 | 53.42% [51.30,55.54] | +1.47 |
| 121202 | Half vs fixed | 4217/182/3793 | 52.59% [50.47,54.71] | +0.95 |
| 121201 | Fixed vs 905216 | 4130/221/3841 | 51.76% [49.64,53.89] | +0.54 |
| 121202 | Fixed vs 905216 | 4055/209/3928 | 50.78% [48.65,52.90] | +0.34 |
| 121201 | Half vs 905216 | 4415/216/3561 | 55.21% [53.09,57.33] | +2.10 |
| 121202 | Half vs 905216 | 4287/198/3707 | 53.54% [51.42,55.66] | +1.30 |
| 121201 | Fixed vs 708608 | 5760/144/2288 | 71.19% [69.07,73.31] | +9.17 |
| 121202 | Fixed vs 708608 | 6009/146/2037 | 74.24% [72.12,76.37] | +11.27 |
| 121201 | Half vs 708608 | 6022/162/2008 | 74.50% [72.38,76.62] | +10.70 |
| 121202 | Half vs 708608 | 6170/132/1890 | 76.12% [74.00,78.25] | +12.13 |

At 32 simulations per side, the fixed-rate arm measured 1597.2
[1579.6,1615.6] and 1618.9 [1600.1,1638.7] against the anchors.
The selected half-rate arm measured 1626.2 [1607.3,1646.2] and
1636.4 [1616.7,1657.4]. All 81,920 arena games passed verification.
The direct comparisons, not the difference in anchor ratings, support
the learning-rate change.

`masterhalf-20261220-rLR4fn4H` also tested the 937984 half-rate T4
models against Expert (905216 T4 seed 121202). Both sides searched
256 simulations with bundled payments. All 1,024 games on 256 fresh
pairs per seed finished naturally. Both estimates favor the new models,
but both paired 95% Hoeffding intervals include 50%. Only the separate
708608 comparison estimates internal Elo. Neither confirms Master.

| Seed | W/D/L | Score [paired 95%] | VP gap | R2 Temple / SH / both vs Expert |
| --- | --- | --- | --- | --- |
| 121201 | 263/24/225 | 53.71% [45.22,62.20] | +1.02 | 478/77/44 vs 478/50/16 |
| 121202 | 265/13/234 | 53.03% [44.54,61.52] | +1.81 | 474/48/11 vs 471/47/7 |

Search screen: `negativefpu-20261220-XCcHRplt`. At a node the
network evaluates as losing, initializing each unseen action at zero
can make weak moves look better than visited ones. Test the lower of
zero and the current node's value for unvisited actions only. Unlike
the earlier node-value test this leaves positive nodes alone. Same
937984 T4 checkpoint on both sides, 256 simulations each, 512 new
pairs per seed. Track visits to moves with prior below 1/256 by root
value sign. Only pursue a larger fresh test if both seeds score above
50% with positive VP margins. No adoption or rating from this screen.

All 2,048 games finished naturally. Both seeds passed the screen, but
only the second paired Hoeffding interval excludes 50%. Bootstrap
intervals resample whole setups 20,000 times and are descriptive.
Opening counts include both buildings in the first two columns.

| Seed | W/D/L | Score [paired 95%] | Bootstrap 95% | VP gap | R2 Temple / SH / both vs control |
| --- | --- | --- | --- | --- | --- |
| 121201 | 529/41/454 | 53.66% [47.66,59.66] | [51.56,55.76] | +1.75 | 939/144/62 vs 939/138/56 |
| 121202 | 553/43/428 | 56.10% [50.10,62.11] | [54.15,58.11] | +2.68 | 942/108/27 vs 942/110/28 |

At roots with negative network estimates, plans with prior below
1/256 received 2.58% vs 15.25% and 2.67% vs 15.98% of simulations
(candidate vs control). At nonnegative roots the shares were
0.84% vs 0.89% and 0.93% vs 1.30%. These are different positions
within games, not a matched causal estimate. Swarmlings built both
early in 32 vs 31 of 83 and 0 vs 0 of 60 appearances.

`fpurep-20261220-LI1AYEYb` repeats this exact comparison on 4,096
fresh pairs per seed. Exclude all screen games. Require both paired
95% Hoeffding lower bounds above 50% and both VP margins positive
before measuring the change against the fixed anchors and Expert.
This is not an Elo or Master confirmation test.

Dec 21, 05:25 PST: negative first-play urgency replicated. All 16,384
games ended naturally. With the same network on both sides, using
min(0, node value) for unvisited moves beat zero on both seeds.
Each row used 4,096 fresh setups, T4 at 256 on both sides. R2 counts
include both buildings in the Temple and Stronghold columns.

| Seed | W/D/L | Score [paired 95%] | Bootstrap 95% | VP gap | R2 Temple / SH / both vs control |
| --- | --- | --- | --- | --- | --- |
| 121201 | 4296/335/3561 | 54.49% [52.36,56.61] | [53.77,55.21] | +1.78 | 7511/1133/473 vs 7507/1127/470 |
| 121202 | 4439/293/3460 | 55.98% [53.85,58.10] | [55.27,56.67] | +2.69 | 7592/784/188 vs 7596/779/186 |

At negative roots, plans with prior below 1/256 received 2.80% vs
15.32% and 2.84% vs 16.24% of simulations. At nonnegative roots the
shares were 0.86% vs 1.01% and 0.87% vs 1.22%. The two sides reached
different positions. Swarmlings built both early in 222 vs 217 of
583 and 1 vs 1 of 569 games. The gain did not require a large change
in opening frequencies. Both seeds passed for fresh reference and
Expert tests, not for promotion.

Dec 21: `swafpu8-20261221-BglsybYL` separately tests negative FPU on
the averaged 1,003,520 T8 models. Root mixing increased visits to
low-prior plans but helped only one seed. With a broader learned prior,
does reducing optimism about unseen moves in losing positions help?
Use the same T8 model on both sides, no root mixing, 256 simulations
each, 512 new paired setups per seed. Compare against zero unvisited
value. Repeat on fresh setups only if both seeds score above 50% with
positive VP margins. No pooling with the 937984 T4 test, control
change, rating credit or Master attempt.

Dec 21, 09:12 PST: the T8 screen passed on both seeds. All 2,048
games ended naturally. Only the second paired Hoeffding interval
excluded 50%. Bootstrap intervals resample whole setups.

| Seed | W/D/L | Score [paired 95%] | Bootstrap 95% | VP gap | R2 Temple / SH / both vs control |
| --- | --- | --- | --- | --- | --- |
| 121201 | 539/28/457 | 54.00% [48.00,60.01] | [52.10,55.91] | +2.06 | 925/160/66 vs 926/161/67 |
| 121202 | 586/40/398 | 59.18% [53.18,65.18] | [57.23,61.18] | +3.35 | 962/85/23 vs 965/85/27 |

At negative roots the share of visits to plans with prior below 1/256
was 2.18% vs 13.82% and 2.09% vs 14.85%. At nonnegative roots it was
0.52% vs 0.67% and 0.50% vs 0.84%. Positions differed between sides.
Swarmlings built both early in 27 vs 26 of 71 and 0 vs 0 of 68 games.

`swafpu8rep-20261221-OFBao9lV` repeats the comparison on 4,096 fresh
setups per seed, swapping controllers each time. Exclude all screen
games. Require paired 95% Hoeffding lower bounds above 50% and positive
mean VP margins on both seeds before fresh reference and Expert tests.

Dec 20: `paymentplans-20261219` inherited both 937984 half-rate models,
Adam states and rate 0.00125. Both eight-update forks reproduced exactly.
Both seeds finished another 32,768 × 64 games (357,328,402 and
350,312,958 decisions). The tapes, optimizer states and T1/T4 exports
passed verification. Dense self-play samples the website's payment
plans directly, including the immediate purchase. A plan is one choice
on tape (TMPGT002); the game still executes each native move. This is
not 128-simulation training. Keep the old executable for old tapes.
Compare T4 to the selected parents, then to 708608, each on 4,096 new
paired setups per seed at 32 simulations. Use unchanged Actor search on
both sides to isolate the trained weights. Keep the new pair only if both
parent comparisons have lower bounds above 50%. No target attempt.

The 970752 pair scored slightly above 50% against 937984, but neither
paired 95% interval excluded 50%. The selection rule retains 937984.
The conditional `masterpay-20261220-t0yTJ3Rt` handoff skipped both
256-simulation arenas after the anchor test. No new Master Elo.

| Seed | W/D/L vs parent | Score [95%] | VP gap | R2 Temple only / SH only / both / neither vs parent |
| --- | --- | --- | --- | --- |
| 121201 | 4096/206/3890 | 51.26% [49.14,53.38] | +0.50 | 6997/719/461/15 vs 7214/530/429/19 |
| 121202 | 4120/212/3860 | 51.59% [49.46,53.71] | +0.52 | 7395/668/120/9 vs 7403/594/194/1 |

Swarmlings built both by R2 in 231 vs 222 of 560 and 0 vs 1 of
573 appearances. All 16,384 games and opening counts verified.

The separate 32-vs-32 anchor comparison verified all 16,384 games.
These ratings belong to the **unselected** 970752 models. Swarmlings
built both in 243 vs 238 of 617 and 0 vs 0 of 625 appearances.

| Seed | W/D/L vs 708608 | Score [95%] | Internal Elo [95%] | R2 Temple only / SH only / both / neither vs anchor |
| --- | --- | --- | --- | --- |
| 121201 | 6103/125/1964 | 75.26% [73.14,77.38] | 1633.3 [1614.0,1653.7] | 6994/700/485/13 vs 7329/391/450/22 |
| 121202 | 6252/135/1805 | 77.14% [75.02,79.26] | 1646.3 [1626.0,1667.9] | 7390/632/159/11 vs 7712/408/35/37 |

Completed: `paydecay-20261220-542DDQUM`. The previous learning-rate
reduction helped both seeds. Test another halving from the same
937984 Adam states (0.00125 → 0.000625). Train twice as long, 65,536
updates per seed, to see if smaller steps accumulate a repeatable gain.
The final vs parent test measures the combined change; only it selects
the final pair, with both lower bounds above 50%. Measure the final
pair separately against 708608. To isolate rate at equal game counts,
also test the midpoint vs the existing 970752 models: the same first
32,768 training setup streams, independent self-play trajectories.
No midpoint selection. All three tests use 4,096 fresh paired setups
per seed, T4 Actor at 32 simulations per side. No Master attempt.

Both seeds finished 4,194,304 natural games. The full tape, optimizer
and checkpoint checks passed. Both beat their parents on point estimates
but missed the selection rule. The new weights do not qualify for the
256-simulation handoff. Early counts are through R2; draws count half.

| Seed | W/D/L vs 937984 | Score [paired 95%] | VP gap | Temple only / SH only / both / neither vs parent |
| --- | --- | --- | --- | --- |
| 121201 | 4158/207/3827 | 52.02% [49.90,54.14] | +0.77 | 6944/772/461/15 vs 7162/553/455/22 |
| 121202 | 4174/172/3846 | 52.00% [49.88,54.12] | +0.91 | 7449/610/124/9 vs 7445/554/191/2 |

Swarmlings built both early in 233 vs 239 of 608 appearances and
1 vs 1 of 591. The equal-game learning-rate test is separate.

The 32-vs-32 ratings below belong to the **unselected** final models.
At equal training length the lower rate did not reliably improve either
seed. Matched rows compare the two 970752 models, not the final 1003520
models. All 49,152 evaluation games finished naturally. Keep 937984.

| Test | Seed | W/D/L | Score [paired 95%] | VP gap | Internal Elo [95%] | R2 Temple only / SH only / both / neither vs opponent |
| --- | --- | --- | --- | --- | --- | --- |
| Anchor | 121201 | 6093/157/1942 | 75.34% [73.21,77.46] | +11.25 | 1634.0 [1614.7,1654.4] | 7012/725/428/27 vs 7348/404/408/32 |
| Anchor | 121202 | 6342/152/1698 | 78.34% [76.22,80.47] | +13.52 | 1658.4 [1637.4,1680.9] | 7351/654/172/15 vs 7669/445/48/30 |
| Matched | 121201 | 4014/213/3965 | 50.30% [48.18,52.42] | +0.12 | — | 7054/602/515/21 vs 6990/683/498/21 |
| Matched | 121202 | 3960/188/4044 | 49.49% [47.37,51.61] | +0.04 | — | 7417/623/138/14 vs 7414/631/139/8 |

Completed: `softvalue-recovery-20261220-ZWkMm5EQ`. The first handoff
(`softvalue-20261220-JIqIlQB5`) stopped before training because it
checked the new rate against the old checkpoint. Recovery checks
0.00125 on the parent and 0.000625 on the fork. Only this check changed.
The actor trains on relative VP
margin, but the critic treats every win alike. Test whether predicting
the size of the result helps search distinguish positions. Train on
`tanh((first VP − second VP) / 13.4397181)`, reversing sign for the
second seat. The scale is the existing self-play margin divisor.
The prediction is no longer a win probability. Game results, terminal
search values and the actor's paired return stay unchanged. Shared
weights mean the new target can affect both policy and value.

Match paydecay's 937984 parents, optimizer, rate, 65,536 updates,
setup streams and batch size. The first 64 self-play games matched
byte-for-byte in both seeds, excluding provenance. The updates changed
and each reproduced. Compare T4 at 32 simulations against the parent,
fixed anchors and the equal-training paydecay pair on 4,096 fresh
seat-swapped setups per seed per test. Only advance if both seeds'
paired 95% Hoeffding lower bounds exceed 50% against both parent and
paydecay. No Master credit from these tests.

Both seeds finished 4,194,304 natural games and passed tape, checkpoint
and optimizer verification. Neither beat its parent at the required
lower bound. All three tests reproduced from 49,152 natural games.
The anchor ratings below apply only to the unselected models at 32.
The direct comparison against paydecay isolates the change in critic
target. Neither seed showed a reliable gain. Keep the win/loss critic.

| Opponent | Seed | W/D/L | Score [paired 95%] | VP gap | Elo [95%] | R2 Temple only / SH only / both / neither vs opponent |
| --- | --- | --- | --- | --- | --- | --- |
| Parent | 121201 | 4076/196/3920 | 50.95% [48.83,53.07] | +0.93 | — | 6907/758/515/12 vs 7215/569/394/14 |
| Parent | 121202 | 4023/187/3982 | 50.25% [48.13,52.37] | +0.65 | — | 7447/612/109/24 vs 7482/532/175/3 |
| Anchor | 121201 | 6107/115/1970 | 75.25% [73.13,77.37] | +11.34 | 1633.2 [1613.9,1653.6] | 6970/692/516/14 vs 7394/361/420/17 |
| Anchor | 121202 | 6248/146/1798 | 77.16% [75.04,79.28] | +13.21 | 1646.5 [1626.2,1668.1] | 7366/650/155/21 vs 7683/430/37/42 |
| Paydecay | 121201 | 3974/201/4017 | 49.74% [47.62,51.86] | +0.41 | — | 6934/666/567/25 vs 6983/687/493/29 |
| Paydecay | 121202 | 3884/240/4068 | 48.88% [46.75,51.00] | +0.06 | — | 7402/646/136/8 vs 7411/615/160/6 |

Swarmlings built both early in 253 vs 218 of 549 and 0 vs 0 of
595 appearances against their parents. Against paydecay the counts
were 246 vs 223 of 610 and 0 vs 0 of 580.

**Within-run weight averaging.** Paydecay's final snapshot scored
about 52% against each parent, missing the selection rule. Test whether
the late trajectory is more useful than its last update. In
`swa-20261220-0LfrMFWD`, average the final quarter of that run
(16 checkpoints, +50,176 to +65,536, stride 1,024) within each seed
before T4 export. This follows the idea of [stochastic weight averaging](https://arxiv.org/abs/1803.05407).
The window is an experiment choice. No cross-seed mixing, new training
or averaging of optimizer state. The evaluation-only export binds the
endpoint and a digest of all 16 ordered source IDs.

Each test uses 4,096 new seat-swapped pairs per seed at 32 simulations.
Require both paired 95% lower bounds above 50% against 937984 to
advance to fresh 256 development matches. Rate separately against
708608. Only the third test against the actual paydecay endpoint
isolates averaging; require both lower bounds above 50% there to
claim an averaging gain. Keep the 937984 training parents.

All three comparisons reproduced from 49,152 natural games. The averaged
policies beat their 937984 parents in both seeds. That measures extra
training **and** averaging together. Neither seed established an advantage
over the last snapshot, so we cannot attribute the gain to averaging.

| Opponent | Seed | W/D/L | Score [paired 95%] | VP gap | Elo [95%] | R2 Temple only / SH only / both / neither vs opponent |
| --- | --- | --- | --- | --- | --- | --- |
| Parent | 121201 | 4214/178/3800 | 52.53% [50.40,54.65] | +1.06 | — | 6961/741/461/29 vs 7174/538/457/23 |
| Parent | 121202 | 4199/169/3824 | 52.29% [50.17,54.41] | +1.13 | — | 7431/636/117/8 vs 7443/574/173/2 |
| Anchor | 121201 | 6138/158/1896 | 75.89% [73.77,78.01] | +11.32 | 1639.2 [1619.6,1660.0] | 6988/733/453/18 vs 7337/408/422/25 |
| Anchor | 121202 | 6384/135/1673 | 78.75% [76.63,80.88] | +13.52 | 1662.6 [1641.3,1685.5] | 7376/633/169/14 vs 7654/456/48/34 |
| Endpoint | 121201 | 4080/190/3922 | 50.96% [48.84,53.09] | +0.41 | — | 7026/679/454/33 vs 7005/686/472/29 |
| Endpoint | 121202 | 4028/176/3988 | 50.24% [48.12,52.37] | +0.14 | — | 7401/603/183/5 vs 7417/584/185/6 |

Swarmlings built both by R2 in 226 vs 217 of 570 and 0 vs 2 of 596
against the parents. Against the endpoints it was 190 vs 184 and
2 vs 2, each out of 542.
The new development screen (`masterswa-20261220-mU38eWBH`) tests
these T4 exports at 256 website simulations against 708608 Actor 32
and then Expert 121202 T4 at 256. Each comparison uses 256 distinct
fresh mirrored setups per seed. No confirmation attempt.

**Sparse temperature exploration.** The two seeds still disagree about
Swarmlings and ignore several town tiles even when available. Test
whether occasionally sampling a much wider distribution can uncover
useful alternatives without making the whole game noisy.
`sparseheat-20261220-eKcjxy9q` draws T8 with probability 1/16 and
T1 otherwise at each self-play decision with multiple plans. T8
previously helped search on 905216; the frequency reuses the guided
sampler's cadence. Neither is a known optimum. Sample temperature
independently of action sampling. Divide logits before correcting for
duplicate payment plans. Differentiate the conditional log probability
and entropy through the same temperature. No action or faction bonuses.

Match paydecay's 937984 weights, Adam states, game setups, signed paired
VP returns, win/loss critic, rate and duration. Only the sampling policy
and corresponding gradient change. At +32,768 and +65,536 replay the
last 128 updates per seed against the same setup IDs in decayaudit.
Extra coverage alone is not a win. Compare the final T4 export at 32
against 937984, 708608 and the matched paydecay endpoint on 4,096
fresh mirrored setups per seed per opponent. Only advance to fresh
256 tests if both paired 95% Hoeffding lower bounds exceed 50% against
both 937984 and paydecay. The anchor test only measures 32-vs-32 Elo.

Both sparseheat runs finished 4,194,304 natural games and passed
checkpoint, optimizer and tape verification. Test 1 reproduced from
16,384 games. The first lower bound was 49.965%, so the pair cannot
advance. Keep 937984.

| Seed | W/D/L vs 937984 | Score [paired 95%] | VP gap | R2 Temple only / SH only / both / neither vs parent |
| --- | --- | --- | --- | --- |
| 121201 | 4162/210/3820 | 52.09% [49.97,54.21] | +0.92 | 6926/729/519/18 vs 7144/568/461/19 |
| 121202 | 4236/198/3758 | 52.92% [50.80,55.04] | +1.00 | 7376/694/110/12 vs 7406/607/177/2 |

Swarmlings built both by R2 in 237 vs 224 of 615 and 1 vs 2 of 572.
Only the direct comparison with paydecay isolates extra exploration.

Tests 2 and 3 verified another 32,768 natural games. The extra T8
sampling did not reliably improve either seed over matched T1 training.
Each row uses 4,096 new setups in both seats at 32 simulations.

| Opponent | Seed | W/D/L | Score [paired 95%] | VP gap | R2 Temple only / SH only / both / neither vs opponent |
| --- | --- | --- | --- | --- | --- |
| 708608 | 121201 | 6039/152/2001 | 74.65% [72.52,76.77] | +11.04 | 7029/645/502/16 vs 7374/400/386/32 |
| 708608 | 121202 | 6274/116/1802 | 77.29% [75.17,79.42] | +12.97 | 7405/662/119/6 vs 7662/462/44/24 |
| paydecay | 121201 | 4044/192/3956 | 50.54% [48.42,52.66] | +0.10 | 6998/623/546/25 vs 6978/678/500/36 |
| paydecay | 121202 | 4048/190/3954 | 50.57% [48.45,52.70] | +0.33 | 7453/614/123/2 vs 7471/565/150/6 |

The 32-vs-32 reference ratings are 1627.6 [1608.6,1647.6] and
1647.8 [1627.5,1669.6]. Swarmlings built both by R2 in 223 vs 215
of 564 and 0 vs 3 of 596 against 708608; 222 vs 217 of 569 and
1 vs 1 of 607 against paydecay.

**Longer training with averaged weights, Dec 21.** The paydecay
average beat both retained parents. Test whether more self-play
improves on that average. `longavg-20261221-4DOXIvQn` continues the
raw 1,003,520 paydecay weights and Adam state for another 131,072
updates × 64 games per seed at 0.000625. Same T1 sampling, matched VP
margin actor and WDL critic. Only evaluate the mean of the final 16
weight snapshots, spaced 1,024 updates apart through 1,134,592.
Do not average optimizer state or replace the 937984 training parents.

Use 4,096 fresh paired setups per seed and opponent, Actor 32 both
sides. Compare the T4 average with (1) 937984 T4, (2) fixed 708608 T1
and (3) the previous paydecay average T4. Test 2 measures reference
Elo only. Require both paired 95% Hoeffding lower bounds above 50%
in test 1 and positive VP gaps and scores above 50% in both seeds
in test 3 before fresh 256 development games against the reference
and Expert. Only claim improvement over the previous average if both
test 3 lower bounds also exceed 50%. Replay the last 128 batches per
seed separately for coverage on new setups.

`paymentaudit-20261220-HwPAJlll` replays the last 128 batches ending
at +1,024, +16,384 and +32,768 for each seed. The tape indexes ordered
payment plans. Check legal atomic moves, final keys, WDL and town totals.
Early Stronghold availability includes plans that pay for the upgrade
immediately. These are training samples, not matched evaluation games.

At +1,024, all 8,192 games per seed reproduced. Each row counts seat
appearances. Temple and Stronghold include games with both by R2.

| Seed | Faction | Appearances | SH available | Temple | SH | Both |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 121201 | All | 16384 | 13927 | 15093 | 2302 | 1044 |
| 121202 | All | 16384 | 13604 | 15195 | 1587 | 413 |
| 121201 | Witches | 1136 | 1051 | 1112 | 1 | 1 |
| 121202 | Witches | 1198 | 1078 | 1198 | 8 | 8 |
| 121201 | Swarmlings | 1214 | 1214 | 1201 | 566 | 553 |
| 121202 | Swarmlings | 1212 | 1167 | 1209 | 4 | 3 |
| 121201 | Giants | 1204 | 1204 | 242 | 1204 | 242 |
| 121202 | Giants | 1226 | 1226 | 252 | 1226 | 252 |

All 14 factions appeared. Shipping towns were never taken despite
21,698 / 22,411 offers at claimed sites. Points towns were taken
7 / 140 times and DoubleCult 788 / 816 times. Both seeds took the
single-step Cult town whenever available (16,178 / 16,187 times).

At +16,384, the midpoint audit reproduced another 8,192 games per seed.
All 14 factions appeared. The two seeds still diverged on early
Swarmlings Strongholds (38.6% vs 0.35%) and Alchemists (46.0% vs 3.6%).
These are separate training samples, not matched strength tests.

| Seed | Faction | Appearances | SH available | Temple | SH | Both |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 121201 | All | 16384 | 13450 | 14912 | 2405 | 963 |
| 121202 | All | 16384 | 13507 | 15109 | 1610 | 350 |
| 121201 | Witches | 1186 | 1075 | 1173 | 0 | 0 |
| 121202 | Witches | 1126 | 993 | 1126 | 1 | 1 |
| 121201 | Swarmlings | 1160 | 1160 | 1148 | 448 | 436 |
| 121202 | Swarmlings | 1134 | 1111 | 1132 | 4 | 4 |
| 121201 | Alchemists | 1194 | 1039 | 873 | 549 | 228 |
| 121202 | Alchemists | 1246 | 996 | 1234 | 45 | 42 |
| 121201 | Giants | 1184 | 1184 | 220 | 1184 | 220 |
| 121202 | Giants | 1246 | 1246 | 192 | 1246 | 192 |

Neither seed took Shipping, Coins, Power or Workers in 22,145 / 22,661
town claims. Both took the single-step Cult tile whenever available
(16,199 / 16,174); the other picks were Priest (5,332 / 5,003),
DoubleCult (609 / 1,347) and Points (5 / 137).

The last window (+32,768) reproduced all 16,384 games across both
seeds. Neither took Shipping, Coins, Power or Workers in 22,225 / 22,504
claims. Single-step Cult was always taken when available (16,244 /
16,182). Other choices: Priest 5,044 / 4,572, DoubleCult 935 / 1,391,
Points 2 / 359. The early Stronghold differences persisted.

| Seed | Faction | Appearances | SH available | Temple | SH | Both |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 121201 | All | 16384 | 13559 | 14987 | 2477 | 1109 |
| 121202 | All | 16384 | 13073 | 15197 | 1487 | 311 |
| 121201 | Witches | 1132 | 1018 | 1113 | 3 | 1 |
| 121202 | Witches | 1208 | 1031 | 1208 | 5 | 5 |
| 121201 | Swarmlings | 1172 | 1172 | 1172 | 532 | 532 |
| 121202 | Swarmlings | 1116 | 1086 | 1116 | 0 | 0 |
| 121201 | Alchemists | 1166 | 983 | 865 | 558 | 259 |
| 121202 | Alchemists | 1188 | 871 | 1186 | 29 | 29 |
| 121201 | Giants | 1144 | 1144 | 221 | 1144 | 221 |
| 121202 | Giants | 1130 | 1130 | 164 | 1130 | 164 |

The lower-rate midpoint (`decayaudit-20261220-9QSWkIf5`, +32,768)
reproduced 8,192 games per seed. The batch, setup, repetition, seat
and faction identifiers match the previous window above. Both seeds
still had frequent chances to build early Swarmlings Strongholds,
but only the first built them regularly. This describes training
behavior, not which opening wins. Counts through R2 include both.

| Seed | Faction | Appearances | SH available | Temple | SH | Both |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 121201 | All | 16384 | 13526 | 15043 | 2386 | 1068 |
| 121202 | All | 16384 | 13218 | 15181 | 1458 | 282 |
| 121201 | Witches | 1132 | 1016 | 1117 | 2 | 0 |
| 121202 | Witches | 1208 | 1075 | 1208 | 2 | 2 |
| 121201 | Swarmlings | 1172 | 1172 | 1155 | 526 | 511 |
| 121202 | Swarmlings | 1116 | 1080 | 1113 | 2 | 2 |
| 121201 | Alchemists | 1166 | 1011 | 915 | 470 | 219 |
| 121202 | Alchemists | 1188 | 892 | 1180 | 13 | 13 |
| 121201 | Giants | 1144 | 1144 | 232 | 1144 | 232 |
| 121202 | Giants | 1130 | 1130 | 161 | 1128 | 159 |

Neither seed took Shipping, Coins, Power or Workers in 22,232 / 22,467
town claims. Both took single-step Cult whenever offered (16,241 /
16,196). Other picks: Priest 5,017 / 4,874, DoubleCult 952 / 1,286,
Points 22 / 111.

The final +65,536 window reproduced all 8,192 games per seed. Shipping,
Coins and Workers were never taken in 22,292 / 22,498 claims. Power
was taken 0 / 1 times. Single-step Cult was always taken when offered
(16,231 / 16,169); the other choices were Priest 4,923 / 3,890,
DoubleCult 1,119 / 1,924 and Points 19 / 514.

| Seed | Faction | Appearances | SH available | Temple | SH | Both |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 121201 | All | 16384 | 13730 | 14937 | 2450 | 1041 |
| 121202 | All | 16384 | 13278 | 15278 | 1502 | 406 |
| 121201 | Witches | 1134 | 985 | 1110 | 2 | 0 |
| 121202 | Witches | 1224 | 1094 | 1224 | 4 | 4 |
| 121201 | Swarmlings | 1126 | 1126 | 1094 | 494 | 462 |
| 121202 | Swarmlings | 1114 | 1091 | 1114 | 0 | 0 |
| 121201 | Alchemists | 1182 | 1015 | 908 | 532 | 263 |
| 121202 | Alchemists | 1170 | 879 | 1164 | 35 | 35 |
| 121201 | Giants | 1168 | 1167 | 228 | 1167 | 227 |
| 121202 | Giants | 1150 | 1150 | 212 | 1150 | 212 |

The score-margin critic midpoint (`softaudit-20261220-MJdlhzGO`,
+32,768) reproduced 8,192 training games per seed. Setup and faction
identifiers matched the lower-rate midpoint. All 14 factions appeared.
The two seeds still made very different Swarmlings openings despite
similar access to a funded Stronghold. This is not a strength test.

| Seed | Faction | Appearances | SH available | Temple | SH | Both |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 121201 | All | 16384 | 13736 | 15133 | 2344 | 1128 |
| 121202 | All | 16384 | 13170 | 15243 | 1452 | 316 |
| 121201 | Witches | 1132 | 1006 | 1113 | 0 | 0 |
| 121202 | Witches | 1208 | 1086 | 1208 | 4 | 4 |
| 121201 | Swarmlings | 1172 | 1172 | 1165 | 511 | 504 |
| 121202 | Swarmlings | 1116 | 1099 | 1116 | 2 | 2 |
| 121201 | Alchemists | 1166 | 1006 | 961 | 475 | 272 |
| 121202 | Alchemists | 1188 | 909 | 1186 | 27 | 27 |
| 121201 | Giants | 1144 | 1144 | 261 | 1144 | 261 |
| 121202 | Giants | 1130 | 1130 | 184 | 1130 | 184 |

Neither seed took Shipping, Coins or Workers in 22,356 / 22,372 town
claims. Both took single-step Cult whenever offered (16,227 / 16,172).
Other picks: Priest 5,171 / 4,587, DoubleCult 931 / 1,314, Points
27 / 297 and Power 0 / 2.

The final score-margin critic replay (+65,536) verified another
8,192 games per seed on the same setups as the paydecay endpoint.
Swarmlings could afford a Stronghold in nearly every sampled game,
but only the first seed regularly built one by R2.

| Seed | Faction | Appearances | SH available | Temple | SH | Both |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 121201 | All | 16384 | 14161 | 14933 | 2551 | 1120 |
| 121202 | All | 16384 | 12718 | 15189 | 1513 | 333 |
| 121201 | Witches | 1134 | 1002 | 1120 | 4 | 4 |
| 121202 | Witches | 1224 | 1074 | 1224 | 11 | 11 |
| 121201 | Swarmlings | 1126 | 1126 | 1110 | 535 | 519 |
| 121202 | Swarmlings | 1114 | 1089 | 1114 | 0 | 0 |
| 121201 | Alchemists | 1182 | 1062 | 891 | 572 | 281 |
| 121202 | Alchemists | 1170 | 820 | 1161 | 36 | 36 |
| 121201 | Giants | 1168 | 1168 | 212 | 1168 | 212 |
| 121202 | Giants | 1150 | 1150 | 150 | 1150 | 150 |

Of 22,249 / 22,642 town claims, neither seed chose Shipping, Workers,
Coins or Power. They took Cult 16,166 / 16,195 times, Priest
4,940 / 4,822, DoubleCult 1,118 / 1,356 and Points 25 / 269.

The sparseheat midpoint (`heataudit-20261220-K8QgXAea`, +32,768)
reproduced 8,192 games per seed. Setup, repetition, seat and faction
identifiers matched the paydecay midpoint. The additional exploration
occasionally reached Shipping (3/22,068 and 4/22,333 town claims vs
0/22,232 and 0/22,467). Workers appeared once on 121202; neither seed
took Coins or Power. Other picks: Cult 16,148 / 16,176, Priest
4,970 / 4,199, DoubleCult 912 / 1,726 and Points 35 / 227. This is
sampling behavior, not evidence that the regular policy learned to
use Shipping or that strength improved.

| Seed | Faction | Appearances | SH available | Temple | SH | Both |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 121201 | All | 16384 | 13753 | 15081 | 2330 | 1047 |
| 121202 | All | 16384 | 13079 | 15170 | 1454 | 261 |
| 121201 | Witches | 1132 | 1030 | 1119 | 0 | 0 |
| 121202 | Witches | 1208 | 1043 | 1206 | 2 | 2 |
| 121201 | Swarmlings | 1172 | 1170 | 1163 | 473 | 464 |
| 121202 | Swarmlings | 1116 | 1086 | 1112 | 2 | 2 |
| 121201 | Alchemists | 1166 | 1003 | 938 | 454 | 227 |
| 121202 | Alchemists | 1188 | 950 | 1185 | 19 | 17 |
| 121201 | Giants | 1144 | 1144 | 248 | 1144 | 248 |
| 121202 | Giants | 1130 | 1129 | 148 | 1129 | 148 |

Despite nearly universal availability, early Swarmlings Strongholds
fell from 526 to 473 on 121201 and stayed at two on 121202. The
seeds still play different openings. Counts through R2 include both.

At +65,536, the final sparseheat sample replayed all 8,192 games per
seed and matched paydecay's setup and faction identifiers. Counts below
are through R2. Swarmlings could afford the Stronghold in nearly every
game but still rarely built it on 121202. With regular T1 sampling the
corresponding Stronghold counts were 494 and 0.

| Seed | Faction | Appearances | SH available | Temple | SH | Both |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 121201 | All | 16384 | 13442 | 15031 | 2412 | 1092 |
| 121202 | All | 16384 | 13459 | 15202 | 1541 | 370 |
| 121201 | Witches | 1134 | 989 | 1112 | 1 | 1 |
| 121202 | Witches | 1224 | 1151 | 1224 | 9 | 9 |
| 121201 | Swarmlings | 1126 | 1125 | 1116 | 485 | 475 |
| 121202 | Swarmlings | 1114 | 1098 | 1113 | 1 | 1 |
| 121201 | Alchemists | 1182 | 991 | 889 | 514 | 223 |
| 121202 | Alchemists | 1170 | 950 | 1168 | 45 | 43 |
| 121201 | Giants | 1168 | 1166 | 297 | 1166 | 295 |
| 121202 | Giants | 1150 | 1150 | 148 | 1149 | 147 |

Shipping was available on every town claim but selected only 0/22,012
and 2/22,537 times, versus 0/22,292 and 0/22,498 in paydecay.
Other sparseheat picks: Cult 16,178 / 16,193, Priest 4,844 / 4,359,
DoubleCult 932 / 1,772, Points 58 / 210, Workers 0 / 1, no Coins or
Power. The extra sampling did not sustain broad town exploration.

`townprobe-20261220-YKb6yLSa` checks whether 256 simulations even
visit the ignored options. Replay the final eight batches of the
midpoint window (+16,384, 512 games per seed). At every recorded claim compare the
selected 937984 T4 parent with itself, changing only the root priors
to uniform across all plans. Hold tie seeds and positions fixed.
Count visits and choices by tile across sites. Neither hypothetical
choice changes the replay. This measures search coverage on recorded
states, not the strength of those moves or the later training policy.

All 1,024 games matched the coverage replay and every normal probe
matched the ordinary move selector. Early Temple / SH / both from the
recorded training games: 941 / 169 / 91 and 950 / 104 / 30 per 1,024
seat appearances. Uniform root priors changed the tile or whether to
claim in 702/1,368 and 780/1,388 decisions. The table counts decisions,
not visits. Each cell shows normal → uniform.

| Seed | Shipping visited at least once | Shipping chosen | Points chosen | Cult chosen | DoubleCult chosen |
| --- | --- | --- | --- | --- | --- |
| 121201 | 612 → 1367 | 0 → 2 | 19 → 280 | 982 → 454 | 75 → 296 |
| 121202 | 611 → 1382 | 31 → 205 | 19 → 135 | 956 → 368 | 59 → 246 |

With normal search, Shipping received more than one visit on only
6/1,368 and 151/1,388 decisions, versus 1,214 and 1,362 with uniform
priors. The seeds still disagreed on Shipping when both explored it.
These are hypothetical choices, not evidence that choosing Shipping wins.

`rootmix-20261220-1OcjDst1` tests whether broader exploration actually
wins games. During root search only, use 75% learned prior and 25%
uniform over distinct actions, dividing each action's uniform share
equally among its payment plans. No tile-specific changes. Keep learned
priors below the root and for final tie breaks. One 937984 T4 model per
seed plays both sides at 256, 512 new seat-swapped pairs per seed.
Use the same reporting and replication rule as the negative-FPU screen,
with separate draws and no change to unvisited values. No rating credit.

All 2,048 games finished naturally. Broader root search increased the
share of visits to plans with original prior below 1/256. At negative
roots it rose from 15.74% to 23.15% and from 16.14% to 23.56%; at
nonnegative roots, from 0.97% to 5.01% and from 1.14% to 5.14%.
The two sides saw different positions. Swarmlings built both by R2 in
22 vs 24 of 63 and 0 vs 0 of 64 appearances.

| Seed | W/D/L | Score [paired 95%] | Bootstrap 95% | VP gap | R2 Temple / SH / both vs control |
| --- | --- | --- | --- | --- | --- |
| 121201 | 514/48/462 | 52.54% [46.54,58.54] | [50.63,54.39] | +0.55 | 949/130/56 vs 949/129/54 |
| 121202 | 514/27/483 | 51.51% [45.51,57.52] | [49.71,53.32] | +0.15 | 942/108/29 vs 942/103/23 |

Both score and VP differences were positive, but both paired Hoeffding
intervals include 50%. `mixrep-20261220-HKiauK8Z` repeats the test on
4,096 new paired setups per seed. Do not pool with the screen. Require
both lower bounds above 50% and positive VP gaps before testing transfer.
This comparison changes root priors only; it cannot tell us whether
combining the change with negative FPU would help.

Dec 21: all 16,384 replication games ended naturally. The mix improved
121201 but not 121202, so it does not advance. Both sides kept the same
937984 T4 weights within seed. R2 counts include both in each column.

| Seed | W/D/L | Score [paired 95%] | Bootstrap 95% | VP gap | R2 Temple / SH / both vs control |
| --- | --- | --- | --- | --- | --- |
| 121201 | 4205/275/3712 | 53.01% [50.89,55.13] | [52.32,53.69] | +0.61 | 7606/1052/483 vs 7606/1060/487 |
| 121202 | 3957/222/4013 | 49.66% [47.54,51.78] | [49.00,50.31] | −0.19 | 7621/762/197 vs 7621/753/188 |

The mix increased visits to plans with original prior below 1/256 on
both seeds: 23.17% vs 15.58% and 23.81% vs 16.17% at negative roots,
4.81% vs 0.98% and 5.30% vs 1.06% at nonnegative roots. These are
different positions. Swarmlings built both early in 196 vs 214 of
567 and 0 vs 0 of 612 games. Neither seed built an early Witches
Stronghold with the mix.

**Separate search tests, Dec 19.** At 905216, compare changes to the
website's bundled-payment search, not the ladder's individual-move
Actor arena. Both sides used 32 simulations per decision, T4, the same
competitive setup in both seat orders and no auction. Each row covers
128 pairs. The two variants reused setups within each seed. Scores and
paired 95% Hoeffding intervals come from `parallel-lab-20261219/check.cjs`.

| Variant vs single seed | Seed | W/D/L | Score [95%] | Mean VP difference |
| --- | --- | --- | --- | --- |
| Node value for unvisited moves | 121201 | 133/4/119 | 52.73% [40.73, 64.74] | +0.76 |
| Node value for unvisited moves | 121202 | 126/13/117 | 51.76% [39.75, 63.76] | +0.53 |
| Average both models' logits and values | 121201 | 113/7/136 | 45.51% [33.50, 57.51] | −1.52 |
| Average both models' logits and values | 121202 | 124/8/124 | 50.00% [38.00, 62.00] | +0.46 |

Neither change established a gain. Averaging requires two network
evaluations per inference and shares the same models across both rows.
Set it aside. The node-value variant has no extra network call and
positive point estimates on both seeds. The follow-up used 4,096 new
pairs per seed, excluding this screen. All 16,384 games finished naturally.
Neither lower bound cleared 50%, so retain zero for unvisited moves.
No transfer test, training change or Elo credit.

| Seed | Node value W/D/L vs zero | Score [paired 95%] | Mean VP difference | Root visits |
| --- | --- | --- | --- | --- |
| 121201 | 4111/201/3880 | 51.41% [49.29, 53.53] | +0.38 | 45,291,040 |
| 121202 | 4050/192/3950 | 50.61% [48.49, 52.73] | +0.28 | 43,902,784 |

Openings by round two, node value vs zero. Counts include both buildings
in each relevant column. See `nodevalue-20261219-HUrI3b1q/check.cjs`.

| Seed | Factions | Games per side | Temple | Stronghold | Both |
| --- | --- | ---: | --- | --- | --- |
| 121201 | All | 8192 | 7648 vs 7652 | 925 vs 930 | 403 vs 413 |
| 121202 | All | 8192 | 7649 vs 7647 | 684 vs 686 | 145 vs 144 |
| 121201 | Swarmlings | 562 | 551 vs 553 | 204 vs 205 | 193 vs 196 |
| 121202 | Swarmlings | 552 | 550 vs 550 | 0 vs 0 | 0 vs 0 |

The seeds still differ sharply on Swarmlings. The next independent
diagnostic (`prior8-20261219-OB6hCTw8`) tests whether reducing the gaps
between policy logits helps search explore. Use the standard individual
move Actor arena and the same 905216 weights at T8 vs T4, not the
bundled-payment arena. Only the policy temperature changes. Keep zero
for unvisited moves, 32 simulations each, 4,096 fresh seat-swapped pairs
per seed. Require both paired 95% lower bounds above 50% before testing
transfer. Openings are descriptive; this is not a rating attempt.

Dec 20: T8 passed narrowly at 32. Early counts include both in each
building column. The gain did not resolve the opening differences:
Swarmlings built both 199 vs 206 times in 591 games on seed 121201,
and neither policy did so in 553 games on 121202.

| Seed | T8 W/D/L | Score [paired 95%] | VP gap | Temple T8/T4 | SH T8/T4 | Both T8/T4 |
| --- | --- | --- | --- | --- | --- | --- |
| 121201 | 4231/160/3801 | 52.62% [50.50,54.75] | +0.63 | 7669/7675 | 873/879 | 375/388 |
| 121202 | 4170/205/3817 | 52.15% [50.03,54.28] | +0.62 | 7594/7586 | 748/754 | 154/153 |

`prior256-20261220-UiEEgKzu` tested T8 vs T4 with the website's
bundled payments at 256 on both sides. Same 905216 weights, 4,096 fresh
pairs per seed, no auction. Require both paired 95% Hoeffding lower
bounds above 50% before testing T8 on a new selection. This is a direct
search comparison, not an anchor rating or confirmation attempt.

T8 won on both seeds. All 16,384 games finished naturally. Broadening
the policy probabilities used to guide search helped even with the
same network and simulation count. It did not substantially change
early building frequencies. The two seeds' results are separate.

| Seed | W/D/L | Score [paired 95%] | VP gap | R2 Temple / SH / both vs T4 |
| --- | --- | --- | --- | --- |
| 121201 | 4315/272/3605 | 54.33% [52.21,56.46] | +1.36 | 7610/970/418 vs 7615/955/409 |
| 121202 | 4339/230/3623 | 54.37% [52.25,56.49] | +1.23 | 7616/709/140 vs 7630/712/155 |

Two independent follow-ups use the selected 937984 weights:
`mastert8-20261220-rAz9Da8Q` measures T8 at 256 against the fixed
32-simulation anchors and Expert at 256 on 256 fresh pairs each per
seed. `t8transfer-20261220-8DRv1Qzj` repeats T8 vs T4 on 4,096 other
pairs per seed. Require both paired lower bounds above 50% in the
direct comparison before making T8 the next search control. Neither
test is a Master confirmation.

Dec 21, 09:33 PST: all 16,384 transfer games finished naturally.
Both paired Hoeffding lower bounds cleared 50%, so T8 replaces T4
as the control for new 256 search tests. No frozen trial, 32-simulation
training comparison, Elo reference or website configuration changes.

| Seed | T8 W/D/L vs T4 | Score [paired 95%] | Paired bootstrap 95% | Mean VP gap | R2 Temple / SH / both vs T4 |
| --- | --- | --- | --- | --- | --- |
| 121201 | 4321/269/3602 | 54.39% [52.27,56.51] | [53.66,55.12] | +1.16 | 7527/1106/457 vs 7547/1100/471 |
| 121202 | 4265/194/3733 | 53.25% [51.13,55.37] | [52.56,53.92] | +1.05 | 7603/762/180 vs 7630/752/193 |

Swarmlings built both early in 218 vs 241 of 581 games and 0 vs 0
of 587. Witches built an early Stronghold in 0 vs 0 of 593 and 1 vs 2
of 627. As Swarmlings the T8 players won 327/581 and 250/587 games.
Seed 121201 won 137/218 with an R1 Stronghold and 190/363 without;
121202 never opened with one. Each played its own seed's T4 model,
not a common opponent. The opening was not randomized.

Since T8 beat T4 on 905216, `t16probe-20261220-uOlm6wOF` asks whether
doubling the prior temperature again helps or spreads visits too thin.
Compare 937984 T16 directly to T8 with 256 simulations each on 512 new
seat-swapped setups per seed. Replicate only if both scores exceed 50%
and both mean VP gaps are positive. This screen cannot select T16 or
change the separate T8 vs T4 decision.

All 2,048 games finished naturally. Both seeds passed the screen,
but the second won only two more games than it lost. Neither paired
Hoeffding interval rules out a tie.

| Seed | T16 W/D/L | Score [paired 95%] | VP gap | R2 Temple / SH / both vs T8 |
| --- | --- | --- | --- | --- |
| 121201 | 526/34/464 | 53.03% [47.03,59.03] | +0.76 | 948/130/60 vs 951/126/54 |
| 121202 | 503/20/501 | 50.10% [44.10,56.10] | +0.02 | 955/95/26 vs 957/85/19 |

Both temperatures built both buildings early as Swarmlings in 26/71
and 0/76 appearances respectively by seed. As Witches, T16 built early
Strongholds in 0/75 and 2/65 games, T8 in neither sample.

`t16rep-20261221-GvMBMW4V` repeats this comparison with the same
exports and arena on 4,096 new mirrored setups per seed. Exclude the
screen. Require both paired 95% Hoeffding lower bounds above 50% and
both VP gaps positive before testing T16 against the anchors and
Expert at 256. No rating, adoption or Master credit from this test.

**Expert website estimate (Dec 19, separate from the ladder).** The
private 1600 level uses the 905216 T4 export for seed 121202. With that
same checkpoint and bundled-payment search on both sides, 256 vs 32
simulations scored 205/8/123 (62.20%, +2.66 VP per game). Swapped seats
on 168 random competitive setups without auction. Resampling whole pairs
gave a 95% bootstrap interval of 58.63–65.92%, or +61 to +115 Elo around
a +87 estimate. See `artifacts/az/web-expert-20261219-SNbiIM3F/check.cjs`.
Adding +87 to 1622 gives about 1710 for orientation, not a measured
rating. The interval only covers this match, not uncertainty in the
anchor rating or transfer between search methods. This is one seed,
unequal budgets and a different action representation from the ladder.

On 112 additional seat-swapped setups, the same Expert checkpoint at
256 vs 128 scored 119/9/96 (55.13%, +1.40 VP), or +36 Elo with a paired
95% bootstrap interval of +8 to +66. See
`artifacts/az/web-expert128-20261219-C5cGuG7h/check.cjs`. This measures
search effort on Expert, not the difference between Expert and Strong.

Dec 18 start: freeze the 708,608-update opponents from
`advance-20261216/spatial-SEED/262144.play`. Set their competitive
reference ratings to their published base ratings (121201: 1440;
121202: 1435). This is a scale convention, not a measured transfer
between rulesets. Do not add competitive results to the historical
base ladder or chain gains against changing opponents.

Both sides use competitive settings, 32 simulations per decision,
fresh seat-swapped pairs for confirmation and half credit for draws.
Per seed, rating = reference + 400 log10(score / (1 − score)).
Exceeding 1700 requires >81.71% and >82.13% respectively (use unrounded
values). The goal is a demonstrated strength gain, not one high
development result. For a target attempt freeze both actor hashes and
the pair count before drawing new setups. Require both lower bounds
above 1700. For attempt k starting at 1, allocate one-sided error
0.05 / (2 k (k+1)) per seed with the paired Hoeffding bound, to cover
both seeds and repeated attempts. Keep a record of every attempt.

First stage: `artifacts/az/competitive-20261218/plan.json`. Continue
the same spatial model and optimizer at 0.0025 for 65,536 batches of
64 games per seed. Development compares five offsets on 1,024 reused
pairs per seed. Test 300 uses 4,096 fresh pairs per seed for the
selected offset. This measures improvement, not the final target test.
Both eight-update branches reproduced exactly. Before any updates, both
competitive forks matched their parent results with seats swapped
on three smoke pairs per seed. No opening heuristics or auction offsets.

Training finished at 774,144 total updates. A separate readback verified
all 130 segment checkpoint and tape hashes, parent links, game lengths,
terminal labels and receipt counts. Each seed played 4,194,304 new
games (735,862,516 and 729,435,812 decisions respectively). The
readback checked the stored records, not a second simulation of every game.

Development scores against frozen parents (percent; paired 95% bounds).
The last two columns split all factions by shipping card availability,
with seed 121201 first. The same 505/512 pairs with the card and
519/512 without it recur at every offset. Do not pool the rows.

| Extra updates | 121201 | 121202 | Card drawn | Card absent |
|---:|---:|---:|---:|---:|
| 8,192 | 55.86 [51.62, 60.10] | 54.17 [49.93, 58.42] | 60.35 / 58.64 | 51.49 / 49.71 |
| 16,384 | 54.17 [49.93, 58.42] | 52.27 [48.03, 56.51] | 56.78 / 56.54 | 51.64 / 48.00 |
| 32,768 | 55.13 [50.88, 59.37] | 53.66 [49.42, 57.91] | 59.85 / 57.86 | 50.53 / 49.46 |
| 49,152 | 52.88 [48.64, 57.12] | 54.32 [50.08, 58.57] | 57.72 / 59.18 | 48.17 / 49.46 |
| 65,536 | 53.42 [49.17, 57.66] | 54.91 [50.66, 59.15] | 59.06 / 60.84 | 47.93 / 48.97 |

The highest minimum development score selected +8,192 (716,800 total).
Test 300 used 4,096 fresh seat-swapped pairs per seed. Only seed 121201
cleared 50% at the lower bound, so the gain did **not** replicate by
the planned criterion. The Elo goal remains open.

| Seed | W/D/L | Score [paired 95%] | Competitive Elo [95%] | Mean VP, new vs old |
|---|---:|---:|---:|---:|
| 121201 | 4,376/244/3,572 | 54.91% [52.79, 57.03] | 1474.2 [1459.4, 1489.2] | 140.89 vs 138.52 |
| 121202 | 4,143/245/3,804 | 52.07% [49.95, 54.19] | 1449.4 [1434.6, 1464.2] | 138.66 vs 137.65 |

With the shipping card available, the selected actors scored 58.97%
and 54.53% (2,043 and 2,031 pairs); without it, 50.86% and 49.65%
(2,053 and 2,065 pairs). There is no clear gain without the card.
These are descriptive splits, not a causal comparison of otherwise
identical setups. Early Strongholds remained rare for Witches (4/609,
4/572) and differed between seeds for Swarmlings (150/567, 55/590).

### Exploration comparison (Dec 18)

The previous Witches probe found Stronghold priors below one in a
million when a Temple was chosen instead. Test whether wider exploration
helps strength without telling the actor which moves to explore.
Branch both seeds from competitive +8,192. Sample all self-play moves
from softmax(logits / 1.5); differentiate the sampled log probability
and entropy through that same temperature. This is a local experimental
setting: relative odds of 1:1,000,000 become 1:10,000. Leave the value
target, optimizer, setup distribution and inference temperature alone.

Train another 24,576 batches per seed. Compare against the unmodified
competitive +32,768 checkpoints at equal training games on 4,096 fresh
seat-swapped pairs per seed, then independently against the frozen
708,608 references on another 4,096 pairs per seed. Both tests use
32 simulations each. Report paired 95% intervals, shipping split and
opening frequencies. Only the reference comparison measures internal
Elo. Neither is the final 1700 attempt.

Both seeds finished training at 741,376 updates. Verification of the
50 segment records found 1,572,864 natural games per seed and
274,138,048 / 271,573,266 decisions. The 32,768 evaluation games
completed naturally. Recomputing outcomes from raw VP and checking
actor hashes, seeds, profiles, visits and paired bounds reproduced:

| T=1.5 training vs | Seed | W/D/L | Score [paired 95%] | Shipping card in / out | Mean VP |
|---|---:|---:|---:|---:|---:|
| T=1, equal games | 121201 | 4006/274/3912 | 50.57 [48.45, 52.70] | 50.73 / 50.42 | 141.24 vs 141.05 |
| T=1, equal games | 121202 | 4105/230/3857 | 51.51 [49.39, 53.64] | 52.03 / 51.04 | 139.55 vs 138.74 |
| Fixed 708608 | 121201 | 4501/266/3425 | 56.57 [54.45, 58.69] | 61.43 / 51.81 | 142.38 vs 139.25 |
| Fixed 708608 | 121202 | 4307/244/3641 | 54.06 [51.94, 56.19] | 57.47 / 50.73 | 139.68 vs 137.93 |

Both beat their fixed references: **1485.9 [1471.0, 1501.0]** and
**1463.3 [1448.5, 1478.2]** Elo. Neither matched comparison established
that temperature caused the gain. Preserve these models; do not add
their ratings to the earlier gains or count this as target confirmation.
Against matched controls, tempered early Temple rates were 7732/8192
and 7636/8192; early Strongholds 736/8192 and 669/8192. Witches built
early Strongholds in 2/621 and 3/579, Swarmlings 142/549 and 79/586,
Giants 561/595 and 452/579. These are descriptive, not training targets.

To measure exploration directly, `artifacts/az/coverage-20261218`
reconstructs the last 128 training batches at +1,024, +12,288 and
+24,576 from 716,800. Compare identical setups at each offset within
seed (4,096 setups, two continuations each, per arm). These are
training choices without search, not additional arena games.

At +12,288, both policies took the 8 VP cult town **every time** it
was available at a claimed location. The counts for control vs T=1.5
were 16,000 vs 16,026 and 15,920 vs 15,833 for the two seeds. Neither
policy took a shipping town in this window despite every claim offering
one. Witches early Strongholds per game with an early legal opportunity:
5/999 vs 6/1,092 and 7/1,145 vs 4/1,134. This is evidence that
temperature alone left some decisions almost deterministic, not that
the alternatives would improve results.

At +24,576, control vs tempered took 28/20,965 vs 190/21,128 promo
towns for seed 121201, and 0/20,974 vs 0/20,977 for seed 121202.
The shipping tile was offered at every town and never chosen by either
arm. Witches early Strongholds when legal: 5/1,057 vs 5/1,103 and
9/1,194 vs 5/1,204. All six paired windows matched the setup hashes,
terminal keys and outcomes of the saved games. Increasing temperature
did not reliably reopen these options.

### Log-barrier comparison (rejected)

The entropy gradient for a suppressed action approaches zero along
with its probability. `--recipe barrier` replaces the entropy bonus with
0.01 times the mean log probability over legal actions in each sampled
state. Its logit gradient is `0.01 * (1 / legal_count - probability)`,
which stays positive for a suppressed action even after underflow.
This adapts the [log barrier in Agarwal et al., §5.2](https://jmlr.org/papers/volume22/19-736/19-736.pdf#page=18)
to visited states; the tabular guarantee does not apply. Keeping the
coefficient fixed does not equate the sizes of the two penalties.
No move, faction or opening receives a special target. Compare with
ordinary competitive training, not with a simultaneous temperature
change. Check for new errors as well as increased coverage.

`artifacts/az/barrier-20261218/plan.json` fixes the same two 716,800
parents, 24,576 updates of 64 games at 0.0025, T=1. Compare at 741,376
against the matched ordinary control and separately against 708,608
on fresh 4,096 seat-swapped pairs per test per seed, 32 simulations
per side. Require both primary paired 95% lower bounds above 50% for
a replicated improvement. Only the reference test estimates Elo.
Repeat the three training coverage windows against the saved controls.

The first two paired replay windows matched setup hashes and verified
terminal keys, WDL and town counts. At +1,024, barrier actors founded
536 / 635 towns vs 20,969 / 20,728 under the control in 8,192 games
per seed. At +12,288 they recovered to 7,670 / 8,591 vs 20,908 / 20,905.
They took 3,355 / 677 promo tiles, including 75 / 50 shipping towns,
but built early Temples in only 6,872 / 5,329 of 16,384 player-games
vs 15,498 / 15,345. Coverage increased for some choices while the
frequency of reaching those choices dropped. These are self-play
observations, not evidence of stronger play.

At +24,576 the verified self-play samples had 10,084 / 11,435 towns
(2,657 / 625 promo picks), still far below 20,965 / 20,974 control
towns. Across all 1,572,864 games per seed the barrier actors made
177,275,748 / 171,799,371 decisions. The 50 segment records and
checkpoint chains passed readback. This was equal games, not equal work.

The matched 32-simulation test ruled out continuing this recipe:

| Seed | W/D/L | Score [paired 95%] | VP vs control | Shipping card in / out |
|---|---:|---:|---:|---:|
| 121201 | 62/12/8118 | 0.83% [0, 2.95] | 97.04 vs 149.49 | 0.51% / 1.15% |
| 121202 | 33/14/8145 | 0.49% [0, 2.61] | 95.78 vs 150.08 | 0.46% / 0.52% |

In those matches, early Temples fell to 5,010 / 4,920 of 8,192 games
vs 7,752 / 7,750 for controls. Early Strongholds fell to 474 / 431 vs
831 / 578. More varied town picks did not compensate for the broader
regression. Do not use these weights as parents.

The 708,608 reference test scored 58/14/8120 and 51/8/8133 W/D/L:
0.79% [0, 2.92] and 0.67% [0, 2.79]. Both lower bounds hit zero,
so the original Elo formatter stopped after publishing both results.
Independent verification of all 32,768 arena games gave 601.2 and
567.0 Elo, upper bounds 831.0 and 818.4, no finite lower bounds.
These estimates describe rejected runs, not the retained models.

### Episodic exploration (in progress)

Instead of rewarding higher probability on every legal action, keep
the original paired REINFORCE and entropy gradients. In training only,
draw a bias once per move class per player per game. This tests whether
trying the same kind of move more consistently helps the actor learn
its follow-ups. Use the actual decision owner, including on reactions.
Locations sharing a class get the same shift. New games, including
the second continuation on the same setup, get new draws. Gradients
use the perturbed probabilities; inference is unchanged.

This is inspired by [parameter-space exploration](https://arxiv.org/abs/1706.01905).
The independent Cauchy(0, 0.5) biases are a local experiment, not a
published recommendation. Their pairwise difference has median absolute
size one logit, with long tails that can overturn a large gap. The
experiment tests a change in sampling, not whether a particular opening
is good.

`artifacts/az/episodic-20261218/plan.json` fixes both 716,800 parents,
the original temperature and optimizer, and fresh paired draws. Screen
at +8,192 against the equal-games competitive checkpoints on 1,024
pairs per seed at 32 simulations each. Stop for regression if **both**
paired 95% upper bounds fall below 50%. Otherwise finish +24,576 and
use the same two contrasts as the barrier trial on separate, fresh
4,096 pairs per seed each. The screen is not a strength claim.

At +1,024, the matched training samples showed broader town choices.
Seeds 121201 and 121202 took 164/19,689 and 136/20,125 promo tiles
vs 22/20,969 and 3/20,728 under ordinary training. Shipping towns
accounted for 53 and 43 picks vs zero in the controls. Witches built
early Strongholds in 10/1,037 and 13/1,100 games where legal vs
14/1,044 and 6/1,132. These samples include the training perturbations.

The +8,192 screen did not trigger the stop. Against matched controls,
the unperturbed actors scored 962/71/1015 W/D/L (48.71%, paired 95%
44.46–52.95) and 991/57/1000 (49.78%, 45.54–54.02). Mean VP was
140.42 vs 141.33 and 138.37 vs 138.32. The actors took no shipping
towns and built no early Witches Strongholds in 155 and 166 Witches
games. Sampling different moves in training does not establish that
the actor adopted those moves or became stronger.

At +24,576, both seeds completed 1,572,864 games each (266,970,741
and 264,694,398 decisions). All checkpoint and tape hashes, parent
links and game counts checked. The matched +12,288 and +24,576
training samples passed terminal replay and setup checks. Shipping
towns were taken 45/38 times at the midpoint and 44/28 times at the
end, versus zero in controls. All promo picks at the end: 523/20,463
and 115/19,666 vs 28/20,965 and 0/20,974.

In the primary equal-games test the noise-free actors **did not
improve**. Seed 121201 scored 3,569/275/4,348 W/D/L (45.25%, paired
95% 43.12–47.37), 139.44 vs 141.77 VP. Seed 121202 scored
3,809/272/4,111 (48.16%, 46.03–50.28), 139.16 vs 139.86 VP.
Shipping card drawn / absent: 43.73% / 46.77% and 47.53% / 48.76%.
Neither actor took a shipping town. Early Strongholds for Witches
were 3/568 and 2/567, Swarmlings 141/589 and 93/600, Giants 519/572
and 453/614. Exploration increased during training but did not fix
the observed omissions at evaluation. These counts do not tell us
which moves would have been better.

Against the frozen 708,608 references, neither paired interval excluded
50%. All 36,864 games across the screen and two final comparisons
finished naturally. The independent readback verified actor identities,
setup streams, visit counts, outcomes and ratings. No model was adopted.

| Seed | W/D/L vs reference | Score [paired 95%] | Elo [95%] | Shipping card in / out | Mean VP |
|---|---:|---:|---:|---:|---:|
| 121201 | 4121/250/3821 | 51.83% [49.71, 53.95] | 1452.7 [1438.0, 1467.5] | 56.14% / 47.52% | 139.93 vs 139.37 |
| 121202 | 4114/238/3840 | 51.67% [49.55, 53.79] | 1446.6 [1431.9, 1461.4] | 54.30% / 49.02% | 139.23 vs 138.57 |

### Paired margin comparison (Dec 18)

The exploration trials widened sampling without a repeatable gain
over ordinary training. Next test the **learning signal**. The actor
currently gets the same preference for a 1 VP or 40 VP improvement
over a second self-play game with the same setup. For `--recipe margin`,
let D be the difference between the two games' final first-seat VP
margins. Use D / 13.4397181 for the first trajectory, the opposite for
the second; reverse both signs for the second seat. The independent
game is a baseline, not an expert target. The value head still learns
win/draw/loss. Maximizing expected margin need not maximize wins;
judge the change only by seat-swapped match results.

The fixed divisor matches the root mean square of the original sign
returns. Replaying the last 128 training batches per seed before the
716,800 fork gave 1,391,001 summed squared differences and 7,701
non-ties across 8,192 pairs. See `artifacts/az/scale-20261218/`.
No evaluation outcomes enter this scale.

Use the original 716,800 parents, optimizer, entropy and T=1 without
episodic noise. The same +8,192 regression screen and +24,576
matched-control and fixed-reference tests apply, with fresh setup
streams in `artifacts/az/margin-20261218/plan.json`. This is not a
1700 confirmation attempt.

At +8,192, all 4,096 screen games completed naturally. The actors
scored 971/78/999 (49.32%, paired 95% 45.07–53.56) and 998/64/986
(50.29%, 46.05–54.54) against equal-training controls. Mean VP:
140.01 vs 139.90 and 138.72 vs 138.09. Neither interval excludes
parity. Training continued. Shipping towns differed by seed in both
arms: 0/2,636 vs 4/2,631 and 81/2,681 vs 104/2,608. The second seed's
shipping choices were also present in the control, so they cannot be
credited to the new reward.

Both seeds completed 1,572,864 natural games (275,249,079 and
274,374,669 decisions). All segment hashes, parent links and counts
checked. The three matched training samples passed replay checks.
At +24,576, promo towns accounted for 105/21,182 and 62/21,340
claims vs 28/20,965 and 0/20,974 in the controls. Neither arm took
a shipping town in that window. Early Witches Strongholds when legal:
3/1,096 and 4/1,186 vs 5/1,057 and 9/1,194.

Both actors beat their fixed references, but **neither established
that the margin reward beats sign-only training**. All 36,864 games
including the screen passed independent results verification.

| Opponent | Seed | W/D/L | Score [paired 95%] | Shipping card in / out | Mean VP |
|---|---:|---:|---:|---:|---:|
| Equal games, sign only | 121201 | 4119/269/3804 | 51.92% [49.80, 54.04] | 51.29% / 52.57% | 141.43 vs 140.65 |
| Equal games, sign only | 121202 | 4039/255/3898 | 50.86% [48.74, 52.98] | 50.97% / 50.76% | 139.52 vs 138.71 |
| Fixed 708608 | 121201 | 4436/262/3494 | 55.75% [53.63, 57.87] | 60.90% / 50.85% | 141.58 vs 138.59 |
| Fixed 708608 | 121202 | 4399/215/3578 | 55.01% [52.89, 57.13] | 58.38% / 51.54% | 139.15 vs 137.21 |

Fixed-reference Elo: 1480.1 [1465.3, 1495.2] and 1469.9 [1455.1,
1484.9]. In the equal-games match the margin actors chose shipping
towns 0/10,562 and 350/10,801 times, vs 1/10,513 and 416/10,440 for
controls. Early Strongholds: Witches 0/620 and 0/555, Swarmlings
154/590 and 100/607, Giants 519/538 and 415/566. Neither more
diverse play across both seeds nor auction performance is established.

### Search priors on frozen actors (Dec 18)

Test whether the search itself is too reluctant to visit alternatives.
On the older 315,392 base actors, dividing policy logits by four during
search scored 52.93% and 52.11% vs the unmodified actors. Both paired
intervals included parity (`improve-20261214/result-302.json`). This is
a reason to test that setting, not evidence it works on current models.

Freeze tempered 741,376 for both seeds, independent of the margin
results. These actors had the strongest measured competitive ratings
before that trial. Use `export --temperature 4` for the challenger only.
This changes priors at every node, not the value head, final visit-max
choice or training. A million-to-one policy ratio becomes about 32:1.
Verify every transformed and untouched weight against the T=1 exports.

Test 1 compares T=4 with T=1 from the **same checkpoint**. Test 2
compares T=4 with the unchanged 708,608 opponents. Each test uses
4,096 new seat-swapped competitive pairs per seed, 32 simulations on
both sides. Require both paired 95% lower bounds above 50% in test 1
to call a replicated search gain. Test 2 measures fixed-reference Elo,
not target confirmation. See `artifacts/az/searchprior-20261218/plan.json`.

**T=4 improved search on both seeds at the same simulation budget.**
All 32,768 games finished naturally. Independent checks reproduced
the export transformation, player identities, setup streams, visit
counts, scores, intervals and ratings. No training updates were made.

| Opponent | Seed | W/D/L | Score [paired 95%] | Shipping card in / out | Mean VP |
|---|---:|---:|---:|---:|---:|
| Same actor T=1 | 121201 | 4227/243/3722 | 53.08% [50.96, 55.20] | 53.29% / 52.87% | 142.70 vs 141.95 |
| Same actor T=1 | 121202 | 4244/216/3732 | 53.13% [51.00, 55.25] | 53.53% / 52.72% | 139.89 vs 139.10 |
| Fixed 708608 | 121201 | 4736/237/3219 | 59.26% [57.14, 61.38] | 64.23% / 54.44% | 142.57 vs 138.73 |
| Fixed 708608 | 121202 | 4491/221/3480 | 56.17% [54.05, 58.29] | 59.63% / 52.74% | 139.89 vs 137.73 |

Fixed-reference Elo: **1505.1 [1489.9, 1520.5]** and **1478.1
[1463.2, 1493.2]**. Preserve `searchprior-20261218/prior4-SEED.play`
and the original tempered checkpoints. This is a search gain on those
actors, not evidence that all models benefit or that T=4 is optimal.
In the direct comparison the T=4 actors chose shipping towns 3/10,683
and 234/10,625 times vs 2/10,637 and 259/10,561. Early Strongholds
were almost unchanged overall (763 vs 765, 620 vs 623 per 8,192 games).
Witches still built early Strongholds in only 4/609 and 2/584 games.

### Longer paired margin test (Dec 18)

Both seeds had positive point estimates against matched training at
741,376, but neither resolved the effect. Continue the same margin
actors and Adam states another 32,768 updates to 774,144, the longest
available equal-games control. This is a follow-up on the same
training seeds, not independent replication. The search-prior results
do not change the protocol. Use T=1 and 32 simulations each.

In `longmargin-20261218/plan.json`, test 1 compares with ordinary
competitive training at 774,144. Both paired 95% lower bounds must
exceed 50% for a replicated gain. Test 2 measures Elo against the
unchanged anchors. Test 3 checks whether continuing training beats
the direct 741,376 margin parents. Each contrast uses its own 4,096
fresh swapped pairs per seed. No checkpoint sweep or target attempt.

Both runs reached 774,144 with 2,097,152 new training games each
(367,122,618 and 365,153,072 decisions). The longer margin run
**beat ordinary training at equal games** on both seeds in test 1:

| Seed | W/D/L | Score [paired 95%] | Shipping card in / out | Mean VP |
|---|---:|---:|---:|---:|
| 121201 | 4233/261/3698 | 53.27% [51.14, 55.39] | 53.18% / 53.35% | 141.64 vs 140.38 |
| 121202 | 4175/245/3772 | 52.46% [50.34, 54.58] | 53.30% / 51.65% | 139.87 vs 138.97 |

Test 2 against the unchanged 708,608 references:

| Seed | W/D/L | Score [paired 95%] | Elo [95%] | Shipping card in / out | Mean VP |
|---|---:|---:|---:|---:|---:|
| 121201 | 4566/213/3413 | 57.04% [54.92, 59.16] | 1489.2 [1474.3, 1504.4] | 61.45% / 52.32% | 142.05 vs 138.64 |
| 121202 | 4433/239/3520 | 55.57% [53.45, 57.69] | 1473.9 [1459.0, 1488.9] | 59.75% / 51.30% | 140.30 vs 137.84 |

The last 128 training batches (8,192 games per seed and recipe)
replayed to the recorded terminal keys and outcomes on matched setups.
Margin chose shipping towns 0/21,097 and 0/21,222 times offered. In
tests 1 and 2 with search, seed 121202 chose 287/10,673 and 295/10,581
shipping towns; seed 121201 chose none. The arena also changes opponents
and positions, so the difference cannot be attributed to search alone.
In training, Witches built no early Strongholds despite 1,053 and 975
legal opportunities (counting once per player-game). Swarmlings built
296/1,231 and 134/1,120 when legal; Giants built 1,188/1,248 and 886/1,156.

Test 3 isolated continued training against the 741,376 margin parents.
Both improved at T=1: 4,160/251/3,781 (52.31% [50.19, 54.44]) and
4,271/227/3,694 (53.52% [51.40, 55.64]). All three contrasts passed
raw game, checkpoint and visit checks (49,152 games).

### Search transfer to margin (Dec 19 UTC)

`marginprior-20261219/plan.json` freezes the two 774,144 margin
actors before the fixed-reference results. Test 1 compares T=4
search priors with the same actors at T=1. Require both paired 95%
lower bounds above 50% for replication. Test 2 compares T=4 against
the unchanged 708,608 anchors. Each test gets 4,096 new seat-swapped
competitive pairs per seed, 32 simulations per side. No additional
training, checkpoint selection or target confirmation.

Test 1 replicated the search gain: 4,218/242/3,732 (52.97% [50.84,
55.09]) and 4,242/228/3,722 (53.17% [51.05, 55.30]). T4 vs T1 early
Strongholds were 725 vs 728 and 653 vs 656 out of 8,192 games per
side. Witches: 4 vs 3 and 1 vs 1. Swarmlings: 143 vs 143 and 71 vs
72. Shipping towns: 0 vs 0 and 306 vs 315. The gain did not require
a large change in these frequencies.

Test 2 verified the combined margin actor and broader search against
the fixed references. All 32,768 games across both tests finished
naturally. These are the highest point estimates so far, not evidence
of a head-to-head win over the earlier tempered T4 actors.

| Seed | W/D/L | Score [paired 95%] | Competitive Elo [95%] | Shipping card in / out | Mean VP |
|---|---:|---:|---:|---:|---:|
| 121201 | 4746/264/3182 | 59.55% [57.42, 61.67] | 1507.2 [1492.0, 1522.6] | 64.06% / 54.97% | 142.21 vs 138.35 |
| 121202 | 4635/206/3351 | 57.84% [55.71, 59.96] | 1489.9 [1474.9, 1505.1] | 62.25% / 53.39% | 140.76 vs 137.71 |

### Continued margin training with broader evaluation (Dec 19)

The two direct improvements motivate testing them together.
`extendmargin-20261219/plan.json` fixes 65,536 more batches of 64
games per seed from 774,144 with the same Adam state, learning rate,
paired margin actor and WDL value. No search in training. Evaluate
839,680 only: T4 against the 774,144 T4 parent (primary; require both
paired 95% lower bounds above 50%), T4 against the fixed T1 references
for Elo, and T1 against the T1 parent as a secondary training check.
Use 4,096 new swapped pairs per seed and contrast, 32 simulations on
each side. No target attempt.

## Competitive setup

Use this profile for the next campaign. Keep the base map, 14 randomly
assigned factions, 20 VP each and existing round scoring schedule.
Draw five different bonus cards from ten. The shipping card gives
3 power at income and 3 VP per permanent shipping level on passing.
It appears in half of setups in expectation. Every game adds two
4 VP + shipping towns, one 11 VP town and one 2 VP + two keys +
two steps on each cult town, even if the shipping card is absent.

Use `branch --recipe competitive` from a full spatial checkpoint,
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

Secondary checks used 2,048 fresh pairs per seed per row. These are
separate contrasts, not additional samples for the primary estimate.

| Test | Opponent | Simulations each | 121201 [95%] | 121202 [95%] |
|---|---|---:|---:|---:|
| 301 | 479,232 | 32 | 56.04% [53.04, 59.04] | 57.64% [54.64, 60.64] |
| 302 | 446,464 | 0 | 56.85% [53.85, 59.85] | 59.61% [56.61, 62.61] |
| 303 | 446,464 opposite seed | 32 | 58.69% [55.69, 61.69] | 53.08% [50.08, 56.08] |
| 304 | 446,464 | 128 | 58.01% [55.01, 61.01] | 59.23% [56.23, 62.23] |

The gain persists without search. These checks do not measure the
benefit of raising the search budget, since both sides changed together.
Opening differences remain: in test 300 the new Witches built a Stronghold
by round two in 3/583 and 2/546 games, Swarmlings in 182/595 and 66/580.
Next, compare the selected checkpoints before and after competitive
self-play on the same competitive rules. Track those openings and
Mermaids with and without the shipping card; test auctions separately.

The main queue completed Dec 17 at 22:57 PST, with 39,452,672 training
games and 180,224 arena games excluding preflight and reproduction.
The separate connected-buildings study adds 4,194,304 and 32,768.
Under `artifacts/az/advance-20261216`, use `spatial-SEED/262144` for
optimizer state or append `.play` for inference. The local restore
archive was verified through test 300. Tests 301–304 are separate
on disk. No off-machine copy or deployment.

### Protocol and exploratory comparisons

Both seeds start from the verified spatial checkpoints below. Compare one
Adam step per 64 games against two full-batch steps on those same games
using the [PPO-Clip objective](https://arxiv.org/abs/1707.06347) with
clip width 0.2. This is a paired-return variant, not standard GAE.
Keep the architecture, learning rates, entropy bonus, paired final VP
preference and terminal WDL value target fixed. Recompute activations and
action probabilities on the second pass. Count each game once.

The first 512 games per seed reproduced exactly for both recipes. The new
binary also reproduced the prior control's weights, Adam moments and tapes.
These checks establish reproducibility, not playing strength.

In `artifacts/az/advance-20261216/protocol.json`, tests 3 and 4 compare
recipes at equal game count and nearest elapsed training time. Test 20
compares prior architectures at approximately five hours of continuation
each. Development scores select which recipe and checkpoint to test.
Only test 300 evaluates that frozen choice against 446,464 on fresh draws:
4,096 swapped pairs per seed at 32 simulations each. Report both paired
95% intervals separately. No training on opening statistics.

The queue continued single-pass paired REINFORCE. In each exploratory
comparison below, the first model's score counts draws as half. Each seed
used 4,096 fresh swapped pairs at 32 simulations per side.

| Test | Comparison | 121201 [paired 95%] | 121202 [paired 95%] |
|---|---|---:|---:|
| 3 | PPO vs REINFORCE, +32,768 batches each | 45.89% [43.77, 48.01] | 46.77% [44.64, 48.89] |
| 4 | PPO vs REINFORCE, matched time | 45.28% [43.15, 47.40] | 47.46% [45.34, 49.58] |
| 20 | Prior spatial vs compact, matched continuation time | 51.54% [49.42, 53.67] | 54.38% [52.26, 56.50] |

Test 4 matched +24,576 PPO batches (10,582 s) with +32,768 single-pass
batches (10,538 s). This rejects this PPO configuration for continuation,
not PPO generally. Test 20 matched the prior runs after their first
16,384 batches: 18,075 vs 17,988 seconds of further training. Timings
include verification under different loads, not identical compute.

### December 17: connected buildings (separate experiment)

Training and evaluation use the base map, 20 VP per side, no bidding
or faction handicaps. The reported final scores include those 20 VP.
In development test 109, replaying the 626,688-update actor's Mermaid
games reproduced all 283 final score pairs. Seeds 121201 and 121202
had legal river towns in 105/136 and 50/147 games, respectively, and
claimed at least one in every such game. They finished with two towns
in only 3/136 and 24/147 games. These counts alone cannot tell us whether
different placements or delaying a claim would have been better.

The `links` branch adds 20,736 zero-initialized weights to the spatial
actor. It describes the acting player's building groups touching the
first target, directly or via each adjacent river hex separately.
Features include group count, building count, power, Sanctuary presence
and prior town membership. There are no new rewards or scripted moves.
Both seeds reproduced the spatial control's first 512 games and optimizer
state. The new branch matched the control's first 64 games before its
first update, then reproduced its own first 512 games.

`artifacts/az/links-20261217/plan.json` fixes a separate equal-game test:
same 446,464-update parents, +16,384 batches each, then 4,096 fresh
seat-swapped pairs per seed at 32 simulations. Controls come from the
original run. Report faction metrics descriptively; this test cannot
select the primary campaign's challenger.

Test 1 completed all 16,384 games. Neither paired 95% interval excludes
50%. More players finished with at least two towns overall, but the
change did not carry over to Mermaids. Arrows show spatial → links.

| Seed | Links score [paired 95%] | 2+ towns, all factions | Mermaid VP | Mermaid 2+ towns | Mermaid games with river claim / opportunity |
|---|---:|---:|---:|---:|---:|
| 121201 | 50.23% [48.10, 52.35] | 28.9% → 31.3% | 132.2 → 131.5 | 2 → 0 of 577 | 467/476 → 469/469 |
| 121202 | 51.28% [49.16, 53.40] | 25.5% → 27.1% | 127.1 → 127.4 | 43 → 44 of 616 | 182/182 → 214/249 |

Mean Mermaid towns per game: 1.00 → 0.99 and 1.05 → 1.05. A river
opportunity means at least one legal river-town action during that game.
These rates do not establish whether accepting or delaying was better.

Test 2 at +32,768 finished on another 4,096 swapped pairs per seed.
All 506 files covered by the side run's checksum manifest verified.

| Seed | Links score [paired 95%] | 2+ towns, all factions | Mermaid VP | Mermaid 2+ towns | Mermaid games with river claim / opportunity |
|---|---:|---:|---:|---:|---:|
| 121201 | 49.48% [47.36, 51.60] | 29.2% → 31.3% | 132.3 → 131.5 | 0 → 1 of 591 | 468/471 → 480/480 |
| 121202 | 50.11% [47.99, 52.23] | 26.3% → 29.7% | 126.1 → 126.6 | 48 → 35 of 578 | 193/193 → 218/221 |

Mean Mermaid towns: 0.995 → 0.995 and 1.07 → 1.05. Both trials increased
the overall two-town rate, but neither established a playing-strength gain
or a consistent improvement for Mermaids. Keep the spatial control.

**December 16 verified challenger: spatial at 446,464 updates.** After
131,072 more updates (8,388,608 self-play games per seed), the selected
checkpoint beat the December 15 incumbent on fresh draws. In
`artifacts/az/next-20261215` see `selection.json`, `result-300.json`,
and `spatial-SEED/131072.play` (omit the extension for optimizer state).
Each seed used 4,096 new seat-swapped pairs at 32 simulations per move.

| Seed | Wins / draws / losses | Score [paired 95%] | Mean VP, new vs old |
|---|---:|---:|---:|
| 121201 | 4,588 / 264 / 3,340 | 57.62% [55.50%, 59.74%] | 141.14 vs 137.46 |
| 121202 | 4,525 / 252 / 3,415 | 56.77% [54.65%, 58.90%] | 139.15 vs 135.79 |

This confirms a gain for the trained model, not the architecture
alone. Both the architecture and the amount of self-play changed.

Secondary checks used 2,048 fresh swapped pairs per seed and test.
The gain persists without tree search and against the other training
seed. Each row compares equal search budgets, not different budgets
against one another.

| Test | Opponent | Simulations each | 121201 | 121202 |
|---|---|---:|---:|---:|
| 301 | Same spatial model at 331,776 updates | 32 | 55.44% | 57.01% |
| 302 | December 15 incumbent | 0 | 56.14% | 56.43% |
| 303 | December 15 incumbent, opposite seed | 32 | 57.98% | 53.58% |
| 304 | December 15 incumbent | 128 | 57.28% | 56.74% |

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
is the offset from 212,992. No bot is deployed.

### December 15–16 comparison

Two changes are tested separately against the same continuing control.
Both use only self-play. Each starts from both incumbent checkpoints,
including Adam state. Each adds 16,384 updates of 64 games with unchanged
rates. Equal games do not imply equal training time.

- `spatial` adds a learned move embedding from the target hex, its
  six directed neighbors and any second target. Weights depend on
  cell, relative direction and board feature. New weights start at zero;
  4,345,184 total slots including padding, up from 1,055,072. The first
  batch matched the control game for game. See `spatial-20261215`, test 3.
- `ranked` keeps the compact model but plays four games on each of
  16 random setups instead of two on 32. Each game's actor signal is
  the average of its three signed first-seat VP margin comparisons;
  ties contribute zero. The other seat gets the opposite signal.
  The value head still learns terminal WDL. The six comparisons per
  group are correlated, not six independent draws. See `next-20261215`,
  test 1.

Development uses a common opponent and setups. Choose the best lower
of the two seed scores, breaking ties by mean, then extend that recipe.
Freeze the selected checkpoint before test 300: 4,096 new pairs per
seed at 32 simulations per side versus 315,392. Report a replicated
gain only if both individual paired 95% Hoeffding lower bounds exceed
50%. Monitor early Temples and Strongholds without rewarding them.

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

## Nonlinear self-play experiments

The three new recipes add a neural correction to the faction actor and
its value estimate. All have 232,544 weight slots, including the original
38,048. The 308 inputs are the 288 observer-relative game features, ten
building counts, a one-hot current scoring tile and a constant. Two shared
256-unit tanh layers predict a value correction and 64 numbers that score
learned move embeddings. The correction starts at zero. No expert data,
curated starts, or opening bonuses are used.

| Recipe | Linear Adam rate | Neural Adam rate | Entropy coefficient |
| --- | ---: | ---: | ---: |
| `dense` | .01 | .001 | 0 |
| `entropy` | .01 | .001 | .01 |
| `slow` | .01 | .0002 | 0 |

These rates are experimental settings for `--learning-rate .01`. The
entropy variant adds the [entropy gradient](https://proceedings.mlr.press/v48/mniha16.pdf#page=4)
to the policy update. It does not change the terminal target. Each game
uses a frozen policy throughout; after the final result, backpropagation
uses each decision owner's advantage, with no derivative through the
advantage in the policy objective. The neural state and move projections
use FP32, the optimizer uses FP64. On macOS use
`VECLIB_MAXIMUM_THREADS=1` and the pinned executable for reproduction.
Nonlinear exports support policy temperature scaling but not weight averaging.

## Scaling results

December 12–13: 64 complete games per update. Scores count draws as half
and use 32 simulations per decision on both sides, 1,024 setups × both
seat assignments per seed per row. Brackets are individual 95% Hoeffding
intervals on pair means. All are development tests, not a human rating.

| Challenger vs opponent (updates) | 121201 | 121202 |
| --- | ---: | ---: |
| Entropy vs faction, both 49,152 | 63.5% [59.3, 67.7] | 59.3% [55.0, 63.5] |
| Entropy 114,688 vs entropy 49,152 | 54.4% [50.2, 58.7] | 57.5% [53.3, 61.8] |
| Entropy 114,688 vs faction 4,096 | 77.6% [73.3, 81.8] | 76.6% [72.4, 80.9] |
| Entropy 114,688 vs faction 16,384 | 71.0% [66.8, 75.2] | 70.0% [65.7, 74.2] |

Local results: `artifacts/az/scale-20261212/`, comparisons m311 and
m500–502. The first row changes both representation and entropy
regularization; only the second isolates continued training of one
recipe. The final three matches came after locking the checkpoint.
The local `extended.tar.gz` has both complete training chains.

## Spatial expansion

`board` adds 822,528 weights to `entropy`, for 1,055,072 total. The
42 non-mask planes × 153 padded cells describe terrain, buildings,
towns, bridges and pending decisions relative to the acting player.
Sum the projection rows of active bits, divide by the square root of
their count, and add to the first 128 hidden preactivations. The other
128 units still see only global inputs. No move receives a scripted bonus.

The [function-preserving transfer idea](https://arxiv.org/abs/1511.05641)
here uses zero new input weights rather than duplicating units.
`expand-board` preserves the old weights, Adam moments, seed and update
index. The new checkpoint records the source ID and a zero tape ID
because expansion itself plays no games. It requires a trained entropy
checkpoint, not a play export. The new runtime owns subsequent updates.

From `server/`, after building the native binary, with `src` pointing
to a full seed-121201 entropy checkpoint and new output paths:

```sh
export VECLIB_MAXIMUM_THREADS=1
bin=bazel-bin/rust_engine/tm_az_native
"$bin" expand-board expanded --source "$src"
"$bin" reinforce trial --parent expanded --recipe board --seed 121201 --games 64 --updates 32 --learning-rate .01
"$bin" reproduce trial --parent expanded --recipe board --seed 121201 --games 64 --updates 32 --learning-rate .01
```

In `artifacts/az/scale-20261213/`, match 300 tested the development
choice on 2,048 fresh seat-swapped setups per seed. Its individual
95% score intervals were [52.32%, 58.32%] and [51.05%, 57.05%].
This compares different sizes **and** training lengths. At 241,664
updates for both models, board scored 46.36% and 49.27% against
continued entropy (301). More weights alone did not show a benefit.

## Learning from the incumbent

Local run: `artifacts/az/improve-20261214/`. See `plan.json` and
`STATUS.md`. Match 1 compared the same board weights at 128 simulations
vs no search: 565/26/433 and 573/22/429 W/D/L. With 512 setup pairs
per seed that is 56.45% [50.44%, 62.45%] and 57.03% [51.03%, 63.03%].
This shows a search advantage at extra cost, not a training gain.

`branch` copies the full board model, Adam state and update count into
a new lineage. All three branches use rates 0.0025 (linear) and 0.00025
(network) and fit the value head to actual terminal outcomes:

- `board` (decay): continue outcome-based policy gradients at those rates.
- `paired`: play two stochastic games on each of 32 random setups per
  update. Reinforce the trajectory with the larger first-seat final VP
  margin for that seat and the opposite trajectory for the other seat.
  A tied margin gives no preference. This tests a different objective;
  only actual wins and draws count in the arena.
- `guided`: at one in sixteen non-forced choices in expectation, search
  128 times, sample from the visits and fit that distribution instead
  of applying a policy gradient there. Other decisions use the direct
  objective. This hybrid borrows visit targets from
  [AlphaZero](https://arxiv.org/abs/1712.01815) and varying search effort
  from [KataGo](https://arxiv.org/abs/1902.10565). The schedule is local.

Match 300 compares the selected unmodified model to its 212,992 parent
on 4,096 fresh setup pairs per seed at 32 simulations each. Keep the
seeds separate. Both individual 95% Hoeffding lower bounds must exceed
50% for a replicated gain. Search temperature, cross-seed opponents,
greedy play and 128-simulation matches are secondary. No final suite.

```sh
"$bin" branch fork --source "$parent" --recipe guided --learning-rate .0025
"$bin" reinforce next --parent fork --recipe guided --learning-rate .0025 --seed 121201 --games 64 --updates 8
"$bin" export next.play --source next
```

To change rates mid-run, use `branch` with the **same** recipe and a
full checkpoint, then pass the new rate to subsequent segments.
Board can branch to guided or paired. Paired can expand to spatial or
switch to ranked; ranked can revert to paired. The separate `lr-step/`
experiment forks the paired actors at 274,432 updates and compares
8,192 further updates at the existing rate against 4× and 10× cuts.
It reuses the saved control after checking that the new binary reproduces
its first 1,024 updates, including the game records and Adam state.

### Why inspect the full visit distribution?

The guided actor samples from search visits. A stable top move need
not mean stable play. In a replay of update 1 (64 games per seed),
the search and network picked different top moves on just 8/594 and
2/609 searched decisions. Yet moves with individual prior below 1/128
received 12.50% and 10.00% of all visit mass on average, versus 0.055%
and 0.046% of network mass. For roots with a negative value estimate,
this visit mass reached 23.67% and 21.24%.

The default search gives unvisited moves a value of zero. On the same
negative roots, using the current node prediction instead reduced the
two figures to 2.03% and 2.80%. This also **increased** low-prior mass
on nonnegative roots (0.95% to 5.29% and 0.75% to 2.91%). This isolates
a search effect, not an improvement in training or playing strength.
See `performance/probe.json` and `performance/pilot-plan.json`.

## 7,168-update development check

Continuing the 4,096-update faction actors for 196,608 more games each
improved their scores against their respective parents. After screening
without search, we compared the checkpoints on new development setups
with 32 simulations for both seats. For each seed, 1,024 setups × both
seat assignments, no noise, half credit for draws. These are individual
95% Hoeffding intervals over setup means, not simultaneous bounds across
the experiment. No reserved-suite evaluation.

| Seed | W/D/L | Score [95%] | Mean VP change | Early Temple | Early Stronghold |
| --- | --- | --- | ---: | ---: | ---: |
| 121201 | 1092/44/912 | 54.4% [50.2, 58.6] | +2.56 | 2048/2048 | 2/2048 |
| 121202 | 1133/37/878 | 56.2% [52.0, 60.5] | +3.40 | 2048/2048 | 1/2048 |

Local exports: `artifacts/az/scale-20261212/base-SEED/7168.play`.
Evaluation blocks `m14-SEED-32-{0..7}`, 128 pairs/block, arena seed
`202613001400 + 20 × (SEED − 121201) + block`. See `STATUS.md` in that
directory for later comparisons. Keep all interim play weights separate
from any final selected pair.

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
The website's private solo games use `choose_plan` at 128 simulations
for Apprentice, Good player and Strong player, and 256 for Expert.
The server checks the actor IDs in `server/web/solo.rs` against private
play exports in `server/web/models/`. Supply those files separately for
solo play, model-backed tests and the server image. Never commit them.
The levels are not human ratings. Website moves never enter training.

The `export` command writes a play-only actor, without optimizer state.
Use it in either API or in the arena. It cannot be a training parent.
For linear models only, `--average PATH` takes the mean of same-schema weights;
`--temperature T` divides policy logits, not the value estimate, by T.
