# JT-1 part 2 report: (a) the classification, (b) the matrix

Both tables are finished; nothing is left for later. No tracked file changed: `git status --short` shows only part 1's two staged files (`M  crates/eml_native/tests/placement.rs`, `M  crates/eml_native/tests/rc.rs`), and `git --no-pager diff --no-ext-diff --stat` (unstaged) is empty.

## For the Architect (9.6), from (b)

**Every program that loads `Std.Async` holds ten task rows spread over JT-7, JT-9, JT-11, JT-12 and JT-13.** The engine's `Async` entry functions (`Std.Async.start_task`, `resume_task`, `io_wait`, `resume_io`) are placed in every program that loads `Std.Async`, including one that starts no task (`std/Atomic.em` imports `Async` for that reason). `start_task`'s handler has nine clauses, each calling one park row: `AsyncPark`, `AsyncReady` (JT-7), `AsyncParkTime`, `AsyncParkDrain` (JT-9), `AsyncParkSend`, `AsyncParkRecv` (JT-11), `AsyncParkIo`, `AsyncParkIoUntil` (JT-12), `AsyncParkSignal` (JT-13). `io_wait` holds `AsyncOpReady` (JT-12). All 159 refused files that hold any task row hold all ten. `NativeMachine::load` lowers every function, and a refused form panics there. What follows:
1. With the plan's map and order, **no UI file with a task row turns on before JT-13**. Per unit: JT-6 0, JT-7 0, JT-8 24, JT-9 to JT-12 0, JT-13 133, JT-14 9, JT-15 10, JT-16 7.
2. **JT-6's test "`std_atomic.em` natively" and S-13 cannot hold at JT-6**: `std_atomic.em` and `counter.em` both hold `AsyncParkSignal`.
3. `[I]` The restated tests whose programs load `Std.Async` cannot load before JT-13. In the plan's order that blocks JT-10's `tasks` and JT-11's `chan` restatements.
- **PROPOSED P1**: move the eight later rows (`AsyncParkTime`, `AsyncParkDrain`, `AsyncParkSend`, `AsyncParkRecv`, `AsyncParkIo`, `AsyncParkIoUntil`, `AsyncOpReady`, `AsyncParkSignal`) to JT-7. Per unit: JT-7 8, JT-8 24, JT-9 42, JT-11 14, JT-12 10, JT-13 59, JT-14 9, JT-15 10, JT-16 7. `[I]` Whether each park row's body can be written at JT-7 is the Architect's to rule. `AsyncParkSignal` comes with JT-13's `Registry::watch`, and `AsyncOpReady` with H-9's JT-12 condition.
- **Order of JT-9 to JT-15**: confirmed as planned. As an option, **PROPOSED order B** is JT-9, JT-12, JT-13, JT-11, JT-14, JT-15, which turns the `Net` files on earlier (scores below). I do not propose putting JT-13 before JT-12. Without P1, the order of JT-9 to JT-12 makes no difference to the UI files.

## For the user

No kind-1 or kind-2 test change outside 7.4. The tests not restated and those left to `jit-repl` fall under 7.4.1's last row. No restated test's value changes (K2). Seven restated tests carry a K2 risk, listed in (a) under "differs" item 8. If one of them fails natively, its unit stops under K2's rule. That would then be a plan amendment, not part of this report.

## (a) `.git/nc-keep/jt/a-classification.md`

- **Counts.** 322 tests: 301 VM tests plus 21 from `gui.rs`. Every source count per file matches the plan's 7.4.4.
- **`cargo nextest list` on Linux.** `-p eml_vm -p eml_rows` gives 318 for these files:
  - `api` 32: one test is `cfg(windows)`.
  - `gui` 18, with `--features gui`: three per-OS `gui-native` tests and one `cfg(not(gui-native))` test.
- **Classification.** Restated 254, `jit-repl` 20, not restated 48.
- **Restated by unit.** JT-8 9, JT-10 43, JT-11 11, JT-12 3, JT-13 41, JT-14 4, JT-15 41, JT-16 32, JT-17 70. All 70 at N > 1 are JT-17.
- **Other columns.** 32 restated tests are `fatal::`. 84 tests are real-time in the original (all classes).
- **Per-file three counts** (restated / `jit-repl` / not restated):

  | File | R | J | N |
  |---|---|---|---|
  | run | 14 | 0 | 6 |
  | api | 17 | 2 | 14 |
  | tasks | 29 | 0 | 0 |
  | roots | 0 | 7 | 1 |
  | par | 9 | 0 | 10 |
  | chan | 17 | 0 | 0 |
  | io | 41 | 0 | 0 |
  | signal | 10 | 0 | 1 |
  | pinned | 32 | 1 | 1 |
  | seat | 2 | 1 | 6 |
  | gui | 21 | 0 | 0 |
  | ffi | 29 | 3 | 2 |
  | ffi_abandon | 10 | 2 | 0 |
  | workers | 23 | 4 | 7 |

