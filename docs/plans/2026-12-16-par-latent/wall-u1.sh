#!/usr/bin/env bash
# U1の実時間の線: 呼び出しだけの5つのプログラムと、確保の多い4つのプログラムを、N = 1、CPU 0-7で、base、bas2 (base
# のバイトの写し。床を示す)、candを交互にして5巡5回ずつ測る。静かな機械で、リポジトリの根から流す。
# 使い方: wall-u1.sh BASE BAS2 CAND > wall.txt   (判定は wall-summary.py wall.txt)
set -u
A=docs/plans/2026-12-16-par-latent
X="python3 -I $A/bench.py"
C="base=$1 bas2=$2 cand=$3"
export TASKSET=0-7
echo "LOAD start $(uptime)"
for p in fib38 tak ack evenodd fib3; do $X "$p" 1 5 5 1 "$A/programs/$p.em" -- $C; done
for p in rbtree_long std_map_long list_long orders_long; do $X "$p" 1 5 5 1 "$A/programs/$p.em" -- $C; done
echo "LOAD end $(uptime)"
