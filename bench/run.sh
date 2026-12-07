#!/usr/bin/env bash
# 基準のプログラムをreleaseビルドの`eml run`で、プロセス全体と`--load-only` (ロードだけ) の両方を走らせ、命令の数
# (valgrindの`Ir`) と、実行の分 (全体の命令の数からそのプログラムのロードの命令の数を引いた値) と、valgrindを通さない
# 3回の実時間の中央値と、`--stats`の仕事の数をMarkdownの表で出す (docs/implementation/benchmarks.mdの「命令の数の測り方」)。
# 表は標準出力の1行目から始まり、環境の行は表の後に出す。
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=bench/measure.sh
source "$root/bench/measure.sh"
bench_require bench/run.sh
# 実時間の中央値を1つの値に決めるため、奇数にする
runs=3
# 1回の実行の上限 (秒)。止まらないプログラムで表が出ないままになるのを防ぐ
limit=60

cargo build --release -p eml_cli --manifest-path "$root/Cargo.toml" >&2
eml="$root/target/release/eml"
# workerの数を1に固める。`eml run`の既定はCPUの数で、valgrindはプロセスのすべてのスレッドの命令を足すので、
# 固めないと`par_tree`の値が機械のCPUの数とスレッドの順で変わるためである
export EML_WORKERS=1
# 呼び手の`EML_GUI`が測る実行を変えないように外す
unset EML_GUI

# `runs` 個の値の中央値
median() {
  printf '%s\n' "$@" | sort -n | sed -n "$(( (runs + 1) / 2 ))p"
}

# `$1`が空白で区切った`eml run`の引数 (空か`--load-only`。語に分けるため引用符なしで展開する)、`$2`がファイルのとき、
# 命令の数と実時間の中央値を空白で区切って出す。命令の数は同じ木でほとんど揺れないので、1回だけ数える
# (docs/implementation/benchmarks.mdの「命令の数の測り方」)
measure() {
  local mode="$1" file="$2"
  local name
  local seconds=()
  name="$(basename "$file" .em)"
  # 実行時エラーで失敗したら止める。値の欠けた表を記録しないためである
  # shellcheck disable=SC2086
  if ! bench_count --limit "$limit" "$eml" run $mode "$file" >/dev/null; then
    echo "bench/run.sh: $name ($mode) がvalgrindの下で失敗した" >&2
    exit 1
  fi
  for _ in $(seq "$runs"); do
    # shellcheck disable=SC2086
    if ! bench_run --limit "$limit" "$eml" run $mode "$file" >/dev/null; then
      echo "bench/run.sh: $name ($mode) が失敗した" >&2
      exit 1
    fi
    seconds+=("$BENCH_SECONDS")
  done
  echo "$BENCH_COUNT $(median "${seconds[@]}")"
}

# `--stats` の仕事の数のうち、名前 `$2` の値 (`$1` は stats の行)
stat() {
  tr ' ' '\n' <<<"$1" | sed -n "s/^$2=//p"
}

# プログラム`$1`の`--stats`の`stats:`の行。runが失敗するか行がなければ失敗する
limited_stats() {
  timeout "$limit" "$eml" run --stats "$1" 2>&1 >/dev/null | grep '^stats:'
}

echo "| プログラム | 命令の数 (Ir) | ロード (Ir) | 実行の分 | 実時間 (s) | dup | decref | alloc | reuse |"
echo "|---|---:|---:|---:|---:|---:|---:|---:|---:|"
for file in "$root"/bench/*.em; do
  name="$(basename "$file" .em)"
  # 代入の形で受けるのは、`measure`が止まったときに`set -e`でこのスクリプトも止めるためである。here-stringの中の
  # コマンド置換では、`measure`の`exit`はサブシェルだけを終え、`read`は空の行を読んで0を返す。そうなると空の数の行が出て、
  # bench/run-gate.shはその行を判定できない
  result="$(measure "" "$file")"
  read -r count elapsed <<<"$result"
  result="$(measure --load-only "$file")"
  read -r load _ <<<"$result"
  part=$(( count - load ))
  # 0 以下の実行の分は、段の前後で比べられる値でない。表に残さずに止める
  if (( part <= 0 )); then
    echo "bench/run.sh: $name の実行の分 (命令の数 $count - ロードの命令の数 $load) が $part で、0 以下になった。" >&2
    echo "bench/run.sh: $name の実行がロードの揺れより小さい。$name を個別に測って調べる" >&2
    exit 1
  fi
  if ! stats="$(limited_stats "$file")"; then
    echo "bench/run.sh: $name の --stats が失敗した" >&2
    exit 1
  fi
  echo "| \`$name\` | $count | $load | $part | $elapsed | $(stat "$stats" rc_increments) | $(stat "$stats" rc_decrements) | $(stat "$stats" allocations) | $(stat "$stats" reuses) |"
done
echo
bench_environment
