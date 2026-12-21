#!/usr/bin/env bash
set -euo pipefail

native="$PWD/$1"
transfer="$PWD/$2"
root="$TEST_TMPDIR/transfer"
checkpoint_sha() { tail -c 32 "$1" | od -An -v -tx1 | tr -d '[:space:]'; }
"$native" init "$root" --seed 37 --channels 8 --blocks 0 --games 1 --simulations 2 --updates 1 --batch 1
parent="$root/weights-000000.native"
id=$(checkpoint_sha "$parent")
mkdir "$root/fit"

a=$("$transfer" replay "$parent" "$id" 220 2 2 "$root/a.native")
b=$("$transfer" replay "$parent" "$id" 221 2 2 "$root/b.native")
[[ "$a" == "$("$transfer" replay "$parent" "$id" 220 2 2 "$root/a.native")" ]]
if "$transfer" replay "$parent" "$id" 222 2 2 "$root/a.native"; then
    echo 'wrong saved replay seed was accepted' >&2
    exit 1
fi
sha() { sed -n 's/.*"sha256":"\([0-9a-f]*\)".*/\1/p' <<<"$1"; }
a_id=$(sha "$a")
b_id=$(sha "$b")
score=$("$transfer" score "$parent" "$id" 220 2 2 "$root/a.native" "$a_id" "$parent")
grep -q "\"model\":\"$id\",\"teacher\":\"$id\",\"replay\":\"$a_id\",\"metrics\":" <<<"$score"
if "$transfer" score "$parent" "$id" 220 2 2 "$root/a.native" "$b_id" "$parent"; then
    echo 'wrong score replay digest accepted' >&2
    exit 1
fi
args=(fit "$parent" "$id" 317 318 1 2 2 0.0001,0.003 "$root/fit" 220 "$(sha "$a")" "$root/a.native" 221 "$(sha "$b")" "$root/b.native")
fit=$("$transfer" "${args[@]}")
[[ "$fit" == "$("$transfer" "${args[@]}")" ]]
grep -q '"training_games":\[[0-3], [0-3], [0-3]\],"validation_games":\[[0-3]\]' <<<"$fit"
grep -Eq '"learning_rate":0\.0001,"updates":([1-9][0-9]*).*"learning_rate":0\.003,"updates":\1,' <<<"$fit"
weight_id=$(checkpoint_sha "$root/fit/lr-0.003.native")
[[ "$weight_id" != "$(checkpoint_sha "$root/fit/lr-0.0001.native")" ]]
arena=$("$native" arena "$root/fit/lr-0.003.native" "$parent" --seed 38 --pairs 1 --simulations 2)
grep -q "candidate=$weight_id baseline=$id .*natural_games=2" <<<"$arena"
if "$transfer" fit "$parent" "$id" 317 318 1 2 2 0.003 "$root/fit" 220 "$(sha "$a")" "$root/a.native" 220 "$(sha "$a")" "$root/a.native"; then
    echo 'duplicated replay shard was accepted' >&2
    exit 1
fi
for rates in '0.003,3e-3' NaN 0 -0.01; do
    if "$transfer" fit "$parent" "$id" 317 318 1 2 2 "$rates" "$root/fit" "${args[@]:10}"; then
        echo "invalid learning rate list accepted: $rates" >&2
        exit 1
    fi
done
if "$transfer" fit "$parent" "$id" 317 319 1 2 2 0.003 "$root/fit" "${args[@]:10}"; then
    echo 'wrong saved minibatch seed was accepted' >&2
    exit 1
fi
