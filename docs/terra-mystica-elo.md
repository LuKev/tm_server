# 1v1 Terra Mystica: checkpoint Elo

## Current reference: TM-1800-v1 (Dec 24, 2026)

**1800 is fixed**, not refitted. Use one opponent for every candidate:
seed A (121201), longavg T8, previously estimated at 1808. Use its
archived negative-FPU payment-plan search, 256 simulations, no visit
reuse, competitive base-map draws, no auction. Never substitute seed
B, the website player or a newer search under the same name.

The [reference check](../scripts/reference_1800.py) pins the private
weights, source and executable by hash. Run `python3 -B scripts/reference_1800.py`
to check both seats against the archived Giants–Cultists trace.
The private bundle is in `artifacts/az/reference-1800-v1/`. For compatible
carry-search candidates, call `scripts.reference_1800.matches(path, frame,
start, pairs, budget)`. The private adapter in `artifacts/az/reference-arena-v1/`
loads the fixed opponent separately. It checks trace parity **with the
actual candidate supplied**, then verifies the resulting games with
the unmodified archived binary. Never commit either bundle.

**Bridge convention:** the archived `parity` mode reproduces the bot
on both sides. In that legacy CLI, `reference` means a 32-visit
opponent, **not TM-1800-v1**. Even `archive` loads both policies from
the first argument. For another candidate load the frozen A policy
separately on the opponent side, as a negative-FPU `choose_plan(256)`
session. Keep its source and weights pinned; do not pass the new
candidate as the opponent.

Use direct paired games only. Swap seats within each setup. With half
credit for draws, report `1800 + 400 log10(score / (1 − score))`, the
setup-paired interval transformed the same way, candidate budget and
actual time. Keep matched-compute diagnostics separate. The older
tables below are historical; do not add gains measured on other scales.

As a cross-check, the existing seed A 2,048-visit experiment against
this exact opponent scored 382/15/115 (76.07%) on 256 pairs, equivalent
to 2001 [1973,2031] by paired bootstrap or [1928,2095] by Hoeffding.
This is a retrospective re-expression, **not a new gain or a confirmed
2000 result**. It used 10.4× the opponent's decision time. The old
seed B matchup was against a different bot and cannot be rebased.

## Direct ratings, Dec 25, 2026

4,096 games against TM-1800-v1: 512 competitive setups shared by
all four challengers, both seats. Both players received 256 fresh
simulations per searched decision. Only the challenger retained its
subtree. Intervals resample setups (95%). Times are total decision
seconds under concurrent load, challenger/reference.

| Source and evaluator | W/D/L | Score | Direct Elo | Seconds |
|---|---:|---:|---:|---:|
| A, original | 610/33/381 | 61.18% | 1879 [1864,1895] | 1373/1009 |
| A, frontier | 622/26/376 | 62.01% | 1885 [1870,1901] | 1418/1003 |
| B, original | 526/29/469 | 52.78% | 1819 [1802,1837] | 1185/1049 |
| B, frontier | 515/39/470 | 52.20% | 1815 [1798,1833] | 1216/1046 |

Both A configurations beat the anchor under simultaneous 95%
Hoeffding bounds; neither B result cleared that bar. The paired
effect of the frontier correction included zero on both sources.
Keep A with its original evaluator and tree reuse as the control.
This comparison is not equal-time. The [search study](terra-mystica-position-search.md)
reports direct matches separately from these ratings.

**512 fresh simulations plus reuse.** The original evaluators played
the same 512 swapped setups against the same fixed 256-visit reference.
The faster search kernel reproduced the earlier 256-visit traces before
scaling. Search times are measured, not clock limits.

| Source | W/D/L | Score | Direct Elo | Mean VP gap | Seconds |
|---|---:|---:|---:|---:|---:|
| A | 688/25/311 | 68.41% | 1934 [1917,1952] | +4.78 | 1185/1180 |
| B | 569/38/417 | 57.42% | 1852 [1834,1870] | +0.66 | 1087/1241 |

Simultaneous 95% Hoeffding rating bounds: A 1884–1990, B 1806–1900.
Against the 256-visit challengers' scores on the same draws, the gains
were +7.23 [4.69,9.81] and +4.64 [2.10,7.23] percentage points
(95% paired bootstrap). This is a gain from search, not new weights.
The setups are shared; the two estimates are not independent.

