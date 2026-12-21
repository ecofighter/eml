#!/bin/bash
# emlバイナリと実行系のライブラリの各変種に入る他者のコードのライセンスの全文を、devShellのcargo-aboutで通知のファイルに
# 書き出す (docs/implementation/distribution.mdの「他者のクレートのライセンス」)。書き出すのは、ツールの
# THIRD-PARTY-LICENSES.mdと、nix/variants.shの変種ごとのlicenses/runtime/<変種>.mdである。
# 使い方: nix develop .#base -c nix/third-party-licenses.sh [--check]
# --checkは書き出さずに、生成した結果とコミットしたファイルを比べ、変種の通知のcrateの組と、プロファイル用の
# 双子のcrateの組を確かめる。1つでも外れれば失敗する (CIのlicensesのジョブ)
set -euo pipefail

cd "$(dirname "$0")/.."

# shellcheck source=nix/variants.sh
. nix/variants.sh
# shellcheck source=nix/crate-patterns.sh
. nix/crate-patterns.sh

case "${1:-}" in
  "" | --check) mode=${1:-write} ;;
  *)
    echo "使い方: nix/third-party-licenses.sh [--check]" >&2
    exit 2
    ;;
esac

fail() {
  echo "third-party-licenses: $1" >&2
  exit 1
}

# --frozenはClearlyDefinedを引かず、手元のcrateのファイルだけを読むので、出力がネットワークに左右されない。
# その代わり、ほかのOSでだけ使うcrateも含めて、Cargo.lockのcrateを先に揃えておく
cargo fetch --locked

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# about.tomlやabout-std.tomlで指定したファイルのchecksumがcrateの更新で合わなくなると、cargo-aboutは警告だけを出して
# 指定を捨て、自動の判定が拾う別のファイルやSPDXの雛形の文面に戻る。そのまま書き出すと、その文面に替わったことに
# 気づけないので、警告を誤りとして扱う。除くのは1つだけで、tlsのない変種で、グラフにないaws-lc-rsとaws-lc-sysの設定を
# 指す警告である。about.tomlは変種のどれにも使うので、その変種ではaws-lcの設定が使われない。ほかのcrateの設定が使われない
# のは、名前の誤りか古い設定なので止める
unused_aws_lc=0
about() {
  local out=$1 status=0
  shift
  cargo-about generate --frozen --fail "$@" -o "$out" 2>"$work/log" || status=$?
  # 警告は空行で終わる塊で出る。aws-lcの設定を指す、使われない設定の警告の塊だけを落とす
  awk -v drop="$unused_aws_lc" '
    { block = block $0 "\n" }
    /^$/ { flush() }
    END { flush() }
    function flush() {
      if (!(drop && block ~ /^warning: config found for a crate not present in the graph\n/ &&
        block ~ /\[aws-lc-(rs|sys)\.clarify\]/)) printf "%s", block
      block = ""
    }' "$work/log" >"$work/rest"
  if [ "$status" -ne 0 ] || [ -s "$work/rest" ]; then
    cat "$work/log" >&2
    fail "cargo-aboutが失敗したか警告を出した。about.toml、about-std.tomlの範囲とchecksumをcrateの今のファイルに合わせる"
  fi
}

# 診断の表示が使う文字の幅の表はUnicodeの文字のデータから作るので、emlのバイナリはそのデータを含む。ライセンスの文は
# 表の見出しにあるものを写し、写しを2つ持たない (docs/implementation/distribution.mdの「他者のクレートのライセンス」)
width_table=crates/eml_diagnostics/width.txt
grep -qx '# UNICODE LICENSE V3' "$width_table" || fail "${width_table}の見出しにUnicode License v3の文がない"
unicode_section() {
  cat <<'EOF'
## Unicode character data

The `eml` binary contains a table of character display widths derived from the
Unicode Character Database (`EastAsianWidth.txt` and
`DerivedGeneralCategory.txt`). The data is used under the Unicode License v3:

````text
EOF
  sed -n -e '/^[^#]/q' -e '/^# UNICODE LICENSE V3$/,$p' "$width_table" | sed -e 's/^# //' -e 's/^#$//'
  printf '````\n'
}

# 標準ライブラリの節は、devShellのtoolchainのrust-srcから作る。rust-srcは`library/Cargo.lock`と`vendor`を持つので、
# crates.ioをvendorに差し替えてネットワークなしで解決できる。木の中のcrateが使うnightlyの機能を読むために
# RUSTC_BOOTSTRAPが要る
channel=$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)
[ "$(rustc -V | cut -d' ' -f2)" = "$channel" ] || fail "rustcの版がrust-toolchain.tomlのchannelの${channel}と違う"
grep -qF "of Rust $channel:" about-std.hbs || fail "about-std.hbsの前書きの版がrust-toolchain.tomlのchannelの${channel}と違う。前書きを今のtoolchainに合わせる"
library="$(rustc --print sysroot)/lib/rustlib/src/rust/library"
[ -f "$library/Cargo.lock" ] && [ -d "$library/vendor" ] || fail "rust-srcがない: $library"
doc="$(rustc --print sysroot)/share/doc/rust"
[ -f "$doc/COPYRIGHT-library.html" ] && [ -f "$doc/licenses/Unicode-3.0.txt" ] ||
  fail "toolchainのCOPYRIGHT-library.htmlかlicenses/Unicode-3.0.txtがない: $doc"
