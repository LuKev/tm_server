#!/usr/bin/env bash
set -euo pipefail
script="${BASH_SOURCE[0]}"
while [[ -L "$script" ]]; do
    dir="$(dirname "$script")"
    script="$(readlink "$script")"
    [[ "$script" == /* ]] || script="$dir/$script"
done
root="${TM_REPO_ROOT:-$(cd "$(dirname "$script")/../.." && pwd)}"
exec "$1" "$root"/client/e2e/fixtures/*_actions.json
