#!/usr/bin/env bash
# 1回のemlの実行の命令の数 (valgrind cachegrindの`Ir`、すべてのスレッドの和) を、プロセス全体と`--load-only`で数える。
# devShellの中で流す。使い方: ir.sh ラベル 条件 N バイナリ ファイル [引数...]
# 出力: ラベル 条件 N=.. whole=.. load=.. run=..
set -u
label=$1 cond=$2 n=$3 bin=$4; shift 4
count() {
  local d; d=$(mktemp -d)
  systemd-run --user --scope -q -p MemoryMax=8G timeout 900 valgrind --tool=cachegrind --cache-sim=no --branch-sim=no \
    --cachegrind-out-file="$d/out" --log-file="$d/log" "$bin" run --workers "$n" "$@" > /dev/null 2>&1 \
    || echo "FAIL $label $cond $*" >&2
  awk '/I refs:/ { gsub(",", "", $NF); print $NF }' "$d/log"; rm -rf "$d"
}
w=$(count "$@"); l=$(count --load-only "$@")
echo "$label $cond N=$n whole=$w load=$l run=$((w - l))"
