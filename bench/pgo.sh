#!/usr/bin/env bash
# Build the CLI twice. Only the second build ever goes in the release directory.
set -euo pipefail
cd "$(dirname "$0")/.."

host=$(rustc --print host-tuple)
target=${1:-$host}
profdata="$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-profdata"
if [[ ! -x $profdata ]]; then
  echo 'Install llvm-profdata: rustup component add llvm-tools' >&2
  exit 1
fi

# Zig rejects -u __llvm_profile_runtime, so only use it for the final musl link.
builder=build
if [[ $target == x86_64-unknown-linux-musl && $host == x86_64-unknown-linux-gnu ]]; then
  builder=zigbuild
elif [[ $target != "$host" ]]; then
  echo "Cannot train $target on $host" >&2
  exit 1
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/tidy-pgo.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
work=$(cd "$work" && pwd -P)
args=(--locked --release --target "$target" -p tidy --features cli)
CARGO_ENCODED_RUSTFLAGS="-Cprofile-generate" cargo build "${args[@]}" --target-dir "$work/build"
trainer="$work/build/$target/release/tidy"

# Train on a throwaway copy of tracked files.
mkdir "$work/inputs"
git archive HEAD -- bench docs tests/oracle editors crates/tidy_napi www \
  crates/tidy/tests .github/workflows package.json readme.md | tar -xf - -C "$work/inputs"
(
  cd "$work/inputs"
  export LLVM_PROFILE_FILE="$work/tidy-%m.profraw"
  flags=(--threads 1 --no-config --no-gitignore)
  # A clean check exits 0 and a dirty one exits 1. Fail the build on any error.
  check() { "$trainer" check "${flags[@]}" "$@" >/dev/null || test "$?" = 1; }
  "$trainer" up "${flags[@]}" . .github/workflows >/dev/null
  check . .github/workflows
  check --tailwind crates/tidy/tests/fixtures/tailwind
  # A single query is lost among the JS and Markdown. Train on a schema-sized document too.
  for _ in {1..32}; do cat bench/pgo/releases.graphql; done >schema.graphql
  check schema.graphql
)
"$profdata" merge -o "$work/tidy.profdata" "$work"/*.profraw
CARGO_ENCODED_RUSTFLAGS="-Cprofile-use=$work/tidy.profdata" cargo "$builder" "${args[@]}"