**2,048 fresh simulations plus reuse.** Same 512 setup pairs and fixed
reference. This run used the earlier, slower search implementation.

| Source | W/D/L | Score | Direct Elo | Mean VP gap | Seconds |
|---|---:|---:|---:|---:|---:|
| A | 778/30/216 | 77.44% | 2014 [1994,2036] | +7.97 | 11965/1192 |
| B | 650/34/340 | 65.14% | 1909 [1891,1927] | +3.04 | 10953/1252 |

Simultaneous 95% Hoeffding rating bounds: A 1955–2088, B 1860–1961.
A's point estimate exceeds 2000, but neither interval establishes a
rating above 2000. A used 10.04× the reference's decision time and
B 8.75×. The speedups measured elsewhere do not retroactively change
those costs. These ratings reflect deeper search with the original
weights, not the new position evaluator.

**Independent confirmation, 12:34 UTC.** Original A weights, indexed
tree reuse, fixed TM-1800-v1 opponent at 256. The two budgets used
the same 2,048 new setups, both seats. Intervals after Elo are 95%
paired setup bootstraps. H = simultaneous 95% Hoeffding bounds over
both budgets. Seconds are total decision times, challenger/reference.

| Fresh visits | W/D/L | Score | Direct Elo | H | VP gap | Seconds |
|---|---:|---:|---:|---:|---:|---:|
| 512 | 2744/122/1230 | 68.48% | 1935 [1926,1944] | 1909–1962 | +4.74 | 3868/4950 |
| 4096 | 3157/145/794 | 78.85% | 2029 [2018,2040] | 1996–2065 | +8.65 | 29234/5023 |

Increasing fresh visits improved the score against the reference by
10.36 [9.08,11.65] percentage points and the margin by 3.91 [3.54,4.29]
VP. The deeper bot clears 2000 by paired bootstrap, but not by the
more conservative simultaneous bound. It used 5.82× the opponent's
time. The 512 version used 0.78×. Neither was time-matched. These
are gains from search with the existing evaluator, not new weights.

**Search allocation, verified 23:34 UTC.** A with indexed reuse vs
TM-1800-v1, 3,072 independent new setups, each played in both seats
by both challengers. Same A weights throughout. Fixed adds 4,096
simulations at every nonforced decision. Bank earns the same allowance,
stops on a mathematically locked winner when replies cannot affect
the move, and spends up to 8,192 with savings. The opponent always
uses its archived 256. Intervals are paired setup bootstraps; H gives
simultaneous 95% Hoeffding bounds for the two ratings.

| Search | W/D/L | Score | Direct Elo | H | VP gap | Seconds, challenger/reference |
|---|---:|---:|---:|---:|---:|---:|
| Fixed | 4726/207/1211 | 78.61% | 2026 [2018,2035] | 1999.6–2055.0 | +8.41 | 43928/7940 |
| Bank | 4767/204/1173 | 79.25% | 2033 [2024,2042] | 2005.8–2062.5 | +8.73 | 36879/7959 |

Bank clears 2000 under both intervals. It used 4.63× the frozen
opponent's decision time, down from 5.53× for fixed. Against that
common opponent the paired change was +0.64 [−0.15,+1.42] score
points and +0.315 [+0.111,+0.518] VP. The 16.0% reduction in
candidate decision time is clear; the score change is not. This is
neither a direct Bank-vs-Fixed result nor an equal-time rating.

**Double allowance, Dec 26 03:04 UTC.** Same A network and frozen
256-simulation opponent, first 2,048 setup pairs of the preceding
study. Only the last row is new. Ratings use paired 95% bootstrap;
H is simultaneous 95% Hoeffding over these three rows.

| Search | W/D/L | Score | Direct Elo | H | VP gap | Seconds, challenger/reference |
|---|---:|---:|---:|---:|---:|---:|
| Fixed 4096 | 3137/135/824 | 78.23% | 2022 [2012,2033] | 1989.1–2059.4 | +8.36 | 29101/5255 |
| Bank 4096 | 3178/128/790 | 79.15% | 2032 [2021,2043] | 1997.7–2070.2 | +8.75 | 24460/5269 |
| Bank 8192 | 3294/134/668 | 82.06% | 2064 [2053,2076] | 2026.4–2107.9 | +10.03 | 52322/5780 |

