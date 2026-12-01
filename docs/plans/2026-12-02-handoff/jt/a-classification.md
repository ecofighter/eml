# JT-1 (a): the classification of the 322 VM tests

Read at f1f843d2 (branch `plan/jit-tasks`, JT-1 part 2). Every test read in its file: its body, the helpers it calls and the program it runs. Nothing was run natively. Tags: a cell or note marked `[I]` is inferred (from the spec and the code read, not from a run); everything else is derived from the test's text.

Throwaway files (`.git/nc-keep/jt/work/p2/`): `extract.py` (finds every `#[test]` with its module path and line range), `tests.json` (its output), `classes.py` (the hand classification, one entry per test), `render_a.py` (checks that every test has exactly one entry and renders the tables below), `nextest-list.txt` (`cargo nextest list -p eml_vm -p eml_rows`), `nextest-list-rows-gui.txt` (`cargo nextest list -p eml_rows --features gui,tls`).

## Rules applied

- By construct (the plan's JT-1 (a)): a `Machine::new(..)` / `execute` that loads and runs one program is restated on `NativeMachine` (through `execute_native` or the native `with_driver`); `Machine::extend`, session roots (`root_get` / `root_set`, `run_lir_merged`), recovery, `run_shown` and a merged `Machine` at N > 1 are `jit-repl`; `with_driver` is restated at one worker in the merged seat (the 13 sites of the plan, all found: api.rs 449, 552; ffi.rs 528; io.rs 384, 436, 610, 660, 1001, 1065, 1071, 1794; signal.rs 310; seat.rs 68); `placed` / `placed_jobs` are read as `claims` or as what the job did (`[I]`: that native `claims` count what these tests mean), or the test is not restated; `preemptions`, `Seeded` preemption and `Seat` internals are not restated.
- Also not restated (the plan's "not restated: reason"): a test that runs no program (type properties, `RunConfig` builders, `RuntimeError` methods), a VM disassembly, a VM `CodeBase` check, a test that pins `Limits.max_depth` (native.md 「VMとの違い」 item 1), a test whose expected error names a function where native code names `<native code>` (item 4), the VM-only collect of (i), and two tests whose native twin already exists with the same name and program (`checked::`). Seeded tests that read only schedule-free fields are restated (native runs take a seed through `Standard::of`, JT-3); a seeded test about preemption is not.
- Unit: the unit 7.4.4 gives the file, except that a test runs at N > 1 goes to JT-17, and a test whose program reaches a row of a later unit goes to that unit (4 `tasks.rs` tests call `Async.compute`, JT-14; marked `[I]` because the rows were read from the program's text, not compiled). `run.rs` (all 20 tests synchronous) is placed at JT-10, the unit whose Work restates it; 7.4.4 also names "JT-3 (sync)" for it, and JT-3's Work does not list it: open question 1.
- N: the `Limits.workers` the original sets (or `1` by default). A test that runs at both 1 and N workers is N > 1. A pinned or GUI run at `workers = 1` has two threads (worker 0 and the main worker) and is `1` here.
- `fatal::` (section 6): a restated run that ends early (error, stop, interrupt, `exit`) at N > 1, or through an entry's error at one worker. At one worker an uncaught fault, `panic`, safepoint stop or the root's failure is recorded by an entry (`worker::record`, native.md 「externの失敗」 step 4) and ends through `eml_fatal`, so it is `fatal::`; a leak found at the end, an `exit` (unwound normally), a `Deadlock`, and a stop the loop takes while every task waits are not (`[I]` where the note says so). An `exit` or error in a pinned run at `workers = 1` is marked `fatal::` `[I]`: two threads run.
- Real time: the original runs on `Clock::Real` (or a real-clock helper: `run_real*`, `run_on_files`, `run_exec`, `machine()` of `ffi_abandon.rs`), or waits on wall time (`thread::sleep`, `Instant`, `recv_timeout` watchdogs). 7.4.5: the restatements of these are the only real-time tests the stage may add.

## Counts per file

Plan = the plan's 7.4.4 column. `nextest list` = the Linux listing at f1f843d2: `api.rs` lists 32 (its `a_stream_open_of_a_device_fails_at_once` is `cfg(windows)`); `gui.rs` needs `--features gui` (default features list `gui_off::` instead) and lists 18: of its 21 source tests, the three backend tests are `cfg(gui-native)` per OS and `a_failed_backend_creation_fails_each_run_and_lowers_the_holds` is `cfg(not(gui-native))`, so a Linux build with `gui-native` lists 18 too (the Qt test in place of that one). Every source count matches the plan's; no count was adjusted.

| VM file | Tests (source) | Plan | `nextest list` (Linux) | Restated | `jit-repl` | Not restated | Restated by unit | of them N > 1 | of them `fatal::` | Real time (all classes) | Native file |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `crates/eml_vm/tests/run.rs` | 20 | 20 | 20 | 14 | 0 | 6 | JT-10 14 | 0 | 3 | 0 | `vm_run.rs` |
| `crates/eml_vm/tests/api.rs` | 33 | 33 | 32 | 17 | 2 | 14 | JT-10 4, JT-12 2, JT-13 10, JT-17 1 | 1 | 1 | 14 | `vm_api.rs` |
| `crates/eml_vm/tests/tasks.rs` | 29 | 29 | 29 | 29 | 0 | 0 | JT-10 25, JT-14 4 | 0 | 2 | 0 | `tasks.rs` |
| `crates/eml_vm/tests/roots.rs` | 8 | 8 | 8 | 0 | 7 | 1 |  | 0 | 0 | 0 | (none) |
| `crates/eml_vm/tests/par.rs` | 19 | 19 | 19 | 9 | 0 | 10 | JT-8 9 | 0 | 3 | 0 | `par.rs` |
| `crates/eml_vm/tests/chan.rs` | 17 | 17 | 17 | 17 | 0 | 0 | JT-11 11, JT-17 6 | 6 | 0 | 0 | `chan.rs` |
| `crates/eml_vm/tests/io.rs` | 41 | 41 | 41 | 41 | 0 | 0 | JT-12 1, JT-13 26, JT-17 14 | 14 | 1 | 12 | `io.rs` |
| `crates/eml_vm/tests/signal.rs` | 11 | 11 | 11 | 10 | 0 | 1 | JT-13 5, JT-17 5 | 5 | 3 | 11 | `signal.rs` |
| `crates/eml_vm/tests/pinned.rs` | 34 | 34 | 34 | 32 | 1 | 1 | JT-15 22, JT-17 10 | 10 | 5 | 13 | `pinned.rs` |
| `crates/eml_vm/tests/seat.rs` | 9 | 9 | 9 | 2 | 1 | 6 | JT-15 2 | 0 | 0 | 1 | `seat.rs` |
| `crates/eml_rows/tests/gui.rs` | 21 | 21 | 18 | 21 | 0 | 0 | JT-15 17, JT-17 4 | 4 | 1 | 2 | `gui.rs` |
| `crates/eml_vm/tests/ffi.rs` | 34 | 34 | 34 | 29 | 3 | 2 | JT-16 26, JT-17 3 | 3 | 2 | 13 | `ffi.rs` |
| `crates/eml_vm/tests/ffi_abandon.rs` | 12 | 12 | 12 | 10 | 2 | 0 | JT-16 6, JT-17 4 | 4 | 4 | 12 | `ffi_abandon.rs` |
| `crates/eml_vm/tests/workers.rs` | 34 | 34 | 34 | 23 | 4 | 7 | JT-17 23 | 23 | 7 | 6 | `workers.rs` |
| total | 322 | 322 | 318 | 254 | 20 | 48 | | 70 | 32 | 84 | |

## Where the classification differs from what 7.4.4 expected (reported, not adjusted)

1. `roots.rs`: 7.4.4 has 8 tests -> native `roots.rs` at JT-10. All 8 use session roots (`run_lir_merged`, or `extend` with recovery in `run_inputs`) or a disassembly: 7 `jit-repl`, 1 not restated, 0 restated. No native `roots.rs` this stage.
2. `par.rs`: 7.4.4 names JT-8 and JT-17. Every `par.rs` run is at one worker (`Limits::default()`), so JT-17 gets none from it; 6 of its 19 tests pin `max_depth` and are not restated (open question 2).
3. `seat.rs`: 7.4.4 has "JT-15 (1 `with_driver`)". The site (seat.rs:68) is `a_separate_machine_refuses_an_injected_driver`, which has no native form (the native seat follows from `with_driver`, H-1): not restated. Restated: 2 of 9.
4. `tasks.rs`: 4 tests reach the job rows (`Async.compute`) and go to JT-14, not JT-10 `[I]`.
5. `api.rs`: two `Std.Stream` tests on the real clock go to JT-12, a unit 7.4.4 does not name for `api.rs`; one test runs at 1 and 4 workers (JT-17).
6. `io.rs`: its one-worker `Std.Stream` tests all run on an injected driver (`FileWatch`, `with_driver`), so they go to JT-13 with the other injected-driver restatements; its `Std.Exec` tests all run at 4 workers (JT-17). JT-12 restates from `io.rs` only `io::child_main` (the child process of the `Exec` tests, a `#[test]` that returns at once without its variable). JT-12's "restated `io` (its `Stream` / `Exec` part, one worker)" is therefore empty but for that helper; JT-12's restated tests are `api.rs`'s two `Stream` tests.
7. `ffi_abandon.rs`: H-5's ASan test `ffi_abandon::a_call_the_run_abandoned_still_reads_its_lent_argument` has no original to restate: the nearest original that reads a lent argument after the run abandoned the call is `a_large_string_lent_to_an_abandoned_call_is_read_after_recovery` (`jit-repl`: `extend` after recovery); the one-worker `a_large_array_lent_to_an_abandoned_call_keeps_its_page` is restated. So the ASan test is a new test (the re-examination's "if not, it is a new test").
8. Seven restated tests carry a K2 risk the plan should know before their unit (their expected value may differ natively; by K2's stop rule the unit then stops and the test becomes VM-only by amendment): `run::a_heap_fault_inside_an_extern_with_a_position_carries_it`, `tasks::a_root_failure_names_main`, `tasks::await_raises_the_panic_of_the_task_again` (the native name of a re-raised root failure must be `main`), `par::a_child_does_not_reach_the_handler_of_its_parent` (the native message of a missing evidence), `workers::stats_at_two_workers_equal_one_worker` (`schedule_independent` keeps `shared_objects`, which 7.4.2 row 12 makes schedule-dependent natively at N > 1), and every `placed` reader re-pointed to `claims` `[I]`.

9. The units in this table assume the plan's row -> unit map. (b) finds that every program that loads `Std.Async` holds ten rows of JT-7, JT-9, JT-11, JT-12 and JT-13 (the `Async` handler's park clauses and `io_wait`), so `[I]` no restated test whose program loads `Std.Async` can load natively before JT-13 in the plan's order: the JT-10 (`tasks.rs`, `vm_api.rs`, the async `vm_run.rs`: none) and JT-11 (`chan.rs`) restatements are blocked unless (b)'s PROPOSED P1 is taken. `par.rs` (hand-written LIR without `Std.Async`) and the synchronous `vm_run.rs` / `vm_api.rs` tests are not affected.

None of these is a kind-1 or kind-2 change outside 7.4: the not-restated and `jit-repl` tests are 7.4.1's last row ("VM tests not restated: 7.4.4's third column", deleted at VR-2), and a restated test's value is never changed (K2).

## Proposed final native file names

Under `crates/eml_native/tests/`, none colliding with the existing `abi, abort, apply, calls, c, checked, clif, data, effects, evidence, machine, placement, raise, rc, reuse, rows, unsupported` (`.rs`), `common/`, `ir/`: `vm_run.rs`, `vm_api.rs`, `tasks.rs`, `par.rs`, `chan.rs`, `io.rs`, `signal.rs`, `pinned.rs`, `seat.rs`, `gui.rs`, `ffi.rs`, `ffi_abandon.rs`, `workers.rs` (13 files; no `roots.rs`). Constraints found: `io.rs` must keep that name and `child_main` its path, because the `Exec` tests start the test binary with `--exact io::child_main`; `par.rs` also holds the plan's CLIF pin `par::the_sequence_has_no_unwind_point` (no name clash with the 9 restated names); `gui.rs` needs `eml_rows` with `gui` as a dev-dependency of `eml_native` (deliverable (e)). The VM's `run.rs` / `api.rs` keep the `vm_` prefix the plan proposed because `eml_nrt/tests` has `run::` and the names read better apart; nothing forces it.

## Lists

### Real-time tests (84)

- `api::an_interrupt_wakes_a_sleeping_worker` (restated)
- `api::a_real_run_with_a_doorbell_has_a_monitor_from_its_start` (restated)
- `api::a_real_connection_is_accepted` (restated)
- `api::a_real_connection_carries_bytes_between_tasks` (restated)
- `api::a_real_read_after_a_finished_probe_does_not_wait` (restated)
- `api::a_real_read_chunk_within_keeps_the_stream` (restated)
- `api::a_real_read_line_reads_lines_split_across_writes` (restated)
- `api::a_real_write_of_8_mib_arrives_whole` (restated)
- `api::an_interrupt_stops_a_run_blocked_in_a_real_accept` (restated)
- `api::an_interrupt_stops_a_run_waiting_on_a_lookup` (restated)
- `api::a_timeout_around_a_slow_lookup_returns_none` (restated)
- `api::a_real_file_is_written_and_read_back` (restated)
- `api::a_stream_open_of_a_fifo_or_a_socket_fails_at_once` (restated)
- `api::a_stream_open_of_a_device_fails_at_once` (restated)
- `io::a_stream_closed_on_worker_1_reaches_its_peer` (restated)
- `io::a_stream_accepted_and_closed_on_worker_1_reaches_its_peer` (restated)
- `io::a_stream_closed_by_its_busy_host_reaches_its_peer_on_worker_1` (restated)
- `io::an_echo_between_two_workers_completes` (restated)
- `io::an_accepted_stream_is_used_on_the_worker_of_its_first_task` (restated)
- `io::a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host` (restated)
- `io::an_accepted_stream_closed_before_any_op_reaches_its_peer` (restated)
- `io::an_accepted_stream_left_at_an_exit_is_closed` (restated)
- `io::child_main` (restated)
- `io::a_child_pipe_is_adopted_by_another_worker` (restated)
- `io::a_wait_from_a_task_placed_on_worker_2_ends` (restated)
- `io::a_cancelled_exec_wait_kills_the_child` (restated)
- `signal::a_relayed_signal_without_a_waiter_stops_the_run` (restated)
- `signal::a_pending_signal_reaches_a_waiter_through_the_monitor` (restated)
- `signal::a_waiter_keeps_an_otherwise_idle_run_alive` (restated)
- `signal::an_unheard_scheduled_terminate_stops_the_run` (restated)
- `signal::a_busy_worker_collects_a_signal_and_a_second_one_stops_it` (not restated)
- `signal::an_injected_driver_does_not_listen_for_os_signals` (restated)
- `signal::a_pending_signal_reaches_a_waiter_on_two_workers` (restated)
- `signal::a_pending_signal_reaches_a_waiter_on_worker_1` (restated)
- `signal::a_second_terminate_stops_a_run_on_two_workers` (restated)
- `signal::an_interrupt_stops_a_run_on_two_workers` (restated)
- `signal::the_memory_limit_wakes_a_worker_sleeping_on_a_long_deadline` (restated)
- `pinned::a_pinned_timer_fires_on_the_real_clock` (restated)
- `pinned::a_pinned_listener_serves_a_worker_0_client` (restated)
- `pinned::a_socket_moves_from_a_pinned_task_to_worker_0` (restated)
- `pinned::an_error_in_main_ends_a_run_with_a_pinned_read_in_flight` (restated)
- `pinned::a_pinned_task_closing_a_socket_wakes_a_sleeping_worker_0` (restated)
- `pinned::a_main_park_runs_on_the_caller_thread` (restated)
- `pinned::a_holding_park_defers_the_deadlock_verdict` (restated)
- `pinned::a_park_that_never_runs_pending_still_ends_main` (restated)
- `pinned::a_park_that_returns_at_its_timeout_collects_a_pinned_timer` (restated)
- `pinned::an_interrupt_reaches_a_main_worker_in_a_custom_park` (restated)
- `pinned::a_pinned_socket_read_completes_under_the_default_park` (restated)
- `pinned::io_source::a_park_waiting_on_the_io_source_finishes_a_pinned_exchange` (restated)
- `pinned::io_source::a_wake_with_nothing_in_flight_does_not_leave_the_source_ready` (restated)
- `seat::a_separate_machine_runs_twice` (restated)
- `ffi::a_blocking_call_copies_mixed_object_arguments_on_the_pool` (restated)
- `ffi::a_blocking_call_writes_an_array_on_the_pool` (restated)
- `ffi::another_task_runs_during_a_blocking_call` (restated)
- `ffi::a_blocking_call_runs_on_the_driver_of_worker_one` (restated)
- `ffi::a_cancelled_blocking_call_resumes_after_its_job` (restated)
- `ffi::a_failing_scope_waits_for_its_cancelled_blocking_call` (restated)
- `ffi::a_cancelled_blocking_call_writes_its_array_back` (restated)
- `ffi::a_blocking_call_receives_a_large_array_itself` (restated)
- `ffi::a_blocking_call_receives_a_copy_of_a_small_array` (restated)
- `ffi::a_blocking_call_fills_a_large_array_on_the_pool` (restated)
- `ffi::another_task_allocates_while_a_blocking_call_writes_a_large_array` (restated)
- `ffi::a_blocking_call_reads_a_large_string_shared_with_another_worker` (restated)
- `ffi::a_blocking_call_reads_a_large_constant_string` (restated)
- `ffi_abandon::an_exit_during_a_blocking_call_keeps_its_code` (restated)
- `ffi_abandon::an_exit_during_a_blocking_call_keeps_its_code_on_worker_one` (restated)
- `ffi_abandon::two_hung_workers_share_one_budget` (restated)
- `ffi_abandon::an_interrupt_during_a_blocking_call_recovers` (restated)
- `ffi_abandon::an_interrupt_during_a_blocking_call_recovers_on_worker_one` (restated)
- `ffi_abandon::a_machine_that_abandoned_a_job_runs_again` (jit-repl)
- `ffi_abandon::a_handle_lent_to_an_abandoned_call_is_destroyed_after_it_returns` (restated)
- `ffi_abandon::an_array_lent_to_an_abandoned_call_is_written_to_a_copy` (restated)
- `ffi_abandon::execute_keeps_the_exit_code_of_a_run_that_abandoned_a_job` (restated)
- `ffi_abandon::a_large_array_lent_to_an_abandoned_call_keeps_its_page` (restated)
- `ffi_abandon::a_large_array_lent_on_worker_one_keeps_its_page` (restated)
- `ffi_abandon::a_large_string_lent_to_an_abandoned_call_is_read_after_recovery` (jit-repl)
- `workers::an_interrupt_ends_a_run_with_idle_workers` (restated)
- `workers::an_interrupt_stops_a_child_on_another_worker` (restated)
- `workers::an_interrupt_reaches_worker_0_parked_in_join_wait` (restated)
- `workers::an_interrupt_reaches_a_parked_worker_without_a_doorbell` (restated)
- `workers::a_timer_on_worker_1_fires_on_the_real_clock` (restated)
- `workers::tasks_on_other_workers_run_while_main_blocks_in_an_extern` (restated)
- `gui::quit_after_the_run_returned_interrupts_the_program` (restated)
- `gui::pinned_net_io_completes_inside_a_gui_run_on_the_real_clock` (restated)

### Restated at N > 1 (70, all JT-17)

- `api::a_real_file_is_written_and_read_back`
- `chan::producers_on_both_workers_feed_the_root_task`
- `chan::parked_receivers_on_both_workers_are_woken_by_the_root`
- `chan::lin_items_cross_workers_and_come_back`
- `chan::receivers_cancelled_on_both_workers_leave_the_queue`
- `chan::every_item_reaches_one_receiver_on_eight_workers`
- `chan::counters_add_atomically_across_workers`
- `io::a_forwarded_submit_is_settled_by_its_host`
- `io::a_shutdown_on_worker_1_is_done_by_its_host`
- `io::a_forwarded_control_in_a_cancelled_scope_completes`
- `io::a_stream_closed_on_worker_1_reaches_its_peer`
- `io::a_stream_accepted_and_closed_on_worker_1_reaches_its_peer`
- `io::a_stream_closed_by_its_busy_host_reaches_its_peer_on_worker_1`
- `io::an_echo_between_two_workers_completes`
- `io::an_accepted_stream_is_used_on_the_worker_of_its_first_task`
- `io::a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host`
- `io::an_accepted_stream_closed_before_any_op_reaches_its_peer`
- `io::an_accepted_stream_left_at_an_exit_is_closed` (`fatal::`)
- `io::a_child_pipe_is_adopted_by_another_worker`
- `io::a_wait_from_a_task_placed_on_worker_2_ends`
- `io::a_cancelled_exec_wait_kills_the_child`
- `signal::a_pending_signal_reaches_a_waiter_on_two_workers`
- `signal::a_pending_signal_reaches_a_waiter_on_worker_1`
- `signal::a_second_terminate_stops_a_run_on_two_workers` (`fatal::`)
- `signal::an_interrupt_stops_a_run_on_two_workers` (`fatal::`)
- `signal::the_memory_limit_wakes_a_worker_sleeping_on_a_long_deadline` (`fatal::`)
- `pinned::children_of_a_pinned_task_stay_on_the_main_worker`
- `pinned::par_in_a_pinned_task_is_placed_on_a_worker`
- `pinned::compute_in_a_pinned_task_is_placed_on_a_worker`
- `pinned::pinned_tasks_are_counted`
- `pinned::spawn_off_main_from_a_pinned_task_runs_on_a_worker`
- `pinned::closing_a_pinned_scope_waits_for_an_unpinned_child`
- `pinned::cancelling_a_pinned_scope_reaches_an_unpinned_child`
- `pinned::a_park_that_never_runs_pending_still_ends_main`
- `pinned::an_interrupt_reaches_a_main_worker_in_a_custom_park` (`fatal::`)
- `pinned::worker_panic::a_park_whose_drop_panics_ends_the_run`
- `ffi::c_calls_on_two_workers`
- `ffi::a_blocking_call_runs_on_the_driver_of_worker_one`
- `ffi::a_blocking_call_reads_a_large_string_shared_with_another_worker`
- `ffi_abandon::an_exit_during_a_blocking_call_keeps_its_code_on_worker_one` (`fatal::`)
- `ffi_abandon::two_hung_workers_share_one_budget` (`fatal::`)
- `ffi_abandon::an_interrupt_during_a_blocking_call_recovers_on_worker_one` (`fatal::`)
- `ffi_abandon::a_large_array_lent_on_worker_one_keeps_its_page` (`fatal::`)
- `workers::a_run_with_workers_starts_them_at_the_start`
- `workers::the_workers_exist_before_the_first_fork`
- `workers::an_interrupt_ends_a_run_with_idle_workers` (`fatal::`)
- `workers::a_child_runs_on_another_worker`
- `workers::stats_at_two_workers_equal_one_worker`
- `workers::an_interrupt_stops_a_child_on_another_worker` (`fatal::`)
- `workers::an_interrupt_reaches_worker_0_parked_in_join_wait` (`fatal::`)
- `workers::an_interrupt_reaches_a_parked_worker_without_a_doorbell` (`fatal::`)
- `workers::exit_abandons_a_child_on_another_worker` (`fatal::`)
- `workers::a_job_is_placed_on_an_idle_worker`
- `workers::exit_abandons_a_job_on_another_worker` (`fatal::`)
- `workers::a_cancelled_job_on_another_worker_counts_one_cancel`
- `workers::a_timer_task_and_a_child_on_other_workers_agree`
- `workers::the_first_start_places_on_worker_1`
- `workers::exit_in_a_task_on_another_worker` (`fatal::`)
- `workers::a_timer_on_worker_1_advances_the_virtual_clock`
- `workers::a_timer_on_worker_1_fires_on_the_real_clock`
- `workers::handles_dropped_on_every_worker_are_freed_once`
- `workers::the_fast_mode_runs_tasks_on_four_workers`
- `workers::a_try_send_loop_takes_in_the_frees_of_its_receiver`
- `workers::a_spawn_loop_takes_in_the_frees_of_its_tasks`
- `workers::the_fast_mode_runs_the_data_parallel_functions_on_four_workers`
- `workers::tasks_on_other_workers_run_while_main_blocks_in_an_extern`
- `gui::a_program_without_a_gui_runs_as_under_the_default_park`
- `gui::posts_from_other_tasks_wait_for_room_and_all_arrive`
- `gui::quit_after_the_run_returned_interrupts_the_program` (`fatal::`)
- `gui::progress_posts_from_off_main_work`

## Open questions

1. `run.rs`: JT-10 (as placed here, the unit whose Work restates `run`) or JT-3 (7.4.4's "JT-3 (sync)")? Every `run.rs` test is synchronous and could pass at JT-3.
2. The `max_depth` tests (6 in `par.rs`, 5 in `workers.rs`, 1 in `pinned.rs`) recurse without end; natively they would stop at the worker stack with the same message but after a 1 GiB recursion. Not restated here by item 1; restating them would need the stack sized down or a run-time cost the 1 s rule may not allow.

## Per-test tables

### `crates/eml_vm/tests/run.rs` (20)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `hello_prints_a_line` | restated | JT-10 | `vm_run::hello_prints_a_line` | 1 |  |  |
| 2 | `a_call_returns_its_result_to_the_caller` | restated | JT-10 | `vm_run::a_call_returns_its_result_to_the_caller` | 1 |  |  |
| 3 | `an_int_wider_than_the_immediate_is_a_constant` | restated | JT-10 | `vm_run::an_int_wider_than_the_immediate_is_a_constant` | 1 |  |  |
| 4 | `a_tail_call_reuses_the_frame_header` | restated | JT-10 | `vm_run::a_tail_call_reuses_the_frame_header` | 1 |  |  |
| 5 | `a_division_by_zero_carries_the_position_of_the_extern` | restated | JT-10 | `vm_run::fatal::a_division_by_zero_carries_the_position_of_the_extern` | 1 |  | uncaught fault recorded by `eml_nrt_failed` (native.md 「externの失敗」 step 4) |
| 6 | `output_before_an_error_is_flushed` | restated | JT-10 | `vm_run::fatal::output_before_an_error_is_flushed` | 1 |  | ends in an uncaught fault |
| 7 | `an_entry_that_returns_an_object_does_not_leak` | restated | JT-10 | `vm_run::an_entry_that_returns_an_object_does_not_leak` | 1 |  |  |
| 8 | `a_forgotten_object_is_a_leak` | not restated |  |  |  |  | [I] its fast half asserts success; a native fast run ends with the census (`native_options`), which reports the leak |
| 9 | `an_abort_through_a_refused_frame_releases_nothing` | not restated |  |  |  |  | a native test of the same name and program exists: `checked::an_abort_through_a_refused_frame_releases_nothing` |
| 10 | `an_abort_through_a_marked_apply_of_a_refused_frame_releases_nothing` | not restated |  |  |  |  | a native test of the same name and program exists: `checked::an_abort_through_a_marked_apply_of_a_refused_frame_releases_nothing` |
| 11 | `an_unused_call_result_does_not_overwrite_a_live_value` | restated | JT-10 | `vm_run::an_unused_call_result_does_not_overwrite_a_live_value` | 1 |  |  |
| 12 | `swapped_block_arguments_arrive_swapped` | restated | JT-10 | `vm_run::swapped_block_arguments_arrive_swapped` | 1 |  |  |
| 13 | `a_call_resumes_at_the_next_statement_of_its_block` | restated | JT-10 | `vm_run::a_call_resumes_at_the_next_statement_of_its_block` | 1 |  |  |
| 14 | `a_fault_outside_an_extern_has_no_position` | not restated |  |  |  |  | native.md 「VMとの違い」 item 4: a `decref` fault found by the checked audit names `<native code>`, the test expects `main` |
| 15 | `a_heap_fault_inside_an_extern_with_a_position_carries_it` | restated | JT-10 | `vm_run::fatal::a_heap_fault_inside_an_extern_with_a_position_carries_it` | 1 |  | [I] the fault is raised by the row (`faults`), so native code names `main` with the site position; at risk of K2 if the checked row entry records it as `<native code>` |
| 16 | `a_dup_of_a_file_is_a_runtime_error` | not restated |  |  |  |  | native.md 「VMとの違い」 item 4: the `dup` audit names `<native code>`, the test expects `f` |
| 17 | `leaks_are_displayed_with_the_object_counts` | not restated |  |  |  |  | runs no program: `RuntimeError::Leak`'s `Display` (shared type, engine-independent) |
| 18 | `boxed_float_survives_a_list` | restated | JT-10 | `vm_run::boxed_float_survives_a_list` | 1 |  |  |
| 19 | `zero_and_negative_zero_constants_stay_distinct` | restated | JT-10 | `vm_run::zero_and_negative_zero_constants_stay_distinct` | 1 |  |  |
| 20 | `thaw_copies_only_shared_arrays` | restated | JT-10 | `vm_run::thaw_copies_only_shared_arrays` | 1 |  |  |

### `crates/eml_vm/tests/api.rs` (33)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_code_base_is_shared_and_a_task_moves` | not restated |  |  |  |  | VM types only (`CodeBase`, `Task`); runs nothing |
| 2 | `a_finished_moves` | not restated |  |  |  |  | a type property; runs nothing |
| 3 | `a_policy_moves_and_a_sched_is_shared` | not restated |  |  |  |  | VM policy types (`Normal`, `Ready`, `Entry`); runs nothing |
| 4 | `the_default_config_is_fast_with_a_fresh_unbounded_control` | not restated |  |  |  |  | `RunConfig` defaults; runs nothing |
| 5 | `with_debug_heap_sets_the_flag` | not restated |  |  |  |  | `RunConfig` builder; runs nothing |
| 6 | `the_default_sched_is_sequential` | not restated |  |  |  |  | `RunConfig` defaults; runs nothing |
| 7 | `the_default_clock_is_virtual` | not restated |  |  |  |  | `RunConfig` defaults; runs nothing |
| 8 | `with_control_replaces_the_control` | not restated |  |  |  |  | `RunConfig` builder; runs nothing |
| 9 | `a_cloned_config_shares_its_control` | not restated |  |  |  |  | `RunConfig`/`Control`; runs nothing |
| 10 | `a_seeded_run_of_one_task_does_not_preempt` | not restated |  |  |  |  | reads `preemptions` (`Seeded` preemption, VM-only) |
| 11 | `an_interrupted_control_stops_at_the_first_safepoint` | restated | JT-10 | `vm_api::fatal::an_interrupted_control_stops_at_the_first_safepoint` | 1 |  | stop at `main`'s entry safepoint |
| 12 | `an_interrupt_inside_read_all_is_an_interrupt` | not restated |  |  |  |  | [I] every native function starts at an entry safepoint (native.md 「安全点」), so the native run stops at `main`'s entry with `RunFault::Stopped`, not inside `read_all` with `RunFault::Extern`: another expected value (K2) |
| 13 | `only_an_interrupt_is_interrupted` | not restated |  |  |  |  | `RuntimeError::interrupted`; runs nothing |
| 14 | `only_a_terminate_is_terminated` | not restated |  |  |  |  | `RuntimeError::terminated`; runs nothing |
| 15 | `an_exit_is_written_to_the_end_field` | restated | JT-10 | `vm_api::an_exit_is_written_to_the_end_field` | 1 |  | `exit` at one worker unwinds normally (native.md 「巻き戻しの地点」) |
| 16 | `a_machine_runs_again_after_an_exit` | jit-repl |  |  |  |  | `Machine::extend` (appending) |
| 17 | `an_exit_from_a_task_recovers_and_reports_the_code` | jit-repl |  |  |  |  | `Machine::extend` and recovery |
| 18 | `an_interrupt_wakes_a_sleeping_worker` | restated | JT-10 | `vm_api::an_interrupt_wakes_a_sleeping_worker` | 1 | yes | [I] fatal: the stop is taken by the loop while every task sleeps, not by an entry |
| 19 | `an_injected_driver_waits_until_its_deadline` | restated | JT-13 | `vm_api::an_injected_driver_waits_until_its_deadline` | 1 |  | `with_driver` (site api.rs:449), one merged worker |
| 20 | `a_real_run_with_a_doorbell_has_a_monitor_from_its_start` | restated | JT-10 | `vm_api::a_real_run_with_a_doorbell_has_a_monitor_from_its_start` | 1 | yes | Linux only; [I] the doorbell reaches the native run through `RunConfig`; fatal as above [I] |
| 21 | `a_real_connection_is_accepted` | restated | JT-13 | `vm_api::a_real_connection_is_accepted` | 1 | yes |  |
| 22 | `a_real_connection_carries_bytes_between_tasks` | restated | JT-13 | `vm_api::a_real_connection_carries_bytes_between_tasks` | 1 | yes |  |
| 23 | `a_real_read_after_a_finished_probe_does_not_wait` | restated | JT-13 | `vm_api::a_real_read_after_a_finished_probe_does_not_wait` | 1 | yes | `with_driver` (site api.rs:552, `run_real_on`), one merged worker |
| 24 | `a_real_read_chunk_within_keeps_the_stream` | restated | JT-13 | `vm_api::a_real_read_chunk_within_keeps_the_stream` | 1 | yes |  |
| 25 | `a_real_read_line_reads_lines_split_across_writes` | restated | JT-13 | `vm_api::a_real_read_line_reads_lines_split_across_writes` | 1 | yes |  |
| 26 | `a_real_write_of_8_mib_arrives_whole` | restated | JT-13 | `vm_api::a_real_write_of_8_mib_arrives_whole` | 1 | yes |  |
| 27 | `an_interrupt_stops_a_run_blocked_in_a_real_accept` | restated | JT-13 | `vm_api::an_interrupt_stops_a_run_blocked_in_a_real_accept` | 1 | yes | [I] not fatal: the interrupt is read by the idle loop |
| 28 | `an_interrupt_stops_a_run_waiting_on_a_lookup` | restated | JT-13 | `vm_api::an_interrupt_stops_a_run_waiting_on_a_lookup` | 1 | yes | `with_driver` (site api.rs:552, `run_real_on`), one merged worker |
| 29 | `a_timeout_around_a_slow_lookup_returns_none` | restated | JT-13 | `vm_api::a_timeout_around_a_slow_lookup_returns_none` | 1 | yes | `with_driver` (site api.rs:552, `run_real_on`), one merged worker |
| 30 | `a_real_file_is_written_and_read_back` | restated | JT-17 | `vm_api::a_real_file_is_written_and_read_back` | N>1 | yes | runs at 1 and 4 workers |
| 31 | `a_stream_open_of_a_fifo_or_a_socket_fails_at_once` | restated | JT-12 | `vm_api::a_stream_open_of_a_fifo_or_a_socket_fails_at_once` | 1 | yes | unix |
| 32 | `a_stream_open_of_a_device_fails_at_once` | restated | JT-12 | `vm_api::a_stream_open_of_a_device_fails_at_once` | 1 | yes | windows; not in the Linux `nextest list` |
| 33 | `the_stats_fields_follow_the_declaration` | not restated |  |  |  |  | `RunStats::fields`; runs nothing |

### `crates/eml_vm/tests/tasks.rs` (29)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `scope_returns_the_value_of_its_body` | restated | JT-10 | `tasks::scope_returns_the_value_of_its_body` | 1 |  |  |
| 2 | `main_is_the_root_task` | restated | JT-10 | `tasks::main_is_the_root_task` | 1 |  |  |
| 3 | `a_root_failure_names_main` | restated | JT-10 | `tasks::fatal::a_root_failure_names_main` | 1 |  | [I] at risk of K2: the native `root_result` must name `main` as vm.md says the VM does |
| 4 | `run_waits_for_the_tasks_started_in_its_scope` | restated | JT-10 | `tasks::run_waits_for_the_tasks_started_in_its_scope` | 1 |  |  |
| 5 | `the_seeded_runs_agree_with_the_sequential_run` | restated | JT-10 | `tasks::the_seeded_runs_agree_with_the_sequential_run` | 1 |  | seeded, but reads only schedule-free fields (no `preemptions`) |
| 6 | `await_returns_the_value_before_and_after_the_task_ends` | restated | JT-10 | `tasks::await_returns_the_value_before_and_after_the_task_ends` | 1 |  |  |
| 7 | `yield_now_takes_turns` | restated | JT-10 | `tasks::yield_now_takes_turns` | 1 |  |  |
| 8 | `await_raises_the_panic_of_the_task_again` | restated | JT-10 | `tasks::fatal::await_raises_the_panic_of_the_task_again` | 1 |  | its first half ends in the root failure; [I] same naming risk as `a_root_failure_names_main` |
| 9 | `an_unawaited_lin_result_does_not_leak` | restated | JT-10 | `tasks::an_unawaited_lin_result_does_not_leak` | 1 |  |  |
| 10 | `await_returns_a_lin_result` | restated | JT-10 | `tasks::await_returns_a_lin_result` | 1 |  |  |
| 11 | `a_task_result_is_marked_before_it_is_deposited` | restated | JT-10 | `tasks::a_task_result_is_marked_before_it_is_deposited` | 1 |  |  |
| 12 | `the_second_failure_of_a_scope_is_counted_as_dropped` | restated | JT-10 | `tasks::the_second_failure_of_a_scope_is_counted_as_dropped` | 1 |  |  |
| 13 | `the_task_counts_do_not_depend_on_the_schedule` | restated | JT-10 | `tasks::the_task_counts_do_not_depend_on_the_schedule` | 1 |  | seeded, but reads only schedule-free fields (no `preemptions`) |
| 14 | `a_dropped_handle_cancels_a_parked_task` | restated | JT-10 | `tasks::a_dropped_handle_cancels_a_parked_task` | 1 |  |  |
| 15 | `the_budget_yields_once_every_128_checks` | restated | JT-10 | `tasks::the_budget_yields_once_every_128_checks` | 1 |  |  |
| 16 | `a_task_sleeps_and_prints` | restated | JT-10 | `tasks::a_task_sleeps_and_prints` | 1 |  |  |
| 17 | `sleeps_registered_together_end_in_the_order_of_their_lengths` | restated | JT-10 | `tasks::sleeps_registered_together_end_in_the_order_of_their_lengths` | 1 |  | seeded, but reads only schedule-free fields (no `preemptions`) |
| 18 | `a_sleep_of_zero_or_less_yields` | restated | JT-10 | `tasks::a_sleep_of_zero_or_less_yields` | 1 |  |  |
| 19 | `a_dropped_handle_cancels_a_sleeping_task` | restated | JT-10 | `tasks::a_dropped_handle_cancels_a_sleeping_task` | 1 |  |  |
| 20 | `a_shielded_sleep_is_not_cancelled` | restated | JT-10 | `tasks::a_shielded_sleep_is_not_cancelled` | 1 |  |  |
| 21 | `the_longest_sleeps_saturate` | restated | JT-10 | `tasks::the_longest_sleeps_saturate` | 1 |  |  |
| 22 | `a_long_sleep_on_the_virtual_clock_does_not_wait` | restated | JT-10 | `tasks::a_long_sleep_on_the_virtual_clock_does_not_wait` | 1 |  |  |
| 23 | `timeout_runs_the_body_in_the_calling_task` | restated | JT-10 | `tasks::timeout_runs_the_body_in_the_calling_task` | 1 |  |  |
| 24 | `race_decides_the_winner_in_one_claim` | restated | JT-10 | `tasks::race_decides_the_winner_in_one_claim` | 1 |  |  |
| 25 | `drain_within_waits_until_the_scope_has_no_task` | restated | JT-10 | `tasks::drain_within_waits_until_the_scope_has_no_task` | 1 |  |  |
| 26 | `a_task_parked_on_a_job_lets_the_worker_run_other_tasks` | restated | JT-14 | `tasks::a_task_parked_on_a_job_lets_the_worker_run_other_tasks` | 1 |  | [I] unit: the program calls `Async.compute` (job rows, JT-14), later than the file's JT-10 |
| 27 | `a_cancel_reaches_a_task_parked_on_a_job_only_after_the_job` | restated | JT-14 | `tasks::a_cancel_reaches_a_task_parked_on_a_job_only_after_the_job` | 1 |  | [I] unit: the program calls `Async.compute` (job rows, JT-14), later than the file's JT-10 |
| 28 | `a_cancelled_compute_counts_one_park_and_one_cancel_under_every_schedule` | restated | JT-14 | `tasks::a_cancelled_compute_counts_one_park_and_one_cancel_under_every_schedule` | 1 |  | [I] unit as above; seeded, reads `parks` and `cancels` only |
| 29 | `exit_abandons_a_queued_job` | restated | JT-14 | `tasks::exit_abandons_a_queued_job` | 1 |  | [I] unit as above; `exit` at one worker |

### `crates/eml_vm/tests/roots.rs` (8)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_value_set_in_a_root_is_read_back` | jit-repl |  |  |  |  | session roots through a merged `Machine` (`run_lir_merged`) |
| 2 | `reading_an_empty_root_is_an_error` | jit-repl |  |  |  |  | session roots through a merged `Machine` (`run_lir_merged`) |
| 3 | `root_primitives_name_their_root` | not restated |  |  |  |  | a VM disassembly snapshot |
| 4 | `a_right_child_reads_a_root` | jit-repl |  |  |  |  | session roots, `extend` and recovery (`run_inputs`) |
| 5 | `a_par_after_a_child_error_reads_the_roots_again` | jit-repl |  |  |  |  | session roots, `extend` and recovery (`run_inputs`) |
| 6 | `a_root_shared_by_an_earlier_fork_is_read_again` | jit-repl |  |  |  |  | session roots, `extend` and recovery (`run_inputs`) |
| 7 | `a_nested_right_child_reads_a_root` | jit-repl |  |  |  |  | session roots, `extend` and recovery (`run_inputs`) |
| 8 | `a_root_set_below_the_shared_ones_is_shared_at_the_next_fork` | jit-repl |  |  |  |  | session roots, `extend` and recovery (`run_inputs`) |

### `crates/eml_vm/tests/par.rs` (19)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `both_children_return_values` | restated | JT-8 | `par::both_children_return_values` | 1 |  |  |
| 2 | `a_child_panic_is_caught_by_the_child_try_panic` | restated | JT-8 | `par::a_child_panic_is_caught_by_the_child_try_panic` | 1 |  |  |
| 3 | `an_uncaught_child_panic_is_a_runtime_error` | restated | JT-8 | `par::fatal::an_uncaught_child_panic_is_a_runtime_error` | 1 |  |  |
| 4 | `a_child_does_not_reach_the_handler_of_its_parent` | restated | JT-8 | `par::fatal::a_child_does_not_reach_the_handler_of_its_parent` | 1 |  | [I] the native message for a missing evidence must be the VM's (`... in `fail7``) |
| 5 | `nested_pars_return_nested_pairs` | restated | JT-8 | `par::nested_pars_return_nested_pairs` | 1 |  |  |
| 6 | `a_right_depth_error_ends_the_run` | not restated |  |  |  |  | pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1) |
| 7 | `a_left_depth_error_stops_at_once` | not restated |  |  |  |  | pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1) |
| 8 | `one_of_two_failing_children_ends_the_run` | not restated |  |  |  |  | pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1) |
| 9 | `a_right_child_error_ends_the_run_with_its_own_child_unrun` | not restated |  |  |  |  | pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1) |
| 10 | `recursion_through_par_hits_the_depth_limit` | not restated |  |  |  |  | pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1) |
| 11 | `an_interrupt_stops_the_run_before_the_right_child_runs` | restated | JT-8 | `par::fatal::an_interrupt_stops_the_run_before_the_right_child_runs` | 1 |  |  |
| 12 | `a_transferred_mut_array_is_written_by_both` | restated | JT-8 | `par::a_transferred_mut_array_is_written_by_both` | 1 |  |  |
| 13 | `a_captured_value_the_parent_keeps_is_marked_and_shared` | restated | JT-8 | `par::a_captured_value_the_parent_keeps_is_marked_and_shared` | 1 |  |  |
| 14 | `a_lin_result_moves_back_to_the_parent` | restated | JT-8 | `par::a_lin_result_moves_back_to_the_parent` | 1 |  |  |
| 15 | `a_child_that_leaks_fails_at_its_join` | not restated |  |  |  |  | [I] item 4: the join is a runtime entry, so the `TransferLeak` names `<native code>`; the test expects `main` |
| 16 | `seeds_preempt_long_children_and_sequential_never_preempts` | not restated |  |  |  |  | reads `preemptions` (`Seeded` preemption) |
| 17 | `a_seed_reruns_the_same_schedule` | not restated |  |  |  |  | compares whole `Finished` of two `Seeded` runs of a program built for preemption (`LONG`); `Seeded` preemption |
| 18 | `the_run_stats_do_not_depend_on_the_schedule` | not restated |  |  |  |  | its subject is that a preemption touches no RC (`Seeded` preemption); natively there is no preemption |
| 19 | `source::a_left_panic_does_not_rescue_a_right_error` | not restated |  |  |  |  | pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1) |

