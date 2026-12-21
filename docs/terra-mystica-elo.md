# 1v1 Terra Mystica: checkpoint Elo

## Competitive ratings after the Dec 19 passing correction

Each model played its own seed's fixed 708608 reference at 32 simulations
per side. Development estimates use 4,096 seat-swapped pairs per seed
with half credit for draws and paired 95% Hoeffding intervals. Compare
within a column. These are not human ratings or the separate
[Master test at 256 simulations](terra-mystica-self-play.md#master-1850-at-256-simulations).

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
