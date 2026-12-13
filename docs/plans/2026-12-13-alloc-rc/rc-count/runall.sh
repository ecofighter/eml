#!/usr/bin/env bash
# Run the four RC-list runs with the probe of rc-probe.diff, in checked mode (stats) and fast mode.
# Usage: runall.sh TREE LOG CSV OUT
#   TREE  a worktree with rc-probe.diff applied and the profiling build made
#         (cargo build --release --config .cargo/prof.toml --target-dir target/prof -p eml_cli)
#   LOG   gen.py log 1000 output (bench/scripts/access-1000k.log once AR-1 is in)
#   CSV   gen.py csv 1000 output
#   OUT   directory for <name>.<mode>.{load,probe,err}
set -euo pipefail
tree=$1; log=$2; csv=$3; out=$4
mkdir -p "$out"
eml=$tree/target/prof/release/eml
cd "$tree"
run() { # name mode input args...
  local name=$1 mode=$2 input=$3; shift 3
  local flag=(); [ "$mode" = stats ] && flag=(--stats)
  EML_DUMP_LOAD=$out/$name.$mode.load EML_PROBE_OUT=$out/$name.$mode.probe \
    systemd-run --user --scope -q -p MemoryMax=8G timeout 60 "$eml" run "${flag[@]}" "$@" \
    < "$input" > /dev/null 2> "$out/$name.$mode.err" || true
  echo "$name $mode: $(grep -o 'rc_increments=[0-9]*' "$out/$name.$mode.err" || echo fast)"
}
for mode in stats fast; do
  run logstat "$mode" "$log" tests/ui/run/scripts/logstat/main.em -n 3
  run whole "$mode" "$log" tests/ui/run/scripts/logstat/main.em --whole -n 3
  run grep "$mode" "$log" tests/ui/run/scripts/grep/main.em -n エラー
  run csv "$mode" /dev/null tests/ui/run/scripts/csv2jsonl/main.em --columns name,note "$csv" "$out/csv.jsonl"
done
