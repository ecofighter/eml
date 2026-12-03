#!/usr/bin/env bash
# JT-1 part 1: apply each mutant to crates/eml_native/src, run the pin, restore src with git checkout.
set -u
cd /home/arakaki/Projects/eml
R=crates/eml_native/src/lower/rc.rs
M=crates/eml_native/src/mem.rs
D=crates/eml_native/src/lower/data.rs
T=crates/eml_native/src/thunk.rs
PIN_P='test(placement::heap_stores_have_three_sites)'
PIN_R='test(rc::the_inline_store_is_dominated_by_the_local_range_compare)'
run() { # name, filter, file, perl-expr
  local name=$1 filter=$2 file=$3 expr=$4
  perl -0pi -e "$expr" "$file"
  if git --no-pager diff --no-ext-diff --quiet -- "$file"; then echo "MUTANT $name: NOT APPLIED"; return; fi
  echo "=== MUTANT $name ($file)"; git --no-pager diff --no-ext-diff -U0 -- "$file" | grep '^[-+][^-+]'
  bash .git/nc-keep/jt/dev.sh cargo nextest run -p eml_native --test integration --no-fail-fast -E "$filter" 2>&1 | grep -E '^\s+(PASS|FAIL|SIGSEGV|TIMEOUT)|Summary|error(\[|:)|panicked|assertion' | head -12
  git checkout -- "$file"
}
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