Doubling the deposit improved score against TM-1800-v1 by 2.91
[1.84,3.94] percentage points and the margin by 1.28 [0.97,1.58] VP.
Compared with fixed 4,096 these changes were +3.82 [2.72,4.91] points
and +1.67 [1.36,1.97] VP. These are paired differences against a
common opponent. Bank 8,192 used 9.05× the reference decision time
under concurrent load, not equal time. This isolates search budget,
not learning or a direct match between budgets.

**Search-trained network, Dec 26 06:34 UTC.** Q epoch 3, source A,
same bank 8,192 implementation and 2,048 paired setups as above. Both
challengers played the archived TM-1800-v1 at 256. Only the Q row is
new. Intervals are paired 95% bootstraps, H simultaneous 95% Hoeffding
over the three configurations (including original bank 4,096).

| Network, bank 8192 | W/D/L | Score | Direct Elo | H | VP gap | Seconds, challenger/reference |
|---|---:|---:|---:|---:|---:|---:|
| Original A | 3294/134/668 | 82.06% | 2064 [2053,2076] | 2026.4–2107.9 | +10.03 | 52322/5780 |
| Q A | 3214/91/791 | 79.58% | 2036 [2025,2048] | 2001.8–2075.4 | +10.07 | 54853/5482 |

Against this common reference, Q lost 2.48 [1.28,3.63] percentage
points relative to original bank 8,192. The mean VP difference changed
by +0.04 [−0.35,+0.44]. Against original bank 4,096's result the
changes were +0.43 [−0.77,+1.62] points and +1.32 [0.92,1.72] VP.
Q used 10.01× the reference's decision time under concurrent load.
The requested interim read used the first half, not independent
evidence. No stopping or model selection based on that read.
Original bank 8,192 remains the strongest verified configuration.
This is not an equal-time or direct Q-vs-original comparison.

**Round-six evaluator, Dec 26 12:12 UTC.** Original A with a learned
round-six value correction, bank 8,192 vs TM-1800-v1 at 256. Same
2,048 seat-swapped setups as above. Only the corrected row is new.

| Network, bank 8192 | W/D/L | Score | Direct Elo, paired 95% | Simultaneous H | VP gap | Seconds, challenger/reference |
|---|---:|---:|---:|---:|---:|---:|
| Original A | 3294/134/668 | 82.06% | 2064 [2053,2076] | 2026.4–2107.9 | +10.03 | 52322/5780 |
| A + round-six correction | 3320/121/655 | 82.53% | 2070 [2058,2082] | 2031.3–2114.6 | +10.13 | 56280/5460 |

The correction changed the score by +0.48 [−0.28,+1.21] percentage
points, equivalent to +5.7 [−3.3,+14.4] rating points against this
opponent. Mean margin changed by +0.10 [−0.05,+0.25] VP. Compared
with original bank 4,096, the differences were +3.38 [2.29,4.44]
points and +1.38 [1.06,1.70] VP. H covers these three configurations.
The corrected player used 10.31× the reference's decision time
under concurrent load. Highest point estimate so far, but not a
demonstrated gain over original 8,192 or an equal-time comparison.
Use the separate direct matches on both sources for model selection.

## Historical competitive ratings after the Dec 19 passing correction

