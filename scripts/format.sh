#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../client"
npm run lint:fix
npm run type-check
cd ../server
find core sessions web cmd replay rust_engine -name '*.rs' -exec rustfmt --edition 2021 --config skip_children=true {} +
bazel build //web:server //rust_engine:engine --aspects=@rules_rust//rust:defs.bzl%rust_clippy_aspect --output_groups=clippy_checks
