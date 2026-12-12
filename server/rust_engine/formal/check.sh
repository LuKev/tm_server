#!/usr/bin/env bash
set -euo pipefail
runfile() {
    case "$1" in
        /*) printf '%s\n' "$1" ;;
        external/*) printf '%s/%s\n' "$TEST_SRCDIR" "${1#external/}" ;;
        *) printf '%s/%s\n' "$PWD" "$1" ;;
    esac
}
if (( $# )); then
    checker=("$(runfile "$1")" -XX:+UseParallelGC -cp "$(runfile "$2")" tlc2.TLC)
else
    case "$(uname -m)" in
        arm64|aarch64) cpu=arm64 ;;
        x86_64) cpu=x64 ;;
        *) exit 2 ;;
    esac
    os=$(uname -s | tr '[:upper:]' '[:lower:]')
    checker=("$TEST_SRCDIR/everystate/native/$os-$cpu/everystate")
    "${checker[@]}" --version
fi
dir="$PWD/rust_engine/formal"
cd "$TEST_TMPDIR"
for model in "$dir"/*.tla; do
    test -f "${model%.tla}.cfg" || { echo "Missing config for $model"; exit 1; }
done
for config in "$dir"/*.cfg; do
    name=$(basename "$config" .cfg)
    model="$dir/${name%.bad}.tla"
    echo "Checking $name"
    test -f "$model"
    if [[ "$name" == *.bad ]]; then
        case "$name" in
            Construction.bad) expected=ReactionBeforeReward ;;
            Delivery.bad) expected=AtMostOnce ;;
            Viewer.bad) expected=SnapshotOwner ;;
            *) echo "Missing expected violation for $name"; exit 1 ;;
        esac
        if "${checker[@]}" -workers 1 -config "$config" "$model" >bad.log 2>&1 ||
            ! grep -Fq "Invariant $expected is violated" bad.log; then
            cat bad.log
            exit 1
        fi
        cat bad.log
    else
        "${checker[@]}" -workers 1 -config "$config" "$model"
    fi
done
