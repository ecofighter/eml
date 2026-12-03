# JT-1 (b): the matrix "refused UI file -> what its compiled program reaches"

Read at f1f843d2 (branch `plan/jit-tasks`, JT-1 part 2). Derived from the compiled programs; no file was run.

## How it was derived

- Harness: `.git/nc-keep/jt/work/p2/jt1_matrix.rs`, copied to `crates/eml_cli/examples/jt1_matrix.rs` (an untracked file; no tracked file was touched), run once with `bash .git/nc-keep/jt/dev.sh timeout 900 cargo run -q -p eml_cli --example jt1_matrix` (exit 0), then the `examples/` directory was removed (`git status --short` afterwards showed only part 1's two staged files). It walks `tests/ui/run` and `tests/ui/run-fail` with the UI harness's own `marked_files` (`#[path]` to `crates/eml_cli/tests/common/mod.rs`), skips `-- native: skip` files as `for_each_native_file` does, compiles each entry with `Session::compile` as `ui.rs`'s `compile` does, calls `eml_native::unsupported` on it, and for every refused file prints each LIR function with the task rows (`Extern::is_async`, the 101 rows) its `let`s call, its `par` calls and its blocking C calls (`ExternRef::CSubmit` / `CTake`), and the `FnIdx`es its `Debug` text names. Output: `work/p2/matrix-raw.txt`. Analysis: `work/p2/analyze_b.py` (row -> unit from `i-rows.md`, 101 rows), output `work/p2/b-files.json`.
- Check against the count snapshots (`crates/eml_cli/tests/snapshots/integration__ui__run_native.snap`, `..._run_fail_native.snap`): the harness found `run` 492 accepted, 5 skipped, 148 refused (first form: `async row` 123, `par` 25) and `run-fail` 47 accepted, 2 skipped, 35 refused (`async row` 34, `par` 1): the snapshots' numbers exactly. 183 refused files.
- "Reaches" = the program contains the row anywhere, which is what decides refusal (`unsupported` scans every function; `NativeMachine::load`'s doc says a refused form panics in the lowering, and the lowering lowers every function). The `FnIdx` closure from the entry is not used: it misses the handler clauses (159 of the 159 files with a task row hold rows outside it).
- "Turns on" = the last unit among: the units of its rows (i), JT-8 for `par`, JT-16 for blocking C, and the unit whose harness change a mark needs (JT-13 for `-- clock: real` and `-- signal:`, "the harness honours the clock and signal marks natively"; JT-15 for `-- gui: stub`). The marks move no file: every marked file reaches a row of that unit or a later one anyway.

## The finding: ten rows are in every program that loads `Std.Async`

Every one of the 159 refused files that holds any task row holds these ten, and no file holds only some of them:

| Row | Unit (i) | Held by |
|---|---|---|
| `AsyncPark` | JT-7 | `Std.Async.start_task$handle0$await_cell` |
| `AsyncReady` | JT-7 | `Std.Async.start_task$handle0$reschedule` |
| `AsyncParkTime` | JT-9 | `Std.Async.start_task$handle0$await_time` |
| `AsyncParkDrain` | JT-9 | `Std.Async.start_task$handle0$await_drain` |
| `AsyncParkSend` | JT-11 | `Std.Async.start_task$handle0$await_send` |
| `AsyncParkRecv` | JT-11 | `Std.Async.start_task$handle0$await_recv` |
| `AsyncParkIo` | JT-12 | `Std.Async.start_task$handle0$await_io` |
| `AsyncParkIoUntil` | JT-12 | `Std.Async.start_task$handle0$await_io_until` |
| `AsyncParkSignal` | JT-13 | `Std.Async.start_task$handle0$await_signal` |
| `AsyncOpReady` | JT-12 | `Std.Async.io_wait` |

`Std.Async.start_task`, `resume_task`, `io_wait` and `resume_io` are the engine's entry functions of vm.md 「`Async`のタスク」; they are placed in every program that loads `Std.Async`, also when nothing starts a task (`std/Atomic.em` says it imports `Async` for that reason). `start_task` installs the `Async` handler, whose nine clauses each call one park row. Example: `run/std/std_atomic.em` (`main : Unit -> <IO> Unit`, four `Atomic` calls, no task) holds the four `Atomic` rows and these ten; `run/io/try_io_pipe_stderr_on_proc.em` (no `Async` at all in its text; `Exec` loads it) holds only these ten.

Consequences, by the plan's row -> unit map (i) and its unit order:

1. **No refused file with a task row turns on before JT-13.** JT-6 turns on 0 files, JT-7 0, JT-8 24 (the `par` files with no task row), JT-9 to JT-12 0, JT-13 133, JT-14 9, JT-15 10, JT-16 7.
2. JT-6's Tests line "`std_atomic.em` natively" and S-13's "`tests/ui/run/std/std_atomic.em` and `tests/ui/run/async/counter.em` pass natively" cannot hold at JT-6: both files hold `AsyncParkSignal` (JT-13). This is a plan item that cannot be met as written (for the Architect, 9.6).
3. `[I]` The same holds for the restated tests: a VM test's program that loads `Std.Async` (every `tasks.rs`, `chan.rs`, `io.rs`, `signal.rs`, `pinned.rs`, `gui.rs` program, and the `Std.Async` ones of `api.rs`, `ffi.rs`, `ffi_abandon.rs`, `workers.rs`) contains the same ten rows, so `NativeMachine::load` cannot lower it until the last of the ten has a lowering. JT-10 (restated `tasks`, after JT-9) and JT-11 (restated `chan`) cannot run their restated tests in the plan's order. Inferred: the test programs were not compiled by the harness, but they load `Std.Async` and the mechanism is the same.
4. The stand-in tests of `eml_nrt` (Rust thunks, no compiled program) are not affected.