- **Differences from 7.4.4 (reported, not adjusted):**
  - `roots.rs` restates 0. All its tests use session roots or a disassembly.
  - `par.rs` has no test at N > 1, and 6 of its tests pin `max_depth`.
  - `seat.rs`'s `with_driver` test is not restated. The native seat follows from `with_driver`.
  - 4 `tasks.rs` tests go to JT-14 (they call `compute`).
  - `api.rs` has 2 tests at JT-12.
  - `io.rs`'s one-worker `Stream` tests all use an injected driver, so they go to JT-13. Its `Exec` tests are all at 4 workers. JT-12 restates only `io::child_main` from `io.rs`.
  - H-5's ASan test `ffi_abandon::a_call_the_run_abandoned_still_reads_its_lent_argument` has no restatable original, so it is a new test.
- **Proposed native files** (no collisions): `vm_run.rs`, `vm_api.rs`, `tasks.rs`, `par.rs`, `chan.rs`, `io.rs`, `signal.rs`, `pinned.rs`, `seat.rs`, `gui.rs`, `ffi.rs`, `ffi_abandon.rs`, `workers.rs`. There is no `roots.rs`. `io.rs` must keep its name because the `Exec` tests start the binary with `--exact io::child_main`.
- **`[I]`:** 58 notes. They cover:
  - the `fatal::` calls on stops the loop takes, and on pinned runs at `workers = 1`;
  - the `claims` readings of `placed`;
  - the item-4 and census judgements;
  - the K2 risks;
  - the JT-14 unit of the `compute` tests;
  - the seat panic tests;
  - `api::an_interrupt_inside_read_all_is_an_interrupt`: not restated, because native code stops at `main`'s entry safepoint first.
- **Not verified:** nothing was run natively. The source programs of the tests were read, not compiled.

## (b) `.git/nc-keep/jt/b-matrix.md`

- **How it was derived.** A throwaway example, `work/p2/jt1_matrix.rs`, was copied to `crates/eml_cli/examples/` (untracked), run once through `dev.sh` (exit 0), and then removed. It uses the UI harness's `marked_files` and `Session::compile`, and records per function the task rows, `par` and blocking C, plus `FnIdx` references. The raw output is `work/p2/matrix-raw.txt`, analysed by `work/p2/analyze_b.py`.
- **Snapshot check.** `run` gives 492 accepted / 5 skipped / 148 refused (123 async, 25 `par`). `run-fail` gives 47 / 2 / 35 (34, 1). These match the two snapshots exactly. There are 183 refused files.
- **Contents of the file:**
  - one table row per file: marks, `par`, blocking C, groups by unit, and the turn-on unit under the plan's map and under P1;
  - the files per unit, under both maps;
  - the smallest set: the ten rows alone turn on `run/io/try_io_pipe_stderr_on_proc.em`. 15 rows (adding root start and result plus the three finish rows) turn on two files with an `Async` main. Of the plan's 12 JT-7 rows, `AsyncStartInRaw` is needed by none of P1's 8 JT-7 files;
  - the wrapper question. The entry wrapper reaches only JT-7 rows; the `Async` entry functions reach the ten rows. Std wrappers: `Async.timeout` and `Net` reach JT-9 rows, `Gui.run_here` reaches `Chan` rows (JT-11), and `Tls.close` reaches the shield rows and `Net`;
  - the order scores: the sum of each file's turn-on positions over the 720 orders, under P1. The plan's order scores 848, order B 809, and the best 767 (JT-13 directly after JT-9).
- **`AsyncCancelRaw`.** It appears in 10 files, always from user code calling `Async.cancel`, never through a std wrapper.
  - 9 of the 10 also need JT-9 rows.
  - Under P1, with `AsyncCancelRaw` at JT-9, they turn on at JT-9 (6), JT-12 (2), JT-13 (1) and JT-16 (1).
  - Placing it at JT-7 moves only `async/cancel_persists.em` to JT-7.
  - The matrix supports JT-9 but does not require it.
- **`[I]`:** consequence 3 (the restated test programs were not compiled), and P1's feasibility. Everything else in (b) is derived.

## Open questions

1. `run.rs`: JT-10, as classified, or JT-3, as 7.4.4's "JT-3 (sync)" has it?
2. The 12 `max_depth` tests are not restated (item 1). Restating them would mean recursing to the 1 GiB worker stack, which may break the 1 s rule.
3. P1 or an alternative (the Architect's call), and with it the 7.4.2 row-10 steps and JT-6's `std_atomic.em` line.

## Commands (all cargo through `dev.sh`, one at a time)

- `cargo nextest list -p eml_vm -p eml_rows`: exit 0.
- `cargo nextest list -p eml_rows --features gui,tls`: exit 0.
- `timeout 900 cargo run -q -p eml_cli --example jt1_matrix`: exit 0, 23,626 lines.
- No eml program was run, and no test was run.

The working files are under `.git/nc-keep/jt/work/p2/`: `extract.py`, `tests.json`, `classes.py`, `render_a.py`, `jt1_matrix.rs`, `matrix-raw.txt`, `analyze_b.py`, `b-files.json`, and the partial tables.

No background task is left. `ps aux | grep -E '[c]argo|[n]extest|[r]ustc'` prints nothing.
