#!/usr/bin/env bash
# プロファイル用のビルドのバイナリで、SIGPROFのハンドラ`eml_prof_on_sigprof`から届く関数を逆アセンブルでたどり、
# シグナルの文脈で呼んでよいものだけに届くことを確かめる (docs/spec/profile.mdの「信頼の一覧」のPR-3、
# docs/implementation/testing.mdの「`eml_prof`の検証」)。
# 使い方: nix/prof-handler.sh [--test-binary]
# 引数なしは`eml` (target/prof/release/eml) を、--test-binaryは`eml_prof`のreleaseの結合テストのバイナリを組んで調べる。
# 呼ばれる関数の一覧、memcpy、memset、memmoveの結び方、各関数のスタックの調整を書き出し、次のどれかで失敗する。
# - 直接の呼び先の名前が`eml_prof::`、`<eml_prof::`、`core::` (`core::panicking`を除く)、`<core::`で始まらない。aarch64の
#   Linuxでは、バイナリの中に定義したoutline-atomicsの補助も許し、それが何も呼ばないことと、それを呼ぶ所が1つだけで
#   あることを求める (ハンドラの読み書きして足す操作は`foreign`の1つだけである)
# - 間接の呼び出しか飛び越しの先が、memcpy、memset、memmoveを名指す動的な再配置を持つGOTの枠でない。aarch64のLinuxでは、
#   `memcpy@plt`、`memset@plt`、`memmove@plt`への直接の呼び出しを、その記号の呼び出しとして終わりにする (再配置がなければ失敗)。
#   Mach-Oでは、届く呼び出しの枠が`__la_symbol_ptr` (遅れた結び) でもない
# - 動的な節が`BIND_NOW`を持たない (持てば、`JUMP_SLOT`と`GLOB_DAT`のどちらの枠も読み込みの時に結ばれる)。届かない枠は縛らない
# - 届く関数のどれかのスタックの調整の和か、最も深い道の調整の和が4096バイト以上である
# macOSのMach-Oでは、`xcrun llvm-objdump -d --no-show-raw-insn --demangle`の逆アセンブルと`xcrun dyld_info -fixups`の
# 結びの表を、上のELFの形に直してから同じ規則で調べる。`__stubs`の入口への呼び出しは、入口が読む枠を通る間接の呼び出し
# に直し、その枠がmemcpy、memset、memmoveのどれに結ばれるかは`dyld_info`の表から読む。遅れた結びの行
# (`__la_symbol_ptr`) と読めない行は、3つを名指すものがあれば、道が呼ばなくても失敗とする (プロファイル用のビルドは
# aarch64のmacOSでチェーンされた結びを使う)。
set -euo pipefail

cd "$(dirname "$0")/.."

# devShellの`xcrun`はnixpkgsのxcbuildの代わりで、`DEVELOPER_DIR`もnixのSDKを指すので、どちらの道具も見つけない。
# そのため、システムの`xcrun`を、この2つの変数を外して呼ぶ
xc() {
  env -u DEVELOPER_DIR -u SDKROOT /usr/bin/xcrun "$@"
}

if [ "$(uname -s)" = Darwin ]; then
  macho=1
  for tool in llvm-objdump dyld_info; do
    if ! xc --find "$tool" > /dev/null 2>&1; then
      echo "prof-handler: the system xcrun cannot find $tool (Xcode's command line tools have it)" >&2
      exit 1
    fi
  done
else
  macho=
  for tool in objdump nm; do
    if ! command -v "$tool" > /dev/null; then
      echo "prof-handler: $tool is not on PATH (the dev shell has it; on CI's Linux runners it comes with binutils)" >&2
      exit 1
    fi
  done
fi

case "${1:-}" in
  --test-binary)
    binary=$(cargo test --color never --release --no-run --config .cargo/prof.toml --target-dir target/prof -p eml_prof --test integration 2>&1 |
      sed -n 's/^ *Executable .*(\(.*\))$/\1/p')
    ;;
  "")
    cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof
    binary=target/prof/release/eml
    ;;
  *)
    echo "usage: nix/prof-handler.sh [--test-binary]" >&2
    exit 2
    ;;
esac
if [ -z "$binary" ] || [ ! -f "$binary" ]; then
  echo "prof-handler: no binary was built" >&2
  exit 1
