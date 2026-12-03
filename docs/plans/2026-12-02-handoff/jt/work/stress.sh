#!/usr/bin/env bash
# usage: stress.sh <binary> <runs> <exact test name>...
bin=$1; runs=$2; shift 2
fail=0
for i in $(seq 1 "$runs"); do
  for t in "$@"; do
    if ! timeout 60 "$bin" --exact "$t" -q --test-threads 1 >/dev/null 2>&1; then
      fail=$((fail+1)); echo "fail run $i: $t"
    fi
  done
done
echo "runs=$runs tests=$# failures=$fail"
