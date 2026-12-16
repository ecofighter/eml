#!/usr/bin/env bash
# U3の並列の実時間の線 (L4-L7): 1,000,000回の平らなループ (`bench/par_flat.em 1`) をN = 1、2、4、8で、pfib 30をN = 2、4、8で、
# baseとcandを交互にして3巡測る。静かな機械で、U3のコミットのリポジトリの根から流す。
# 使い方: par-wall.sh BASE CAND > par.txt   (判定は par-summary.py par.txt)
set -u
A=docs/plans/2026-12-16-par-latent
X="python3 -I $A/bench.py"
C="base=$1 cand=$2"
echo "LOAD start $(uptime)"
$X par_flat 1 3 7 1 bench/par_flat.em 1 -- $C
$X par_flat 2 3 7 1 bench/par_flat.em 1 -- $C
$X par_flat 4 3 5 1 bench/par_flat.em 1 -- $C
$X par_flat 8 3 5 1 bench/par_flat.em 1 -- $C
$X pfib30 2 3 7 1 bench/pfib.em 30 -- $C
$X pfib30 4 3 5 1 bench/pfib.em 30 -- $C
$X pfib30 8 3 5 1 bench/pfib.em 30 -- $C
echo "LOAD end $(uptime)"