### `crates/eml_vm/tests/chan.rs` (17)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `send_waits_for_room_and_recv_waits_for_items` | restated | JT-11 | `chan::send_waits_for_room_and_recv_waits_for_items` | 1 |  |  |
| 2 | `waiting_senders_are_woken_in_order` | restated | JT-11 | `chan::waiting_senders_are_woken_in_order` | 1 |  |  |
| 3 | `waiting_receivers_are_woken_in_order` | restated | JT-11 | `chan::waiting_receivers_are_woken_in_order` | 1 |  |  |
| 4 | `close_wakes_every_waiter` | restated | JT-11 | `chan::close_wakes_every_waiter` | 1 |  |  |
| 5 | `a_cancelled_waiting_sender_leaves_the_queue_and_frees_its_value` | restated | JT-11 | `chan::a_cancelled_waiting_sender_leaves_the_queue_and_frees_its_value` | 1 |  |  |
| 6 | `a_woken_receiver_waits_again_when_the_item_was_taken` | restated | JT-11 | `chan::a_woken_receiver_waits_again_when_the_item_was_taken` | 1 |  |  |
| 7 | `a_sender_woken_for_a_cancelled_receiver_waits_again` | restated | JT-11 | `chan::a_sender_woken_for_a_cancelled_receiver_waits_again` | 1 |  |  |
| 8 | `a_woken_receiver_receives_before_its_cancellation_is_raised` | restated | JT-11 | `chan::a_woken_receiver_receives_before_its_cancellation_is_raised` | 1 |  |  |
| 9 | `a_refused_value_is_not_marked` | restated | JT-11 | `chan::a_refused_value_is_not_marked` | 1 |  |  |
| 10 | `the_fast_paths_spend_the_budget` | restated | JT-11 | `chan::the_fast_paths_spend_the_budget` | 1 |  |  |
| 11 | `the_channels_left_at_the_end_are_swept` | restated | JT-11 | `chan::the_channels_left_at_the_end_are_swept` | 1 |  |  |
| 12 | `producers_on_both_workers_feed_the_root_task` | restated | JT-17 | `chan::producers_on_both_workers_feed_the_root_task` | N>1 |  | reads `placed_tasks` (a `Counts` field, filled natively) |
| 13 | `parked_receivers_on_both_workers_are_woken_by_the_root` | restated | JT-17 | `chan::parked_receivers_on_both_workers_are_woken_by_the_root` | N>1 |  | reads `placed_tasks` (a `Counts` field, filled natively) |
| 14 | `lin_items_cross_workers_and_come_back` | restated | JT-17 | `chan::lin_items_cross_workers_and_come_back` | N>1 |  | reads `placed_tasks` (a `Counts` field, filled natively) |
| 15 | `receivers_cancelled_on_both_workers_leave_the_queue` | restated | JT-17 | `chan::receivers_cancelled_on_both_workers_leave_the_queue` | N>1 |  | reads `placed_tasks` (a `Counts` field, filled natively) |
| 16 | `every_item_reaches_one_receiver_on_eight_workers` | restated | JT-17 | `chan::every_item_reaches_one_receiver_on_eight_workers` | N>1 |  | reads `placed_tasks` (a `Counts` field, filled natively) |
| 17 | `counters_add_atomically_across_workers` | restated | JT-17 | `chan::counters_add_atomically_across_workers` | N>1 |  | reads `placed_tasks` (a `Counts` field, filled natively) |

