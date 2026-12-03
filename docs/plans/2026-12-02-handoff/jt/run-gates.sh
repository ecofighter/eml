#!/usr/bin/env bash
# The Steward's gate run on the staged tree: G of plan 7.3.1 and the standing checks, raw outputs kept.
# Usage: bash run-gates.sh <out-dir-name> [extra line IDs: timing=<nextest args> miri-vm miri-nrt asan-nrt asan-native tsan-sched tsan-nrt cross]
R=/home/arakaki/Projects/eml; J=$R/.git/nc-keep/jt; O=$J/$1; shift; mkdir -p "$O"; cd "$R" || exit 1
D="bash $J/dev.sh"; M="bash $J/dev-miri.sh"; X="bash $J/dev-cross.sh"
if pgrep -x cargo >/dev/null || pgrep -x rustc >/dev/null; then echo "BUSY: cargo or rustc is running"; exit 9; fi
run() { local id=$1; shift; local t0=$SECONDS; "$@" >"$O/$id.txt" 2>&1; local rc=$?; echo "$id rc=$rc $((SECONDS-t0))s $(grep -E 'Summary|test result:|verification results' "$O/$id.txt" | tail -1 | cut -c1-110)"; }
run G1 $D cargo build
run G2-full $D cargo nextest run --no-fail-fast
run G3a $D cargo clippy --all-targets -- -D warnings
run G3b $D cargo fmt --check
run G4 $D bash nix/crate-graph.sh --check
run G5 $D cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'
echo "G6 snaps: $(git status --porcelain | grep -c '\.snap')"; git status --porcelain | grep '\.snap'
CLIP='--workspace --exclude eml_tls --all-targets --no-default-features --features eml_cli/run,eml_test_support/run'
for a in "$@"; do case "$a" in
  timing=*) run G7 $D bash -c "cargo nextest run --profile timing -j 1 ${a#timing=}" ;;
  miri-vm) run MIRI-vm $M env MIRIFLAGS=-Zmiri-strict-provenance cargo miri test -p eml_vm --test integration miri::; run MIRI-vm-tb $M env MIRIFLAGS='-Zmiri-strict-provenance -Zmiri-tree-borrows' cargo miri test -p eml_vm --test integration miri:: ;;
  miri-nrt) run MIRI-nrt $M env MIRIFLAGS=-Zmiri-strict-provenance cargo miri test -p eml_nrt --lib -- entries:: census:: constants:: stack:: exec:: rows:: worker:: scripts::; run MIRI-nrt-tb $M env MIRIFLAGS='-Zmiri-strict-provenance -Zmiri-tree-borrows' cargo miri test -p eml_nrt --lib -- entries:: census:: constants:: stack:: exec:: rows:: worker:: scripts:: ;;
  asan-nrt) run ASAN-nrt $M bash -c 'RUSTFLAGS=-Zsanitizer=address CARGO_TARGET_DIR=target/asan cargo test -Zbuild-std --target $(rustc -vV | sed -n "s/^host: //p") -p eml_nrt -- --skip fatal::' ;;
  asan-native) run ASAN-native $M bash -c 'RUSTFLAGS=-Zsanitizer=address CARGO_TARGET_DIR=target/asan cargo test -Zbuild-std --target $(rustc -vV | sed -n "s/^host: //p") -p eml_native -- --skip fatal::' ;;
  asan-sched) run ASAN-sched $M bash -c 'RUSTFLAGS=-Zsanitizer=address CARGO_TARGET_DIR=target/asan cargo test -Zbuild-std --target $(rustc -vV | sed -n "s/^host: //p") -p eml_sched' ;;
  tsan-sched) run TSAN-sched $M bash -c 'RUSTFLAGS=-Zsanitizer=thread TSAN_OPTIONS=halt_on_error=1 CARGO_TARGET_DIR=target/tsan cargo test -Zbuild-std --target $(rustc -vV | sed -n "s/^host: //p") -p eml_sched --test integration' ;;
  tsan-nrt) run TSAN-nrt $M bash -c 'RUSTFLAGS=-Zsanitizer=thread TSAN_OPTIONS=halt_on_error=1 CARGO_TARGET_DIR=target/tsan cargo test -Zbuild-std --target $(rustc -vV | sed -n "s/^host: //p") -p eml_nrt --test integration' ;;
  tsan-nrt-lib) run TSAN-nrt-lib $M bash -c 'RUSTFLAGS=-Zsanitizer=thread TSAN_OPTIONS=halt_on_error=1 CARGO_TARGET_DIR=target/tsan cargo test -Zbuild-std --target $(rustc -vV | sed -n "s/^host: //p") -p eml_nrt --lib -- exec::tasks::' ;;
  cross) for t in x86_64-pc-windows-msvc x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu aarch64-apple-darwin; do run X-$t $X cargo clippy --target $t $CLIP -- -D warnings; done ;;
esac; done
B=f1f843d2
echo "K1 eml_vm: $(git --no-pager diff --no-ext-diff --stat $B -- crates/eml_vm | sed '$d' | awk '{print $1}' 2>/dev/null | tr '\n' ' ' || git --no-pager diff --no-ext-diff --name-only $B -- crates/eml_vm | tr '\n' ' ')"
echo "K1 eml_vm: $(git --no-pager diff --no-ext-diff --name-only $B -- crates/eml_vm | tr '\n' ' ')"
echo "K3 eml_sched/src: $(git --no-pager diff --no-ext-diff --name-only $B -- crates/eml_sched/src | tr '\n' ' ')"
echo "K2a: $(grep -rn 'strand\|Stacks\|CreateFiber\|thread_local!' crates/eml_nrt/src crates/eml_native/src | wc -l) K2b: $(grep -rn 'thread::Builder\|thread::scope\|thread::spawn\|clear_end' crates/eml_nrt/src | wc -l) K2c: $(grep -rn 'rows::call\|#\[used\]' crates/eml_nrt/src | wc -l)"
echo "K4:"; bash $R/.git/nc-keep/sc/ja-space.sh | cut -c1-150 | head -12
echo "unstaged: $(git --no-pager diff --no-ext-diff --name-only | wc -l)  cmp plan: $(cmp -s docs/plans/2026-11-17-jit-tasks.md $R/.git/nc-keep/jt-plan/jit-tasks-plan.md && echo same || echo DIFFERENT)"
git --no-pager diff --no-ext-diff --cached --name-status | cat > "$O/NAMES.txt"; echo "staged files: $(wc -l < "$O/NAMES.txt")"
