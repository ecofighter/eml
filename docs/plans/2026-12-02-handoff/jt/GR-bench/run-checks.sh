#!/usr/bin/env bash
# The scratch checks of the comparison and the option handling (no measuring)
W=/home/arakaki/Projects/eml/.git/nc-keep/jt/GR-bench
run() { echo "\$ $*"; "$@"; echo "exit=$?"; echo; }
echo "=== native-gate.sh compare ==="
run bash $W/native-compare.sh $W/native-over 1 "" ""
run bash $W/native-compare.sh $W/native-over 1 "" "fib=300000"
run bash $W/native-compare.sh $W/native-over 1 "" "fib=350000 loop=1000"
run bash $W/native-compare.sh $W/native-over 1 "" "fib=400000"
run bash $W/native-compare.sh $W/native-over 1 "" "fib=396611"
run bash $W/native-compare.sh $W/native-over 1 "" "fibb=1"
run bash $W/native-compare.sh $W/native-over 1 "fib" "fib=300000"
echo "=== rt-gate.sh compare ==="
run bash $W/rt-compare.sh $W/rt-over 1 "" 0.1 ""
run bash $W/rt-compare.sh $W/rt-over 1 "" 0.1 "concat-copy=18000123"
run bash $W/rt-compare.sh $W/rt-over 1 "" 0.1 "concat-copy=18000000"
run bash $W/rt-compare.sh $W/rt-over 1 "" 0.1 "concat-copy=30000000"
run bash $W/rt-compare.sh $W/rt-over 1 "" 0.1 "concat-cop=1"
run bash $W/rt-compare.sh $W/rt-over 1 "concat-copy list" 2.0 ""
run bash $W/rt-compare.sh $W/rt-over 1 "concat-copy" 2.0 "concat-copy=18000123"