### `crates/eml_vm/tests/io.rs` (41)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_write_counts_one_completion` | restated | JT-13 | `io::a_write_counts_one_completion` | 1 |  |  |
| 2 | `a_read_at_the_peer_eof_returns_the_buffer_unchanged` | restated | JT-13 | `io::a_read_at_the_peer_eof_returns_the_buffer_unchanged` | 1 |  |  |
| 3 | `a_listen_counts_one_completion` | restated | JT-13 | `io::a_listen_counts_one_completion` | 1 |  |  |
| 4 | `an_accept_and_a_connect_count_three_completions` | restated | JT-13 | `io::an_accept_and_a_connect_count_three_completions` | 1 |  |  |
| 5 | `a_net_write_and_read_count_three_more_completions_than_setup` | restated | JT-13 | `io::a_net_write_and_read_count_three_more_completions_than_setup` | 1 |  |  |
| 6 | `a_timed_out_net_read_counts_one_completion_and_one_timer` | restated | JT-13 | `io::a_timed_out_net_read_counts_one_completion_and_one_timer` | 1 |  |  |
| 7 | `a_buffered_read_line_counts_no_completion` | restated | JT-13 | `io::a_buffered_read_line_counts_no_completion` | 1 |  |  |
| 8 | `a_read_line_that_is_not_utf8_raises_not_utf8` | restated | JT-13 | `io::a_read_line_that_is_not_utf8_raises_not_utf8` | 1 |  |  |
| 9 | `a_cancelled_net_write_wait_raises_cancelled` | restated | JT-13 | `io::a_cancelled_net_write_wait_raises_cancelled` | 1 |  | `with_driver` (site io.rs:384), one merged worker |
| 10 | `a_read_cancelled_during_its_transfer_raises_cancelled` | restated | JT-13 | `io::a_read_cancelled_during_its_transfer_raises_cancelled` | 1 |  | `with_driver` (site io.rs:436), one merged worker |
| 11 | `an_op_record_left_at_an_exit_does_not_leak` | restated | JT-13 | `io::an_op_record_left_at_an_exit_does_not_leak` | 1 |  | `exit` at one worker |
| 12 | `one_task_of_finished_ops_never_waits_on_the_driver` | restated | JT-13 | `io::one_task_of_finished_ops_never_waits_on_the_driver` | 1 |  | `with_driver` (site io.rs:610), one merged worker |
| 13 | `a_shutdown_and_nodelay_are_ops_that_end_at_submit` | restated | JT-13 | `io::a_shutdown_and_nodelay_are_ops_that_end_at_submit` | 1 |  | `with_driver` (site io.rs:660), one merged worker |
| 14 | `many_controls_spend_no_budget` | restated | JT-13 | `io::many_controls_spend_no_budget` | 1 |  |  |
| 15 | `write_bytes_returns_the_same_buffer` | restated | JT-13 | `io::write_bytes_returns_the_same_buffer` | 1 |  |  |
| 16 | `echo_counts_do_not_depend_on_the_seed` | restated | JT-13 | `io::echo_counts_do_not_depend_on_the_seed` | 1 |  | seeded, schedule-free fields only; [I] H-9: the item budget refills at the extra yields under a seed |
| 17 | `a_fast_path_loop_yields_to_another_task_under_sequential` | restated | JT-13 | `io::a_fast_path_loop_yields_to_another_task_under_sequential` | 1 |  |  |
| 18 | `a_cancelled_fast_path_loop_stops_at_its_next_wait` | restated | JT-13 | `io::a_cancelled_fast_path_loop_stops_at_its_next_wait` | 1 |  |  |
| 19 | `the_budget_runs_out_at_the_same_point_in_every_schedule` | restated | JT-13 | `io::the_budget_runs_out_at_the_same_point_in_every_schedule` | 1 |  | seeded, schedule-free fields only; [I] H-9: the item budget refills at the extra yields under a seed |
| 20 | `a_spent_budget_looks_at_the_os_and_goes_on_alone` | restated | JT-13 | `io::a_spent_budget_looks_at_the_os_and_goes_on_alone` | 1 |  | `with_driver` (site io.rs:1001), one merged worker |
| 21 | `a_read_into_room_does_not_probe` | restated | JT-13 | `io::a_read_into_room_does_not_probe` | 1 |  | `with_driver` (site io.rs:1065, 1071), one merged worker |
| 22 | `a_read_into_word_slack_probes_first` | restated | JT-13 | `io::a_read_into_word_slack_probes_first` | 1 |  | `with_driver` (site io.rs:1065, 1071), one merged worker |
| 23 | `a_read_into_empty_bytes_probes_first` | restated | JT-13 | `io::a_read_into_empty_bytes_probes_first` | 1 |  | `with_driver` (site io.rs:1065, 1071), one merged worker |
| 24 | `a_probe_done_at_submit_reads_at_once` | restated | JT-13 | `io::a_probe_done_at_submit_reads_at_once` | 1 |  | `with_driver` (site io.rs:1065, 1071), one merged worker |
| 25 | `a_forwarded_submit_is_settled_by_its_host` | restated | JT-17 | `io::a_forwarded_submit_is_settled_by_its_host` | N>1 |  |  |
| 26 | `a_shutdown_on_worker_1_is_done_by_its_host` | restated | JT-17 | `io::a_shutdown_on_worker_1_is_done_by_its_host` | N>1 |  |  |
| 27 | `a_forwarded_control_in_a_cancelled_scope_completes` | restated | JT-17 | `io::a_forwarded_control_in_a_cancelled_scope_completes` | N>1 |  |  |
| 28 | `a_stream_closed_on_worker_1_reaches_its_peer` | restated | JT-17 | `io::a_stream_closed_on_worker_1_reaches_its_peer` | N>1 | yes |  |
| 29 | `a_stream_accepted_and_closed_on_worker_1_reaches_its_peer` | restated | JT-17 | `io::a_stream_accepted_and_closed_on_worker_1_reaches_its_peer` | N>1 | yes |  |
| 30 | `a_stream_closed_by_its_busy_host_reaches_its_peer_on_worker_1` | restated | JT-17 | `io::a_stream_closed_by_its_busy_host_reaches_its_peer_on_worker_1` | N>1 | yes | (i): restatable, `main` calls `Async.yield_now` every round |
| 31 | `an_echo_between_two_workers_completes` | restated | JT-17 | `io::an_echo_between_two_workers_completes` | N>1 | yes |  |
| 32 | `an_accepted_stream_is_used_on_the_worker_of_its_first_task` | restated | JT-17 | `io::an_accepted_stream_is_used_on_the_worker_of_its_first_task` | N>1 | yes |  |
| 33 | `a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host` | restated | JT-17 | `io::a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host` | N>1 | yes |  |
| 34 | `an_accepted_stream_closed_before_any_op_reaches_its_peer` | restated | JT-17 | `io::an_accepted_stream_closed_before_any_op_reaches_its_peer` | N>1 | yes |  |
| 35 | `an_accepted_stream_left_at_an_exit_is_closed` | restated | JT-17 | `io::fatal::an_accepted_stream_left_at_an_exit_is_closed` | N>1 | yes | `exit` at two workers |
| 36 | `an_open_cancelled_while_it_waits_closes_its_file` | restated | JT-13 | `io::an_open_cancelled_while_it_waits_closes_its_file` | 1 |  | `with_driver` (site io.rs:1794), one merged worker |
| 37 | `a_cancelled_reopening_task_leaves_no_file_open` | restated | JT-13 | `io::a_cancelled_reopening_task_leaves_no_file_open` | 1 |  | `with_driver` (site io.rs:1794), one merged worker |
| 38 | `child_main` | restated | JT-12 | `io::child_main` | 1 | yes | not a test of its own: the child process of the `Std.Exec` tests (`--exact io::child_main`), restated with them under the same path |
| 39 | `a_child_pipe_is_adopted_by_another_worker` | restated | JT-17 | `io::a_child_pipe_is_adopted_by_another_worker` | N>1 | yes | 4 workers, `Std.Exec` |
| 40 | `a_wait_from_a_task_placed_on_worker_2_ends` | restated | JT-17 | `io::a_wait_from_a_task_placed_on_worker_2_ends` | N>1 | yes | 4 workers, `Std.Exec` |
| 41 | `a_cancelled_exec_wait_kills_the_child` | restated | JT-17 | `io::a_cancelled_exec_wait_kills_the_child` | N>1 | yes | runs at 1 and 4 workers, `Std.Exec` |

