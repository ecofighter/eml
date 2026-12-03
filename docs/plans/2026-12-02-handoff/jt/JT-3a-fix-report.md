# JT-3a review fixes (F-1 to F-8): report

Staged, not committed. I did not touch `docs/plans/2026-11-17-jit-tasks.md`; its staged diff is the Steward's. Nothing for the Architect or the user.

## Per finding

- **F-1** `crates/eml_nrt/src/stack.rs`, test `the_caller_pair_brackets_the_stack_pointer`: `SIZE` went from 4 MiB to `2 << 20` (2 MiB). The bound is now `SIZE / 2 < width && width <= 4 * SIZE`, so the upper bound is 8 MiB (< 16 MiB), and a comment gives the reason.
  - Mutants, each applied to `caller` as `let _ = lowest(top)?; let base = <m>;`, then the test was run and the file restored exactly (`cmp` with a saved copy):
    - `top`: killed (`caller` returns `None`, and the `expect` at stack.rs:91 panics).
    - `top - (1 << 20)`: killed (width assertion at stack.rs:110, 1 MiB is not > 1 MiB).
    - `top - (16 << 20)`: killed (width assertion at stack.rs:110, 16 MiB > 8 MiB).
  - Unmutated, the test passes.
- **F-2** docs/implementation/architecture.md 「外部 crate」, the `libc` and `windows-sys` rows:
  - The `libc` row now names `eml_nrt`: unix only, used for the calling thread's stack bounds (`pthread_getattr_np`, `pthread_attr_getstack`, `pthread_attr_destroy`, `gettid`, `getpid`; on macOS `pthread_get_stackaddr_np`, `pthread_get_stacksize_np`).
  - The `windows-sys` row now names `eml_nrt`: Windows only, `GetCurrentThreadStackLimits`.
  - I removed the old spaces between Japanese and Latin text in the edited `windows-sys` row.
- **F-3** `Entrances` lost `start`, `resume` and `job`. The `None` lines went from the 5 literals: `jit.rs`, `tests/common/native.rs`, `eml_nrt/tests/run.rs` (2) and `tests/services.rs`. The doc comment in image.rs and native.md 「`Image`」 now say only what exists, and native.md says `NativeMachine`は`root_result`に`None`を渡す. `surface.rs` needed no change: the removed fields had no entries.
- **F-4** docs/spec/vm.md 「`RunStats`」 head: the pattern gains `claims, join_waits, reorders`, plus one sentence. EN: "claims, join_waits and reorders: the VM reports 0 in each." JA: 「`claims`、`join_waits`、`reorders`には、VMはどれも0を報告する。」
- **F-5** `crates/eml_sched/src/config.rs`: each field has its own `///` comment.
  - claims. EN: "The number of jobs a worker took from another worker's open list. The scheduler counts it as `sequence::Counts`'s `claims`, and the VM reports 0." JA: 「workerがほかのworkerの開いた一覧から取った仕事の数。スケジューラが`sequence::Counts`の`claims`に数えるもので、VMは0を報告する」
  - join_waits. EN: "The number of calls to `fork::wait_join`; …" JA: 「`fork::wait_join`の呼び出しの数。…」
  - reorders. EN: "The sum of the picks of a non-head item of the ready queue and the budgets shorter than 128 that ran out (once per entry); …" JA: 「準備のできた列の頭でない項の選びの数と、128より短い予算が切れた数 (エントリごとに1回) の和。…」
  - runtime.md 「runの手順」 6. EN: "`Finished` has fields of the same names for `claims`, `join_waits` and `reorders`, and the VM reports 0 in each." JA: 「`Finished`は、このうち`claims`、`join_waits`、`reorders`のために同じ名前の欄を持ち、VMはどれも0を報告する。」
- **F-6** run.rs: I rewrapped the `# Safety` paragraph of `run` (comment only, same text).
- **F-7** The Miri ignore reason is now "Miri does not run inline assembly".
- **F-8** `result_rc` now has a doc comment. EN: "Whether the entry's result is a counted word the run drops. The entry is `root_result` when it is set, else `main`." JA: 「エントリの結果が、runの手放す数える語かどうか。エントリは、`root_result`があればそれで、なければ`main`である。」 native.md 「`Image`」 adds 「そのエントリは、`root_result`があればそれで、なければ`main`である。」
- Other Japanese:
  - The stack test comment. EN: "The upper bound is 4*SIZE, not SIZE, because glibc keeps finished threads' stacks and hands out one up to four times the request, reporting its size. 4*SIZE stays below 16 MiB so a base 16 MiB too low is caught." JA: 「上の限りが`SIZE`でなく`4 * SIZE`なのは、glibcが終わったスレッドのスタックを取っておき、求めた大きさの4倍までのものを渡して、その大きさを報告するためである。`4 * SIZE`は16 MiBより小さくし、16 MiB低すぎる`base`を見逃さない」
  - The `Entrances` doc. JA: 「runがコードに入る所である (…)。`main`と`argv`は、runの`eml_enter`の引数である。`root_result`があれば、…」
  - I wrote it all under the natural-japanese skill (SKILL.md read in full). ja-lint on the added lines found 0 issues, and I checked every paragraph: none.

## Commands (all through the wrappers, one at a time)
- `cargo build`: exit 0.
- `cargo nextest run --no-fail-fast`: exit 0, 5604 tests run: 5604 passed, 45 skipped.
- `cargo clippy --all-targets -- -D warnings`: exit 0.
- `cargo fmt --check`: exit 0, no output.
- surface/citations: 8 passed.
- `--profile timing -j 1 -p eml_nrt --lib`: 78 passed.
- X-win, X-linux, X-arm, X-mac: exit 0 each.
- ASAN-nrt: exit 0. Results 66 passed and 14 passed; no AddressSanitizer report.
- `git status --porcelain | grep '\.snap'`: nothing.
- ja-space.sh: no output.
- K3 (`f1f843d2`, `crates/eml_sched/src`): only `config.rs`.
- K1 (`5a5cbee4`, `crates/eml_vm`): only `src/lib.rs`.
- Lines no local run covers: the macOS and Windows arms of `stack.rs` are type-checked by the cross lines only (I did not change them).

## Cached name-status
M Cargo.lock; M crates/eml_cli/tests/surface.rs; M crates/eml_cli/tests/ui.rs; M crates/eml_native/src/jit.rs; M crates/eml_native/tests/common/native.rs; M crates/eml_nrt/Cargo.toml; M crates/eml_nrt/src/image.rs; M crates/eml_nrt/src/lib.rs; M crates/eml_nrt/src/run.rs; A crates/eml_nrt/src/stack.rs; M crates/eml_nrt/src/trust.rs; M crates/eml_nrt/tests/run.rs; M crates/eml_nrt/tests/services.rs; M crates/eml_sched/src/config.rs; M crates/eml_test_support/src/lib.rs; M crates/eml_vm/src/lib.rs; M docs/implementation/architecture.md; M docs/plans/2026-11-17-jit-tasks.md; M docs/spec/native.md; M docs/spec/runtime.md; M docs/spec/vm.md

## Deviations / open
None. I did not make the optional 「crate の依存関係」 bullet edit from F-2, because the verdict did not ask for it. No cargo, nextest or rustc process is left (pgrep printed nothing), and no background task is running.
