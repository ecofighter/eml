#!/bin/bash
# 実行系のライブラリの4つの変種を組み、実行系のディレクトリに置く (docs/implementation/distribution.mdの「配布物の配置」)。
# ライブラリを組むcargoのコマンドを持つのは、このファイルだけである。
# 使い方: nix/runtime.sh [--prof] [DIR]
# DIRの既定は`target/lib/eml/runtime`で、`--prof`では`target/lib/eml/runtime-prof`である。変種ごとに
# `DIR/<変種>/`へ、アーカイブ、manifest (docs/spec/build.mdの「manifest」)、通知を書く
set -euo pipefail

prof=0
dir=
for arg in "$@"; do
  case "$arg" in
    --prof) prof=1 ;;
    -*)
      echo "使い方: nix/runtime.sh [--prof] [DIR]" >&2
      exit 2
      ;;
    *)
      if [ -n "$dir" ]; then
        echo "使い方: nix/runtime.sh [--prof] [DIR]" >&2
        exit 2
      fi
      dir=$arg
      ;;
  esac
done

# DIRは呼んだ場所から見たパスなので、リポジトリの根に移る前に絶対のパスにする
case "$dir" in
  "") ;;
  /* | [A-Za-z]:*) ;;
  *) dir="$PWD/$dir" ;;
esac

cd "$(dirname "$0")/.."

# shellcheck source=nix/variants.sh
. nix/variants.sh

fail() {
  echo "runtime: $1" >&2
  exit 1
}

# Windowsのbashでは、rustcの出力の行がCRLFで終わる。manifestの値にCRを残さない
target=$(rustc -vV | tr -d '\r' | sed -n 's/^host: //p')
case "$target" in
  *-linux-*) os=linux archive=libeml_rtlib.a ;;
  *-apple-darwin) os=macos archive=libeml_rtlib.a ;;
  *-windows-msvc) os=windows archive=eml_rtlib.lib ;;
  *) fail "対象${target}のライブラリは組めない" ;;
esac

# プロファイル用のビルドがあるのは、unixの3つの対象だけである
if [ "$prof" = 1 ] && [ "$os" = windows ]; then
  echo "error: the profiling build is unix-only" >&2
  exit 2
fi

# 組み方を環境変数で変えさせない。上のディレクトリや`$CARGO_HOME`のcargoの設定ファイルは確かめない。それらは
# ABIの識別子の外にある (docs/spec/native.mdの「ABIの識別子」)。`RUSTFLAGS`と`CARGO_ENCODED_RUSTFLAGS`は設定のファイルの
# rustflagsを置き換えるので、Windowsの`+crt-static`や双子の`--cfg eml_prof`が黙って消える。`CARGO_BUILD_RUSTFLAGS`は
# 設定のファイルにないフラグを足し、`CARGO_BUILD_TARGET`はアーカイブの置き場所を変える。消して組むと呼んだ人の
# 求めたものと違うものができるので、止める。`CARGO_TARGET_<三つ組>_RUSTFLAGS`は設定のファイルのフラグに足されるだけで、
# 開発シェルがリンカの選び方に使うので、止めない
for var in RUSTFLAGS CARGO_ENCODED_RUSTFLAGS CARGO_BUILD_RUSTFLAGS CARGO_BUILD_TARGET; do
  if [ -n "${!var+set}" ]; then
    fail "環境変数${var}が立っている。ライブラリの組み方を変えるので、外してから流す"
  fi
done

# デプロイの対象は、ライブラリを組むときにだけ効く。ほかのOSでは何も変えない
export MACOSX_DEPLOYMENT_TARGET=11.0

# プロファイル用の双子は、既定のコマンドに`.cargo/prof.toml`を足し、置き場所を分ける。macOSのbash 3.2は`set -u`の下で
# 空の配列の展開を誤りにするので、展開は`${twin[@]+...}`で書く
twin=()
build=target/rtlib
if [ "$prof" = 1 ]; then
  twin=(--config .cargo/prof.toml)
  build=target/rtlib-prof
  dir=${dir:-target/lib/eml/runtime-prof}
else
  dir=${dir:-target/lib/eml/runtime}
fi

# CIは`CARGO_TERM_COLOR=always`で流すので、rustcのnoteの行は色の制御列を持つ
esc=$(printf '\033')

# Linuxの`link`の行。rustcの名前は、組んだ機械で`-L`が探すライブラリを指す。利用者の機械には実行用のパッケージだけが
# あるので、Qtとlibstdc++はsonameで名指す。GLのライブラリはQt自身の依存で、リンカがQtのDT_NEEDEDから解くので落とす。
# 表にない名前は、人が分類するまで止める (docs/implementation/distribution.mdの「配布物の配置」)
# 結果は`mapped`に置き、落とす名前では空にする
linux_link() {
  case "$1" in
    -lgcc_s | -lutil | -lrt | -lpthread | -lm | -ldl | -lc) mapped=$1 ;;
    -lQt6Widgets | -lQt6Gui | -lQt6Core) mapped="-l:lib${1#-l}.so.6" ;;
    -lstdc++) mapped="-l:libstdc++.so.6" ;;
    -lGLX | -lOpenGL | -lGL | -lEGL) mapped= ;;
    *) fail "rustcのネイティブのライブラリ「$1」は分類されていない。nix/runtime.shの表に足す" ;;
  esac
}

# macOSの`link`の行。`-lSystem`、`-lc`、`-lm`は、どれもSDKのlibSystemを指す。`cc`のドライバはいつも`-lSystem`を
# 足すので、落とす。残すと、ld64は`-lSystem`が重なったと警告し、利用者の`link on macos "m"`も`-lm`と重なる
# (docs/implementation/distribution.mdの「配布物の配置」)。結果は`mapped`に置き、落とす名前では空にする
macos_link() {
  case "$1" in
    -lSystem | -lc | -lm) mapped= ;;
    *) mapped=$1 ;;
  esac
}

# ABIの識別子の後半は、閉包のcrateのソースの要約である (docs/spec/native.mdの「ABIの識別子」)。cargoがアーカイブに
# 書くdep-infoは、rustcが読んだローカルのファイルと、build scriptが名指したパスをすべて挙げる。そのどれもが、要約の
# 読むファイルでなければならない。閉包のcrateの名前は`crates/eml_runtime/build.rs`の表CLOSUREから読む。パスに空白の
# あるチェックアウトでは、dep-infoの`\ `を読み分けないので止まる
closure=$(tr -d '\r' <crates/eml_runtime/build.rs |
  awk '/^const CLOSURE/{f=1; next} f && /^\];/{f=0} f' | sed -n 's/^ *"\([a-z_]*\)",$/\1/p' | paste -sd'|' -)
[ -n "$closure" ] || fail "crates/eml_runtime/build.rsの表CLOSUREが読めない"

check_inputs() {
  local depinfo=$1 lines entries root outside bad
  [ -f "$depinfo" ] || fail "${name}: dep-info ${depinfo}がない"
  # CRを落とし、`\`を`/`にする。空でない行は、どれも出力の名前の後に`: `を持たなければならない。読めない行を
  # 落とすと、そこにある入力を見逃すためである
  lines=$(tr -d '\r' <"$depinfo" | tr '\\' '/' | sed '/^$/d')
  if printf '%s\n' "$lines" | grep -qv ': '; then
    fail "${name}: ${depinfo}に、\`: \`のない行がある"
  fi
  # 最初の`: `までの出力の名前を落として、空白で分ける
  entries=$(printf '%s\n' "$lines" | awk '{ print substr($0, index($0, ": ") + 2) }' | tr ' ' '\n' | sed '/^$/d')
  # 根は`Cargo.lock`の前の部分である。`Cargo.lock`はちょうど1つでなければならない
  [ "$(printf '%s\n' "$entries" | grep -c '/Cargo\.lock$')" -eq 1 ] ||
    fail "${name}: ${depinfo}のCargo.lockが1つでない"
  root=$(printf '%s\n' "$entries" | sed -n 's|Cargo\.lock$||p')
  outside=$(printf '%s\n' "$entries" | awk -v root="$root" 'index($0, root) != 1' | sed -n 1p)
  [ -z "$outside" ] || fail "${outside} is compiled into the library but is outside the source digest"
  # 根から見たパスを、一覧全体で2回のgrepにかける。許す形に合わないものと、断る形に合うものを集める。build scriptが
  # 名指したパスはcargoが正規化しないので、`//`、`/./`、末尾の`/.`も断る。大文字と小文字を区別しないファイル
  # システムでは`Tests`も`tests`を読むので、`tests`、`examples`、`benches`は大文字と小文字を区別せずに断る
  bad=$(printf '%s\n' "$entries" | awk -v n="${#root}" '{ print substr($0, n + 1) }' | {
    grep -vE "^(Cargo\.toml|Cargo\.lock|crates/(${closure})(/.*)?)$" || true
    } | sed -n 1p)
  if [ -z "$bad" ]; then
    bad=$(printf '%s\n' "$entries" | awk -v n="${#root}" '{ print substr($0, n + 1) }' | {
      grep -iE '^crates/[^/]*/(tests|examples|benches)(/|$)|(^|/)\.[^/]|/\.\./|//|/\./|/\.$' || true
      } | sed -n 1p)
  fi
  [ -z "$bad" ] || fail "${root}${bad} is compiled into the library but is outside the source digest"
}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

