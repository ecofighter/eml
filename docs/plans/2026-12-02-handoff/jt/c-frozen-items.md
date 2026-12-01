# JT-1 (c): frozen items of `eml_sched` -> consumer (unit) -> test (the plan's 5.6, S-16)

Read at f1f843d2 (branch `plan/jit-tasks`, JT-1 part 3) from `.git/nc-keep/sc/cp-a.md` "Freeze" and `cp-b.md` "Freeze" (every item named there, in their order), the plan's 5.3 and 7.2, and A-6's rules (quoted in 5.6). Tags: [V] the item and its consumer named by the plan's text; [I] the consumer or test inferred from the plan's Work lines (the test name is the plan's where one exists, else the module the unit's Tests line names). "Stage" = the stage that has the item when this stage has no consumer: `jit-repl` (A-6: `Scripts::lending`, `Workers::session`), `native-prof` (the hooks, DIR-9's exception), or "eml_sched itself" (called by the loop or the run sequence, not by an engine). No cell is empty.

| # | Frozen item (file) | Frozen at | Consumer unit (production caller in `eml_nrt`) | Test |
|---|---|---|---|---|
| 1 | `Halt { Stopped, Panicked }` (`exec.rs`) | CP-A | JT-3 (`NativeExec::enter`'s result; H-2, H-6) [V] | `end::` one per settle row; `end::fatal::an_entry_panic_reads_nothing` |
| 2 | `Place { Worker(u32), Main }` (`exec.rs`) | CP-A | JT-3 (`NativeWorkers::policy(place)`, `stack(place)`, `Retired`'s place) [V] | `run::a_seed_reaches_the_policy` |
| 3 | `Env::place` (`exec.rs`) | CP-A | JT-3 (`on_worker`) [I] | `run::` (the 14 tests of `eml_nrt/tests/run.rs` on the new run) [I] |
| 4 | `Env::control` (`exec.rs`) | CP-A | JT-3 (`on_worker`: the `Ctx` and the safepoint's word) [I] | `run::`; `limits::` (JT-4) [I] |
| 5 | `Env::owners` (`exec.rs`) | CP-A | JT-3 (`Ctx::for_worker` on the run's `Owners`) [I] | `end::a_leak_in_a_peers_heap_is_reported` |
| 6 | `Env::host` (`exec.rs`) | CP-A | JT-3 (`on_worker`: the worker's `Ctx` host) [I] | `run::` [I] |
| 7 | `Env::take_core` (`exec.rs`) | CP-A | JT-3 (`Worker { core: WorkerCore<Standard>, .. }`, H-2) [V] | `exec::with_then_an_entry_then_with` (Miri, both models) |
| 8 | `Exec` trait: `M`, `P`, `with`, `enter` (`exec.rs`) | CP-A | JT-3 (`impl Exec for NativeExec`) [V] | `exec::with_then_an_entry_then_with`; `placement::the_exec_file_takes_no_reference_to_the_owner`; `placement::eml_enter_has_one_caller`; `placement::set_runtime_has_one_setter_and_one_clearing_site` |
| 9 | `Workers` trait: `Exec`, `Retired`, `on_worker` (`exec.rs`) | CP-A | JT-3 (`NativeWorkers`) [V] | `run::`, `end::` |
| 10 | `Workers::policy` | CP-A | JT-3 (`Standard::of(sched, k)`) [V] | `run::a_seed_reaches_the_policy` |
| 11 | `Workers::stack` | CP-A | JT-3 (`stack(place) = Options.stack`) [V] | `run::the_worker_stack_is_reserved` (kept, worker 0 of a separate run, 7.4.1) |
| 12 | `Workers::session` (default `false`) | CP-A | none here: `eml_nrt` keeps the default; stage `jit-repl` (A-6; deleted at `Close jit-repl` if it has no production caller there) [V] | `jit-repl`'s (none here) |
| 13 | `Root { Main, Result }` (`job.rs`) | CP-A | `Main`: JT-3; `Result`: JT-3 with stand-ins, compiled at JT-7 (H-11, JT-7 Work) [V] | `run::`; `run/async/main_is_the_root.em` natively (13.2, under P1 JT-7) [I] |
| 14 | `EntryKind { Start, Resume, ResumeIo }` (`job.rs`) | CP-A | `Start`, `Resume`: JT-3 (stand-ins), compiled JT-7; `ResumeIo`: JT-12 [V for JT-3, I for JT-12] | `tasks::a_started_closure_is_not_left_shared`, `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled`; `io::` stand-ins (JT-12) |
| 15 | `Entry { cell, worker, kind, word }` (`job.rs`) | CP-A | JT-3 (`enter`'s `Entry` arm) [V] | as row 14 |
| 16 | `Done { Join, Cell }` (`job.rs`) | CP-A | `Join`: JT-8; `Cell`: JT-14 [V] | `par::a_taken_child`; `tasks::compute_` stand-ins |
| 17 | `Job { g, id, site, done }` (`job.rs`) | CP-A | JT-3 (`enter`'s `Job` arm, stand-in), compiled JT-8 [V] | `par::a_taken_child`, `par::fatal::a_failing_taken_child_ends_the_run` |
| 18 | `Item { Root, Entry, Job }` (`job.rs`) | CP-A | JT-3 [V] | `run::`, `tasks::`, `par::` |
| 19 | `Marked::into_word` (`job.rs`) | CP-A | JT-8 (`eml_nrt_left` returns `job.g.into_word()`, H-3) [V] | `par::a_taken_child` |
| 20 | `Stopped { worker, cause }` (`run.rs`) | CP-A | JT-3 (`settle`) [V] | `end::` one per settle row |
| 21 | `Cause { Halt, Fault }` (`run.rs`) | CP-A | JT-3 (`settle`, matched exhaustively) [V] | `end::` (rows 2 to 5 of the settle table) |
| 22 | `Start { owners, host, config }` (`sequence.rs`) | CP-A | JT-3 (built once in `eml_nrt::run`) [V] | `run::` |
| 23 | `Start.driver` (`sequence.rs`, landed SC-11) | CP-B | JT-3 (the native `with_driver`) [V] | `run::an_injected_driver_runs_one_merged_worker`, `run::an_injected_driver_at_two_workers_is_refused`; the injected-driver restatements at JT-13 |
| 24 | `Retiree { place, retired, driver_kept }` (`sequence.rs`) | CP-A | JT-3 (`settle`) [V] | `end::` (the `driver_kept` row) |
| 25 | `Counts.workers` | CP-A | JT-3 (`Finished.workers`) [I] | `run::` [I]; the UI harness's `Finished` compare (JT-19 at N > 1) |
| 26 | `Counts.claims`, `Counts.join_waits` | CP-A | JT-3 (`Finished.claims`, `join_waits`, S-11) [V] | S-11's `Finished` fields; JT-17's `workers::` assertions on schedule-free facts [I] |
| 27 | `Counts.reorders` (landed SC-15) | CP-B | JT-3 (`Finished.reorders`, S-11) [V] | `ui::a_seed_reorders_two_ready_tasks` (JT-19); the Close message's per-seed counts (H-9) |
| 28 | `Counts.placed_tasks`, `Counts.pinned_tasks` (SC-15) | CP-B | JT-3 (into `Finished`, as the VM reports them) [I]; `pinned_tasks` first non-zero at JT-15 | restated `pinned::` (JT-15) [I] |
| 29 | `Counts.holds_raised`, `Counts.holds_lowered` (SC-15) | CP-B | JT-3 (into `Finished`) [I]; first non-zero at JT-15 (`gate.rs`) | restated `gui::` (JT-15) [I] |
| 30 | `Outcome { stop, exit, counts, retired }` (`sequence.rs`) | CP-A | JT-3 (`settle`) [V] | `end::` |
| 31 | `sequence::run` (`sequence.rs`) | CP-A | JT-3 (`eml_nrt::run`, S-5) [V] | `run::`; `placement::enter_has_one_caller` (`eml_sched`) |
| 32 | `WorkerCore::index` (`core.rs`) | CP-A | JT-3 (`take_notice(core.index())` at the safepoint; `Retired`'s index) [V] | `run::`; `limits::` (JT-4) |
| 33 | `WorkerCore::control` | CP-A | JT-3 (the safepoint's `poll`) [V] | `limits::a_task_over_real_raises` (JT-4) [I] |
| 34 | `WorkerCore::shared` | CP-A | JT-7 (the task rows reach the registry through it) [I] | `tasks::` stand-ins (JT-7) |
| 35 | `WorkerCore::here` (`unsafe fn`) | CP-A | JT-7 (task rows pass it to `cells` only, JG-7) [V] | `tasks::` stand-ins; Miri `scripts::` (JT-7) |
| 36 | `WorkerCore::schedule` | CP-A | JT-3 (`enter` schedules what `cells::finish` wakes), JT-7 (rows) [V] | `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled`; `tasks::` |
| 37 | `WorkerCore::set_root` | CP-A | JT-7 (`root_start` calls it) [V] | `tasks::` (the `AsyncRootStart` stand-in); `run/async/main_is_the_root.em` natively [I] |
| 38 | `WorkerCore::set_end` | CP-A | JT-3 (`Job` arm stand-in), JT-8 (`Done::Join`), JT-14 (`Done::Cell`) [V] | `par::a_taken_child`; `tasks::compute_` |
| 39 | `WorkerCore::next_owner` | CP-A | JT-7 (`start` asks `next_owner(false)`), JT-15 (`next_owner(true)`) [V] | `tasks::` (JT-7); restated `pinned::` (JT-15) |
| 40 | `WorkerCore::signs` | CP-B | JT-4 (the worker writes its bounds, `set_stack`; `Signs` read by the hook test) [I]; production reader `native-prof` | `hooks::the_stack_bounds_are_read_from_another_thread` |
| 41 | `WorkerCore::host` | CP-B | JT-12 (I/O rows choose the hosting worker) [V: 5.6 "JT-9, JT-12"] | `io::` stand-ins (JT-12) |
| 42 | `WorkerCore::own_driver` (`unsafe fn`, SC-17) | CP-B | JT-12 (I/O rows, `cells` functions only, JG-7); JT-15 (`GateHost`'s implementer, H-7) [V] | `io::` stand-ins; restated `io::` (JT-13); `gui::` (JT-15) |
| 43 | `WorkerCore::now_floor`, `now_ceil` | CP-B | JT-9 (`AsyncParkTime`, `AsyncCancelPoint`'s deadline reads) [V: 5.6] | `tasks::` (JT-9) |
| 44 | `WorkerCore::open_gate`, `release_gate`, `swap_holds`, `holds`, `wake` | CP-B | JT-15 (`gate.rs`, H-7) [V] | restated `gui::` (JT-15) |
| 45 | `WorkerCore::spend` | CP-B | JT-9 (`AsyncSpendBudget`; every spending row from JT-9 on, H-9), JT-11 (answer 3) [V] | `rows::the_spending_marks_are_runtime_mds_list`; `chan::a_spent_budget_answers_three_before_it_reserves` (JT-11) |
| 46 | `WorkerCore::set_stack` (added at JT-4, A-1, Y-9) | JT-4 (freezes at CP-0) | JT-4 (each worker writes its bounds) [V] | `hooks::the_stack_bounds_are_read_from_another_thread`; `placement::the_hooks_decide_nothing` (`eml_sched`) gains `stack` |
| 47 | `fork::fork` (`unsafe fn`) | CP-A | JT-8 (`eml_nrt_fork`) [V] | `par::a_child_run_in_place`, `par::a_taken_child`; CLIF `par::the_sequence_has_no_unwind_point` |
| 48 | `fork::fork_cell` (`unsafe fn`) | CP-A | JT-14 (`AsyncForkJob`) [V] | `tasks::compute_` stand-ins; `par::a_join_wait_with_a_compute_and_a_task` |
| 49 | `fork::take_own` | CP-A | JT-8 (`eml_nrt_left`) [V] | `par::a_child_run_in_place` |
| 50 | `fork::wait_join` | CP-A | JT-8 (`eml_nrt_join`) [V] | `par::a_taken_child`, `par::fatal::a_stop_during_the_wait` |
| 51 | `fork::join` (`unsafe fn`) | CP-A | JT-8 (`eml_nrt_join`) [V] | `par::the_record_restores_the_parent` |
| 52 | `Policy::pick`, `Policy::budget` (SC-15) | CP-B | no `eml_nrt` caller by design: the loop calls them on `Standard` (H-1: no policy type in `eml_nrt`); this stage's consumer is JT-3's `policy(place)` returning `Standard` [V] | `run::a_seed_reaches_the_policy`; `ui::a_seed_reorders_two_ready_tasks` (JT-19) |
| 53 | `Policy::at`, `Point`, `ShellPoint` | CP-A / CP-B | no `eml_nrt` caller: the loop and the shells call `at` (eml_sched itself); `Standard`'s `at` does nothing; stage `native-prof` reads `Point` (H-6's argument) [I] | `eml_sched`'s own tests (`policy::`, `explore::`); none here |
| 54 | `InOrder`, `Seeded::new` | CP-B | JT-3 (through `Standard::of`) [V] | `run::a_seed_reaches_the_policy` |
| 55 | `Standard`, `Standard::of` | CP-B | JT-3 (`policy(place) = Standard::of(sched, k)`, N for `Place::Main`) [V] | `run::a_seed_reaches_the_policy` |
| 56 | `pool::Answer`, `pool::submit` (`unsafe fn`), `pool::take` (`unsafe fn`) | CP-B (SC-16's `# Safety`) | JT-16 (`rows/blocking.rs`) [V] | restated `ffi::`, `ffi_abandon::`; `ffi_abandon::a_call_the_run_abandoned_still_reads_its_lent_argument` (ASan) |
| 57 | `script::Enter`, `Script::new`, `Scripts::new` | CP-B | JT-7 (`#[cfg(test)] mod scripts` of each `rows/task/` file, H-4), widened by each row unit; no production caller by design (a test harness of `eml_sched`) [V] | Miri `scripts::` (JT-7 on, both models) |
| 58 | `Scripts::lending` (`unsafe fn`) | CP-B | none here; stage `jit-repl` (A-6; deleted at `Close jit-repl` without a production caller) [V] | `jit-repl`'s (none here) |
| 59 | `Signs::current`, `Signs::phase`, `Phase`, `NO_CELL`, `JOB_TAG` (`run.rs`) | CP-B | tests only here (JT-8's spin on `Signs::phase == Join`); production reader stage `native-prof` (the hook exception, DIR-9) [V] | `par::a_taken_child`, `par::fatal::a_stop_during_the_wait` (the spin) |
| 60 | `Signs::stack` (added at JT-4, A-1, Y-9) | JT-4 (freezes at CP-0) | written by JT-4 (`set_stack`); production reader stage `native-prof` (DIR-9's exception) [V] | `hooks::the_stack_bounds_are_read_from_another_thread` |
| 61 | `counters::new`, `counters::find`, `Counter::{word, add_and_load, load, store}` (`counters.rs`) | CP-B | JT-6 (`rows/task/atomic.rs`, D-15) [V] | `tasks::a_counter_word_outside_the_table_is_an_internal_error`; `atomic::checked_calls_the_entry`; `run/std/std_atomic.em` natively (JT-6 in the plan; JT-7 under P1, 13.10) |
| 62 | `eml_steps::limit::{Limit, Site, Probe, Hit, hit}` | CP-B | JT-4 (`eml_nrt_safepoint`, edge `eml_nrt -> eml_steps`) [V] | `limits::a_task_over_real_raises`, `limits::fatal::a_job_over_real_stops` |
| 63 | `eml_steps` kernels `open`, `sleepers`, `plan`, `idle`, `verdict`, `Label` | CP-B | no `eml_nrt` caller by design: the loop (eml_sched itself) [V: cp-b "frozen since SC-3 / SC-6b"] | `eml_steps`' Verus proofs and `explore::`; none here |

Not frozen (cp-b): `park.rs`, `cells`, `config`, `error`, `doorbell`, `driver`. `config.rs`'s `Finished` gains `claims`, `join_waits`, `reorders` at JT-3 (5.4); that is not a frozen item.

Check against A-6 [V]: every item whose consumer is this stage has a production caller in `eml_nrt` by the Close (rows 1 to 11, 13 to 39, 41 to 51, 54 to 56, 61, 62; rows 13, 14, 16, 28, 29 by the units named). The items without one are stated: `Workers::session`, `Scripts::lending` (`jit-repl`); `WorkerCore::signs`, `Signs::{current, phase, stack}`, `Phase`, `NO_CELL`, `JOB_TAG` (`native-prof`); `Policy::{pick, budget, at}`, `Point`, `ShellPoint`, the kernels (called by `eml_sched`'s own loop, which every native run executes); `script::{Enter, Script, Scripts::new}` (a test harness, used by the row scripts).
