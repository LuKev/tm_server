#!/usr/bin/env bash
set -euo pipefail

bin="$PWD/$1"
root="$TEST_TMPDIR/native"
if [[ "${2:-}" == budget32 ]]; then
    "$bin" init "$root" --seed 44 --games 2 --simulations 32 --updates 2 --batch 32
    "$bin" run "$root" --cycles 1
    "$bin" verify "$root" | grep -F 'cycles=1 natural_games=2 learner_updates=2 pending_positions=None'
    exit 0
fi
if [[ "${2:-}" == main ]]; then
    shape=(--channels 128 --blocks 10)
else
    shape=(--channels 8 --blocks 1)
fi
"$bin" init "$root" --seed 44 "${shape[@]}" --games 2 --simulations 2 --updates 2 --batch 2 --replay-cycles 2
"$bin" run "$root" --cycles 1
"$bin" run "$root" --cycles 2
"$bin" verify "$root" | grep -F 'cycles=2 natural_games=4 learner_updates=4 pending_positions=None'
"$bin" run "$root" --cycles 2 | grep -Fx 'verified through cycle 2'

policy=(--seed 781 --games 4 --updates 2 --learning-rate .01)
"$bin" reinforce "$root/actor" "${policy[@]}" | grep -F 'updates=2 natural_games=8'
"$bin" reproduce "$root/actor" "${policy[@]}"
"$bin" reinforce "$root/child" --parent "$root/actor" "${policy[@]}" | grep -F 'updates=4 natural_games=8'
"$bin" reproduce "$root/child" --parent "$root/actor" "${policy[@]}"
if "$bin" reproduce "$root/child" "${policy[@]}"; then
    echo 'unrelated actor lineage unexpectedly verified' >&2
    exit 1
fi
"$bin" arena "$root/child" "$root/actor" --seed 91 --pairs 2 --simulations 0 --candidate-mode actor --baseline-mode actor | grep -F 'candidate_visits=0 baseline_visits=0'

# Rollout always considers the greedy action. Against that same fixed
# continuation policy, its pair score cannot fall below one point.
"$bin" reinforce "$root/inventory" "${policy[@]}" --recipe inventory
"$bin" reinforce "$root/faction" "${policy[@]}" --recipe faction
"$bin" reproduce "$root/faction" "${policy[@]}" --recipe faction
for recipe in dense entropy slow; do
    "$bin" reinforce "$root/$recipe" "${policy[@]}" --recipe "$recipe"
    "$bin" reproduce "$root/$recipe" "${policy[@]}" --recipe "$recipe"
    "$bin" export "$root/$recipe.play" --source "$root/$recipe"
    "$bin" arena "$root/$recipe.play" "$root/$recipe" --candidate-mode actor --baseline-mode actor --seed 323 --pairs 1 --simulations 1 | grep -F 'score=0.500000'
done
"$bin" expand-board "$root/expanded" --source "$root/entropy"
"$bin" reinforce "$root/ppo" "${policy[@]}" --recipe ppo | grep -E 'replayed=[1-9]'
"$bin" reproduce "$root/ppo" "${policy[@]}" --recipe ppo
"$bin" export "$root/ppo.play" --source "$root/ppo"
"$bin" arena "$root/ppo.play" "$root/ppo" --candidate-mode actor --baseline-mode actor --seed 323 --pairs 1 --simulations 1 | grep -F 'score=0.500000'
"$bin" arena "$root/expanded" "$root/entropy" --candidate-mode actor --baseline-mode actor --seed 324 --pairs 1 --simulations 2 | grep -F 'score=0.500000'
"$bin" reinforce "$root/board" --parent "$root/expanded" "${policy[@]}" --recipe board | grep -F 'updates=4 natural_games=8'
"$bin" reproduce "$root/board" --parent "$root/expanded" "${policy[@]}" --recipe board
"$bin" export "$root/board.play" --source "$root/board"
for mode in board guided paired; do
    actor="$root/tuned-$mode"
    "$bin" branch "$actor" --source "$root/board" --recipe "$mode" --learning-rate .0025
    "$bin" arena "$actor" "$root/board" --candidate-mode actor --baseline-mode actor --seed 326 --pairs 1 --simulations 1 | grep -F 'score=0.500000'
    tune=(--parent "$actor" --seed 781 --games 4 --updates 1 --learning-rate .0025 --recipe "$mode")
    "$bin" reinforce "$actor-child" "${tune[@]}" | grep -F 'updates=5 natural_games=4'
    "$bin" reproduce "$actor-child" "${tune[@]}"
    "$bin" export "$actor.play" --source "$actor-child"
    "$bin" arena "$actor.play" "$actor-child" --candidate-mode actor --baseline-mode actor --seed 330 --pairs 1 --simulations 1 | grep -F 'score=0.500000'
