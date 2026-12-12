#!/bin/bash
# emlの配布物をPREFIXの下に組み立てる、ただ1つの手順である (docs/implementation/distribution.mdの「配布物の配置」)。
# 使い方: nix/dist.sh [--features F] [--prof] PREFIX
# `bin/eml`、`lib/eml/runtime/<変種>/`、`share/doc/eml/`の4つのファイルを置く。`--prof`はプロファイル用のビルドの
# `eml`を組むが、実行系のライブラリは既定のものを置く。プロファイル用の双子のライブラリは配布物に入れない。
# 新しいチェックアウトか新しいtargetのディレクトリで流す。残したtargetのディレクトリの下では、ABIの識別子が
# 組んだコードのソースを表さないことがあるためである (docs/spec/native.mdの「ABIの識別子」)
set -euo pipefail

usage() {
  echo "使い方: nix/dist.sh [--features F] [--prof] PREFIX" >&2
  exit 2
}

prof=0
features=
prefix=
while [ $# -gt 0 ]; do
  case "$1" in
    --prof) prof=1 ;;
    --features)
      [ $# -ge 2 ] || usage
      features=$2
      shift
      ;;
    -*) usage ;;
    *)
      [ -z "$prefix" ] || usage
      prefix=$1
      ;;
  esac
  shift
done
[ -n "$prefix" ] || usage

# PREFIXは呼んだ場所から見たパスなので、リポジトリの根に移る前に絶対のパスにする
case "$prefix" in
  /* | [A-Za-z]:*) ;;
  *) prefix="$PWD/$prefix" ;;
esac

cd "$(dirname "$0")/.."

export MACOSX_DEPLOYMENT_TARGET=11.0

exe=
case "$(rustc -vV | tr -d '\r' | sed -n 's/^host: //p')" in
  *-windows-*) exe=.exe ;;
esac

# `--target-dir`は、`CARGO_TARGET_DIR`があってもバイナリの置き場所を決めるために書く。プロファイル用の設定は
# 絶対のパスで渡す。nixpkgsのcargo-auditableが、crateのディレクトリから同じ引数で`cargo metadata`を呼ぶためである
args=(build --release --locked -p eml_cli)
if [ -n "$features" ]; then
  args+=(--features "$features")
fi
if [ "$prof" = 1 ]; then
  args+=(--config "$PWD/.cargo/prof.toml" --target-dir target/prof)
  bin=target/prof/release/eml$exe
else
  args+=(--target-dir target)
  bin=target/release/eml$exe
fi
cargo "${args[@]}"

mkdir -p "$prefix/bin" "$prefix/share/doc/eml"
cp "$bin" "$prefix/bin/eml$exe"
bash nix/runtime.sh "$prefix/lib/eml/runtime"
cp LICENSE.txt THIRD-PARTY-LICENSES.md licenses/GPL-3.0.txt licenses/LGPL-3.0.txt "$prefix/share/doc/eml/"
