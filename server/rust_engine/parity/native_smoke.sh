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