done
"$bin" branch "$root/spatial" --source "$root/tuned-paired-child" --recipe spatial --learning-rate .0025
"$bin" branch "$root/competitive" --source "$root/spatial" --recipe competitive --learning-rate .0025
promo=(--parent "$root/competitive" --recipe competitive --seed 781 --games 4 --updates 1 --learning-rate .0025)
"$bin" reinforce "$root/promo" "${promo[@]}" | grep -F 'updates=6 natural_games=4'
"$bin" reproduce "$root/promo" "${promo[@]}"
"$bin" export "$root/promo.play" --source "$root/promo"
match=(arena "$root/spatial" "$root/promo.play" --candidate-mode actor --baseline-mode actor --seed 323 --pairs 2 --simulations 2)
auto=$("$bin" "${match[@]}")
grep -F 'profile=competitive' <<< "$auto"
[[ $(grep -Ec '^pair=.* shipping_card_drawn=(true|false)' <<< "$auto") == 2 ]]
[[ "$auto" == "$("$bin" "${match[@]}" --profile competitive)" ]]
"$bin" "${match[@]}" --openings true | awk '/^pair=/ {
    for (i=1; i<=NF; i++) {
        split($i, f, "=")
        if (f[1] ~ /_town_(Shipping|Points|DoubleCult)$/) promos++
        if (f[1] ~ /_town_[A-Z]/) tiles += f[2]
        if (f[1] ~ /_(first|second)_towns$/) towns += f[2]
    }
} END { if (promos != 24 || tiles != towns) exit 1 }'
base=$("$bin" "${match[@]}" --profile base)
[[ "$base" != *profile=competitive* ]]
[[ "$base" != *shipping_card_drawn=* ]]
"$bin" branch "$root/hot" --source "$root/competitive" --recipe tempered --learning-rate .0025
"$bin" export "$root/hot.play" --source "$root/hot"
unchanged=$("$bin" arena "$root/hot.play" "$root/competitive" --candidate-mode actor --baseline-mode actor --seed 327 --pairs 2 --simulations 2)
grep -F 'profile=competitive' <<< "$unchanged"
grep -F 'score=0.500000' <<< "$unchanged"
explore=(--parent "$root/hot" --recipe tempered --seed 781 --games 4 --updates 1 --learning-rate .0025)
"$bin" reinforce "$root/hot-child" "${explore[@]}" | grep -F 'updates=6 natural_games=4'
"$bin" reproduce "$root/hot-child" "${explore[@]}"
"$bin" branch "$root/barrier" --source "$root/competitive" --recipe barrier --learning-rate .0025
barrier=(--parent "$root/barrier" --recipe barrier --seed 781 --games 4 --updates 1 --learning-rate .0025)
"$bin" reinforce "$root/barrier-child" "${barrier[@]}" | grep -F 'updates=6 natural_games=4'
"$bin" reproduce "$root/barrier-child" "${barrier[@]}"
"$bin" export "$root/barrier.play" --source "$root/barrier"
"$bin" arena "$root/barrier.play" "$root/competitive" --candidate-mode actor --baseline-mode actor --seed 327 --pairs 2 --simulations 2 | grep -F 'score=0.500000'
"$bin" branch "$root/episodic" --source "$root/competitive" --recipe episodic --learning-rate .0025
episode=(--parent "$root/episodic" --recipe episodic --seed 781 --games 4 --updates 1 --learning-rate .0025)
"$bin" reinforce "$root/episode-child" "${episode[@]}" | grep -F 'updates=6 natural_games=4'
"$bin" reproduce "$root/episode-child" "${episode[@]}"
"$bin" export "$root/episodic.play" --source "$root/episodic"
"$bin" arena "$root/episodic.play" "$root/competitive" --candidate-mode actor --baseline-mode actor --seed 327 --pairs 2 --simulations 2 | grep -F 'score=0.500000'
"$bin" branch "$root/margin" --source "$root/competitive" --recipe margin --learning-rate .0025
margin=(--parent "$root/margin" --recipe margin --seed 781 --games 4 --updates 1 --learning-rate .0025)
"$bin" reinforce "$root/margin-child" "${margin[@]}" | grep -F 'updates=6 natural_games=4'
"$bin" reproduce "$root/margin-child" "${margin[@]}"
test "$(head -c 8 "$root/margin-child.tape")" = TMPGT002
"$bin" export "$root/margin.play" --source "$root/margin"
"$bin" arena "$root/margin.play" "$root/competitive" --candidate-mode actor --baseline-mode actor --seed 327 --pairs 2 --simulations 2 | grep -F 'score=0.500000'
"$bin" branch "$root/rate" --source "$root/tuned-paired-child" --recipe paired --learning-rate .000625
reduced=(--parent "$root/rate" --seed 781 --games 4 --updates 1 --learning-rate .000625 --recipe paired)
"$bin" reinforce "$root/rate-child" "${reduced[@]}" | grep -F 'updates=6 natural_games=4'
"$bin" reproduce "$root/rate-child" "${reduced[@]}"
if "$bin" branch "$root/bad-switch" --source "$root/tuned-paired-child" --recipe guided --learning-rate .000625; then
    echo 'non-board fork changed training objective' >&2
    exit 1
