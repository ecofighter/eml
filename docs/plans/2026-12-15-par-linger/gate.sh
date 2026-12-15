#!/usr/bin/env bash
# 段par-lingerの計測のゲート。使い方: gate.sh REPO BASE BASE2 CAND CAND0 > raw.txt の後に summary.py raw.txt
# REPOは段の作業ツリー (bench/を読む)。BASE、BASE2、CAND、CAND0はreleaseの`eml`である。
set -u
repo=$1 base=$2 base2=$3 cand=$4 cand0=$5
here=$(cd "$(dirname "$0")" && pwd)
P=$here/programs
B=$repo/bench
X="python3 -I $here/bench.py"
# 機械が静かなことを記録する (始めの1分の負荷の平均が1未満でなければ、測り直す)
echo "LOAD start $(uptime)"
# G1: 線 (m5_flatの実行の分)
$X M5 1 1 7 1 "$P/m5_flat.em" -- base="$base" cand="$cand"
$X M5 2 3 7 1 "$P/m5_flat.em" -- base="$base" cand="$cand" cand0="$cand0"
$X M5 4 3 3 1 "$P/m5_flat.em" -- base="$base" cand="$cand" cand0="$cand0"
$X M5 8 3 3 1 "$P/m5_flat.em" -- base="$base" cand="$cand" cand0="$cand0"
# G2: N = 8で遅くならない (実時間とCPU時間)
C="base=$base base2=$base2 cand=$cand cand0=$cand0"
$X G2:fib38 8 3 7 0 "$P/fib38.em" -- $C
$X G2:pfib30 8 3 7 0 "$B/pfib.em" 30 -- $C
$X G2:pfib_cos 8 3 7 0 "$P/pfib_cos.em" -- $C
$X G2:m3_coarse40 8 3 7 0 "$P/m3_coarse40.em" -- $C
$X G2:m4_unbalanced 8 3 7 0 "$P/m4_unbalanced.em" -- $C
$X G2:par_map 8 3 7 0 "$B/par_map.em" -- $C
$X G2:par_reduce 8 3 7 0 "$B/par_reduce.em" -- $C
$X G2:par_tree 8 3 7 0 "$B/par_tree.em" -- $C
# G3: 健康の行 (報告だけ)
H="base=$base cand=$cand"
$X G3:naps 8 1 5 0 "$P/naps.em" -- $H
$X G3:chan_pingpong 8 1 5 0 "$B/async/chan_pingpong.em" -- $H
$X G3:cnap8 8 1 5 0 "$P/cnap8.em" -- $H
$X G3:scan8 8 1 5 0 "$P/scan8.em" -- $H
$X G3:sparse 4 3 5 0 "$P/sparse.em" -- $H
$X G3:sparse 8 3 5 0 "$P/sparse.em" -- $H
echo "LOAD end $(uptime)"
echo DONE
