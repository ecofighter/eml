#!/bin/bash
# The SC-4 check of the diag-render plan (section 5 of the plan: legs A, D, F, S, B).
#
#   sc4.sh --selftest REV     parse the old (ariadne) format of the snapshots at REV; no build
#   sc4.sh BASE TREE WORK     BASE is a commit; TREE is a commit or INDEX (the staged index, via git write-tree);
#                             WORK is an empty or absent scratch directory outside the repository's tracked files
#
# Run inside the dev shell (cargo, python3). WORK holds two source exports and one shared CARGO_TARGET_DIR, so put it
# on a disk with room for a full test build (for example "$PWD/target/sc4").
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
app=$(dirname "$here")
repo=$(git -C "$here" rev-parse --show-toplevel)

export_tree() { # REV DIR [PATHS...]
  local rev=$1 dir=$2
  shift 2
  mkdir -p "$dir"
  git -C "$repo" archive "$rev" "$@" | tar -x -C "$dir"
}

if [ "${1:-}" = "--selftest" ]; then
  [ $# -eq 2 ] || { echo "usage: sc4.sh --selftest REV" >&2; exit 2; }
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  export_tree "$2" "$tmp" crates/eml_cli/tests/snapshots crates/eml_syntax/tests
  exec python3 -I "$here/sc4.py" selftest "$tmp"
fi

[ $# -eq 3 ] || { echo "usage: sc4.sh BASE TREE WORK | sc4.sh --selftest REV" >&2; exit 2; }
base=$(git -C "$repo" rev-parse --verify "$1^{commit}")
if [ "$2" = INDEX ]; then
  tree=$(git -C "$repo" write-tree)
else
  tree=$(git -C "$repo" rev-parse --verify "$2^{commit}")
fi
work=$3
mkdir -p "$work"
work=$(cd "$work" && pwd)
rm -rf "$work/base" "$work/tree" "$work"/*.samples "$work"/*.log "$work"/fuzz.*

for side in base tree; do
  if [ "$side" = base ]; then rev=$base; else rev=$tree; fi
  export_tree "$rev" "$work/$side/tree"
  cp "$here/facts.rs" "$work/$side/tree/crates/eml_cli/tests/sc4_facts.rs"
  printf '\nmod sc4_facts;\n' >>"$work/$side/tree/crates/eml_cli/tests/main.rs"
  if ! SC4_OUT="$work/$side.samples" CARGO_TARGET_DIR="$work/target" \
    cargo test --manifest-path "$work/$side/tree/Cargo.toml" -p eml_cli --test integration -q \
    -- --ignored --exact sc4_facts::dump >"$work/$side.log" 2>&1; then
    cat "$work/$side.log" >&2
    echo "sc4: the facts dump of $side failed" >&2
    exit 1
  fi
done

# Leg F: random samples, rendered by the Rust renderer of TREE against the prototype's expectations.
python3 -I "$app/proto/fuzz.py" --width "$work/tree/tree/crates/eml_diagnostics/width.txt" 1 10000 >"$work/fuzz.txt"
cp "$work/fuzz.txt" "$work/tree/tree/tests/diag/samples.txt"
if CARGO_TARGET_DIR="$work/target" cargo test --manifest-path "$work/tree/tree/Cargo.toml" -p eml_diagnostics \
  --test integration -q -- --exact samples::every_sample_renders_to_its_expected_text >"$work/fuzz.log" 2>&1; then
  echo ok >"$work/fuzz.status"
else
  echo failed >"$work/fuzz.status"
fi

exec python3 -I "$here/sc4.py" check "$work"