Each model played its own seed's fixed 708608 reference at 32 simulations
per side. Development estimates use 4,096 seat-swapped pairs per seed
with half credit for draws and paired 95% Hoeffding intervals. Compare
within a column. These are not human ratings or the separate
[historical 256-simulation tests](terra-mystica-self-play.md#historical-256-simulation-benchmarks).

| Checkpoint | 121201 | 121202 |
| --- | --- | --- |
| 708608 reference | 1440 | 1435 |
| 774144 T4 warm start | 1506 [1490,1521] | 1498 [1483,1514] |
| 839680 T4 | 1578 [1561,1596] | 1608 [1590,1628] |
| 905216 T4 | 1599 [1581,1618] | 1622 [1603,1642] |
| 937984 T4, half rate | 1626 [1607,1646] | 1636 [1617,1657] |
| Paydecay T4, average of last 16 snapshots | 1639 [1620,1660] | 1663 [1641,1685] |

The 937984 pair beat its parents and the constant-rate branch. The
averaged pair beat 937984 but did not clearly beat paydecay's last
snapshot. See [match results](terra-mystica-self-play.md#competitive-1700).

## Historical ratings before the passing correction

Each seed has its own scale anchored at Faction 4096 = 1000. Compare **within a column**, not across seeds or to human ratings. Each match uses 32 simulations per decision, both seats, draws worth half.

| Checkpoint (updates) | 121201 | 121202 |
|---|---:|---:|
| Linear 2048 | 559 | 560 |
| Baseline 2048 | 659 | 710 |
| Local 2048 | 758 | 786 |
| Inventory 2048 | 877 | 836 |
| Local 4096 | 829 | 870 |
| Inventory 4096 | 938 | 928 |
| Faction 4096 | 1000 | 1000 |
| Faction 7168 | 1031 | 1043 |
| Faction 16384 | 1060 | 1059 |
| Faction 32768 | 1094 | 1103 |
| Faction 49152 | 1089 | 1088 |
| Entropy 32768 | 1198 | 1125 |
| Entropy 49152 | 1185 | 1153 |
| Entropy 114688 | 1216 | 1206 |
| board 212992 | 1253 | 1234 |
| paired 315392 | 1337 | 1320 |
| spatial 446464 | 1390 | 1368 |
| spatial 708608 | 1440 | 1435 |

Rows are grouped by model family. Each rating uses the named opponent below, not necessarily the previous row. Early matches are exploratory. Board 212992 onward in this table use fresh test 300 draws after selection.

## Development only

These snapshots reuse setups within campaigns. Do not add their gains together or treat them as independent confirmations. A completed test 300 replaces the corresponding development estimate.

| Checkpoint (updates) | 121201 | 121202 |
|---|---:|---:|
| decay 217088 | 1285 | 1248 |
| paired 217088 | 1289 | 1262 |
| guided 217088 | 814 | 835 |
| decay 241664 | 1299 | 1293 |
| paired 241664 | 1320 | 1292 |
| guided 221184 | 913 | 858 |
| paired 249856 | 1321 | 1303 |
| paired 258048 | 1318 | 1298 |
| paired 266240 | 1329 | 1316 |
| paired 274432 | 1335 | 1314 |
| paired 282624 | 1328 | 1303 |
| paired 290816 | 1336 | 1312 |
| paired 299008 | 1332 | 1306 |
| paired 307200 | 1337 | 1318 |
| paired 323584 | 1344 | 1315 |
| paired 331776 | 1336 | 1324 |
| spatial 331776 | 1342 | 1325 |
| ranked 331776 | 1344 | 1321 |
| spatial 348160 | 1356 | 1337 |
| spatial 364544 | 1356 | 1342 |
| spatial 380928 | 1367 | 1341 |
| spatial 397312 | 1378 | 1355 |
| spatial 413696 | 1380 | 1360 |
| spatial 430080 | 1379 | 1355 |
| spatial 479232 | 1408 | 1376 |
| spatial 495616 | 1408 | 1379 |
| spatial 512000 | 1396 | 1386 |
| spatial 528384 | 1409 | 1399 |
| spatial 544768 | 1415 | 1387 |
| spatial 561152 | 1419 | 1397 |
| spatial 577536 | 1414 | 1403 |
| spatial 593920 | 1429 | 1417 |
| spatial 610304 | 1433 | 1422 |
| spatial 626688 | 1427 | 1427 |
| spatial 643072 | 1435 | 1427 |
| spatial 659456 | 1441 | 1414 |
| spatial 675840 | 1427 | 1432 |
| spatial 692224 | 1431 | 1435 |
| spatial 721920 | 1445 | 1441 |

## Match ledger

Cells show Elo **difference** [individual paired 95% interval] and W/D/L, oriented toward the first column. For score p, add 400 × log10(p / (1 − p)) to the reference rating before rounding. Transform the endpoints of p ± √(ln(40)/(2 × setup pairs)) the same way. These intervals cover a single match, not uncertainty inherited through earlier opponents. Chained ratings are estimates; a direct rematch can disagree.

| Checkpoint | Reference | 121201 | 121202 |
|---|---|---:|---:|
| Inventory 4096 | Faction 4096 | -62 [-93, -32] · 825/36/1187 | -72 [-104, -42] · 797/35/1216 |
| Inventory 2048 | Inventory 4096 | -60 [-91, -30] · 829/37/1182 | -92 [-124, -61] · 732/56/1260 |
| Linear 2048 | Inventory 2048 | -319 [-501, -217] · 65/11/436 | -277 [-415, -187] · 82/9/421 |
| Local 2048 | Inventory 2048 | -120 [-226, -32] · 85/1/170 | -51 [-141, +33] · 107/5/144 |
| Baseline 2048 | Local 2048 | -99 [-199, -13] · 90/5/161 | -76 [-171, +9] · 99/3/154 |
| Local 4096 | Inventory 4096 | -109 [-178, -46] · 175/7/330 | -58 [-121, +1] · 208/11/293 |
| Faction 7168 | Faction 4096 | +31 [+1, +61] · 1092/44/912 | +43 [+14, +74] · 1133/37/878 |
| Entropy 32768 | Faction 4096 | +198 [+160, +241] · 1540/24/484 | +125 [+92, +159] · 1354/45/649 |
| Entropy 114688 | Faction 4096 | +216 [+176, +261] · 1566/46/436 | +206 [+167, +250] · 1541/56/451 |
| Entropy 49152 | Entropy 114688 | -31 [-61, -1] · 915/37/1096 | -53 [-83, -23] · 847/46/1155 |
| Faction 16384 | Entropy 114688 | -156 [-193, -121] · 569/50/1429 | -147 [-184, -113] · 584/62/1402 |
| Faction 32768 | Entropy 32768 | -104 [-138, -73] · 700/51/1297 | -22 [-51, +8] · 931/59/1058 |
| Faction 49152 | Entropy 49152 | -96 [-129, -65] · 719/57/1272 | -65 [-96, -35] · 807/55/1186 |
| board 212992 | Entropy 114688 | +37 [+16, +58] · 2203/126/1767 | +28 [+7, +49] · 2157/114/1825 |
| decay 217088 | board 212992 | +32 [+2, +62] · 1086/64/898 | +14 [-16, +43] · 1036/56/956 |
| paired 217088 | board 212992 | +37 [+7, +67] · 1102/59/887 | +28 [-2, +58] · 1083/46/919 |
| guided 217088 | board 212992 | -438 [-594, -352] · 144/16/1888 | -400 [-517, -325] · 178/17/1853 |
| decay 241664 | board 212992 | +46 [+16, +77] · 1136/47/865 | +59 [+29, +90] · 1167/58/823 |
| paired 241664 | board 212992 | +67 [+37, +98] · 1193/53/802 | +58 [+28, +89] · 1169/48/831 |
| guided 221184 | board 212992 | -340 [-421, -280] · 244/20/1784 | -376 [-477, -308] · 195/31/1822 |
| paired 249856 | board 212992 | +68 [+38, +99] · 1187/69/792 | +68 [+38, +100] · 1193/60/795 |
| paired 258048 | board 212992 | +66 [+35, +97] · 1185/60/803 | +64 [+34, +95] · 1180/61/807 |
| paired 266240 | board 212992 | +76 [+46, +108] · 1219/51/778 | +82 [+51, +114] · 1234/54/760 |
| paired 274432 | board 212992 | +82 [+51, +114] · 1234/55/759 | +79 [+49, +111] · 1220/68/760 |
| paired 282624 | board 212992 | +75 [+45, +107] · 1214/56/778 | +69 [+39, +100] · 1196/56/796 |
| paired 290816 | board 212992 | +83 [+52, +115] · 1229/69/750 | +77 [+47, +109] · 1223/50/775 |
| paired 299008 | board 212992 | +79 [+48, +110] · 1218/68/762 | +72 [+42, +103] · 1201/64/783 |
| paired 307200 | board 212992 | +84 [+54, +116] · 1239/58/751 | +84 [+53, +116] · 1235/61/752 |
| paired 323584 | board 212992 | +91 [+61, +124] · 1247/81/720 | +81 [+50, +113] · 1230/56/762 |
| paired 315392 | board 212992 | +84 [+68, +100] · 4953/224/3015 | +86 [+70, +102] · 4969/239/2984 |
| paired 331776 | paired 315392 | -1 [-25, +23] · 1487/92/1493 | +4 [-21, +28] · 1507/89/1476 |
| spatial 331776 | paired 315392 | +5 [-19, +29] · 1518/82/1472 | +4 [-20, +28] · 1505/100/1467 |
| ranked 331776 | paired 315392 | +7 [-17, +31] · 1518/98/1456 | +1 [-23, +25] · 1490/102/1480 |
| spatial 348160 | paired 315392 | +19 [-10, +49] · 1054/52/942 | +17 [-13, +47] · 1044/59/945 |
| spatial 364544 | paired 315392 | +19 [-10, +49] · 1053/56/939 | +22 [-7, +52] · 1063/53/932 |
| spatial 380928 | paired 315392 | +30 [+1, +60] · 1090/45/913 | +21 [-9, +50] · 1058/53/937 |
| spatial 397312 | paired 315392 | +41 [+11, +71] · 1117/55/876 | +35 [+5, +65] · 1088/75/885 |
| spatial 413696 | paired 315392 | +44 [+14, +74] · 1122/61/865 | +39 [+10, +70] · 1104/71/873 |
| spatial 430080 | paired 315392 | +42 [+12, +72] · 1112/70/866 | +35 [+5, +65] · 1093/66/889 |
| spatial 446464 | paired 315392 | +53 [+38, +69] · 4588/264/3340 | +47 [+32, +62] · 4525/252/3415 |
| spatial 479232 | spatial 446464 | +18 [-11, +48] · 1047/61/940 | +9 [-21, +38] · 1011/78/959 |
| spatial 495616 | spatial 446464 | +18 [-11, +48] · 1052/51/945 | +12 [-18, +41] · 1023/70/955 |
| spatial 512000 | spatial 446464 | +6 [-23, +36] · 1012/60/976 | +19 [-11, +48] · 1054/50/944 |
| spatial 528384 | spatial 446464 | +19 [-11, +49] · 1047/65/936 | +32 [+2, +62] · 1090/54/904 |
| spatial 544768 | spatial 446464 | +25 [-5, +55] · 1067/60/921 | +20 [-10, +50] · 1045/74/929 |
| spatial 561152 | spatial 446464 | +29 [-0, +59] · 1082/55/911 | +29 [-1, +59] · 1080/58/910 |
| spatial 577536 | spatial 446464 | +24 [-6, +53] · 1060/67/921 | +36 [+6, +66] · 1097/63/888 |
| spatial 593920 | spatial 446464 | +39 [+10, +70] · 1113/53/882 | +50 [+20, +80] · 1141/56/851 |
| spatial 610304 | spatial 446464 | +43 [+13, +73] · 1121/58/869 | +54 [+24, +85] · 1150/66/832 |
| spatial 626688 | spatial 446464 | +37 [+8, +67] · 1101/65/882 | +59 [+29, +90] · 1168/58/822 |
| spatial 643072 | spatial 446464 | +45 [+15, +75] · 1132/48/868 | +60 [+30, +91] · 1164/69/815 |
| spatial 659456 | spatial 446464 | +51 [+21, +82] · 1145/57/846 | +47 [+17, +77] · 1133/56/859 |
| spatial 675840 | spatial 446464 | +37 [+7, +67] · 1101/64/883 | +64 [+34, +95] · 1179/64/805 |
| spatial 692224 | spatial 446464 | +41 [+11, +71] · 1116/55/877 | +67 [+37, +99] · 1189/62/797 |
| spatial 721920 | spatial 446464 | +55 [+25, +85] · 1153/61/834 | +74 [+43, +105] · 1203/70/775 |
| spatial 708608 | spatial 446464 | +50 [+35, +65] · 4556/248/3388 | +67 [+52, +83] · 4753/251/3188 |

## Side experiments: direct differences only

| Candidate | Reference | 121201 | 121202 |
|---|---|---:|---:|
| PPO +32768 | spatial +32768 | -29 [-44, -14] · 3632/255/4305 | -23 [-37, -8] · 3713/236/4243 |
| PPO +24576 | spatial +32768 | -33 [-48, -18] · 3581/256/4355 | -18 [-32, -3] · 3765/246/4181 |
| links +16384 | spatial +16384 | +2 [-13, +16] · 3986/257/3949 | +9 [-6, +24] · 4077/248/3867 |
| links +32768 | spatial +32768 | -4 [-18, +11] · 3920/267/4005 | +1 [-14, +16] · 3982/246/3964 |

Offsets are additional self-play batches after 446464. PPO used two optimizer steps per batch. Rebuild from the repository root with `server/bazel-bin/rust_engine/checkpoint_elo artifacts/az` after building `//rust_engine:checkpoint_elo` from `server/`.
