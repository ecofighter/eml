#!/usr/bin/env bash
# JT-1 review fixes (F-3, F-4): apply each mutant to crates/eml_native/src (one or two files), run the pin,
# restore src with git checkout. With OLD=1 the pins under test are the earlier ones (from the index).
set -u
cd /home/arakaki/Projects/eml
R=crates/eml_native/src/lower/rc.rs
M=crates/eml_native/src/mem.rs
D=crates/eml_native/src/lower/data.rs
T=crates/eml_native/src/thunk.rs
PIN_P='test(placement::heap_stores_have_three_sites)'
PIN_R='test(rc::the_inline_store_is_dominated_by_the_local_range_compare)'
run() { # name, filter, then pairs: file perl-expr ...
  local name=$1 filter=$2; shift 2
  local files=()
  while [ $# -gt 0 ]; do perl -0pi -e "$2" "$1"; files+=("$1"); shift 2; done
  if git --no-pager diff --no-ext-diff --quiet -- "${files[@]}"; then echo "MUTANT $name: NOT APPLIED"; return; fi
  echo "=== MUTANT $name (${files[*]})"; git --no-pager diff --no-ext-diff -U0 -- "${files[@]}" | grep '^[-+][^-+]'
  bash .git/nc-keep/jt/dev.sh cargo nextest run -p eml_native --test integration --no-fail-fast -E "$filter" 2>&1 | grep -E '^\s+(PASS|FAIL|SIGSEGV|SIGABRT|TIMEOUT)|Summary|error(\[|:)|panicked|assertion' | head -12
  git checkout -- "${files[@]}"
}
NEW="${ONLY_NEW:-0}"
run P6-a-helper-in-mem-calls-store_rc-bare "$PIN_P" \
  $M 's/(\/\/\/ `BigInt`か`Float`の箱)/pub fn store_rc_again(b: &mut FunctionBuilder, obj: Value, rc: Value) {\n    store_rc(b, obj, rc);\n}\n\n$1/' \
  $R 's/(    mem::store_rc\(b, w, next\);\n)/$1    mem::store_rc_again(b, w, next);\n/'
run P7-store_field-imported-and-called-bare "$PIN_P" \
  $R 's/use crate::mem;\n/use crate::mem;\nuse crate::mem::store_field;\n/; s/(    mem::store_rc\(b, w, next\);\n)/$1    store_field(b, w, 0, 0, next);\n/'
run D6-the-span-widened "$PIN_R" $M 's/biased, i64::from\(span\)\)/biased, i64::from(u32::MAX))/'
run D7-the-bias-zero "$PIN_R" $M 's/iadd_imm_s\(rc, -i64::from\(bias\)\)/iadd_imm_s(rc, 0 * i64::from(bias))/'
run D8-both-edges-to-the-store "$PIN_R" $R 's/b\.ins\(\)\.brif\(is_local, fast, &\[\], other, &\[\]\);/b.ins().brif(is_local, fast, &[], fast, &[]);/'
if [ "$NEW" = 1 ]; then echo "=== src:"; git --no-pager diff --no-ext-diff --stat -- 'crates/*/src'; echo "(end)"; exit 0; fi
run D1-store-on-the-false-edge "$PIN_R" $R 's/b\.ins\(\)\.brif\(is_local, fast, &\[\], other, &\[\]\);/b.ins().brif(is_local, other, &[], fast, &[]);/'
run D2-store-reached-from-the-slow-branch "$PIN_R" $R 's/b\.ins\(\)\.brif\(rc, call, &\[\], done, &\[\]\);/b.ins().brif(rc, call, &[], fast, &[]);/'
run D3-signed-compare "$PIN_R" $M 's/IntCC::UnsignedLessThan, biased/IntCC::SignedLessThan, biased/'
run D4-store-a-constant "$PIN_R" $R 's/mem::store_rc\(b, w, next\);/let k = b.ins().iconst(cranelift_codegen::ir::types::I32, 1);\n    mem::store_rc(b, w, k);/'
run D5-store-before-the-compare "$PIN_R" $R 's/(    let is_local = local\(b, rc\);\n)/    let early = b.ins().iadd_imm_s(rc, delta);\n    mem::store_rc(b, w, early);\n$1/'
run P1-a-fourth-field-store-site "$PIN_P" $D 's/(            self\.store\(w, shape\.scanned, position, value\);\n)/$1$1/'
run P2-a-new-store-helper-in-mem "$PIN_P" $M 's/(\/\/\/ `BigInt`か`Float`の箱)/pub fn store_meta(b: &mut FunctionBuilder, obj: Value, v: Value) {\n    b.ins().store(MemFlagsData::trusted(), v, obj, 0);\n}\n\n$1/'
run P3-a-second-count-store-call "$PIN_P" $R 's/(    mem::store_rc\(b, w, next\);\n)/$1$1/'
run P4-thunk-stores-outside-argv "$PIN_P" $T 's/b\.ins\(\)\.store\(flags, value, argv, 8 \* i as i32\);/b.ins().store(flags, value, entry, 8 * i as i32);/'
run P5-the-reuse-site-removed "$PIN_P" $D 's/            if !skip \{\n                self\.store\(at, shape\.scanned, position, value\);\n            \}/            let _ = (skip, at, position, value);/'
echo "=== src after all mutants:"; git --no-pager diff --no-ext-diff --stat -- 'crates/*/src'; echo "(end)"
