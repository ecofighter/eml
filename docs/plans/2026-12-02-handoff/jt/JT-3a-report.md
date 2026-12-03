# JT-3a report: `Prepare the native run for the scheduler`

Staged (`git add -A`), not committed. The tree's old native run path is unchanged in behaviour.

## For the Architect / Steward first

1. **S-5 / K2b grep vs. the stack test.** `grep -rn 'thread::Builder\|thread::scope\|thread::spawn\|clear_end' crates/eml_nrt/src` now also hits `crates/eml_nrt/src/stack.rs:102` (the test module's `std::thread::Builder::new()` for the thread of a known size). The plan wants this test as a unit test in `src/` (the function is `pub(crate)`) on a sized thread, and S-5 wants that grep empty at the Close. After JT-3b removes run.rs's spawn this hit stays. I did not evade the grep with an alias. Options: (a) S-5's grep excludes `#[cfg(test)] mod tests` (as `placement::` scans already blank tests?) or names `stack.rs`'s test; (b) the sized-thread half moves to `eml_nrt/tests` through some public path (none exists without a `pub` for a test). Needs a ruling (plan amendment class (d)?).
2. **Soundness notes on `caller` (not settled by me):**
   - Linux first thread: glibc reports `size = rlimit` capped at the mapping below. Measured here (scratch program): default rlimit 8 MiB -> width 0x7f07f7; `ulimit -s unlimited` -> glibc reports base `0x6317...` (about 28 TB below top, i.e. down to the heap), the 8 MiB clamp gives 0x800000; `ulimit -s 4096` -> width 0x3f1607 (queried wins). So the clamp is needed. Open: the reported base on the first thread may also lie inside the kernel's stack guard gap; with the 2 MiB calling-thread margin of H-1 that seems harmless, but what a too-low base causes later (a limit below the guard: an overflow faults instead of a depth error) is for the Fable review of JT-3b.
   - macOS: `pthread_get_stacksize_np` on the first thread (the `-stack_size` link flag) is the plan's JT-1 item; not runnable here.
   - Windows: `GetCurrentThreadStackLimits`' low limit is the reservation's bottom, guard pages included; the margins (1-2 MiB) are above it. Not runnable here.
3. vm.md not edited: its list of `Finished`'s fields (vm.md line 1141, 「`RunStats`」 area) is `Finished { stats, exit, preemptions, workers, placed, placed_tasks, pinned_tasks, placed_jobs }`, which lacks `holds_raised`/`holds_lowered`, so it does not read as complete.
4. architecture.md 「CLI と lib API」 (the caller's stack requirement of the native `execute_on`): not written, the sentence is not true yet (the run still spawns its own 1 GiB worker); left for JT-3b.
5. The split: it cost little (one extra gate round); it keeps JT-3b's Fable diff free of the rename and the literal churn. I'd keep it.

## Red step

`stack.rs` written with the test and a stub `caller() -> None`:
`test stack::tests::the_caller_pair_brackets_the_stack_pointer ... FAILED` (panicked at stack.rs:16 "the calling thread's stack is known"). Then implemented: passes.

## Mutants (rule: the pair brackets SP and fits the thread)

| Mutant | Killed by |
|---|---|
| `base = addr + size` (the stack's top as base) | the test (None -> expect panics) |
| `base = top - 1 MiB` (too high) | the test (`SIZE/2 < width`) |
| `base = top - 16 MiB` (too low) | the test (`width <= SIZE`) |
| first-thread branch replaced by `panic!` | not killed: no libtest thread is the process's first thread, even with `--test-threads=1`; the branch was checked by the scratch program above (not a test) |

## The four things

1. `Finished` gains `claims`, `join_waits`, `reorders` (`crates/eml_sched/src/config.rs`, doc comment citing runtime.md 「runの手順」). Literals changed (six, as the plan counts): `config.rs` `Finished::not_run`; `crates/eml_vm/src/lib.rs` `finished` (zeros, K1-a); `crates/eml_nrt/src/run.rs` `finish` (zeros); `crates/eml_cli/tests/ui.rs` x3 (`stats_are_compared_by_cancellations_and_channels`, `stats_of_driver_runs_are_compared_without_the_work_counts`, `finished_with`; kind 3). Docs: runtime.md 「runの手順」 item 6 gains "`Finished`の`claims`、`join_waits`、`reorders`は、同じ名前のこの数の欄で、VMはどれも0を報告する。" (EN: "`Finished`'s `claims`, `join_waits` and `reorders` are the fields of these counts of the same names; the VM reports 0 in each."). native.md 「実行の始めと終わり」 already says every other count is 0, still true.
2. `image::Start` -> `Entrances`, with a new `Door { thunk: Thunk, code: *const u8 }`:
   `Entrances { main: Door, argv: *mut u64, result_rc: bool, root_result: Option<Door>, start: Option<Door>, resume: Option<Door>, job: Option<Door> }`.
   Why: `eml_enter` takes `(thunk, code, argv)`; a stub (compiled or a Rust stand-in) is exactly such a pair, with `argv` per item, so one type serves `main`, the root entry and the three stubs. `Option` for the stubs because the stand-in tests of `eml_nrt` that run only a root need not supply them and `NativeMachine` has none until JT-3b emits them; JT-3b fills `Some(..)` without a rename. `root_result: Option<Door>` as H-2's shape asks. `argv` and `result_rc` stay top-level (shared by the main call; `result_rc` is the entry's). The run reads only `main`, `argv`, `result_rc`. The `unsafe impl Sync` comment stays true (no safe API reads any pointer; only `run` uses them). Users followed: `eml_nrt/src/run.rs`, `eml_native/src/jit.rs`, `eml_native/tests/common/native.rs`, `eml_nrt/tests/{run,services}.rs`; no bench names it. Docs: native.md 「`Image`」 bullet rewritten, 「実行の始めと終わり」 `start.*` -> `entrances.*`; architecture.md 「`eml_nrt`の内部」 (`Entrances`と`Door`, `stack.rs`, the unsafe list).
3. `crates/eml_nrt/src/stack.rs`: `pub(crate) fn caller() -> Option<(usize, usize)>`; `top = arch::stack_pointer()`; Linux `pthread_getattr_np` + `pthread_attr_getstack` + `pthread_attr_destroy`, `base = max(queried, top - 8 MiB)` when `gettid() == getpid()`; macOS `pthread_get_stackaddr_np - pthread_get_stacksize_np`; Windows `GetCurrentThreadStackLimits` low; other OSes `None`; `None` too unless `base < top`. Dead code outside tests: `#[cfg_attr(not(test), expect(dead_code, reason = "the native run reads it once it runs on the scheduler"))]` - an `expect`, not an `allow`: it fails the build once JT-3b uses the function, so it cannot hide dead code. Classification (architecture.md 「公開の面と`unsafe`」): class 1, a safe function (its `unsafe` relies on no argument and no state safe items decide); `pub(crate)`, no `surface.rs` entry. Deps: `libc` (cfg unix), `windows-sys` (cfg windows, the workspace's `Win32_System_Threading` feature); no new crate enters the lock (lock gains two dependency lines of `eml_nrt`), so no THIRD-PARTY-LICENSES regeneration; `crate-graph.sh` lists only `eml_*` edges, unchanged; architecture.md has no per-crate external list to edit.
   Test: `stack::the_caller_pair_brackets_the_stack_pointer`: on the test thread and on a 4 MiB thread, `base < top <= SP of the test frame` (SP, not a local's address: ASan's fake stack), and on the sized thread `SIZE/2 < width <= SIZE`. `#[cfg_attr(miri, ignore = ...)]`: Miri runs no inline asm.
4. `eml_test_support::execute_native` runs `eml_native::execute` on a scoped thread named `eml-native-caller` with `NATIVE_CALLER_STACK = 16 << 20` (private const), panics resumed.

Lists by name (7.4.2 rows 4, 14): `eml_nrt/src/trust.rs` FILES and UNSAFE_FILES gain `stack.rs`; `eml_cli/tests/surface.rs` FIELDS: `Start::{argv,entry,thunk}` replaced by `Door::code`, `Door::thunk`, `Entrances::argv` (Address). Note: the surface scan is lexical, so `Entrances::main` and the `Option<Door>` fields are not listed (their type text names no token); same as before for nested pointer types.

## `unsafe` blocks (all in stack.rs) and contracts

- `pthread_getattr_np(pthread_self(), attr.as_mut_ptr())`: the calling thread's own handle; `attr` points to writable storage; initialised only on return 0 (checked before any read).
- `pthread_attr_getstack(attr.as_ptr(), &mut addr, &mut size)`: `attr` initialised by the call before and not yet destroyed; out-pointers are locals.
- `pthread_attr_destroy`: `attr` initialised, destroyed once, not read after.
- `gettid() == getpid()`: no preconditions.
- macOS `pthread_get_stackaddr_np` / `pthread_get_stacksize_np(pthread_self())`: the calling thread's own record, read only.
- Windows `GetCurrentThreadStackLimits(&mut low, &mut high)`: out-pointers are locals; writes the calling thread's limits.

## Lines no local run covered

`stack.rs`: the `#[cfg(target_os = "macos")] fn lowest` (both calls, `checked_sub`) and the `#[cfg(windows)] fn lowest` - type-checked only by X-mac and X-win; the Linux first-thread clamp branch (run only by the scratch program, not by a test); the `cfg(not(any(linux, macos, windows)))` arm (no such target here).

## Commands and results (all through the wrappers)

- G1 `cargo build`: exit 0.
- G2 `cargo nextest run --no-fail-fast` (full): exit 0, `5604 tests run: 5604 passed, 45 skipped` (15.2 s).
- G3 `cargo clippy --all-targets -- -D warnings`: exit 0. `cargo fmt --check`: exit 0.
- G4 `bash nix/crate-graph.sh --check`: exit 0.
- G5 surface/citations: `8 tests run: 8 passed, 263 skipped`.
- G6 `git status --porcelain | grep '\.snap'`: no output.
- G7 `cargo nextest run --profile timing -j 1 -p eml_nrt --lib`: `78 tests run: 78 passed`; the new test 0.002 s.
- X-win, X-linux, X-arm, X-mac: exit 0 each.
- Miri `MIRIFLAGS=-Zmiri-strict-provenance cargo miri test -p eml_nrt --lib` (unfiltered, as the brief's line): exit 1 in both models, the failure is `trust::every_source_file_is_listed` (`opendir` under isolation; `read_dir` was in trust.rs at HEAD, pre-existing, not this change); the stack test shows `ignored, Miri runs neither inline assembly nor these OS calls`. gates.md's MIRI-nrt line plus `stack::` (`-- entries:: census:: constants:: stack::`): strict provenance `59 passed; 0 failed; 1 ignored`; with tree borrows `59 passed; 0 failed; 1 ignored`.
- ASAN-nrt: exit 0; lib `66 passed`, integration `14 passed`; the stack test ok under ASan.
- K1 `git diff --stat 5a5cbee4 -- crates/eml_vm`: `src/lib.rs` only (3 lines). K3 `git diff --stat f1f843d2 -- crates/eml_sched/src`: `config.rs` only. `grep -rn 'thread_local!' crates/eml_nrt/src crates/eml_native/src`: nothing. K2b: see item 1 above (stack.rs:102 plus run.rs's two lines that JT-3b removes).
- K4 `ja-space.sh`: no output.
- third-party-licenses `--check`: not run (no new crate in the lock).
- Non-test line count `git diff --cached --shortstat -- 'crates/*/src/*'`: `9 files changed, 201 insertions(+), 33 deletions(-)` (includes stack.rs's test module).

Cached name-status:
```
M Cargo.lock
M crates/eml_cli/tests/surface.rs
M crates/eml_cli/tests/ui.rs
M crates/eml_native/src/jit.rs
M crates/eml_native/tests/common/native.rs
M crates/eml_nrt/Cargo.toml
M crates/eml_nrt/src/image.rs
M crates/eml_nrt/src/lib.rs
M crates/eml_nrt/src/run.rs
A crates/eml_nrt/src/stack.rs
M crates/eml_nrt/src/trust.rs
M crates/eml_nrt/tests/run.rs
M crates/eml_nrt/tests/services.rs
M crates/eml_sched/src/config.rs
M crates/eml_test_support/src/lib.rs
M crates/eml_vm/src/lib.rs
M docs/implementation/architecture.md
M docs/spec/native.md
M docs/spec/runtime.md
```

## Japanese

Written under the natural-japanese skill, loaded by reading its SKILL.md in full (no Skill tool). Lint (`ja-lint.sh` on `.git/nc-keep/jt/work/JT-3a-ja.md`, every added Japanese line): 0 findings. Main sentences with drafts:
- config.rs: EN "The number of jobs a worker took from another worker's open list, the number of `fork::wait_join` calls, and the sum of non-head picks and budgets under 128 that ran out. The scheduler counts them in `Outcome.counts`. The VM reports 0 in each."
- image.rs `Door`: EN "One function `eml_enter` calls: it calls `thunk` with `code` and the item's `argv`." `Entrances`: EN "Where a run enters code: the arguments of the run's `eml_enter` (`main` and `argv`), whether the entry's result is a counted word, and the entrance per item kind. With `root_result`, `main` is the start function and `root_result` the entry that takes the root's `Task`. `start`, `resume`, `job` are the stubs that start a task, resume one, run a job."
- stack.rs `FIRST_THREAD_STACK`: EN "On the process's first thread `base` is kept within this below `top`: glibc reports the stack rlimit as this thread's size, and its `base` can lie below where the stack can grow. 8 MiB is the rlimit's default."
- test_support: EN "Every native test run goes through this. The run is called on a thread with a stack of `NATIVE_CALLER_STACK`: the test harness decides the test thread's stack size, so the size a run that uses the calling thread can rely on is fixed here, once."
- native.md 「`Image`」 bullet and runtime.md sentence: drafts as above.

## Deviations

- architecture.md 「`eml_nrt`の内部」 edited (the rename and the new unsafe file made two of its sentences false); the plan names that section for JT-3.
- Miri line: the brief's unfiltered line fails on a pre-existing `trust::` test; I report both it and gates.md's filtered line.

## Open questions

- Item 1 (S-5's grep and the stack test).
- Whether `Door` is an acceptable name (H-2 names no type for the pair).

No background task, cargo, nextest or rustc process is left; `git stash list` is empty. Scratch files are under the session scratchpad only.
