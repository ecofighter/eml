#!/usr/bin/env bash
# プロファイラ入りのビルドの`eml`について、`--prof`を付けたロードの費用の表 (表1) と、既定のビルドとの比べの表 (表2) を出す。
# 表1は各プログラムの`eml run --load-only`と`eml run --load-only --prof /dev/null --prof-hz 1`の命令の数 (valgrindの`Ir`) と
# 比で、同じバイナリの2つの列なので、ビルド自体の費用はどちらにも入らない。表2は`EML_BASE`が既定のビルドの`eml`を指すときだけ出し、
# 各プログラムの`EML_BASE run`と`EML run` (`--prof`なし) の命令の数と比を並べる。
# 表1の比が1.03を超えた行があれば、その行を標準エラーに出し、表を出し終えてから1で終わる。
# 使い方: bench/prof-load.sh [EML]。`EML`の既定は`target/prof/release/eml`。`EML_BASE`は既定のビルドの`eml`である。
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# 呼び手の作業ディレクトリからの相対パスを、リポジトリの根へ移る前に絶対パスにする
eml="$(readlink -f -- "${1:-$root/target/prof/release/eml}")"
base=""
if [[ -n "${EML_BASE:-}" ]]; then
  base="$(readlink -f -- "$EML_BASE")"
fi
cd "$root"
# shellcheck source=bench/measure.sh
source "$root/bench/measure.sh"
bench_require bench/prof-load.sh
# 1回の実行の上限 (秒)。止まらないプログラムで表が出ないままになるのを防ぐ
limit=60

# `eml`の`--prof`の試しの終了コードを`prof_status`に置く。既定のビルドは`--prof`を使い方の誤り (終了コード2) で断る
prof_status() {
  local status=0
  "$1" run --load-only --prof /dev/null --prof-hz 1 bench/empty.em >/dev/null 2>&1 || status=$?
  echo "$status"
}
if [[ -n "$base" && "$(prof_status "$base")" != 2 ]]; then
  echo "bench/prof-load.sh: EML_BASE の $base は既定のビルドでない (--prof が使い方の誤りで断られない)。cargo build --release -p eml_cli で作る" >&2
  exit 2
fi
status="$(prof_status "$eml")"
if (( status == 2 )); then
  echo "bench/prof-load.sh: $eml は --prof を受け付けない。プロファイラ入りのビルドを作る: cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof" >&2
  exit 2
elif (( status != 0 )); then
  echo "bench/prof-load.sh: $eml の --prof の試しが終了コード $status で失敗した" >&2
  exit 1
fi
# workerの数を1に固める。valgrindはすべてのスレッドの命令を足すので、固めないと機械のCPUの数で値が変わるためである
export EML_WORKERS=1
# 呼び手の`EML_GUI`が測る実行を変えないように外す
unset EML_GUI

# `count 名前 コマンド...`: valgrindの下で1回数え、命令の数を出す。失敗したら止める
count() {
  local name="$1"
  shift
  if ! bench_count --limit "$limit" "$@" >/dev/null; then
    echo "bench/prof-load.sh: $name がvalgrindの下で失敗した" >&2
    exit 1
  fi
  echo "$BENCH_COUNT"
}

ratio() {
  awk -v a="$1" -v b="$2" 'BEGIN { printf "%.4f", a / b }'
}

echo "表1: ロードの費用 (\`$eml\` の両方の列、\`--prof\` の有無)"
echo
echo "| プログラム | ロード (Ir) | ロード、\`--prof\` (Ir) | 比 |"
echo "|---|---:|---:|---:|"
worst=0
over=0
for file in "$root"/bench/*.em; do
  name="$(basename "$file" .em)"
  rel="bench/$name.em"
  plain="$(count "$name" "$eml" run --load-only "$rel")"
  prof="$(count "$name (--prof)" "$eml" run --load-only --prof /dev/null --prof-hz 1 "$rel")"
  r="$(ratio "$prof" "$plain")"
  echo "| \`$name\` | $plain | $prof | $r |"
  if awk -v r="$r" -v w="$worst" 'BEGIN { exit !(r > w) }'; then
    worst="$r"
  fi
  if awk -v r="$r" 'BEGIN { exit !(r > 1.03) }'; then
    echo "bench/prof-load.sh: $name の比 $r が1.03を超えた ($plain -> $prof)" >&2
    over=1
  fi
done
echo
echo "最大の比: $worst"

if [[ -n "$base" ]]; then
  echo
  echo "表2: プロファイラ入りのビルドの費用 (\`$base\` と \`$eml\`、どちらも\`--prof\`なし)"
  echo
  echo "| プログラム | 既定のビルド (Ir) | プロファイラ入り (Ir) | 比 |"
  echo "|---|---:|---:|---:|"
  for file in "$root"/bench/*.em; do
    name="$(basename "$file" .em)"
    rel="bench/$name.em"
    plain="$(count "$name (base)" "$base" run "$rel")"
    prof="$(count "$name" "$eml" run "$rel")"
    echo "| \`$name\` | $plain | $prof | $(ratio "$prof" "$plain") |"
  done
fi
echo
bench_environment
exit "$over"
