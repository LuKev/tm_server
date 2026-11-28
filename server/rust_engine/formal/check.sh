#!/usr/bin/env bash
set -euo pipefail
runfile() {
    case "$1" in
        /*) printf '%s\n' "$1" ;;
        external/*) printf '%s/%s\n' "$TEST_SRCDIR" "${1#external/}" ;;
        *) printf '%s/%s\n' "$PWD" "$1" ;;
    esac
}
java_bin=$(runfile "$1")
jar=$(runfile "$2")
shift 2
while (( $# > 0 )); do
    model=$(runfile "$1")
    config=$(runfile "$2")
    shift 2
    if [[ "$config" == *.bad.cfg ]]; then
        log="$TEST_TMPDIR/expected-counterexample.log"
        if ( cd "$TEST_TMPDIR" && "$java_bin" -XX:+UseParallelGC -cp "$jar" tlc2.TLC -workers 1 -config "$config" "$model" ) >"$log" 2>&1; then
            echo "Mutation unexpectedly passed: $config" >&2
            exit 1
        fi
        if ! grep -q 'Invariant ReactionBeforeReward is violated' "$log"; then
            cat "$log" >&2
            exit 1
        fi
        echo "Expected counterexample: ReactionBeforeReward"
    else
        ( cd "$TEST_TMPDIR" && "$java_bin" -XX:+UseParallelGC -cp "$jar" tlc2.TLC -workers 1 -config "$config" "$model" )
    fi
done
