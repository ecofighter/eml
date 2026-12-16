#!/usr/bin/env bash
# N = 1の命令の数を、bench/のどの行と、fib 38、大きさ30のpfib (`pfib30`)、1,000,000回の平らなループ (`par_flat1m`)、
# 大きさ30のpfib_cos (`pfib_cos30`) について、条件ごとに数える。リポジトリの根で、devShellの中で流す。行の一覧はいまの作業ツリーのbench/から取る。
# 使い方: ir-rows.sh 条件=バイナリ [条件=バイナリ ...] > raw.txt
set -u
A=docs/plans/2026-12-16-par-latent
rows=()
for f in bench/*.em; do rows+=("$(basename "$f" .em)|$f"); done
rows+=("fib38|$A/programs/fib38.em" "pfib30|bench/pfib.em 30" "par_flat1m|$A/par_flat.em 1" "pfib_cos30|$A/pfib_cos.em 30")
for r in "${rows[@]}"; do
  for c in "$@"; do echo "${r%%|*} ${c%%=*} ${c#*=} ${r#*|}"; done
done | xargs -P "${JOBS:-8}" -L 1 bash -c 'l=$0 c=$1 b=$2; shift 2; '"$A"'/ir.sh "$l" "$c" 1 "$b" "$@"'