# about-std.hbsの前書きは、toolchainのCOPYRIGHT-library.htmlが木の中のファイルについて挙げる道、ライセンス、著作権の
# 表示を手で写したものである。toolchainを上げて一覧が変わったら止まるよう、そこにある値がどれも前書きにあることを確かめる。
# 前書きの折り返しに左右されないよう、空白を1つにそろえて比べる
preamble=$(sed '/^This section is generated/,$d' about-std.hbs | tr -s ' \n' '  ')
while IFS= read -r value; do
  case "$preamble" in
    *"$value"*) ;;
    *) fail "about-std.hbsの前書きに、COPYRIGHT-library.htmlの木の中のファイルの「$value」がない。前書きを今のtoolchainに合わせる" ;;
  esac
done < <(sed -n '/id="in-tree-files"/,/id="out-of-tree-dependencies"/p' "$doc/COPYRIGHT-library.html" |
  sed -n -e 's|.*<b>File/Directory:</b> <code>\(.*\)</code>.*|\1|p' -e 's|.*<b>License:</b> \(.*\)</p>.*|\1|p' \
    -e 's|.*<b>Copyright:</b> \(.*\)</p>.*|\1|p' | sort -u)
std_about() {
  RUSTC_BOOTSTRAP=1 CARGO_SOURCE_CRATES_IO_REPLACE_WITH=vendored-sources \
    CARGO_SOURCE_VENDORED_SOURCES_DIRECTORY="$library/vendor" \
    about "$1" -c about-std.toml -m "$library/std/Cargo.toml" "${@:2}" about-std.hbs
}
std_about "$work/std.md" --features backtrace,panic-unwind
# coreの`library/core/src/unicode`はUnicode-3.0に従い、その表示と許諾の文面を添えることを求める。cargo-aboutはcoreを
# `MIT OR Apache-2.0`としか見ないので、toolchainが配る文面を節の終わりに足す
{
  # shellcheck disable=SC2016
  printf '\n#### Unicode License v3 (`library/core/src/unicode`)\n\n````text\n'
  cat "$doc/licenses/Unicode-3.0.txt"
  printf '````\n'
} >>"$work/std.md"
# 通知の`- `名前` 版: ライセンス`の行を、cargo treeの行の形`名前 v版`に直す。crate-patterns.shの正規表現をそのまま当てる
listed() {
  # shellcheck disable=SC2016
  sed -n 's/^- `\([^`]*\)` \([^:]*\):.*/\1 v\2/p' "$1" | sort -u
}
# stdのほかのfeatureもcrateを足さないことを確かめる。sysrootのfeatureは、`profiler`を除いてstdのfeatureに渡すだけで、
# `profiler`が足すprofiler_builtinsは木の中のcrateである。sysroot自身はアプリに入らない`test`と`proc_macro`に依存する
# ので、stdの全部のfeatureで比べる
std_about "$work/std-all.md" --all-features
extra=$(comm -13 <(listed "$work/std.md") <(listed "$work/std-all.md"))
[ -z "$extra" ] || fail "stdのほかのfeatureが通知にないcrateを足す: $extra"

# ツールの通知: eml_cliのcrate、標準ライブラリ、Unicodeの文字のデータ、システムのライブラリ。feature gui-nativeが足すnativeのGUIのbackendの
# crateも数える
about "$work/tool-crates.md" --features gui-native -m crates/eml_cli/Cargo.toml about.hbs
{
  cat "$work/tool-crates.md"
  printf '\n'
  cat "$work/std.md"
  printf '\n'
  unicode_section
  printf '\n'
  cat licenses/system-libraries.md
} >"$work/THIRD-PARTY-LICENSES.md"
files=(THIRD-PARTY-LICENSES.md)