### `crates/eml_vm/tests/signal.rs` (11)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_relayed_signal_without_a_waiter_stops_the_run` | restated | JT-13 | `signal::a_relayed_signal_without_a_waiter_stops_the_run` | 1 | yes | [I] not fatal: the stop is taken by the idle loop |
| 2 | `a_pending_signal_reaches_a_waiter_through_the_monitor` | restated | JT-13 | `signal::a_pending_signal_reaches_a_waiter_through_the_monitor` | 1 | yes | Sequential, Normal and Seeded(1); one worker |
| 3 | `a_waiter_keeps_an_otherwise_idle_run_alive` | restated | JT-13 | `signal::a_waiter_keeps_an_otherwise_idle_run_alive` | 1 | yes |  |
| 4 | `an_unheard_scheduled_terminate_stops_the_run` | restated | JT-13 | `signal::an_unheard_scheduled_terminate_stops_the_run` | 1 | yes | [I] not fatal: the stop comes from the timer wheel while `main` sleeps |
| 5 | `a_busy_worker_collects_a_signal_and_a_second_one_stops_it` | not restated |  |  |  | yes | VM-only (JT-1 (i), 7.4.2 row 16): the VM collects at a safepoint inside a running task |
| 6 | `an_injected_driver_does_not_listen_for_os_signals` | restated | JT-13 | `signal::an_injected_driver_does_not_listen_for_os_signals` | 1 | yes | `with_driver` (site signal.rs:310), one merged worker; ends in `Deadlock` [I] not fatal |
| 7 | `a_pending_signal_reaches_a_waiter_on_two_workers` | restated | JT-17 | `signal::a_pending_signal_reaches_a_waiter_on_two_workers` | N>1 | yes |  |
| 8 | `a_pending_signal_reaches_a_waiter_on_worker_1` | restated | JT-17 | `signal::a_pending_signal_reaches_a_waiter_on_worker_1` | N>1 | yes |  |
| 9 | `a_second_terminate_stops_a_run_on_two_workers` | restated | JT-17 | `signal::fatal::a_second_terminate_stops_a_run_on_two_workers` | N>1 | yes |  |
| 10 | `an_interrupt_stops_a_run_on_two_workers` | restated | JT-17 | `signal::fatal::an_interrupt_stops_a_run_on_two_workers` | N>1 | yes |  |
| 11 | `the_memory_limit_wakes_a_worker_sleeping_on_a_long_deadline` | restated | JT-17 | `signal::fatal::the_memory_limit_wakes_a_worker_sleeping_on_a_long_deadline` | N>1 | yes |  |