fi
if "$bin" reinforce "$root/bad-rate" --parent "$root/tuned-paired-child" --seed 781 --games 4 --updates 1 --learning-rate .000625 --recipe paired; then
    echo 'rate changed without an explicit fork' >&2
    exit 1
fi
if "$bin" branch "$root/bad-fork" --source "$root/board.play" --recipe guided --learning-rate .0025; then
    echo 'play-only checkpoint accepted as a training fork' >&2
    exit 1
fi
if "$bin" reinforce "$root/wrong-recipe" --parent "$root/tuned-guided" --seed 781 --games 4 --updates 1 --learning-rate .0025 --recipe board; then
    echo 'silently changed training objective' >&2
    exit 1
fi
if "$bin" expand-board "$root/invalid" --source "$root/entropy.play"; then
    echo 'expanded a play-only model without optimizer state' >&2
    exit 1
fi
if "$bin" reinforce "$root/mixed" --parent "$root/inventory" "${policy[@]}" --recipe faction; then
    echo 'same-sized inventory and faction checkpoints unexpectedly interchangeable' >&2
    exit 1
fi
"$bin" export "$root/faction-player" --source "$root/faction"
openings=$("$bin" arena "$root/faction-player" "$root/faction" --seed 219 --pairs 2 --simulations 2 --candidate-mode actor --baseline-mode actor --openings true)
# Identical agents replay the same game with their labels swapped.
awk '/^pair=/ {
    for (i=1; i<=NF; i++) { split($i, a, "="); fields[a[1]]=a[2] }
    if (fields["first_faction"] == fields["second_faction"]) exit 1
    for (key in fields) if (key ~ /^candidate_(first|second)_(temples_r2|stronghold_round|stronghold_legal_r2|temple_over_stronghold_r2)$/) {
        other=key; sub(/^candidate/, "baseline", other)
        if (fields[key] != fields[other]) exit 1
        checks++
    }
    delete fields
} END { if (checks != 16) exit 1 }' <<< "$openings"
"$bin" export "$root/player" --source "$root/inventory"
match=(arena "$root/player" "$root/inventory" --seed 218 --pairs 2 --baseline-mode rollout:1)
rollout=$("$bin" "${match[@]}" --candidate-mode rollout:2)
grep -E '^candidate_rollout_steps=[1-9][0-9]* baseline_rollout_steps=0$' <<< "$rollout"
awk '/^pair=/ {
    if (($2 ~ /Loss/ && $3 !~ /Win/) || ($3 ~ /Loss/ && $2 !~ /Win/)) exit 1
    pairs++
} END { if (pairs != 2) exit 1 }' <<< "$rollout"
if "$bin" "${match[@]}" --candidate-mode rollout:0; then
    echo 'zero rollout width unexpectedly accepted' >&2
    exit 1
fi

# Self-vs-self on identical starts and seeds must give complementary outcomes.
report=$("$bin" arena "$root/weights-000002.native" "$root/weights-000002.native" --seed 55 --pairs 2 --simulations 2)
printf '%s\n' "$report"
printf '%s\n' "$report" | grep -F 'pairs=2 natural_games=4'
printf '%s\n' "$report" | awk '/^pair=/ { split($2, a, "="); split($3, b, "="); if (!((a[2]=="Draw" && b[2]=="Draw") || (a[2]=="Win" && b[2]=="Loss") || (a[2]=="Loss" && b[2]=="Win"))) exit 1; pairs++ } END { if (pairs != 2) exit 1 }'

"$bin" arena "$root/weights-000002.native" "$root/weights-000000.native" --seed 56 --pairs 1 --simulations 2 | grep -F 'pairs=1 natural_games=2'
"$bin" arena "$root/weights-000002.native" - --seed 57 --pairs 1 --simulations 2 --candidate-mode zero-value --baseline-mode uniform | grep -E 'candidate_visits=[1-9][0-9]* baseline_visits=0$'
"$bin" arena "$root/weights-000002.native" "$root/weights-000000.native" --seed 58 --pairs 1 --candidate-mode policy --baseline-simulations 1 | grep -E 'candidate_visits=0 baseline_visits=[1-9][0-9]*$'
"$bin" probe "$root" --cycle 2 --position 0 --simulations 2 --nodes 1 --depth 1 | grep -F 'outcome=Unknown'
if "$bin" arena "$root/weights-000002.native" "$root/weights-000000.native" --seed 56 --pairs 1 --simulations 2 --max-plies 1; then
    echo 'truncated game unexpectedly scored' >&2
    exit 1
fi
if "$bin" arena "$root/weights-000002.native" "$root/weights-000000.native" --seed 930000001 --pairs 1 --simulations 2; then
    echo 'reserved confirmation seed unexpectedly accepted' >&2
    exit 1
fi
