# JT-1 (d): the ledger rows

Read at f1f843d2 (branch `plan/jit-tasks`, JT-1 part 3): `docs/plans/2026-11-17-runtime/02-ledger.md` (111 rows) and the old design-level plan (`docs/plans/2026-11-17-jit-tasks.md` at f1f843d2, whose unit numbers JT-1..JT-16 the ledger cites). Tags: [V] read; [I] inferred.

## 1. The DIR-14 row (new, row 112)

| # | Section | Rule | Fate | Where | VM copy deleted at |
|---|---|---|---|---|---|
| 112 | (the VM's test files; DIR-14, 00 §D D-21 (b)) | The tests of `crates/eml_vm/tests/{run, api, tasks, par, chan, io, signal, pinned, seat, ffi, ffi_abandon, workers}.rs` and `crates/eml_rows/tests/gui.rs` that `jit-tasks` restates on native code exist twice, with the same names and expected values, until the VM's files go: 254 tests (the `jit-tasks` plan's 7.4.4 and its appendix 13.1) | kept | `crates/eml_native/tests/{vm_run, vm_api, tasks, par, chan, io, signal, pinned, seat, gui, ffi, ffi_abandon, workers}.rs`, restated in `jit-tasks` JT-8 to JT-17 (K2: a test that needs another value natively stops its unit and stays VM-only); the 20 `jit-repl` tests are restated by `jit-repl`; the 48 not restated are deleted with their files (kind 1, listed one by one by VR-2) | vm-retire (VR-2) |

## 2. Rows whose test or unit is "at jit-tasks" (old unit number -> this plan's unit)

The old numbers are the design-level plan's (JT-1..JT-16, replaced by this plan; 5.2 Y-8). Every row below keeps its fate except row 55.

| Row | Section | Old "Where" (jit-tasks part) | New unit | Discharging test | New text of the jit-tasks part of "Where" |
|---|---|---|---|---|---|
| 3 | 誤り、止めること、終わり | "the registry's task check stays with the engine's end (JT-5)" | JT-3 | `end::` (the settle table, H-6: `Engine::end` over every heap on success) [V] | the registry's task check stays with the engine's end (`jit-tasks` JT-3: the settle table's first row; `end::`) |
| 13 | 誤り、止めること、終わり | "X-2: `eml_nrt` runs the mode's end checks over `Outcome.retired` (JT-5)" | JT-3 | `end::a_leak_in_a_peers_heap_is_reported`, `end::fatal::an_entry_panic_reads_nothing` [V] | X-2: `eml_nrt` runs the mode's end checks over `Outcome.retired` (`jit-tasks` JT-3; `end::a_leak_in_a_peers_heap_is_reported`) |
| 15 | 上限と割り込み; `Async` のタスク (タスクの上限) | "...; JT-3" | JT-4 (the safepoint's `limit::hit`, `limits.rs`) | `limits::a_task_over_real_raises`, `limits::fatal::a_job_over_real_stops` [V] | `jit-tasks` JT-4 (`limits::a_task_over_real_raises`, `limits::fatal::a_job_over_real_stops`) |
| 18 | 上限と割り込み | "JT-5 (`spawns.rs`' site list)" | JT-3 (`Masked::new` in `eml_cli` goes), JT-18 (the calling thread's spawn) | `spawns.rs`' site list (7.4.2 row 2) [V] | `jit-tasks` JT-3 and JT-18 (`spawns.rs`' site list) |
| 39 | タスクとスケジュール | "...; JT-5" | JT-3 | S-11 (`Finished.{claims, join_waits, reorders}` from `Outcome.counts`); `run::` [I for the test name] | `jit-tasks` JT-3 (`Finished.claims`, `join_waits`, `reorders` filled from `Outcome.counts`) |
| 55 | タスクとスケジュール | "the engine's safepoint (JT-3)", fate `kept` | JT-3 (`take_notice(core.index())` at the safepoint) | the fate becomes `changed` by 00 §D D-23 (Y-14, A-2): native code lowers NOTICE and collects nothing inside an item; `signal::a_busy_worker_collects_a_signal_and_a_second_one_stops_it` stays VM-only (13.8 / (i)) [V] | fate `changed`; Where: 00 §D D-23 (Y-14, the Architect's A-2): an item lowers its worker's NOTICE at a safepoint and collects nothing; the loop collects between items (runtime.md 「workerのループ」); a stop bit still wins at the safepoint's `poll`; `jit-tasks` JT-3; `signal::a_busy_worker_collects_a_signal_and_a_second_one_stops_it` stays VM-only |
| 69 | GUIのPark | "JT-6 (the native `GateHost` implementer)" | JT-15 (`gate.rs`) | restated `gui::` (13.1) [V] | `jit-tasks` JT-15 (`gate.rs`, the native `GateHost` implementer; restated `gui::`) |
| 92 | `par` の fork と join | "JT-8 (native `par` errors)" | JT-8 | restated `par::` and `par::fatal::a_failing_taken_child_ends_the_run` [I: which test pins the function and position] | `jit-tasks` JT-8 (native `par` errors; the restated `par::` tests) |
| 93 | `par` の fork と join | "...; JT-3" | JT-4 (`limits::set` at `NativeExec::enter` and the three `par` entries, H-8) | `limits::fatal::a_job_over_real_stops` [V] | `jit-tasks` JT-4 (the class set at `enter` and the `par` entries; `limits::fatal::a_job_over_real_stops`) |
| 97 | `par` の fork と join (`compute` の仕事) | "JT-6 (the take row)" | JT-14 (`AsyncTakeJob`) | `tasks::compute_` stand-ins [V] | `jit-tasks` JT-14 (`AsyncTakeJob`; `tasks::compute_`) |
| 101 | `Async` のタスク (終わり) | "JT-6 (the task rows' bottom)" | JT-3 (`enter` calls `cells::finish` with `Current`'s outcome and schedules what it wakes, H-2) and JT-7 (the `finish_*` rows deposit in `Current`) | `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled` (JT-3), `tasks::` stand-ins (JT-7) [V] | `jit-tasks` JT-3 (`enter` hands the end to `cells::finish`; `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled`) and JT-7 (the `finish_*` rows) |
| 105 | `Async` のタスク (取り消しの届け方) | "...; JT-6" | JT-16 (T16's second rule, H-5) | restated `ffi::` / `ffi_abandon::` cancel tests; `run/async/blocking_fixture_cancelled.em` natively [I for the test names] | `jit-tasks` JT-16 (T16's rules; `run/async/blocking_fixture_cancelled.em` natively) |
| 111 | `Async` のタスク (セルと登録表) | "the rows are JT-6's" | JT-6 (same number in this plan) | `tasks::a_counter_word_outside_the_table_is_an_internal_error`, `atomic::checked_calls_the_entry` [V] | the rows are `jit-tasks` JT-6's (`tasks::a_counter_word_outside_the_table_is_an_internal_error`) |

Not "at jit-tasks": row 85 ("the roots: jit-repl"), row 13's "X-3: recovery is session-side (jit-repl JR-4)" (kept as is). No row becomes `dropped` (9.6).