# 実行系のライブラリの変種の通知: emlの実行系と標準ライブラリ自身、その変種の`eml_rtlib`のcrate、Rustの標準ライブラリ、
# guiの変種ではシステムのライブラリとGPLとLGPLの全文。アプリと一緒に配るファイルなので、それだけで足りるようにする
mkdir -p "$work/licenses/runtime"
for row in "${VARIANTS[@]}"; do
  name=${row%%:*}
  features=${row#*:}
  case ",$features," in *,tls,*) unused_aws_lc=0 ;; *) unused_aws_lc=1 ;; esac
  about "$work/$name-crates.md" --no-default-features --features "$features" -m crates/eml_rtlib/Cargo.toml about-runtime.hbs
  {
    cat <<EOF
# Third-party licenses of the eml runtime library (variant \`$name\`)

A program that \`eml build\` links contains the eml runtime library and the code
compiled from eml's standard library, and this notice covers the variant
\`$name\` of the runtime library. Distribute this notice with the program.

The crates listed below are those the crate \`eml_rtlib\` depends on with the
features of this variant, on x86_64 and aarch64 Linux, aarch64 macOS and x86_64
Windows. Development and build dependencies are left out. Procedural macros and
their dependencies run only at compile time but remain in the list. Where a
crate offers a choice of licenses, the license text given is the one under
which eml uses the crate. A crate that ships no license file of its own is
given the standard text of its license.

This file is generated by \`nix/third-party-licenses.sh\` with cargo-about from
\`about.toml\`, \`about-runtime.hbs\`, \`about-std.toml\`, \`about-std.hbs\` and
\`licenses/system-libraries.md\`. Do not edit it by hand; regenerate it with
\`nix develop -c nix/third-party-licenses.sh\`.

## The eml runtime and standard library

The eml runtime library and eml's standard library are distributed under the
MIT License:

\`\`\`\`text
EOF
    cat LICENSE.txt
    printf '````\n\n'
    cat "$work/$name-crates.md"
    printf '\n'
    cat "$work/std.md"
    case ",$features," in
      *,gui,*)
        printf '\n'
        cat licenses/system-libraries.md
        printf '\n## GNU General Public License version 3\n\n````text\n'
        cat licenses/GPL-3.0.txt
        # shellcheck disable=SC2016
        printf '````\n\n## GNU Lesser General Public License version 3\n\n````text\n'
        cat licenses/LGPL-3.0.txt
        printf '````\n'
        ;;
    esac
  } >"$work/licenses/runtime/$name.md"
  files+=("licenses/runtime/$name.md")
done

if [ "$mode" = write ]; then
  mkdir -p licenses/runtime
  for f in "${files[@]}"; do
    cp "$work/$f" "$f"
  done
  exit 0
fi

failed=0
for f in "${files[@]}"; do
  if ! diff -u "$f" "$work/$f"; then
    echo "third-party-licenses: ${f}が生成した結果と違う。nix develop .#base -c nix/third-party-licenses.shで書き直す" >&2
    failed=1
  fi
done

# 変種の通知は、featureのない軸のTlsやGuiのcrateを持たない (nix/crate-graph.shが調べる閉包と同じ組)
for row in "${VARIANTS[@]}"; do
  name=${row%%:*}
  features=${row#*:}
  patterns=()
  case ",$features," in *,tls,*) ;; *) patterns+=("$TLS") ;; esac
  case ",$features," in *,gui,*) ;; *) patterns+=("$GUI") ;; esac
  for pattern in "${patterns[@]}"; do
    if listed "licenses/runtime/$name.md" | grep -E "$pattern"; then
      echo "third-party-licenses: licenses/runtime/${name}.mdがその変種のfeatureにないcrateを挙げる" >&2
      failed=1
    fi
  done
done

# プロファイル用の双子 (`.cargo/prof.toml`で組んだライブラリ) は、既定のライブラリと同じregistryのcrateを持つので、
# 同じ通知を使う。組が違えば、双子に自分の通知が要る。`.cargo/prof.toml`が変えるのは`cfg(eml_prof)`で、それが効くのは
# targetを名指したときだけである。`--target all`はどのtargetの条件の依存も入れ、`cfg(eml_prof)`の依存も既定の側に
# 入ってしまうので、about.tomlの4つのtargetを1つずつ比べる
registry() {
  cargo tree --locked -p eml_rtlib --features "$1" -e normal --target "$2" --prefix none "${@:3}" |
    tr -d '\r' | sed -e 's/ (\*)$//' -e 's/ (proc-macro)$//' | grep -v ' (' | sort -u
}
targets=$(sed -n '/^targets = \[/,/^\]/s/^ *"\(.*\)",$/\1/p' about.toml)
[ -n "$targets" ] || fail "about.tomlのtargetsを読めない"
for row in "${VARIANTS[@]}"; do
  name=${row%%:*}
  features=${row#*:}
  for target in $targets; do
    if ! diff -u --label "$name $target" --label "$name $target (profiling)" <(registry "$features" "$target") \
      <(registry "$features" "$target" --config .cargo/prof.toml); then
      echo "third-party-licenses: 変種${name}のプロファイル用の双子が、${target}で既定のライブラリと違うcrateを持つ" >&2
      failed=1
    fi
  done
done

exit "$failed"
