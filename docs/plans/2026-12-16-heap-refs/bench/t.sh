#!/usr/bin/env bash
# 使い方: t.sh FILE [MODE] -- 5回の実時間 (秒) の中央値
E=/tmp/claude-1000/-home-arakaki-Projects-eml/904bcbc4-e46b-4561-9559-8192c66ebd2a/scratchpad/patterns/wt-s3/target/release/eml
f=$1; mode=$2
ts=()
for i in 1 2 3 4 5; do
  s=$(date +%s.%N)
  EML_WORKERS=1 timeout 20 $E run $mode $f >/dev/null || { echo FAIL; exit 1; }
  e=$(date +%s.%N)
  ts+=($(python3 -c "print(round($e-$s,4))"))
done
printf '%s\n' "${ts[@]}" | sort -n | sed -n 3p
