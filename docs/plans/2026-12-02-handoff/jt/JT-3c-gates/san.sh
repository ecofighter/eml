#!/bin/bash
cd /home/arakaki/Projects/eml
M="bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev-miri.sh"
G=/home/arakaki/Projects/eml/.git/nc-keep/jt/JT-3c-gates
$M bash -c 'RUSTFLAGS=-Zsanitizer=address CARGO_TARGET_DIR=target/asan cargo test -Zbuild-std --target $(rustc -vV | sed -n "s/^host: //p") -p eml_nrt -- --skip fatal::' > $G/ASAN-nrt.txt 2>&1; echo "exit=$?" >> $G/ASAN-nrt.txt
$M bash -c 'RUSTFLAGS=-Zsanitizer=address CARGO_TARGET_DIR=target/asan cargo test -Zbuild-std --target $(rustc -vV | sed -n "s/^host: //p") -p eml_native -- --skip fatal::' > $G/ASAN-native.txt 2>&1; echo "exit=$?" >> $G/ASAN-native.txt
$M bash -c 'RUSTFLAGS=-Zsanitizer=address CARGO_TARGET_DIR=target/asan cargo test -Zbuild-std --target $(rustc -vV | sed -n "s/^host: //p") -p eml_sched' > $G/ASAN-sched.txt 2>&1; echo "exit=$?" >> $G/ASAN-sched.txt
$M bash -c 'RUSTFLAGS=-Zsanitizer=thread TSAN_OPTIONS=halt_on_error=1 CARGO_TARGET_DIR=target/tsan cargo test -Zbuild-std --target $(rustc -vV | sed -n "s/^host: //p") -p eml_sched --test integration' > $G/TSAN-sched.txt 2>&1; echo "exit=$?" >> $G/TSAN-sched.txt
$M bash -c 'RUSTFLAGS=-Zsanitizer=thread TSAN_OPTIONS=halt_on_error=1 CARGO_TARGET_DIR=target/tsan cargo test -Zbuild-std --target $(rustc -vV | sed -n "s/^host: //p") -p eml_nrt --test integration' > $G/TSAN-nrt.txt 2>&1; echo "exit=$?" >> $G/TSAN-nrt.txt
$M bash -c 'RUSTFLAGS=-Zsanitizer=thread TSAN_OPTIONS=halt_on_error=1 CARGO_TARGET_DIR=target/tsan cargo test -Zbuild-std --target $(rustc -vV | sed -n "s/^host: //p") -p eml_nrt --lib -- exec::tasks:: run::policy::' > $G/TSAN-nrt-lib.txt 2>&1; echo "exit=$?" >> $G/TSAN-nrt-lib.txt
