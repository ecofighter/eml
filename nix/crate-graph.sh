#!/usr/bin/env bash
# workspaceのcrateの依存の辺、feature、他のcrateからの再exportを表に持ち、cargoの解決した結果と比べる
# (docs/implementation/architecture.mdの「crate の依存関係」)。辺・feature・再exportを変える変更は、同じコミットで下の表を直す。
# 使い方: nix/crate-graph.sh [--check]
# 引数なしは、いまの結果を表の見出しつきで書き出す (表に貼る用)。--checkは表との差と閉包の検査をすべて走らせ、
# 1つでも外れれば失敗する (CIのcrate graphのstep)。cargo treeの出力はWindowsのGit Bashでも読めるようCRを落とす
set -euo pipefail

cd "$(dirname "$0")/.."

# 直接の辺 (normal、optional、target固有)。crateごとに1行
EDGES='eml_aot: eml_lir eml_native
eml_cabi: eml_extern
eml_cli: eml_aot eml_clink eml_core_ir eml_diagnostics eml_extern eml_gui eml_hir eml_io eml_jit eml_lir eml_native eml_prof eml_runtime eml_sched eml_syntax eml_tls eml_types
eml_clink: eml_cabi eml_extern
eml_core_ir: eml_diagnostics eml_extern eml_hir eml_lir eml_types
eml_diagnostics:
eml_extern:
eml_fuzz: eml_cli eml_core_ir eml_heap eml_lir eml_sched eml_test_support
eml_gui:
eml_heap:
eml_hir: eml_diagnostics eml_extern eml_syntax
eml_io: eml_heap eml_tls
eml_jit: eml_cabi eml_extern eml_lir eml_native eml_runtime eml_sched
eml_lir: eml_extern
eml_native: eml_cabi eml_extern eml_heap eml_lir eml_runtime
eml_prof:
eml_rtlib: eml_runtime
eml_runtime: eml_cabi eml_extern eml_gui eml_heap eml_io eml_prof eml_sched eml_steps eml_tls
eml_sched: eml_heap eml_io eml_prof eml_steps
eml_steps:
eml_syntax: eml_diagnostics eml_extern
eml_test_support: eml_cli eml_clink eml_core_ir eml_diagnostics eml_heap eml_hir eml_io eml_jit eml_lir eml_prof eml_runtime eml_sched eml_syntax eml_types
eml_tls:
eml_types: eml_diagnostics eml_extern eml_hir'

# [features] の節 (空行とコメントを除く)
FEATURES='[eml_cli]
default = ["run", "tls", "gui"]
types = ["dep:eml_types"]
core = ["types", "dep:eml_core_ir", "dep:eml_extern", "dep:eml_lir"]
run = ["core", "dep:eml_aot", "dep:eml_clink", "dep:eml_io", "dep:eml_jit", "dep:eml_native", "dep:eml_prof", "dep:eml_runtime", "dep:eml_sched", "dep:find-msvc-tools", "dep:libc", "dep:rustyline", "dep:windows-sys"]
tls = ["run", "eml_runtime/tls", "eml_io/tls", "dep:eml_tls"]
gui = ["run", "eml_runtime/gui"]
gui-native = ["gui", "dep:eml_gui", "eml_runtime/gui-native"]
[eml_gui]
native = [
    "dep:objc2",
    "dep:objc2-foundation",
    "dep:objc2-app-kit",
    "dep:objc2-core-foundation",
    "dep:cxx",
    "dep:cxx-build",
    "dep:qt-build-utils",
    "dep:windows-collections",
    "dep:windows-core",
    "dep:windows-reference",
    "dep:windows-time",
]
[eml_io]
tls = ["dep:eml_tls"]
[eml_rtlib]
tls = ["eml_runtime/tls"]
gui = ["eml_runtime/gui-native"]
[eml_runtime]
tls = ["dep:eml_tls"]
gui = ["dep:eml_gui"]
gui-native = ["gui", "eml_gui/native"]
[eml_test_support]
default = ["run"]
hir = ["dep:eml_hir", "dep:eml_cli"]
types = ["hir", "dep:eml_types", "eml_cli/types"]
core = ["types", "dep:eml_core_ir", "dep:eml_lir", "eml_cli/core"]
run = ["core", "dep:eml_clink", "dep:eml_io", "dep:eml_jit", "dep:eml_runtime", "dep:eml_heap", "dep:eml_sched", "dep:eml_prof", "eml_cli/run"]'

