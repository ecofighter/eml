# Gate lines for jit-tasks on this machine (the gate runner's only source of commands)

Rules for the runner: run from any directory (the wrappers `cd` to the repository); one command at a time, never beside another cargo, Miri, sanitizer, Verus, valgrind or bench process (`ps aux | grep -E '[c]argo|[n]extest|[r]ustc|[v]algrind'` must be empty first); run each line exactly as written; record for each: the line's ID, exit status, wall time, the totals line of its output; keep the raw output as `.git/nc-keep/jt/JT-<n>-gates/<ID>.txt`; fix nothing, edit nothing, re-run nothing to make it pass; a line that fails is recorded and the run continues with the next line unless the line says "stop on failure". Long lines: run with the Bash tool's `run_in_background` and wait for the completion notice. Write the summary to `.git/nc-keep/jt/JT-<n>-gates.md` with "party: this machine" on every line you ran.

D = `bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh`, M = `bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev-miri.sh`, X = `bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev-cross.sh`. `<base>` = f1f843d2. Substitute nothing else; where a line has `<...>`, the Steward's prompt gives the value.

## G (plan 7.3.1), every unit, on the staged tree

| ID | Line | Pass when |
|---|---|---|
| G1 | `D cargo build` | exit 0 (stop on failure) |
| G2-full | `D cargo nextest run --no-fail-fast` | exit 0; record "N tests run: N passed, M skipped" and the time |
| G2-crates | `D cargo nextest run --no-fail-fast <-p flags from the prompt>` | exit 0 |
| G3a | `D cargo clippy --all-targets -- -D warnings` | exit 0 |
| G3b | `D cargo fmt --check` | exit 0, no output |
| G3c | the feature-combination clippy lines the prompt lists (testing.md 「feature の組み合わせの確認」), each as `D <line>` | exit 0 each |
| G4 | `D bash nix/crate-graph.sh --check` | exit 0 |
| G5 | `D cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) \| test(/^citations::/)'` (the `\|` is a plain `|` inside the quotes) | exit 0 |
| G6 | `git -C /home/arakaki/Projects/eml status --porcelain \| grep '\.snap'` (plain `|`) | prints only the snapshots the prompt names (usually nothing; grep's exit 1 with no output is a pass) |
| G7 | `D cargo nextest run --profile timing -j 1 <the binaries or filter from the prompt>` | exit 0 |
| G8 | the cross lines below, when the prompt says per-OS code changed | exit 0 each |

## Standing checks (plan 7.3.2)

| ID | Line | Pass when |
|---|---|---|
| K1 | `git -C /home/arakaki/Projects/eml --no-pager diff --no-ext-diff --stat <base> -- crates/eml_vm` (staged work included: add `--cached` is wrong here; the line compares the working tree) | lists only the K1 files the prompt names |
| K2a | `grep -rn 'strand\|Stacks\|CreateFiber\|thread_local!' /home/arakaki/Projects/eml/crates/eml_nrt/src /home/arakaki/Projects/eml/crates/eml_native/src` | from JT-3: no output |
| K2b | `grep -rn 'thread::Builder\|thread::scope\|thread::spawn\|clear_end' /home/arakaki/Projects/eml/crates/eml_nrt/src` | from JT-3b: only the line inside `stack.rs`'s `#[cfg(test)]` module |
| K2c | `grep -rn 'rows::call\|#\[used\]' /home/arakaki/Projects/eml/crates/eml_nrt/src` | no output |
| K3 | `git -C /home/arakaki/Projects/eml --no-pager diff --no-ext-diff --stat <base> -- crates/eml_sched/src` | nothing before JT-3; `config.rs` from JT-3; `config.rs`, `core.rs`, `run.rs` from JT-4 |
| K4 | `bash /home/arakaki/Projects/eml/.git/nc-keep/sc/ja-space.sh` (reads the staged diff) | no output; print every line it gives, do not judge |
| SRC | `git -C /home/arakaki/Projects/eml --no-pager diff --no-ext-diff --stat <base> -- 'crates/*/src' std` | JT-1, JT-1b: no output |
| NAMES | `git -C /home/arakaki/Projects/eml --no-pager diff --no-ext-diff --cached --name-status` | record verbatim |

## Miri (plan 7.3.3; both settings: run each line twice, once as written and once with `-Zmiri-strict-provenance -Zmiri-tree-borrows`)

| ID | Line | Checked here |
|---|---|---|
| MIRI-nrt | `M env MIRIFLAGS=-Zmiri-strict-provenance cargo miri test -p eml_nrt --lib -- entries:: census:: constants::` | yes (JT-1) |
| MIRI-nrt-tb | `M env MIRIFLAGS='-Zmiri-strict-provenance -Zmiri-tree-borrows' cargo miri test -p eml_nrt --lib -- entries:: census:: constants::` | yes (JT-1) |
| MIRI-exec (from JT-3) | as MIRI-nrt with `-- exec::` appended to the filter list | - |

The `eml_nrt` Miri line is always filtered (from JT-3a: `-- entries:: census:: constants:: stack::`; `stack::`'s test is ignored under Miri: no inline asm, no OS calls). Unfiltered, `cargo miri test -p eml_nrt --lib` fails on `trust::every_source_file_is_listed` (`read_dir` under Miri's isolation); that test reads the source tree and was the same at the stage base (`trust.rs` had the `read_dir` before this stage): not a gate, not a regression.
| MIRI-scripts (from JT-7) | `M env MIRIFLAGS=-Zmiri-strict-provenance cargo miri test -p eml_nrt --lib -- scripts::` (and the tree-borrows form) | - |

Record the `user` time of each Miri line: prefix the line with `bash -c 'time ...'` is not possible through the wrapper; use `M bash -c 'time env MIRIFLAGS=... cargo miri test ...'`.

## Sanitizers (the `--target` must be evaluated inside the shell, so each is one `bash -c` string)

| ID | Line | Checked here |
|---|---|---|
| ASAN-nrt | `M bash -c 'RUSTFLAGS=-Zsanitizer=address CARGO_TARGET_DIR=target/asan cargo test -Zbuild-std --target $(rustc -vV \| sed -n "s/^host: //p") -p eml_nrt -- --skip fatal::'` (plain `|`) | yes (probe, 2026-12-02) |
| ASAN-native | the same with `-p eml_native -- --skip fatal::` | - |
| ASAN-sched | the same with `-p eml_sched` and no `--` part | - |
| TSAN-sched | `M bash -c 'RUSTFLAGS=-Zsanitizer=thread TSAN_OPTIONS=halt_on_error=1 CARGO_TARGET_DIR=target/tsan cargo test -Zbuild-std --target $(rustc -vV \| sed -n "s/^host: //p") -p eml_sched --test integration'` (plain `|`) | yes (probe, 2026-12-02) |
| TSAN-nrt (from JT-8/JT-10) | the same with `-p eml_nrt --test integration` | yes (JT-3b) |
| TSAN-nrt-lib (from JT-3c) | the same with `-p eml_nrt --lib -- exec::tasks::` (CI's seventh TSan step; `run-gates.sh` ID `tsan-nrt-lib`) | yes (JT-3c) |

## Cross-target clippy (testing.md 「よく使うコマンド」)

| ID | Line | Checked here |
|---|---|---|
| X-win | `X cargo clippy --target x86_64-pc-windows-msvc --workspace --exclude eml_tls --all-targets --no-default-features --features eml_cli/run,eml_test_support/run -- -D warnings` | yes (probe, 2026-12-02) |
| X-win-gui | the same with `--features eml_cli/run,eml_test_support/run,eml_cli/gui-native` | - |
| X-linux | X-win's line with `--target x86_64-unknown-linux-gnu` | yes (probe, 2026-12-02) |
| X-arm | X-win's line with `--target aarch64-unknown-linux-gnu` | yes (probe, 2026-12-02) |
| X-mac | X-win's line with `--target aarch64-apple-darwin` | yes (tooling commit) |
| X-mac-gui | X-win-gui's line with `--target aarch64-apple-darwin` | yes (tooling commit) |

## Verus (checkpoints)

| ID | Line |
|---|---|
| V-rt | `D bash -c 'cargo clean -p eml_rt && cargo verus verify -p eml_rt'` |
| V-steps | `D bash -c 'cargo clean -p eml_steps && cargo verus verify -p eml_steps'` |

## Bench (from JT-1b; each alone on the machine, on a clean committed tree)

| ID | Line |
|---|---|
| B-native-gate | `D bench/native-gate.sh <JT-1b's commit>` |
| B-rt-gate | `D bench/rt-gate.sh <JT-1b's commit>` (only on an escalation) |

## CI

`gh workflow run CI --ref plan/jit-tasks` (only the Steward dispatches; never while an earlier run on the branch is in progress: `gh run list --branch plan/jit-tasks --limit 5` first). Read with `gh run view <id> --json status,conclusion,jobs`. Party: the CI job's name.
