#!/bin/bash
# Qtの開発用のパッケージのない機械で、`gui`のアプリをリンクできて、読み込む共有ライブラリがそろうかを確かめる
# (docs/implementation/testing.mdの「CI」)。CIのジョブ`aot`が、新しい`ubuntu:24.04`のコンテナの中で、
# リポジトリの根を作業ディレクトリにして流す。
# 使い方: docker run --rm -v "$PWD":/w:ro -w /w ubuntu:24.04 bash nix/gui-link-check.sh
# リポジトリは読むだけにする。rootのコンテナが作業ツリーとtarget/にファイルを残さないためで、書くのはmktempの下だけである
# 先に`nix/runtime.sh`と、`target/debug/eml`を組むテストを流しておく。コンテナの中ではcargoを流さず、組んである
# `target/debug/eml`を動かすだけである。ソースの時刻の変わった写しの上で`target/`を組み直すと、ABIの識別子の
# 後半がソースと合わなくなりうるためである (docs/spec/native.mdの「ABIの識別子」)
set -euo pipefail

fail() {
  echo "gui-link-check: $1" >&2
  exit 1
}

# パッケージを入れるので、使い捨てのコンテナの中でだけ流す
[ "$(id -u)" = 0 ] || fail "rootで流す。docker runの中で流すためのスクリプトである"

cd "$(dirname "$0")/.."
eml=target/debug/eml
[ -x "$eml" ] || fail "${eml}がない。先にcargo nextest run -p eml_cliなどで組む"

# 利用者の機械にあるものとして、Cのコンパイラとlibcの開発用のファイルと、Qt Widgetsの実行用のパッケージだけを入れる
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends gcc libc6-dev libqt6widgets6 >/dev/null

out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT

# このプログラムのobjectはtoolkitを呼ぶので、リンクはQtの記号を解かなければならない
"$eml" build --profile gui -o "$out/counter" tests/ui/run/gui/counter.em ||
  fail "eml build --profile guiが失敗した"
ldd "$out/counter" | tee "$out/ldd"
if grep -q 'not found' "$out/ldd"; then
  fail "lddに見つからないライブラリがある"
fi
grep -q 'libQt6Widgets\.so\.6' "$out/ldd" || fail "アプリがlibQt6Widgets.so.6を読み込まない"
echo "gui-link-check: ok" >&2
