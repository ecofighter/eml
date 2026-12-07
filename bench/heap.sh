#!/usr/bin/env bash
# eml_heapの速いモードの計測用プログラム (crates/eml_heap/examples/rt_bench.rsと、externのrt_extern_bench.rs) と、
# ネイティブの実行系のエントリの計測 (crates/eml_runtime/examples/nrt_bench.rs) をreleaseビルドで走らせ、命令の数
# (valgrindの`Ir`) と、valgrindを通さない3回の実時間の中央値を、プログラムごとにMarkdownの表で出す
# (docs/implementation/benchmarks.md)。測り方はbench/run.shと同じである。
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=bench/measure.sh
source "$root/bench/measure.sh"
bench_require bench/heap.sh
# 実時間の中央値を1つの値に決めるため、奇数にする
runs=3

cargo build --release -p eml_heap -p eml_runtime --example rt_bench --example rt_extern_bench --example nrt_bench \
  --manifest-path "$root/Cargo.toml" >&2
examples="$root/target/release/examples"

# `runs` 個の値の中央値
median() {
  printf '%s\n' "$@" | sort -n | sed -n "$(( (runs + 1) / 2 ))p"
}

# measureが出した行 ("計測 命令の数 実時間の中央値")。比の表はこの行を読む
results=""

# measure <プログラム> <計測>…: 計測ごとに1行の表を出す。命令の数は1回だけ数える (bench/run.shと同じ)
measure() {
  local bin="$1"
  shift
  echo "| 計測 | 命令の数 (Ir) | 実時間 (s) |"
  echo "|---|---:|---:|"
  local case seconds sec_median
  for case in "$@"; do
    seconds=()
    if ! bench_count "$bin" "$case" >/dev/null; then
      echo "bench/heap.sh: ${case}がvalgrindの下で失敗した" >&2
      exit 1
    fi
    for _ in $(seq "$runs"); do
      if ! bench_run "$bin" "$case" >/dev/null; then
        echo "bench/heap.sh: $case が失敗した" >&2
        exit 1
      fi
      seconds+=("$BENCH_SECONDS")
    done
    sec_median="$(median "${seconds[@]}")"
    results+="$case $BENCH_COUNT $sec_median"$'\n'
    echo "| \`$case\` | $BENCH_COUNT | $sec_median |"
  done
}

# ratios <eml の計測> <参照の計測>…: 組ごとに eml / 参照の比を表の1行に出す
ratios() {
  echo "| eml の計測 | 参照の計測 | 命令の数の比 | 実時間の比 |"
  echo "|---|---|---:|---:|"
  local eml ref
  while [[ $# -gt 0 ]]; do
    eml="$1"
    ref="$2"
    shift 2
    awk -v eml="$eml" -v ref="$ref" '
      $1 == eml { ei = $2; es = $3 }
      $1 == ref { ri = $2; rs = $3 }
      END {
        if (ei == "" || ri == "") { print "bench/heap.sh: " eml " か " ref " の計測がない" > "/dev/stderr"; exit 1 }
        # 実時間は 0.01 秒きざみなので、参照が 0 秒なら比を出さない
        time = (rs + 0 > 0) ? sprintf("%.2f", es / rs) : "-"
        printf "| `%s` | `%s` | %.2f | %s |\n", eml, ref, ei / ri, time
      }' <<<"$results"
  done
}

bench_environment
echo
measure "$examples/rt_bench" \
  empty list box-list dup free map map-reuse append perform perform-deep handle yield mask poll
echo
echo "extern の計測 (rt_extern_bench)"
echo
measure "$examples/rt_extern_bench" \
  string-eq string-eq-early compare concat-copy show-int show-int-long show-string show-string-dense \
  println-block println-line read-all read-all-unsized \
  find-byte-1mib find-byte-1mib-position find-bytes-1mib find-bytes-1mib-windows \
  find-byte find-byte-swar find-sub find-sub-contains slice-short slice-short-box \
  read-all-bytes read-all-bytes-std read-line-bytes-64mib read-line-bytes-64mib-std \
  stdout-write-line-10m
echo
echo "ネイティブの実行系のエントリ (nrt_bench)"
echo
measure "$examples/nrt_bench" enter entry-plain entry-shim
echo
echo "eml / 参照の比 (1 MiB の2組は目標が2倍、続く4組は予算の行、最後の組は記録だけの行。docs/implementation/benchmarks.md)"
echo
ratios \
  find-byte-1mib find-byte-1mib-position \
  find-bytes-1mib find-bytes-1mib-windows \
  find-byte find-byte-swar \
  find-sub find-sub-contains \
  slice-short slice-short-box \
  read-all-bytes read-all-bytes-std \
  read-line-bytes-64mib read-line-bytes-64mib-std