for row in "${VARIANTS[@]}"; do
  name=${row%%:*}
  features=${row#*:}
  echo "runtime: ${name}を組む" >&2
  # `.cargo/rtlib.toml`は、WindowsでVCのruntimeを静的に、UCRTを動的につなぐ (docs/implementation/distribution.mdの
  # 「配布物の配置」)。ほかの対象には何も足さない
  cargo rustc --locked -p eml_rtlib --profile rtlib --config .cargo/rtlib.toml ${twin[@]+"${twin[@]}"} --target-dir "$build" \
    --features "$features" -- --print native-static-libs 2>&1 | tee "$work/log"

  # cargoは、組み直さないときもこの行を出し直すので、前のビルドを消さずに読める
  tr -d '\r' <"$work/log" | sed "s/${esc}\[[0-9;]*m//g" |
    sed -n 's/^note: native-static-libs: //p' >"$work/libs"
  [ "$(wc -l <"$work/libs")" -eq 1 ] || fail "${name}: native-static-libsの行が1つでない"

  [ -f "$build/rtlib/$archive" ] || fail "${name}: アーカイブ${build}/rtlib/${archive}がない"
  check_inputs "$build/rtlib/${archive%.*}.d"
  # ABIの識別子は、ソースでなく組んだアーカイブから取る
  grep -a -o 'eml_abi_[0-9a-f]\{16\}_[0-9a-f]\{16\}' "$build/rtlib/$archive" | sort -u >"$work/abi" || true
  [ "$(wc -l <"$work/abi")" -eq 1 ] || fail "${name}: アーカイブのeml_abi_の記号が1つでない"
  abi=$(cat "$work/abi")

  read -r -a tokens <"$work/libs"
  {
    printf 'format 1\ntarget %s\nvariant %s\nabi %s\narchive %s\n' \
      "$target" "$name" "${abi#eml_abi_}" "$archive"
    for token in "${tokens[@]}"; do
      mapped=$token
      if [ "$os" = linux ]; then
        linux_link "$token"
      elif [ "$os" = macos ]; then
        macos_link "$token"
      fi
      if [ -n "$mapped" ]; then
        printf 'link %s\n' "$mapped"
      fi
    done
    if [ "$os" = windows ]; then
      printf 'link %s\n' /NODEFAULTLIB:libucrt.lib ucrt.lib
    fi
  } >"$work/manifest"

  mkdir -p "$dir/$name"
  cp "$build/rtlib/$archive" "$dir/$name/$archive"
  cp "licenses/runtime/$name.md" "$dir/$name/THIRD-PARTY-LICENSES-runtime.md"
  cp "$work/manifest" "$dir/$name/manifest"
done