fi
echo "binary: $binary"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [ -n "$macho" ]; then
  xc llvm-objdump -d --no-show-raw-insn --demangle "$binary" > "$work/macho-disassembly"
  xc dyld_info -fixups "$binary" > "$work/macho-fixups"
  # 失敗した時に、読み違えた所を見つけられるよう、2つの出力の抜粋を書く
  macho_dump() {
    {
      echo "--- llvm-objdump: the handler"
      awk '/^[0-9a-f]+ <_?eml_prof_on_sigprof>:$/ { on = 1; n = 0 } on { print; if (++n >= 80) on = 0 }' "$work/macho-disassembly"
      echo "--- llvm-objdump: the sections and the stubs"
      grep '^Disassembly of section' "$work/macho-disassembly"
      awk '/^Disassembly of section __TEXT,__stubs/ { on = 1; n = 0 } on { print; if (++n >= 40) on = 0 }' "$work/macho-disassembly"
      echo "--- dyld_info -fixups: the head and the rows of memcpy, memset and memmove"
      head -n 12 "$work/macho-fixups"
      grep -E 'mem(cpy|set|move)' "$work/macho-fixups" || true
    } >&2
  }
  awk -f /dev/stdin "$work/macho-disassembly" "$work/macho-disassembly" > "$work/disassembly" <<'MACHO'
