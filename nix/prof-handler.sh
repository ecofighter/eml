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
# - 間接の呼び出しか飛び越しの先が、memcpy、memset、memmoveを名指す動的な再配置を持つGOTの枠でない
# - 動的な節が`BIND_NOW`を持たないか、3つのどれかに`.rela.plt`の再配置がある (遅れた結び)
# - 届く関数のどれかのスタックの調整の和か、最も深い道の調整の和が4096バイト以上である
# Mach-Oの半分はまだない。macOSでは、そう書いて0で終わる。
set -euo pipefail

cd "$(dirname "$0")/.."

if [ "$(uname -s)" = Darwin ]; then
  echo "prof-handler: the Mach-O half of this check is not written yet"
  exit 0
fi

for tool in objdump nm; do
  if ! command -v "$tool" > /dev/null; then
    echo "prof-handler: $tool is not on PATH (the dev shell has it; on CI's Linux runners it comes with binutils)" >&2
    exit 1
  fi
done

case "${1:-}" in
  --test-binary)
    binary=$(cargo test --release --no-run --config .cargo/prof.toml --target-dir target/prof -p eml_prof --test integration 2>&1 |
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
      if (field[2] ~ /JUMP_SLOT/) fail(symbol " is bound lazily through .rela.plt")
    }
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
      }
    }
    ncallees[f] = 0
    for (k = 1; k <= nedges[f]; k++) {
      to = edge[f, k]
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
    printf "  %s:%s%s\n", name, (name in bound) ? bound[name] : "  no relocation", used ? " (called by the handler'"'"'s path)" : " (not called by the handler'"'"'s path)"
  }
  total = depth("eml_prof_on_sigprof")
  printf "deepest path: %d bytes of stack adjustments\n", total
  if (total >= 4096) fail(sprintf("the deepest path adjusts the stack by %d bytes", total))
  exit failed
}
' "$work/disassembly"
