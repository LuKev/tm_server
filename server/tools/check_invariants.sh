#!/usr/bin/env bash
# The browser and edge packages are siblings of the Bazel workspace.
set -euo pipefail
export LC_ALL=C
cd "${TM_REPO_ROOT:-${BUILD_WORKSPACE_DIRECTORY:?Run through Bazel}/..}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Include new sources before staging and omit pending deletions.
git ls-files -co --exclude-standard -z >"$tmp/paths"
while IFS= read -r -d '' path; do
    [[ -f "$path" ]] || continue
    case "$path" in
        *.rs|*.sh|*.js|*.mjs|*.ts|*.mts|*.tsx|*.tla|*.css|*.html|*.go|*.py|*.jsx|*.cjs|*.bzl)
            printf '%s\n' "$path" ;;
    esac
done <"$tmp/paths" | sort >"$tmp/current"

# One row per directory and contract. A duplicate owner fails the diff.
awk -F '|' '/^\| `/ {
    gsub(/[` ]/, "", $2)
    split($4, files, " ")
    for (i in files) print $2 "/" files[i]
}' docs/invariants/sources.md | sort >"$tmp/registered"
diff -u "$tmp/registered" "$tmp/current"
echo "Registered $(wc -l <"$tmp/current" | tr -d ' ') source files."
