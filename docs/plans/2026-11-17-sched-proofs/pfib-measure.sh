#!/usr/bin/env bash
# usage: pf.sh <eml binary (absolute)> <workers> <runs> [extra flag]
bin=$1; n=$2; runs=$3; extra=$4
cd "$(git rev-parse --show-toplevel)"
ts=()
for i in $(seq $runs); do
  s=${EPOCHREALTIME/./}
  timeout 20 taskset -c 0-7 $bin run --workers $n $extra bench/pfib.em 30 >/dev/null 2>&1
  e=${EPOCHREALTIME/./}
  ts+=($((e - s)))
done
sorted=($(printf '%s\n' "${ts[@]}" | sort -n))
echo "min ${sorted[0]} us  median ${sorted[$((runs/2))]} us  max ${sorted[$((runs-1))]} us"