# eml_cliとeml_test_support以外のcrateが、ほかのworkspaceのcrateから再exportする項目。再exportするのは自分の公開の
# シグネチャの型と、公開の総称な関数を具体化する型だけで、moduleはeml_runtimeの__rtだけである
REEXPORTS='crates/eml_aot/src/lib.rs: pub use eml_native::Failure;
crates/eml_clink/src/lib.rs: pub use eml_cabi::Linked;
crates/eml_clink/src/lib.rs: pub use eml_extern::{CFunction, CHandleType, CLibrary, Os};
crates/eml_jit/src/lib.rs: pub use eml_runtime::image::Options;
crates/eml_lir/src/lib.rs: pub use eml_extern::{FloatBits, Mark, OpRet, Repr, StructId};
crates/eml_runtime/src/gui.rs: pub use eml_gui::{Backend, Script};
crates/eml_runtime/src/image.rs: pub use eml_heap::MaskItem as MaskRow;
crates/eml_runtime/src/lib.rs: pub use eml_heap as __rt;
crates/eml_runtime/src/lib.rs: pub use eml_heap::{HostRef, IoDriver};
crates/eml_runtime/src/lib.rs: pub use eml_sched::config::{CompileMode, Finished, RunConfig, RunStats, Seat};
crates/eml_runtime/src/lib.rs: pub use eml_sched::error::{RunFault, RuntimeError};
crates/eml_runtime/src/mode.rs: pub use eml_heap::{Checked, Fast};
crates/eml_runtime/src/rows/handle.rs: pub use eml_cabi::Dtor;
crates/eml_sched/src/lib.rs: pub use eml_heap::{Control, HostRef, Limits, Stop};'

failed=0

fail() {
  echo "crate-graph: $*" >&2
  failed=1
}

crates() {
  local dir
  for dir in crates/*/; do
    basename "$dir"
  done
}

edges() {
  local c list
  for c in $(crates); do
    list=$(cargo tree -p "$c" -e normal --depth 1 --prefix none --all-features --target all |
      tr -d '\r' | { grep '^eml_' || true; } | sed 's/ .*//' | { grep -vx "$c" || true; } | sort -u | paste -sd' ' -)
    if [ -n "$list" ]; then
      echo "$c: $list"
    else
      echo "$c:"
    fi
  done
}

features() {
  local c
  for c in $(crates); do
    if tr -d '\r' <"crates/$c/Cargo.toml" | grep -q '^\[features\]'; then
      echo "[$c]"
      tr -d '\r' <"crates/$c/Cargo.toml" |
        awk '/^\[features\]/{f=1; next} /^\[/{f=0} f' |
        grep -vE '^[[:space:]]*(#|$)' || true
    fi
  done
}

