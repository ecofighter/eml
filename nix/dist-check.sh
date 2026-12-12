#!/bin/bash
# `nix/dist.sh`が組み立てた配布物を、利用者の機械と同じ条件で確かめる (docs/implementation/distribution.mdの「リリース」)。
# 使い方: nix/dist-check.sh DIR
# `release.yml`が、アーカイブにする前の各targetのDIRに流す。Linuxでは、`gcc`、`libc6-dev`、`libqt6widgets6`だけを
# 入れた新しいコンテナの中で流す。ファイルの一覧を配布物の木と比べ、`bin/eml`で`--version`、`run`、`build`を試す。
# 書くのはmktempの下だけで、リポジトリとDIRは読むだけである
set -euo pipefail

fail() {
  echo "dist-check: $1" >&2
  exit 1
}

[ $# = 1 ] || {
  echo "使い方: nix/dist-check.sh DIR" >&2
  exit 2
}
dir=$1
[ -d "$dir" ] || fail "${dir}がない"
dir=$(cd "$dir" && pwd)

cd "$(dirname "$0")/.."
# shellcheck source=nix/variants.sh
. nix/variants.sh

# 配布物は、自分の`bin/eml`から見た`../lib/eml/runtime`だけで実行系を見つけなければならない
unset EML_RUNTIME_DIR

exe=
archive=libeml_rtlib.a
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*)
    exe=.exe
    archive=eml_rtlib.lib
    ;;
esac

# ファイルの一覧は、配布物の木とちょうど同じでなければならない。そのため、Qt、`*.dll`、リンカ、`runtime-prof`の
# どれかが紛れ込めば、ここで落ちる (docs/implementation/distribution.mdの「配布物の配置」)
expected=$(
  {
    echo "bin/eml$exe"
    for row in "${VARIANTS[@]}"; do
      name=${row%%:*}
      for file in "$archive" manifest THIRD-PARTY-LICENSES-runtime.md; do
        echo "lib/eml/runtime/$name/$file"
      done
    done
    for file in LICENSE.txt THIRD-PARTY-LICENSES.md GPL-3.0.txt LGPL-3.0.txt; do
      echo "share/doc/eml/$file"
    done
  } | LC_ALL=C sort
)
actual=$(cd "$dir" && find . -mindepth 1 ! -type d | sed 's|^\./||' | LC_ALL=C sort)
if [ "$expected" != "$actual" ]; then
  diff <(echo "$expected") <(echo "$actual") >&2 || true
  fail "ファイルの一覧が配布物の木と違う (<は足りないもの、>は余計なもの)"
fi

eml="$dir/bin/eml$exe"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
# Windowsのbashのパスは、ネイティブのプログラムに渡す前にWindowsのパスに直す
if command -v cygpath >/dev/null; then
  out=$(cygpath -m "$out")
fi

version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
[ "$("$eml" --version | tr -d '\r')" = "eml $version" ] || fail "eml --versionが「eml ${version}」でない"

# 出力を比べる。WindowsのプログラムのCRLFは比べない
expect() {
  local want=$1
  shift
  local got
  got=$("$@" | tr -d '\r') || fail "$*が失敗した"
  [ "$got" = "$want" ] || fail "$*の出力が「${want}」でなく「${got}」である"
}

printf '%s\n' 'main : Unit -> <IO> Unit' 'main () = println "hello"' >"$out/hello.em"
expect hello "$eml" run "$out/hello.em"
# `link`の項目で開いたCのライブラリを、JITのコードから呼ぶ
expect 3 "$eml" run tests/ui/run/ffi/libm_sqrt.em

"$eml" build -o "$out/hello$exe" "$out/hello.em" || fail "eml buildが失敗した"
[ -f "$out/hello-THIRD-PARTY-LICENSES.md" ] || fail "eml buildが通知をコピーしなかった"
expect hello "$out/hello$exe"

# このプログラムのobjectはtoolkitを呼ぶ。リンクまでで、画面がないので動かさない
"$eml" build --profile gui -o "$out/counter$exe" tests/ui/run/gui/counter.em ||
  fail "eml build --profile guiが失敗した"

echo "dist-check: ok" >&2