### `crates/eml_vm/tests/pinned.rs` (34)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `run_on_main_runs_on_the_caller_thread` | restated | JT-15 | `pinned::run_on_main_runs_on_the_caller_thread` | 1 |  |  |
| 2 | `children_of_a_pinned_task_stay_on_the_main_worker` | restated | JT-17 | `pinned::children_of_a_pinned_task_stay_on_the_main_worker` | N>1 |  |  |
| 3 | `par_in_a_pinned_task_is_placed_on_a_worker` | restated | JT-17 | `pinned::par_in_a_pinned_task_is_placed_on_a_worker` | N>1 |  | [I] reads `claims` in place of `placed` |
| 4 | `compute_in_a_pinned_task_is_placed_on_a_worker` | restated | JT-17 | `pinned::compute_in_a_pinned_task_is_placed_on_a_worker` | N>1 |  | [I] reads what the job did (its thread) in place of `placed_jobs` |
| 5 | `exit_in_a_pinned_task_ends_the_run` | restated | JT-15 | `pinned::fatal::exit_in_a_pinned_task_ends_the_run` | 1 |  | [I] fatal: `exit` with two threads (worker 0 and the main worker) running or parked; `Limits.workers` = 1 |
| 6 | `exit_in_main_ends_a_run_with_a_sleeping_pinned_task` | restated | JT-15 | `pinned::fatal::exit_in_main_ends_a_run_with_a_sleeping_pinned_task` | 1 |  | [I] fatal: `exit` with two threads (worker 0 and the main worker) running or parked; `Limits.workers` = 1 |
| 7 | `a_fatal_error_on_worker_1_ends_a_run_with_a_sleeping_pinned_task` | not restated |  |  |  |  | pins `max_depth` = 4096 in a `compute` job (item 1) |
| 8 | `run_on_main_in_a_merged_machine_runs_on_worker_0` | jit-repl |  |  |  |  | a merged `Machine` at 2 workers (the session seat) |
| 9 | `a_pinned_timer_advances_the_virtual_clock` | restated | JT-15 | `pinned::a_pinned_timer_advances_the_virtual_clock` | 1 |  |  |
| 10 | `a_pinned_timer_fires_on_the_real_clock` | restated | JT-15 | `pinned::a_pinned_timer_fires_on_the_real_clock` | 1 | yes |  |
| 11 | `a_pinned_listener_serves_a_worker_0_client` | restated | JT-15 | `pinned::a_pinned_listener_serves_a_worker_0_client` | 1 | yes |  |
| 12 | `a_socket_moves_from_a_pinned_task_to_worker_0` | restated | JT-15 | `pinned::a_socket_moves_from_a_pinned_task_to_worker_0` | 1 | yes |  |
| 13 | `an_error_in_main_ends_a_run_with_a_pinned_read_in_flight` | restated | JT-15 | `pinned::fatal::an_error_in_main_ends_a_run_with_a_pinned_read_in_flight` | 1 | yes | [I] fatal as above |
| 14 | `a_pinned_task_closing_a_socket_wakes_a_sleeping_worker_0` | restated | JT-15 | `pinned::a_pinned_task_closing_a_socket_wakes_a_sleeping_worker_0` | 1 | yes |  |
| 15 | `pinned_tasks_are_counted` | restated | JT-17 | `pinned::pinned_tasks_are_counted` | N>1 |  | runs at 1 and 2 workers; reads `pinned_tasks` (a `Counts` field) |
| 16 | `spawn_off_main_from_a_pinned_task_runs_on_a_worker` | restated | JT-17 | `pinned::spawn_off_main_from_a_pinned_task_runs_on_a_worker` | N>1 |  |  |
| 17 | `closing_a_pinned_scope_waits_for_an_unpinned_child` | restated | JT-17 | `pinned::closing_a_pinned_scope_waits_for_an_unpinned_child` | N>1 |  |  |
| 18 | `cancelling_a_pinned_scope_reaches_an_unpinned_child` | restated | JT-17 | `pinned::cancelling_a_pinned_scope_reaches_an_unpinned_child` | N>1 |  |  |
| 19 | `a_main_park_runs_on_the_caller_thread` | restated | JT-15 | `pinned::a_main_park_runs_on_the_caller_thread` | 1 | yes |  |
| 20 | `a_park_that_returns_at_once_changes_nothing` | restated | JT-15 | `pinned::a_park_that_returns_at_once_changes_nothing` | 1 |  |  |
| 21 | `a_holding_park_defers_the_deadlock_verdict` | restated | JT-15 | `pinned::a_holding_park_defers_the_deadlock_verdict` | 1 | yes |  |
| 22 | `a_holding_park_defers_the_deadlock_verdict_on_the_virtual_clock` | restated | JT-15 | `pinned::a_holding_park_defers_the_deadlock_verdict_on_the_virtual_clock` | 1 |  |  |
| 23 | `a_park_that_raises_holds_once_a_window_is_open_defers_the_verdict` | restated | JT-15 | `pinned::a_park_that_raises_holds_once_a_window_is_open_defers_the_verdict` | 1 |  | ends in `Deadlock`; [I] not fatal: the verdict is taken with every worker idle |
| 24 | `a_park_that_raises_holds_before_run_defers_the_verdict` | restated | JT-15 | `pinned::a_park_that_raises_holds_before_run_defers_the_verdict` | 1 |  | ends in `Deadlock`; [I] not fatal: the verdict is taken with every worker idle |
| 25 | `a_window_opened_by_the_first_pinned_task_is_held` | restated | JT-15 | `pinned::a_window_opened_by_the_first_pinned_task_is_held` | 1 |  | ends in `Deadlock`; [I] not fatal: the verdict is taken with every worker idle |
| 26 | `a_park_that_never_runs_pending_still_ends_main` | restated | JT-17 | `pinned::a_park_that_never_runs_pending_still_ends_main` | N>1 | yes |  |
| 27 | `a_park_that_returns_at_its_timeout_collects_a_pinned_timer` | restated | JT-15 | `pinned::a_park_that_returns_at_its_timeout_collects_a_pinned_timer` | 1 | yes |  |
| 28 | `an_interrupt_reaches_a_main_worker_in_a_custom_park` | restated | JT-17 | `pinned::fatal::an_interrupt_reaches_a_main_worker_in_a_custom_park` | N>1 | yes |  |
| 29 | `a_pinned_socket_read_completes_under_the_default_park` | restated | JT-15 | `pinned::a_pinned_socket_read_completes_under_the_default_park` | 1 | yes |  |
| 30 | `worker_panic::a_park_that_ignores_stopping_fails_in_debug_builds` | restated | JT-15 | `pinned::worker_panic::a_park_that_ignores_stopping_fails_in_debug_builds` | 1 |  | `#[should_panic]`, `cfg(debug_assertions)`: the main worker's check is `eml_sched`'s; [I] not `fatal::` (a Rust panic, no `eml_fatal`) |
| 31 | `worker_panic::a_park_whose_drop_panics_ends_the_run` | restated | JT-17 | `pinned::worker_panic::a_park_whose_drop_panics_ends_the_run` | N>1 |  | a panic of the `Park` (`eml_sched`), re-raised by the run sequence |
| 32 | `io_source::a_park_waiting_on_the_io_source_finishes_a_pinned_exchange` | restated | JT-15 | `pinned::io_source::a_park_waiting_on_the_io_source_finishes_a_pinned_exchange` | 1 | yes |  |
| 33 | `io_source::a_wake_with_nothing_in_flight_does_not_leave_the_source_ready` | restated | JT-15 | `pinned::io_source::a_wake_with_nothing_in_flight_does_not_leave_the_source_ready` | 1 | yes |  |
| 34 | `an_error_of_the_park_stops_the_run_as_a_park_failure` | restated | JT-15 | `pinned::fatal::an_error_of_the_park_stops_the_run_as_a_park_failure` | 1 |  | [I] fatal as above; the error is `eml_sched`'s (`<main worker>`) |