# 文は1行にまとめてから比べる。rustfmtが複数の行に折った`{..}`の並びも、文の全体として見るためである
reexports() {
  local f
  for f in $(grep -rlE '^[[:space:]]*pub use eml_' crates/*/src | tr -d '\r' |
    { grep -vE '^crates/eml_(cli|test_support)/' || true; }); do
    tr -d '\r' <"$f" | awk -v file="$f" '
      !open && /^[[:space:]]*pub use eml_/ { open = 1; text = "" }
      open {
        text = text " " $0
        if ($0 ~ /;/) {
          gsub(/[[:space:]]+/, " ", text)
          sub(/^ /, "", text)
          gsub(/\{ /, "{", text)
          gsub(/,? \}/, "}", text)
          print file ": " text
          open = 0
        }
      }'
  done | sort
}

if [ "${1:-}" != "--check" ]; then
  echo "EDGES"
  edges
  echo "FEATURES"
  features
  echo "REEXPORTS"
  reexports
  exit 0
fi

# 4つ目の引数は、表のある場所である。既定はこのファイルの表である
compare() {
  local name=$1 table=$2 actual=$3 place=${4:-the table of nix/crate-graph.sh}
  if ! diff -u --label "$name (table)" --label "$name (cargo)" <(printf '%s\n' "$table") <(printf '%s\n' "$actual"); then
    fail "$name differs from its table; edit $place in the same commit"
  fi
}

compare EDGES "$EDGES" "$(edges)"
compare FEATURES "$FEATURES" "$(features)"
compare REEXPORTS "$REEXPORTS" "$(reexports)"

# eml_profに直接依存するcrate。既定のビルドとプロファイル用のビルド (`.cargo/prof.toml`) で別に調べる。eml_cliはファイルを
# 読むために両方で依存する。実行時の閉包からsamplerへの辺は、プロファイル用のビルドにだけある
# (docs/implementation/architecture.mdの「crate の依存関係」)
PROF_DEFAULT='eml_cli
eml_prof'
PROF_PROFILING='eml_cli
eml_prof
eml_runtime
eml_sched
eml_test_support'

dependents() {
  cargo tree "$@" -i eml_prof -e normal --depth 1 --prefix none | tr -d '\r' | sed 's/ .*//' | sort -u
}

compare "eml_prof's dependents (default build)" "$PROF_DEFAULT" "$(dependents)"
compare "eml_prof's dependents (profiling build)" "$PROF_PROFILING" "$(dependents --config .cargo/prof.toml)"

# cargo treeの結果のうち、行頭がPATTERNに合う行の数がWANTに等しいことを調べる
expect_tree() {
  local want=$1 pattern=$2 label=$3 got
  shift 3
  got=$(cargo tree "$@" --target all --prefix none | tr -d '\r' | { grep -cE "$pattern" || true; })
  if [ "$got" -ne "$want" ]; then
    fail "$label: $got lines match $pattern, expected $want"
  fi
}

# cargo treeの結果のうち、行頭がPATTERNに合う行が1つ以上あることを調べる
expect_tree_some() {
  local pattern=$1 label=$2 got
  shift 2
  got=$(cargo tree "$@" --target all --prefix none | tr -d '\r' | { grep -cE "$pattern" || true; })
  if [ "$got" -lt 1 ]; then
    fail "$label: no line matches $pattern"
  fi
}

# shellcheck source=nix/crate-patterns.sh
. nix/crate-patterns.sh

expect_tree 0 '^eml_heap v' "eml_lir reaches eml_heap" -p eml_lir -e normal
expect_tree 0 '^(eml_extern|eml_cabi|eml_tls|eml_gui|cranelift[a-z-]*|eml_lir|eml_runtime|eml_native|eml_jit) v' \
  "eml_sched reaches a crate above it" -p eml_sched -e normal
# eml_stepsはworkspaceのcrateに届かない。木に出るeml_の行は自分の1行だけである
expect_tree 1 '^eml_[a-z_]+ v' "eml_steps reaches a workspace crate" -p eml_steps -e normal
expect_tree 0 '^(cc|cmake|cxx-build|bindgen|nasm|pkg-config) v' "the runtime closure needs a C toolchain" -p eml_runtime -e normal,build
expect_tree 0 "$TOOL" "the runtime closure holds a compiler, an engine or a tool" -p eml_runtime -e normal
expect_tree 0 "$TOOL" "the Tls runtime closure holds a compiler, an engine or a tool" -p eml_runtime -e normal --features eml_runtime/tls
expect_tree 0 "$TOOL" "the Gui runtime closure holds a compiler, an engine or a tool" -p eml_runtime -e normal --features eml_runtime/gui-native
expect_tree 0 "$TOOL" "the Tls and Gui runtime closure holds a compiler, an engine or a tool" \
  -p eml_runtime -e normal --features eml_runtime/tls,eml_runtime/gui-native
# 実行時の閉包のどの組み合わせも、自分のfeatureのTlsとGuiのcrateだけを持つ
expect_tree 0 "$TLS" "the base runtime closure holds a Tls crate" -p eml_runtime -e normal
expect_tree 0 "$GUI" "the base runtime closure holds a Gui crate" -p eml_runtime -e normal
expect_tree 0 "$GUI" "the Tls runtime closure holds a Gui crate" -p eml_runtime -e normal --features eml_runtime/tls
expect_tree_some '^eml_tls v' "the Tls runtime closure lacks eml_tls" -p eml_runtime -e normal --features eml_runtime/tls
expect_tree 0 "$TLS" "the Gui runtime closure holds a Tls crate" -p eml_runtime -e normal --features eml_runtime/gui-native
expect_tree_some '^eml_gui v' "the Gui runtime closure lacks eml_gui" -p eml_runtime -e normal --features eml_runtime/gui-native
# 実行系のライブラリの4つの変種も同じである。どの変種も、コンパイラもエンジンもツールも持たず、featureのない軸の
# TlsやGuiのcrateを持たない (docs/implementation/architecture.mdの「crate の依存関係」)
expect_tree 0 "$TOOL" "the base library holds a compiler, an engine or a tool" -p eml_rtlib -e normal
expect_tree 0 "$TOOL" "the tls library holds a compiler, an engine or a tool" -p eml_rtlib -e normal --features eml_rtlib/tls
expect_tree 0 "$TOOL" "the gui library holds a compiler, an engine or a tool" -p eml_rtlib -e normal --features eml_rtlib/gui
expect_tree 0 "$TOOL" "the tls and gui library holds a compiler, an engine or a tool" -p eml_rtlib -e normal --features eml_rtlib/tls,eml_rtlib/gui
expect_tree 0 "$TLS" "the base library holds a Tls crate" -p eml_rtlib -e normal
expect_tree 0 "$GUI" "the base library holds a Gui crate" -p eml_rtlib -e normal
expect_tree 0 "$GUI" "the tls library holds a Gui crate" -p eml_rtlib -e normal --features eml_rtlib/tls
expect_tree_some '^eml_tls v' "the tls library lacks eml_tls" -p eml_rtlib -e normal --features eml_rtlib/tls
expect_tree 0 "$TLS" "the gui library holds a Tls crate" -p eml_rtlib -e normal --features eml_rtlib/gui
expect_tree_some '^eml_gui v' "the gui library lacks eml_gui" -p eml_rtlib -e normal --features eml_rtlib/gui
expect_tree 0 '^eml_io feature "tls"' "a library enables eml_io/tls" -p eml_rtlib -e features --features eml_rtlib/tls,eml_rtlib/gui -i eml_io
# eml_runtimeのtlsはeml_ioのtlsを有効にしない。`tls.localhost`の終端はツールのテストの道具で、eml_cliが有効にする
expect_tree 0 '^eml_io feature "tls"' "eml_runtime/tls enables eml_io/tls" -p eml_runtime -e features --features eml_runtime/tls -i eml_io
got=$(cargo tree -p eml_cli -e features -i eml_io --target all --prefix none | tr -d '\r' | { grep -cE '^eml_io feature "tls"' || true; })
if [ "$got" -lt 1 ]; then
  fail "eml_cli does not enable eml_io/tls"
fi

# eml_rtlibは記号だけのcrateで、`eml_app`の宣言と`main`だけを持つ。`extern "C"`は宣言のblockと`main`の2つ、
# 名前で書き出すのは`main`の1つである (docs/implementation/architecture.mdの「crate の依存関係」)
if [ "$(grep -c 'extern "C"' crates/eml_rtlib/src/lib.rs)" -ne 2 ] ||
  [ "$(grep -c 'no_mangle\|export_name' crates/eml_rtlib/src/lib.rs)" -ne 1 ]; then
  fail "crates/eml_rtlib/src/lib.rs is not the declaration of eml_app and main alone"
fi

# ABIの識別子の後半は、`crates/eml_runtime/build.rs`の表CLOSUREのcrateのソースの要約である。表は、すべてのfeatureで、
# 既定のビルドとプロファイル用のビルドのどちらでも、`eml_rtlib`からnormalとbuildの辺で届くworkspaceのcrateと同じで
# なければならない。要約は各crateの直下の`tests`、`examples`、`benches`を読まないので、要約が読むファイルは、そこの
# ファイルを取り込んではならない (docs/spec/native.mdの「ABIの識別子」)
closure_table=$(tr -d '\r' <crates/eml_runtime/build.rs |
  awk '/^const CLOSURE/{f=1; next} f && /^\];/{f=0} f' | sed -n 's/^ *"\([a-z_]*\)",$/\1/p' | sort)
closure_tree() {
  cargo tree "$@" -p eml_rtlib -e normal,build --all-features --target all --prefix none | tr -d '\r' |
    { grep '^eml_' || true; } | sed 's/ .*//' | sort -u
}
compare "the runtime closure (default build)" "$closure_table" "$(closure_tree)" "CLOSURE of crates/eml_runtime/build.rs"
compare "the runtime closure (profiling build)" "$closure_table" "$(closure_tree --config .cargo/prof.toml)" \
  "CLOSURE of crates/eml_runtime/build.rs"
for name in $closure_table; do
  if find "crates/$name" -mindepth 1 \( -name '.*' -o -path "crates/$name/tests" -o -path "crates/$name/examples" \
    -o -path "crates/$name/benches" \) -prune -o -type f -print0 |
    xargs -0 grep -nE '(include(_str|_bytes)?!|#\[path).*\.\./(tests|examples|benches)/'; then
    fail "a hashed file of crates/$name includes a file under tests/, examples/ or benches/"
  fi
  # 要約はcrateの直下を見張らないので、build scriptはcargoに見つけさせず、見張る`Cargo.toml`で名指す
  declared=0
  if tr -d '\r' <"crates/$name/Cargo.toml" | grep -qx 'build = "build.rs"'; then
    declared=1
  fi
  present=0
  if [ -e "crates/$name/build.rs" ]; then
    present=1
  fi
  if [ "$declared" != "$present" ]; then
    fail "crates/$name: build.rs must exist exactly when its Cargo.toml has the line build = \"build.rs\""
  fi
done

# externの表の葉のcrateと、コードを実行できるようにする道を持たないコード生成器は`unsafe`を書かない。
# `lib.rs`が`#![forbid(unsafe_code)]`を持ち、どのファイルも`allow(unsafe_code)`を書かない
# (コード生成器はdocs/spec/lir.mdの「エンジンの約束」のR-18)
FORBID='eml_extern eml_native eml_aot'
for name in $FORBID; do
  if ! grep -q '^#!\[forbid(unsafe_code)\]$' "crates/$name/src/lib.rs"; then
    fail "crates/$name/src/lib.rs lacks #![forbid(unsafe_code)]"
  fi
  if grep -rn 'allow(unsafe_code)' "crates/$name/src"; then
    fail "crates/$name/src allows unsafe_code"
  fi
done

# eml_schedはエントリのstubもネイティブのコードとの境も持たない。eml_fatalを名指さず、extern "C"の関数もasm!も書かない
if grep -rn 'eml_fatal' crates/eml_sched/src; then
  fail "crates/eml_sched/src names eml_fatal"
fi
if grep -rn 'extern "C" fn\|asm!' crates/eml_sched/src; then
  fail "crates/eml_sched/src has an extern \"C\" fn or asm!"
fi

exit "$failed"
