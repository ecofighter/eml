#!/usr/bin/env bash
# 基準のプログラムをreleaseビルドの`eml run` (VM) と`eml run --native`で、プロセス全体と`--load-only` (ロードだけ) の
# 両方を走らせ、命令の数 (valgrindの`Ir`) と、valgrindを通さない3回の実時間の中央値、native / VMの比 (実行の分どうし) を
# Markdownの表で出す (docs/implementation/benchmarks.mdの「ネイティブの数値」)。命令の数はbench/run.shと同じく1回だけ数える。
# ネイティブが断るプログラムは`rejected`、VMと標準出力が違うプログラムは`differs`と出す。
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=bench/measure.sh
source "$root/bench/measure.sh"
bench_require bench/native.sh
runs=3
# 1回の実行の上限 (秒)。止まらないプログラムで表が出ないままになるのを防ぐ
limit=60

cargo build --release -p eml_cli --manifest-path "$root/Cargo.toml" >&2
eml="$root/target/release/eml"
# valgrindはプロセスのすべてのスレッドの命令を足す。ネイティブはworkerが1つなので、VMも1つに揃える
export EML_WORKERS=1
# `--native` は EML_GUI が設定されていると断るので、両方の実行から外す
unset EML_GUI

limited() {
  if command -v timeout >/dev/null 2>&1; then
    timeout "$limit" "$@"
  else
    "$@"
  fi
}

median() {
  printf '%s\n' "$@" | sort -n | sed -n "$(( (runs + 1) / 2 ))p"
}

# `$1`が空白で区切った`eml run`の引数 (空、`--native`、`--load-only`、`--native --load-only`。語に分けるため引用符なしで展開する)、`$2`がファイルのとき、命令の数と実時間の中央値を空白で区切って出す
measure() {
  local mode="$1" file="$2"
  local name
  local seconds=()
  name="$(basename "$file" .em)"
  # shellcheck disable=SC2086
  if ! bench_count --limit "$limit" "$eml" run $mode "$file" >/dev/null; then
    echo "bench/native.sh: $name ($mode) がvalgrindの下で失敗した" >&2
    exit 1
  fi
  for _ in $(seq "$runs"); do
    # shellcheck disable=SC2086
    if ! bench_run --limit "$limit" "$eml" run $mode "$file" >/dev/null; then
      echo "bench/native.sh: $name ($mode) が失敗した" >&2
      exit 1
    fi
    seconds+=("$BENCH_SECONDS")
  done
  echo "$BENCH_COUNT $(median "${seconds[@]}")"
}

# VM の `--stats` の仕事の数のうち、名前 `$2` の値 (`$1` は stats の行)
stat() {
  tr ' ' '\n' <<<"$1" | sed -n "s/^$2=//p"
}

bench_environment
echo
echo "| プログラム | VM 命令 | native 命令 | VM ロード | native ロード | native / VM (実行) | VM 実時間 (s) | native 実時間 (s) | dup (VM) | decref (VM) | alloc (VM) | reuse (VM) |"
echo "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"

for file in "$root"/bench/*.em; do
  name="$(basename "$file" .em)"
  # 標準出力の比べは、断られたかどうかの判定も兼ねる。断りは終了コード1と標準エラーの E0004 で、実行時の失敗と区別する
  vm_err="$(mktemp)"
  vm_out="$(limited "$eml" run "$file" 2>"$vm_err")" || {
    echo "bench/native.sh: $name が VM で失敗した (終了コード $?)" >&2
    cat "$vm_err" >&2
    rm -f "$vm_err"
    exit 1
  }
  rm -f "$vm_err"
  native_err="$(mktemp)"
  native_status=0
  native_out="$(limited "$eml" run --native "$file" 2>"$native_err")" || native_status=$?
  rejected=0
  if (( native_status == 1 )) && grep -q 'E0004' "$native_err"; then
    rejected=1
  elif (( native_status != 0 )); then
    echo "bench/native.sh: $name の --native が終了コード $native_status で失敗した" >&2
    cat "$native_err" >&2
    rm -f "$native_err"
    exit 1
  fi
  rm -f "$native_err"

  if (( rejected )); then
    echo "| \`$name\` | | rejected | | | rejected | | | | | | |"
    continue
  fi
  if [[ "$vm_out" != "$native_out" ]]; then
    echo "| \`$name\` | differs | differs | | | differs | | | | | | |"
    continue
  fi

  # 代入の形で受けるのは、`measure`が止まったときに`set -e`でこのスクリプトも止めるためである。here-stringの中の
  # コマンド置換では、`measure`の`exit`はサブシェルだけを終え、`read`は空の行を読んで0を返す。そうなると空の数の行が出て、
  # bench/native-gate.shはその行を判定できない
  result="$(measure "" "$file")"
  read -r vm_count vm_seconds <<<"$result"
  result="$(measure --native "$file")"
  read -r native_count native_seconds <<<"$result"
  result="$(measure --load-only "$file")"
  read -r vm_load _ <<<"$result"
  result="$(measure "--native --load-only" "$file")"
  read -r native_load _ <<<"$result"
  stats="$(limited "$eml" run --stats "$file" 2>&1 >/dev/null | grep '^stats:' || true)"
  vm_part=$(( vm_count - vm_load ))
  native_part=$(( native_count - native_load ))
  # 実行の分が 0 以下なら、比は意味を持たない
  if (( vm_part > 0 && native_part > 0 )); then
    ratio="$(awk -v n="$native_part" -v v="$vm_part" 'BEGIN { printf "%.2f", n / v }')"
  else
    ratio="-"
  fi
  echo "| \`$name\` | $vm_count | $native_count | $vm_load | $native_load | $ratio | $vm_seconds | $native_seconds | $(stat "$stats" rc_increments) | $(stat "$stats" rc_decrements) | $(stat "$stats" allocations) | $(stat "$stats" reuses) |"
done