### `crates/eml_vm/tests/seat.rs` (9)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_separate_run_refuses_session_roots` | jit-repl |  |  |  |  | session roots |
| 2 | `a_separate_machine_refuses_an_injected_driver` | not restated |  |  |  |  | [I] `Seat` internals: natively the seat follows from `with_driver` (5.3 H-1), so no separate run with an injected driver exists; JT-3's `run::an_injected_driver_at_two_workers_is_refused` is the native refusal |
| 3 | `a_separate_machine_runs_twice` | restated | JT-15 | `seat::a_separate_machine_runs_twice` | 1 | yes | one `NativeMachine`, the same program run twice (not appending); [I] fatal: the second run is interrupted by a virtual signal while sleeping, not fatal |
| 4 | `worker_0_is_a_spawned_thread_in_a_separate_run` | restated | JT-15 | `seat::worker_0_is_a_spawned_thread_in_a_separate_run` | 1 |  |  |
| 5 | `worker_panic::a_panic_on_worker_0_ends_a_separate_run` | not restated |  |  |  |  | [I] a Host panic inside a row is caught by the native `shim` (native.md 「包みの本体」) and is not re-raised with its payload |
| 6 | `worker_panic::a_machine_refuses_use_after_a_run_panicked` | not restated |  |  |  |  | VM `Machine` state after a panic (merged seat) |
| 7 | `worker_panic::a_panic_on_worker_1_reaches_the_caller_of_a_merged_run` | not restated |  |  |  |  | merged seat at 2 workers; Host panic re-raised (as above) |
| 8 | `worker_panic::a_panicked_heap_runs_its_finalizers_when_the_machine_drops` | not restated |  |  |  |  | [I] needs the Host panic re-raised (as above) |
| 9 | `worker_panic::a_panicked_heap_on_worker_1_runs_its_finalizers_when_the_machine_drops` | not restated |  |  |  |  | [I] as above |

