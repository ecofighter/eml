#!/usr/bin/env bash
# 基準のプログラムを`eml build`で組んだアプリと、releaseビルドの`eml run`の実行の分 (プロセス全体から`--load-only`を引いた命令の数)
# を並べ、アプリの命令の数 (valgrindの`Ir`)、JITの実行の分に対する比、比が1.02を超えた行の印をMarkdownの表で出す
# (docs/implementation/benchmarks.mdの「命令の数の測り方」)。表は標準出力の1行目から始まり、環境の行は表の後に出す。
# 実行系のライブラリは`nix/runtime.sh`で組み、`target/lib/eml/runtime`の`base`の変種を使う。
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=bench/measure.sh
source "$root/bench/measure.sh"
bench_require bench/aot.sh
# 1回の実行の上限 (秒)。止まらないプログラムで表が出ないままになるのを防ぐ
limit=60
# アプリの命令の数がJITの実行の分のこの倍を超えた行に印を付ける。印の付いた行は、原因を表の下に書く
bound=1.02

cargo build --release -p eml_cli --manifest-path "$root/Cargo.toml" >&2
# 実行系のライブラリを今の木から組む。組んだものがあれば、cargoが何もせずに終わる
bash "$root/nix/runtime.sh" >&2
eml="$root/target/release/eml"
# `eml run`と同じworkerの数にそろえる。アプリも`EML_WORKERS`を読む (docs/spec/native.mdの「アプリの始まり」)。
# valgrindはすべてのスレッドの命令を足すので、1つに固める
export EML_WORKERS=1
# `eml build`は`EML_RUNTIME_DIR`があればそこの実行系のライブラリを使う。測るのは今の木から組んだものである
unset EML_GUI EML_RUNTIME_DIR

# アプリは作業ツリーの`target/`に書く。`/tmp`は小さいことがある
mkdir -p "$root/target"
work="$(mktemp -d "$root/target/bench-aot.XXXX")"
trap 'rm -rf "$work"' EXIT

echo "| プログラム | JITの実行の分 (Ir) | アプリ (Ir) | 比 | |"
echo "|---|---:|---:|---:|---|"
for file in "$root"/bench/*.em; do
  name="$(basename "$file" .em)"
  if ! timeout "$limit" "$eml" build -o "$work/$name" "$file" >"$work/$name.log" 2>&1; then
    echo "bench/aot.sh: ${name}を組めなかった" >&2
    cat "$work/$name.log" >&2
    exit 1
  fi
  bench_count --limit "$limit" "$eml" run "$file" >/dev/null || { echo "bench/aot.sh: ${name}がvalgrindの下で失敗した" >&2; exit 1; }
  full=$BENCH_COUNT
  bench_count --limit "$limit" "$eml" run --load-only "$file" >/dev/null || { echo "bench/aot.sh: ${name}の--load-onlyが失敗した" >&2; exit 1; }
  part=$(( full - BENCH_COUNT ))
  if (( part <= 0 )); then
    echo "bench/aot.sh: ${name}の実行の分が${part}で、0以下になった" >&2
    exit 1
  fi
  bench_count --limit "$limit" "$work/$name" >/dev/null || { echo "bench/aot.sh: ${name}のアプリがvalgrindの下で失敗した" >&2; exit 1; }
  app=$BENCH_COUNT
  awk -v n="$name" -v p="$part" -v a="$app" -v b="$bound" \
    'BEGIN { r = a / p; printf "| `%s` | %d | %d | %.3f | %s |\n", n, p, a, r, (r > b ? "超" : "") }'
  rm -f "$work/$name"
done
echo
bench_environment