function hexval(s,    n, i, c) {
  sub(/^0x/, "", s)
  n = 0
  for (i = 1; i <= length(s); i++) {
    c = index("0123456789abcdef", tolower(substr(s, i, 1)))
    if (c == 0) return -1
    n = n * 16 + c - 1
  }
  return n
}
function tohex(n,    s, d) {
  if (n == 0) return "0"
  s = ""
  while (n > 0) {
    d = n % 16
    s = substr("0123456789abcdef", d + 1, 1) s
    n = (n - d) / 16
  }
  return s
}
# 16進の文字列の鍵: 0xと先頭の0を落とす
function key(s) {
  s = tolower(s)
  sub(/^0x/, "", s)
  sub(/^0+/, "", s)
  return s
}
# Mach-Oの記号の先頭の`_`を1つ落とす
function plain(n) {
  if (n ~ /^_[A-Za-z]/) sub(/^_/, "", n)
  return n
}
# `0x1000 <_name+0x10>`の名前だけを直す
function fix(ops,    i, pre, rest, off) {
  i = index(ops, "<")
  if (i == 0) return ops
  pre = substr(ops, 1, i - 1)
  rest = substr(ops, i + 1)
  sub(/>[^>]*$/, "", rest)
  off = ""
  if (rest ~ /\+0x[0-9a-f]+$/) {
    off = rest
    sub(/^.*\+/, "+", off)
    sub(/\+0x[0-9a-f]+$/, "", rest)
  }
  return pre "<" plain(rest) off ">"
}
FNR == 1 { section = "" }
/^Disassembly of section / {
  section = $0
  next
}
section ~ /__TEXT,__stubs/ && /^[ \t]*[0-9a-f]+:[ \t]/ {
  text = $0
  address = text
  sub(/^[ \t]*/, "", address)
  sub(/:.*/, "", address)
  sub(/^[ \t]*[0-9a-f]+:[ \t]*/, "", text)
  sub(/[ \t]*;.*/, "", text)
  mnemonic = text
  sub(/[ \t].*/, "", mnemonic)
  ops = text
  sub(/^[^ \t]+[ \t]*/, "", ops)
  if (FNR == NR) {
    if (mnemonic == "adrp") {
      start = key(address)
      value = ops
      sub(/^[^,]*, */, "", value)
      sub(/[ \t].*/, "", value)
      stubpage = hexval(value)
    } else if (mnemonic == "ldr" && start != "") {
      offset = 0
      if (ops ~ /#/) {
        offset = ops
        sub(/^.*#/, "", offset)
        sub(/\].*/, "", offset)
        offset = offset ~ /^0x/ ? hexval(offset) : offset + 0
      }
      stubslot[start] = tohex(stubpage + offset)
      start = ""
    }
  }
  next
}
FNR == NR { next }
section !~ /__TEXT,__text/ { next }
/^[0-9a-f]+ <.*>:$/ {
  label = $0
  sub(/^[0-9a-f]+ </, "", label)
  sub(/>:$/, "", label)
  address = $0
  sub(/ .*/, "", address)
  print address " <" plain(label) ">:"
  next
}
/^[ \t]*[0-9a-f]+:[ \t]/ {
  text = $0
  address = text
  sub(/^[ \t]*/, "", address)
  sub(/:.*/, "", address)
  sub(/^[ \t]*[0-9a-f]+:[ \t]*/, "", text)
  sub(/[ \t]*;.*/, "", text)
  mnemonic = text
  sub(/[ \t].*/, "", mnemonic)
  ops = text
  sub(/^[^ \t]+[ \t]*/, "", ops)
  if (mnemonic == "bl" || mnemonic == "b") {
    to = ops
    sub(/[ \t].*/, "", to)
    if (key(to) in stubslot) {
      kind = (mnemonic == "bl") ? "call" : "jmp"
      printf "  %s:\t%s *0x0(%%rip)        # 0x%s\n", address, kind, stubslot[key(to)]
      next
    }
    if (ops !~ /</) ops = ops " <unknown " to ">"
  }
  if (ops ~ /^\[[a-z0-9]+\]$/ || ops ~ /, \[[a-z0-9]+\]$/) sub(/\]$/, ", #0]", ops)
  printf "  %s:\t%s %s\n", address, mnemonic, fix(ops)
}
MACHO
  # 結びの表の行 (`segment section address type target`) を、`objdump -R`の形に直す
  awk '
  /0x[0-9a-fA-F]+/ {
    address = ""
    for (i = 1; i <= NF; i++) if ($i ~ /^0x[0-9a-fA-F]+$/) { address = $i; break }
    target = ""
    for (i = NF; i >= 1; i--) if ($i ~ /(^|\/)_[A-Za-z0-9_$.]+$/) { target = $i; break }
    if (address == "" || target == "") next
    sub(/^.*\//, "", target)
    sub(/^_/, "", target)
    address = tolower(address)
    sub(/^0x/, "", address)
    # 遅れた結び、読み込みの時の結び (`bind`)、どちらとも読めない行を分ける。読めない行は読み込みの時の結びとしない
    if ($0 ~ /la_symbol_ptr|lazy/) type = "R_MACHO_JUMP_SLOT"
    else if ($0 ~ /(^|[ \t])bind([ \t]|$)/) type = "R_MACHO_GLOB_DAT"
    else type = "R_MACHO_UNKNOWN"
    print address " " type " " target
  }' "$work/macho-fixups" > "$work/relocations"
  if ! grep -q '^[0-9a-f]* <eml_prof_on_sigprof>:$' "$work/disassembly"; then
    echo "prof-handler: $binary has no eml_prof_on_sigprof" >&2
    macho_dump
    exit 1
  fi
  echo "dyld_info -fixups, the rows naming memcpy, memset or memmove:"
  grep -E '_mem(cpy|set|move)([^A-Za-z0-9_]|$)' "$work/macho-fixups" | sed 's/^ */  /' || true
  # 3つを名指す行は、すべて読み込みの時の結びと読めなければならない。道が呼ばなくても、遅れた結びの行は失敗とする
  # (プロファイル用のビルドはaarch64のmacOSでチェーンされた結びを使い、遅れた枠を持たない)
  rows=$(grep -cE '_mem(cpy|set|move)([^A-Za-z0-9_]|$)' "$work/macho-fixups" || true)
  bound=$(grep -cE ' R_MACHO_GLOB_DAT (memcpy|memset|memmove)$' "$work/relocations" || true)
  if [ "$rows" != "$bound" ]; then
    echo "prof-handler: $rows rows of dyld_info name memcpy, memset or memmove but $bound of them read as bound at load (a lazy or unclassified row fails)" >&2
    macho_dump
    exit 1
  fi
else
  objdump -d --no-show-raw-insn -C "$binary" > "$work/disassembly"
  objdump -R "$binary" > "$work/relocations"

  if ! grep -q '^[0-9a-f]* <eml_prof_on_sigprof>:$' "$work/disassembly"; then
    echo "prof-handler: $binary has no eml_prof_on_sigprof" >&2
    exit 1
  fi

  # 動的な節の`FLAGS`の`DF_BIND_NOW` (0x8) か`FLAGS_1`の`DF_1_NOW` (0x1) がなければ、GOTの枠は読み込みの時に結ばれない
  flags=$(objdump -p "$binary" | sed -n 's/^ *FLAGS  *\(0x[0-9a-f]*\)$/\1/p')
  flags_1=$(objdump -p "$binary" | sed -n 's/^ *FLAGS_1  *\(0x[0-9a-f]*\)$/\1/p')
  if (((${flags:-0} & 0x8) == 0 && (${flags_1:-0} & 0x1) == 0)); then
    echo "prof-handler: the dynamic section has no BIND_NOW (FLAGS ${flags:-none}, FLAGS_1 ${flags_1:-none})" >&2
    exit 1
  fi
  echo "bind now: FLAGS ${flags:-none}, FLAGS_1 ${flags_1:-none}"
fi

# 1つのawkで、再配置の表を読み、逆アセンブルを関数ごとに分け、ハンドラから届く関数をたどる。gawkにしかない機能は使わない
awk -v relocations="$work/relocations" '
function hex(s,    n, i, c) {
  sub(/^0x/, "", s)
  n = 0
  for (i = 1; i <= length(s); i++) {
    c = index("0123456789abcdef", tolower(substr(s, i, 1)))
    if (c == 0) return -1
    n = n * 16 + c - 1
  }
  return n
}
# 逆アセンブルの`<名前+0x10>`の名前
function target(ops,    s) {
  s = ops
  sub(/^[^<]*</, "", s)
  sub(/>[^>]*$/, "", s)
  sub(/\+0x[0-9a-f]+$/, "", s)
  return s
}
function allowed(name) {
  if (name == "eml_prof_on_sigprof") return 1
  if (name ~ /^(<)?eml_prof::/) return 1
  if (name ~ /^core::panicking/) return 0
  if (name ~ /^(<)?core::/) return 1
  return helper(name)
}
function helper(name) {
  return name ~ /^__aarch64_(cas|swp|ldadd|ldclr|ldeor|ldset)(1|2|4|8|16)_(relax|acq|rel|acq_rel|sync)$/ ||
    name ~ /^compiler_builtins::aarch64_linux::/
}
function fail(message) {
  print "prof-handler: " message > "/dev/stderr"
  failed = 1
}
# 関数`f`から最も深い道のスタックの調整の和
function depth(f,    k, d, best) {
  if (f in memo) return memo[f]
  if (f in open) return 0
  open[f] = 1
  best = 0
  for (k = 1; k <= ncallees[f]; k++) {
    d = depth(callee[f, k])
    if (d > best) best = d
  }
  delete open[f]
  memo[f] = frame[f] + best
  return memo[f]
}
BEGIN {
  while ((getline line < relocations) > 0) {
    if (line !~ /^[0-9a-f]+ +R_/) continue
    split(line, field, /[ \t]+/)
    symbol = field[3]
    sub(/@.*/, "", symbol)
    slot[hex(field[1])] = symbol
    if (symbol ~ /^(memcpy|memset|memmove)$/) {
      bound[symbol] = bound[symbol] sprintf("  %s at the slot %s", field[2], field[1])
    }
    kind[hex(field[1])] = field[2]
  }
}
/^[0-9a-f]+ <.*>:$/ {
  current = $0
  sub(/^[0-9a-f]+ </, "", current)
  sub(/>:$/, "", current)
  defined[current] = 1
  frame[current] += 0
  delete page
  delete got
  next
}
current != "" && /^ *[0-9a-f]+:\t/ {
  address = $0
  sub(/^ */, "", address)
  sub(/:.*/, "", address)
  text = $0
  sub(/^[^\t]*\t/, "", text)
  while (text ~ /^(notrack|bnd|rep|lock) /) sub(/^[a-z]+ +/, "", text)
  mnemonic = text
  sub(/[ \t].*/, "", mnemonic)
  ops = text
  sub(/^[^ \t]+[ \t]*/, "", ops)
  # スタックの調整
  if (mnemonic == "sub" && ops ~ /^\$0x[0-9a-f]+,%rsp$/) {
    size = ops
    sub(/^\$/, "", size)
    sub(/,.*/, "", size)
    adjust(hex(size))
  } else if (mnemonic == "sub" && ops ~ /^sp, sp, #/) {
    size = ops
    sub(/^sp, sp, #/, "", size)
    shift = size ~ /lsl #12/ ? 4096 : 1
    sub(/[ ,].*/, "", size)
    adjust((size ~ /^0x/ ? hex(size) : size + 0) * shift)
  } else if (ops ~ /\[sp, #-[0-9]+\]!$/) {
    size = ops
    sub(/^.*\[sp, #-/, "", size)
    sub(/\]!$/, "", size)
    adjust(size + 0)
  }
  # aarch64のGOTの読み: adrpが頁を、ldrがその中の枠を置く
  if (mnemonic == "adrp") {
    register = ops
    sub(/,.*/, "", register)
    value = ops
    sub(/^[^,]*, */, "", value)
    sub(/ .*/, "", value)
    page[register] = hex(value)
    delete got[register]
  } else if (mnemonic == "ldr" && ops ~ /^x[0-9]+, \[x[0-9]+, #[0-9a-fx]+\]$/) {
    register = ops
    sub(/,.*/, "", register)
    base = ops
    sub(/^[^[]*\[/, "", base)
    sub(/,.*/, "", base)
    offset = ops
    sub(/^.*#/, "", offset)
    sub(/\]$/, "", offset)
    if (base in page) got[register] = page[base] + (offset ~ /^0x/ ? hex(offset) : offset + 0)
    else delete got[register]
  }
  # 呼び出しと飛び越し
  direct = mnemonic ~ /^(call|callq|bl|jmp|jmpq|b|j[a-z]+|b\.[a-z]+|cbz|cbnz|tbz|tbnz)$/ && ops ~ /<.*>/ && ops !~ /^\*/
  indirect = mnemonic ~ /^(call|callq|jmp|jmpq)$/ && ops ~ /^\*/ || mnemonic ~ /^(blr|br|braa|blraa|braaz|blraaz)$/
  if (direct) {
    to = target(ops)
    if (to != current) {
      n = ++nedges[current]
      edge[current, n] = to
      site[current, n] = address
    }
  } else if (indirect) {
    n = ++nindirect[current]
    if (ops ~ /\(%rip\)/ && ops ~ /# [0-9a-f]+/) {
      at = ops
      sub(/^.*# /, "", at)
      sub(/ .*/, "", at)
      indirect_slot[current, n] = hex(at)
    } else if (mnemonic ~ /^(blr|br)$/ && (ops in got)) {
      indirect_slot[current, n] = got[ops]
    } else {
      indirect_slot[current, n] = -1
    }
    indirect_text[current, n] = address ": " text
  }
}
function adjust(size) {
  frame[current] += size
}
END {
  queue[1] = "eml_prof_on_sigprof"
  nqueue = 1
  seen["eml_prof_on_sigprof"] = 1
  helper_sites = 0
  for (head = 1; head <= nqueue; head++) {
    f = queue[head]
    if (!(f in defined)) {
      fail("the callee " f " is not defined in the binary")
      continue
    }
    if (!allowed(f)) fail("the handler reaches " f)
    if (frame[f] >= 4096) fail(sprintf("%s adjusts the stack by %d bytes", f, frame[f]))
    if (helper(f) && (nedges[f] > 0 || nindirect[f] > 0)) fail("the outline-atomics helper " f " calls something")
    for (k = 1; k <= nindirect[f]; k++) {
      s = indirect_slot[f, k]
      if (s < 0 || !((s in slot) && slot[s] ~ /^(memcpy|memset|memmove)$/)) {
        fail("an indirect call or jump that is not through a GOT slot of memcpy, memset or memmove: " f " at " indirect_text[f, k])
      } else if (kind[s] == "R_MACHO_JUMP_SLOT") {
        fail("a reached call of " slot[s] " goes through a lazy slot (__la_symbol_ptr): " f " at " indirect_text[f, k])
      }
    }
    ncallees[f] = 0
    for (k = 1; k <= nedges[f]; k++) {
      to = edge[f, k]
      if (to ~ /^(memcpy|memset|memmove)@plt$/) {
        name = to
        sub(/@plt$/, "", name)
        if (!(name in bound)) fail("a call of " to " but no relocation names " name)
        plt_called[name] = 1
        continue
      }
      if (helper(to)) helper_sites++
      if (!((f, to) in linked)) {
        linked[f, to] = 1
        callee[f, ++ncallees[f]] = to
      }
      if (!(to in seen)) {
        seen[to] = 1
        queue[++nqueue] = to
      }
    }
  }
  if (helper_sites > 1) fail(sprintf("%d call sites of outline-atomics helpers are reachable; foreign is the only read-modify-write", helper_sites))
  print "callees (stack adjustment in bytes, name):"
  for (head = 1; head <= nqueue; head++) printf "  %6d  %s\n", frame[queue[head]], queue[head]
  print "memcpy, memset and memmove:"
  for (k = 1; k <= 3; k++) {
    name = k == 1 ? "memcpy" : k == 2 ? "memset" : "memmove"
    used = 0
    for (head = 1; head <= nqueue; head++) {
      for (j = 1; j <= nindirect[queue[head]]; j++) {
        s = indirect_slot[queue[head], j]
        if ((s in slot) && slot[s] == name) used = 1
      }
    }
    if (name in plt_called) used = 1
    printf "  %s:%s%s\n", name, (name in bound) ? bound[name] : "  no relocation", used ? " (called by the handler'"'"'s path)" : " (not called by the handler'"'"'s path)"
  }
  total = depth("eml_prof_on_sigprof")
  printf "deepest path: %d bytes of stack adjustments\n", total
  if (total >= 4096) fail(sprintf("the deepest path adjusts the stack by %d bytes", total))
  exit failed
}
' "$work/disassembly" || {
  status=$?
  if [ -n "$macho" ]; then macho_dump; fi
  exit "$status"
}