### `crates/eml_rows/tests/gui.rs` (21)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `counter` | restated | JT-15 | `gui::counter` | 1 |  |  |
| 2 | `a_program_without_a_gui_runs_as_under_the_default_park` | restated | JT-17 | `gui::a_program_without_a_gui_runs_as_under_the_default_park` | N>1 |  |  |
| 3 | `two_sequential_runs_share_one_loop_and_one_holds_period` | restated | JT-15 | `gui::two_sequential_runs_share_one_loop_and_one_holds_period` | 1 |  |  |
| 4 | `a_widget_from_an_earlier_gui_run_fails_not_found` | restated | JT-15 | `gui::a_widget_from_an_earlier_gui_run_fails_not_found` | 1 |  |  |
| 5 | `a_post_from_the_gui_task_fails_when_the_queue_is_full` | restated | JT-15 | `gui::a_post_from_the_gui_task_fails_when_the_queue_is_full` | 1 |  |  |
| 6 | `posts_from_other_tasks_wait_for_room_and_all_arrive` | restated | JT-17 | `gui::posts_from_other_tasks_wait_for_room_and_all_arrive` | N>1 |  |  |
| 7 | `a_panicking_run_is_reaped_and_a_later_deadlock_is_reported` | restated | JT-15 | `gui::a_panicking_run_is_reaped_and_a_later_deadlock_is_reported` | 1 |  | ends in `Deadlock` or a virtual interrupt with every worker idle; [I] not fatal |
| 8 | `a_cancelled_run_is_reaped_and_a_later_deadlock_is_reported` | restated | JT-15 | `gui::a_cancelled_run_is_reaped_and_a_later_deadlock_is_reported` | 1 |  | ends in `Deadlock` or a virtual interrupt with every worker idle; [I] not fatal |
| 9 | `a_run_cancelled_before_the_open_leaves_the_gui_usable` | restated | JT-15 | `gui::a_run_cancelled_before_the_open_leaves_the_gui_usable` | 1 |  |  |
| 10 | `native_events_come_before_posted_messages` | restated | JT-15 | `gui::native_events_come_before_posted_messages` | 1 |  |  |
| 11 | `a_virtual_interrupt_ends_a_run_with_an_open_ui` | restated | JT-15 | `gui::a_virtual_interrupt_ends_a_run_with_an_open_ui` | 1 |  | ends in `Deadlock` or a virtual interrupt with every worker idle; [I] not fatal |
| 12 | `quit_with_an_open_ui_requests_every_window_to_close` | restated | JT-15 | `gui::quit_with_an_open_ui_requests_every_window_to_close` | 1 |  |  |
| 13 | `quit_after_the_run_returned_interrupts_the_program` | restated | JT-17 | `gui::fatal::quit_after_the_run_returned_interrupts_the_program` | N>1 | yes |  |
| 14 | `a_second_concurrent_run_fails` | restated | JT-15 | `gui::a_second_concurrent_run_fails` | 1 |  |  |
| 15 | `without_the_gui_park_the_gui_is_not_available` | restated | JT-15 | `gui::without_the_gui_park_the_gui_is_not_available` | 1 |  |  |
| 16 | `a_failed_backend_creation_fails_each_run_and_lowers_the_holds` | restated | JT-15 | `gui::a_failed_backend_creation_fails_each_run_and_lowers_the_holds` | 1 |  | cfg: not `gui-native`; ends in `Deadlock` [I] not fatal |
| 17 | `the_appkit_backend_is_made_only_when_a_run_asks_for_a_gui` | restated | JT-15 | `gui::the_appkit_backend_is_made_only_when_a_run_asks_for_a_gui` | 1 |  | cfg: `gui-native` on macOS |
| 18 | `the_qt_backend_is_made_only_when_a_run_asks_for_a_gui` | restated | JT-15 | `gui::the_qt_backend_is_made_only_when_a_run_asks_for_a_gui` | 1 |  | cfg: `gui-native` on Linux |
| 19 | `the_winui_backend_is_made_only_when_a_run_asks_for_a_gui` | restated | JT-15 | `gui::the_winui_backend_is_made_only_when_a_run_asks_for_a_gui` | 1 |  | cfg: `gui-native` on Windows |
| 20 | `progress_posts_from_off_main_work` | restated | JT-17 | `gui::progress_posts_from_off_main_work` | N>1 |  |  |
| 21 | `pinned_net_io_completes_inside_a_gui_run_on_the_real_clock` | restated | JT-15 | `gui::pinned_net_io_completes_inside_a_gui_run_on_the_real_clock` | 1 | yes |  |

### `crates/eml_vm/tests/ffi.rs` (34)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_c_function_returns_an_int_in_both_modes` | restated | JT-16 | `ffi::a_c_function_returns_an_int_in_both_modes` | 1 |  | a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one |
| 2 | `an_i32_argument_is_range_checked_before_the_call` | restated | JT-16 | `ffi::an_i32_argument_is_range_checked_before_the_call` | 1 |  | a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one |
| 3 | `an_uncaught_range_panic_is_a_runtime_error_at_the_call` | restated | JT-16 | `ffi::fatal::an_uncaught_range_panic_is_a_runtime_error_at_the_call` | 1 |  | synchronous C call |
| 4 | `a_null_handle_raises_panic_and_allocates_nothing` | restated | JT-16 | `ffi::a_null_handle_raises_panic_and_allocates_nothing` | 1 |  | a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one |
| 5 | `a_handle_runs_its_dtor_once_when_dropped` | restated | JT-16 | `ffi::a_handle_runs_its_dtor_once_when_dropped` | 1 |  | a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one |
| 6 | `a_c_function_reads_and_writes_raw_arrays` | restated | JT-16 | `ffi::a_c_function_reads_and_writes_raw_arrays` | 1 |  | a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one |
| 7 | `strings_and_bytes_pass_their_payload_pointer` | restated | JT-16 | `ffi::strings_and_bytes_pass_their_payload_pointer` | 1 |  | a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one |
| 8 | `loading_the_same_c_function_twice_keeps_one_entry` | jit-repl |  |  |  |  | `Machine::extend` (appending) |
| 9 | `a_redeclared_c_function_with_another_signature_is_a_mismatch` | jit-repl |  |  |  |  | `Machine::extend` (appending) |
| 10 | `a_misaligned_linked_table_is_a_programming_error` | not restated |  |  |  |  | the VM's `CodeBase::load` check (`should_panic`) |
| 11 | `c_calls_on_two_workers` | restated | JT-17 | `ffi::c_calls_on_two_workers` | N>1 |  | [I] reads `claims` in place of `placed` |
| 12 | `the_disassembly_names_the_c_function` | not restated |  |  |  |  | a VM disassembly |
| 13 | `a_blocking_call_is_submitted_as_a_job` | restated | JT-16 | `ffi::a_blocking_call_is_submitted_as_a_job` | 1 |  | `with_driver` (site ffi.rs:528, `run_counting`), one merged worker |
| 14 | `a_cancelled_task_submits_no_job` | restated | JT-16 | `ffi::a_cancelled_task_submits_no_job` | 1 |  | `with_driver` (site ffi.rs:528, `run_counting`), one merged worker |
| 15 | `a_cancelled_blocking_call_destroys_its_handle_result` | restated | JT-16 | `ffi::a_cancelled_blocking_call_destroys_its_handle_result` | 1 |  |  |
| 16 | `a_blocking_call_whose_job_cannot_run_fails_with_io` | restated | JT-16 | `ffi::a_blocking_call_whose_job_cannot_run_fails_with_io` | 1 |  | `with_driver` (site ffi.rs:528, `run_counting`), one merged worker |
| 17 | `a_blocking_range_panic_creates_no_record` | restated | JT-16 | `ffi::a_blocking_range_panic_creates_no_record` | 1 |  | `with_driver` (site ffi.rs:528, `run_counting`), one merged worker |
| 18 | `a_blocking_null_handle_panics` | restated | JT-16 | `ffi::a_blocking_null_handle_panics` | 1 |  |  |
| 19 | `two_loads_of_a_blocking_row_compare_equal` | jit-repl |  |  |  |  | `Machine::extend` (appending) |
| 20 | `a_blocking_call_copies_mixed_object_arguments` | restated | JT-16 | `ffi::a_blocking_call_copies_mixed_object_arguments` | 1 |  |  |
| 21 | `a_blocking_call_copies_mixed_object_arguments_on_the_pool` | restated | JT-16 | `ffi::a_blocking_call_copies_mixed_object_arguments_on_the_pool` | 1 | yes |  |
| 22 | `a_blocking_call_writes_an_array_on_the_pool` | restated | JT-16 | `ffi::a_blocking_call_writes_an_array_on_the_pool` | 1 | yes |  |
| 23 | `another_task_runs_during_a_blocking_call` | restated | JT-16 | `ffi::another_task_runs_during_a_blocking_call` | 1 | yes |  |
| 24 | `a_blocking_call_runs_on_the_driver_of_worker_one` | restated | JT-17 | `ffi::a_blocking_call_runs_on_the_driver_of_worker_one` | N>1 | yes |  |
| 25 | `a_cancelled_blocking_call_resumes_after_its_job` | restated | JT-16 | `ffi::a_cancelled_blocking_call_resumes_after_its_job` | 1 | yes |  |
| 26 | `a_failing_scope_waits_for_its_cancelled_blocking_call` | restated | JT-16 | `ffi::fatal::a_failing_scope_waits_for_its_cancelled_blocking_call` | 1 | yes | ends in the re-raised `Panic` |
| 27 | `a_cancelled_blocking_call_writes_its_array_back` | restated | JT-16 | `ffi::a_cancelled_blocking_call_writes_its_array_back` | 1 | yes |  |
| 28 | `a_blocking_call_receives_a_large_array_itself` | restated | JT-16 | `ffi::a_blocking_call_receives_a_large_array_itself` | 1 | yes |  |
| 29 | `a_blocking_call_receives_a_copy_of_a_small_array` | restated | JT-16 | `ffi::a_blocking_call_receives_a_copy_of_a_small_array` | 1 | yes |  |
| 30 | `a_blocking_call_fills_a_large_array_on_the_pool` | restated | JT-16 | `ffi::a_blocking_call_fills_a_large_array_on_the_pool` | 1 | yes |  |
| 31 | `another_task_allocates_while_a_blocking_call_writes_a_large_array` | restated | JT-16 | `ffi::another_task_allocates_while_a_blocking_call_writes_a_large_array` | 1 | yes |  |
| 32 | `a_blocking_call_reads_a_large_string_shared_with_another_worker` | restated | JT-17 | `ffi::a_blocking_call_reads_a_large_string_shared_with_another_worker` | N>1 | yes |  |
| 33 | `a_blocking_call_reads_a_large_constant_string` | restated | JT-16 | `ffi::a_blocking_call_reads_a_large_constant_string` | 1 | yes |  |
| 34 | `a_job_dropped_at_the_cancellation_point_releases_its_pin` | restated | JT-16 | `ffi::a_job_dropped_at_the_cancellation_point_releases_its_pin` | 1 |  |  |

