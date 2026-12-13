#!/usr/bin/env bash
# Run part of csv2jsonl in instructions (cachegrind, fast mode).
# Usage (inside the dev shell, for valgrind): ir.sh EML SCRIPT INPUT COLUMNS LABEL [RUNS]
#   EML      the eml binary          SCRIPT   tests/ui/run/scripts/csv2jsonl/main.em
#   INPUT    gen.py csv 1000 output  COLUMNS  e.g. name,note
# Prints one line per run: LABEL full=.. load=.. run=..; the decision uses the median of the run values.
set -euo pipefail
eml=$1; script=$2; input=$3; columns=$4; label=$5; runs=${6:-3}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
ir() { # args: extra eml-run flags
  systemd-run --user --scope -q -p MemoryMax=8G timeout 120 \
    valgrind --tool=cachegrind --cache-sim=no --branch-sim=no \
    --cachegrind-out-file="$work/out" --log-file="$work/log" \
    "$eml" run "$@" "$script" --columns "$columns" "$input" "$work/out.jsonl" </dev/null
  grep -o "I *refs: *[0-9,]*" "$work/log" | tr -dc 0-9
}
for _ in $(seq "$runs"); do
  full=$(ir); load=$(ir --load-only)
  echo "$label full=$full load=$load run=$((full - load))"
done
