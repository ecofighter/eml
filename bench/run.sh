#!/usr/bin/env bash
# 基準のプログラムをreleaseビルドの`eml run` (VMの速いモード) で走らせ、命令の数 (valgrindの`Ir`) と、valgrindを
# 通さない3回の実時間の中央値と、実行の分 (命令の数から`empty`の命令の数を引いた値) をMarkdownの表で出す
# (docs/implementation/benchmarks.mdの「命令の数の測り方」)。
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=bench/measure.sh
source "$root/bench/measure.sh"
bench_require bench/run.sh
# 実時間の中央値を1つの値に決めるため、奇数にする
runs=3

cargo build --release -p eml_cli --manifest-path "$root/Cargo.toml" >&2
eml="$root/target/release/eml"
# workerの数を1に固める。`eml run`の既定はCPUの数で、valgrindはプロセスのすべてのスレッドの命令を足すので、
# 固めないと`par_tree`の値が機械のCPUの数とスレッドの順で変わるためである
export EML_WORKERS=1

# `runs` 個の値の中央値
median() {
  printf '%s\n' "$@" | sort -n | sed -n "$(( (runs + 1) / 2 ))p"
}

# プログラム`$1`の命令の数と実時間の中央値を空白で区切って出す。命令の数は同じ木でほとんど揺れないので、1回だけ数える
# (docs/implementation/benchmarks.mdの「命令の数の測り方」)
measure() {
  local file="$1"
  local name
  local seconds=()
  name="$(basename "$file" .em)"
  # 実行時エラーで失敗したら止める。値の欠けた表を記録しないためである
  if ! bench_count "$eml" run "$file" >/dev/null; then
    echo "bench/run.sh: ${name}がvalgrindの下で失敗した" >&2
    exit 1
  fi
  for _ in $(seq "$runs"); do
    if ! bench_run "$eml" run "$file" >/dev/null; then
      echo "bench/run.sh: $name が失敗した" >&2
      exit 1
    fi
    seconds+=("$BENCH_SECONDS")
  done
  echo "$BENCH_COUNT $(median "${seconds[@]}")"
}

bench_environment
echo
echo "| プログラム | 命令の数 (Ir) | 実行の分 | 実時間 (s) |"
echo "|---|---:|---:|---:|"
# 実行の分は `empty` (フロントエンド、コード生成、起動の費用) を引いた値なので、`empty` を先に測る。
# 代入の形で受けるのは、`measure` が止まったときに `set -e` でこのスクリプトも止めるためである
result="$(measure "$root/bench/empty.em")"
read -r base base_seconds <<<"$result"
echo "| \`empty\` | $base | | $base_seconds |"
for file in "$root"/bench/*.em; do
  name="$(basename "$file" .em)"
  [[ "$name" == empty ]] && continue
  result="$(measure "$file")"
  read -r count elapsed <<<"$result"
  part=$(( count - base ))
  # 0 以下の実行の分は、段の前後で比べられる値でない。表に残さずに止める
  if (( part <= 0 )); then
    echo "bench/run.sh: $name の実行の分 ($name の命令の数 $count - empty の命令の数 $base) が $part で、0 以下になった。" >&2
    echo "bench/run.sh: $name の実行が empty の揺れより小さいか、empty の費用が増えている。empty と $name を個別に測って調べる" >&2
    exit 1
  fi
  echo "| \`$name\` | $count | $part | $elapsed |"
done