### `crates/eml_vm/tests/ffi_abandon.rs` (12)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `an_exit_during_a_blocking_call_keeps_its_code` | restated | JT-16 | `ffi_abandon::an_exit_during_a_blocking_call_keeps_its_code` | 1 | yes | `exit` at one worker |
| 2 | `an_exit_during_a_blocking_call_keeps_its_code_on_worker_one` | restated | JT-17 | `ffi_abandon::fatal::an_exit_during_a_blocking_call_keeps_its_code_on_worker_one` | N>1 | yes | `exit` at 2 or 3 workers |
| 3 | `two_hung_workers_share_one_budget` | restated | JT-17 | `ffi_abandon::fatal::two_hung_workers_share_one_budget` | N>1 | yes | `exit` at 2 or 3 workers |
| 4 | `an_interrupt_during_a_blocking_call_recovers` | restated | JT-16 | `ffi_abandon::an_interrupt_during_a_blocking_call_recovers` | 1 | yes | one load, run and close; natively the `Unrecovered` check holds trivially; [I] not fatal (the interrupt is read while the task waits) |
| 5 | `an_interrupt_during_a_blocking_call_recovers_on_worker_one` | restated | JT-17 | `ffi_abandon::fatal::an_interrupt_during_a_blocking_call_recovers_on_worker_one` | N>1 | yes |  |
| 6 | `a_machine_that_abandoned_a_job_runs_again` | jit-repl |  |  |  | yes | `Machine::extend` after recovery |
| 7 | `a_handle_lent_to_an_abandoned_call_is_destroyed_after_it_returns` | restated | JT-16 | `ffi_abandon::a_handle_lent_to_an_abandoned_call_is_destroyed_after_it_returns` | 1 | yes | `exit` at one worker |
| 8 | `an_array_lent_to_an_abandoned_call_is_written_to_a_copy` | restated | JT-16 | `ffi_abandon::an_array_lent_to_an_abandoned_call_is_written_to_a_copy` | 1 | yes | `exit` at one worker |
| 9 | `execute_keeps_the_exit_code_of_a_run_that_abandoned_a_job` | restated | JT-16 | `ffi_abandon::execute_keeps_the_exit_code_of_a_run_that_abandoned_a_job` | 1 | yes | `exit` at one worker |
| 10 | `a_large_array_lent_to_an_abandoned_call_keeps_its_page` | restated | JT-16 | `ffi_abandon::a_large_array_lent_to_an_abandoned_call_keeps_its_page` | 1 | yes | `exit` at one worker; [I] the nearest original of H-5's new `a_call_the_run_abandoned_still_reads_its_lent_argument` |
| 11 | `a_large_array_lent_on_worker_one_keeps_its_page` | restated | JT-17 | `ffi_abandon::fatal::a_large_array_lent_on_worker_one_keeps_its_page` | N>1 | yes | `exit` at 2 or 3 workers |
| 12 | `a_large_string_lent_to_an_abandoned_call_is_read_after_recovery` | jit-repl |  |  |  | yes | `Machine::extend` after recovery |

### `crates/eml_vm/tests/workers.rs` (34)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_run_with_workers_starts_them_at_the_start` | restated | JT-17 | `workers::a_run_with_workers_starts_them_at_the_start` | N>1 |  |  |
| 2 | `the_workers_exist_before_the_first_fork` | restated | JT-17 | `workers::the_workers_exist_before_the_first_fork` | N>1 |  |  |
| 3 | `code_with_roots_starts_no_worker` | jit-repl |  |  |  |  | session roots and `Machine::extend` |
| 4 | `an_interrupt_ends_a_run_with_idle_workers` | restated | JT-17 | `workers::fatal::an_interrupt_ends_a_run_with_idle_workers` | N>1 | yes |  |
| 5 | `a_child_runs_on_another_worker` | restated | JT-17 | `workers::a_child_runs_on_another_worker` | N>1 |  | [I] reads `claims` in place of `placed` |
| 6 | `stats_at_two_workers_equal_one_worker` | restated | JT-17 | `workers::stats_at_two_workers_equal_one_worker` | N>1 |  | [I] reads `claims` in place of `placed`; at risk of K2: 7.4.2 row 12 makes `shared_objects` and `reuses` schedule-dependent natively at N > 1 |
| 7 | `a_shown_result_from_a_child_is_released_before_the_checks` | jit-repl |  |  |  |  | `Machine::run_shown` (the REPL's shown result) |
| 8 | `an_interrupt_stops_a_child_on_another_worker` | restated | JT-17 | `workers::fatal::an_interrupt_stops_a_child_on_another_worker` | N>1 | yes |  |
| 9 | `an_interrupt_reaches_worker_0_parked_in_join_wait` | restated | JT-17 | `workers::fatal::an_interrupt_reaches_worker_0_parked_in_join_wait` | N>1 | yes |  |
| 10 | `an_interrupt_reaches_a_parked_worker_without_a_doorbell` | restated | JT-17 | `workers::fatal::an_interrupt_reaches_a_parked_worker_without_a_doorbell` | N>1 | yes |  |
| 11 | `exit_abandons_a_child_on_another_worker` | restated | JT-17 | `workers::fatal::exit_abandons_a_child_on_another_worker` | N>1 |  | `exit` at 2 workers |
| 12 | `a_heap_error_in_a_placed_child_ends_the_run` | not restated |  |  |  |  | [I] item 4: the checked audit names `<native code>`; the test expects `twice` |
| 13 | `a_depth_error_in_a_placed_child_ends_the_run` | not restated |  |  |  |  | pins `max_depth` (item 1) |
| 14 | `a_depth_error_in_a_job_stops_the_run` | not restated |  |  |  |  | pins `max_depth` (item 1) |
| 15 | `a_job_is_placed_on_an_idle_worker` | restated | JT-17 | `workers::a_job_is_placed_on_an_idle_worker` | N>1 |  | [I] reads what the job did in place of `placed_jobs` |
| 16 | `exit_abandons_a_job_on_another_worker` | restated | JT-17 | `workers::fatal::exit_abandons_a_job_on_another_worker` | N>1 |  | `exit` at 3 workers; [I] reads what the job did in place of `placed_jobs` |
| 17 | `a_cancelled_job_on_another_worker_counts_one_cancel` | restated | JT-17 | `workers::a_cancelled_job_on_another_worker_counts_one_cancel` | N>1 |  | [I] reads what the job did in place of `placed_jobs` |
| 18 | `recovery_after_an_error_drops_n_heaps` | jit-repl |  |  |  |  | recovery of a `Machine` |
| 19 | `recovery_after_a_child_error_on_another_worker` | jit-repl |  |  |  |  | recovery of a `Machine` |
| 20 | `a_child_error_ends_the_run_while_the_other_child_runs` | not restated |  |  |  |  | pins `max_depth` (item 1) |
| 21 | `two_failing_children_on_two_workers_report_the_first_error` | not restated |  |  |  |  | pins `max_depth` (item 1) |
| 22 | `the_first_error_written_wins_on_either_worker` | not restated |  |  |  |  | pins `max_depth` (item 1) |
| 23 | `a_timer_task_and_a_child_on_other_workers_agree` | restated | JT-17 | `workers::a_timer_task_and_a_child_on_other_workers_agree` | N>1 |  | [I] reads `claims` in place of `placed` |
| 24 | `nested_children_place_on_eight_workers` | not restated |  |  |  |  | [I] pins exactly 7 `placed` forks (the VM's placement rule); a native fork is placed only when another worker claims it |
| 25 | `the_first_start_places_on_worker_1` | restated | JT-17 | `workers::the_first_start_places_on_worker_1` | N>1 |  |  |
| 26 | `exit_in_a_task_on_another_worker` | restated | JT-17 | `workers::fatal::exit_in_a_task_on_another_worker` | N>1 |  | `exit` at 2 workers |
| 27 | `a_timer_on_worker_1_advances_the_virtual_clock` | restated | JT-17 | `workers::a_timer_on_worker_1_advances_the_virtual_clock` | N>1 |  |  |
| 28 | `a_timer_on_worker_1_fires_on_the_real_clock` | restated | JT-17 | `workers::a_timer_on_worker_1_fires_on_the_real_clock` | N>1 | yes |  |
| 29 | `handles_dropped_on_every_worker_are_freed_once` | restated | JT-17 | `workers::handles_dropped_on_every_worker_are_freed_once` | N>1 |  |  |
| 30 | `the_fast_mode_runs_tasks_on_four_workers` | restated | JT-17 | `workers::the_fast_mode_runs_tasks_on_four_workers` | N>1 |  |  |
| 31 | `a_try_send_loop_takes_in_the_frees_of_its_receiver` | restated | JT-17 | `workers::a_try_send_loop_takes_in_the_frees_of_its_receiver` | N>1 |  | [I] (i): holds if native code takes in remote frees at `share` as the VM does |
| 32 | `a_spawn_loop_takes_in_the_frees_of_its_tasks` | restated | JT-17 | `workers::a_spawn_loop_takes_in_the_frees_of_its_tasks` | N>1 |  | [I] (i): holds if native code takes in remote frees at `share` as the VM does |
| 33 | `the_fast_mode_runs_the_data_parallel_functions_on_four_workers` | restated | JT-17 | `workers::the_fast_mode_runs_the_data_parallel_functions_on_four_workers` | N>1 |  | [I] reads `claims` in place of `placed` |
| 34 | `tasks_on_other_workers_run_while_main_blocks_in_an_extern` | restated | JT-17 | `workers::tasks_on_other_workers_run_while_main_blocks_in_an_extern` | N>1 | yes |  |
