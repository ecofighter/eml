# JT-1 part 2 (a): per-test classification, written by hand from reading each test (see a-classification.md).
# key: VM test path (file::...::name). value: (class, unit, fatal, n, real, note)
#   class: R = restated, L = later stage jit-repl, N = not restated
#   fatal: 'Y' / '' ; n: '1' or 'N>1' ; real: 'Y' or ''
#   a note starting with '[I]' marks a cell inferred rather than derived (see the file's legend)
C = {}
def r(t, unit, fatal='', n='1', real='', note=''): C[t] = ('R', unit, fatal, n, real, note)
def l(t, note, real=''): C[t] = ('L', 'jit-repl', '', '', real, note)
def nr(t, note, real=''): C[t] = ('N', '', '', '', real, note)

# ---- run.rs (all sync)
for t in ['hello_prints_a_line', 'a_call_returns_its_result_to_the_caller', 'an_int_wider_than_the_immediate_is_a_constant',
          'a_tail_call_reuses_the_frame_header', 'an_entry_that_returns_an_object_does_not_leak',
          'an_unused_call_result_does_not_overwrite_a_live_value', 'swapped_block_arguments_arrive_swapped',
          'a_call_resumes_at_the_next_statement_of_its_block', 'boxed_float_survives_a_list',
          'zero_and_negative_zero_constants_stay_distinct', 'thaw_copies_only_shared_arrays']:
    r('run::' + t, 'JT-10')
r('run::a_division_by_zero_carries_the_position_of_the_extern', 'JT-10', 'Y', note='uncaught fault recorded by `eml_nrt_failed` (native.md 「externの失敗」 step 4)')
r('run::output_before_an_error_is_flushed', 'JT-10', 'Y', note='ends in an uncaught fault')
r('run::a_heap_fault_inside_an_extern_with_a_position_carries_it', 'JT-10', 'Y',
  note='[I] the fault is raised by the row (`faults`), so native code names `main` with the site position; at risk of K2 if the checked row entry records it as `<native code>`')
nr('run::a_forgotten_object_is_a_leak', '[I] its fast half asserts success; a native fast run ends with the census (`native_options`), which reports the leak')
nr('run::an_abort_through_a_refused_frame_releases_nothing', 'a native test of the same name and program exists: `checked::an_abort_through_a_refused_frame_releases_nothing`')
nr('run::an_abort_through_a_marked_apply_of_a_refused_frame_releases_nothing', 'a native test of the same name and program exists: `checked::an_abort_through_a_marked_apply_of_a_refused_frame_releases_nothing`')
nr('run::a_fault_outside_an_extern_has_no_position', 'native.md 「VMとの違い」 item 4: a `decref` fault found by the checked audit names `<native code>`, the test expects `main`')
nr('run::a_dup_of_a_file_is_a_runtime_error', 'native.md 「VMとの違い」 item 4: the `dup` audit names `<native code>`, the test expects `f`')
nr('run::leaks_are_displayed_with_the_object_counts', 'runs no program: `RuntimeError::Leak`\'s `Display` (shared type, engine-independent)')

# ---- api.rs
for t, why in [('a_code_base_is_shared_and_a_task_moves', 'VM types only (`CodeBase`, `Task`); runs nothing'),
               ('a_finished_moves', 'a type property; runs nothing'),
               ('a_policy_moves_and_a_sched_is_shared', 'VM policy types (`Normal`, `Ready`, `Entry`); runs nothing'),
               ('the_default_config_is_fast_with_a_fresh_unbounded_control', '`RunConfig` defaults; runs nothing'),
               ('with_debug_heap_sets_the_flag', '`RunConfig` builder; runs nothing'),
               ('the_default_sched_is_sequential', '`RunConfig` defaults; runs nothing'),
               ('the_default_clock_is_virtual', '`RunConfig` defaults; runs nothing'),
               ('with_control_replaces_the_control', '`RunConfig` builder; runs nothing'),
               ('a_cloned_config_shares_its_control', '`RunConfig`/`Control`; runs nothing'),
               ('only_an_interrupt_is_interrupted', '`RuntimeError::interrupted`; runs nothing'),
               ('only_a_terminate_is_terminated', '`RuntimeError::terminated`; runs nothing'),
               ('the_stats_fields_follow_the_declaration', '`RunStats::fields`; runs nothing')]:
    nr('api::' + t, why)
nr('api::a_seeded_run_of_one_task_does_not_preempt', 'reads `preemptions` (`Seeded` preemption, VM-only)')
r('api::an_interrupted_control_stops_at_the_first_safepoint', 'JT-10', 'Y', note='stop at `main`\'s entry safepoint')
nr('api::an_interrupt_inside_read_all_is_an_interrupt', '[I] every native function starts at an entry safepoint (native.md 「安全点」), so the native run stops at `main`\'s entry with `RunFault::Stopped`, not inside `read_all` with `RunFault::Extern`: another expected value (K2)')
r('api::an_exit_is_written_to_the_end_field', 'JT-10', note='`exit` at one worker unwinds normally (native.md 「巻き戻しの地点」)')
l('api::a_machine_runs_again_after_an_exit', '`Machine::extend` (appending)')
l('api::an_exit_from_a_task_recovers_and_reports_the_code', '`Machine::extend` and recovery')
r('api::an_interrupt_wakes_a_sleeping_worker', 'JT-10', real='Y', note='[I] fatal: the stop is taken by the loop while every task sleeps, not by an entry')
r('api::an_injected_driver_waits_until_its_deadline', 'JT-13', note='`with_driver` (site api.rs:449), one merged worker')
r('api::a_real_run_with_a_doorbell_has_a_monitor_from_its_start', 'JT-10', real='Y', note='Linux only; [I] the doorbell reaches the native run through `RunConfig`; fatal as above [I]')
for t in ['a_real_connection_is_accepted', 'a_real_connection_carries_bytes_between_tasks', 'a_real_read_chunk_within_keeps_the_stream',
          'a_real_read_line_reads_lines_split_across_writes', 'a_real_write_of_8_mib_arrives_whole']:
    r('api::' + t, 'JT-13', real='Y')
r('api::an_interrupt_stops_a_run_blocked_in_a_real_accept', 'JT-13', real='Y', note='[I] not fatal: the interrupt is read by the idle loop')
for t in ['a_real_read_after_a_finished_probe_does_not_wait', 'an_interrupt_stops_a_run_waiting_on_a_lookup', 'a_timeout_around_a_slow_lookup_returns_none']:
    r('api::' + t, 'JT-13', real='Y', note='`with_driver` (site api.rs:552, `run_real_on`), one merged worker')
r('api::a_real_file_is_written_and_read_back', 'JT-17', n='N>1', real='Y', note='runs at 1 and 4 workers')
r('api::a_stream_open_of_a_fifo_or_a_socket_fails_at_once', 'JT-12', real='Y', note='unix')
r('api::a_stream_open_of_a_device_fails_at_once', 'JT-12', real='Y', note='windows; not in the Linux `nextest list`')

# ---- tasks.rs
for t in ['scope_returns_the_value_of_its_body', 'main_is_the_root_task', 'run_waits_for_the_tasks_started_in_its_scope',
          'await_returns_the_value_before_and_after_the_task_ends', 'yield_now_takes_turns', 'an_unawaited_lin_result_does_not_leak',
          'await_returns_a_lin_result', 'a_task_result_is_marked_before_it_is_deposited', 'the_second_failure_of_a_scope_is_counted_as_dropped',
          'a_dropped_handle_cancels_a_parked_task', 'the_budget_yields_once_every_128_checks', 'a_task_sleeps_and_prints',
          'a_sleep_of_zero_or_less_yields', 'a_dropped_handle_cancels_a_sleeping_task', 'a_shielded_sleep_is_not_cancelled',
          'the_longest_sleeps_saturate', 'a_long_sleep_on_the_virtual_clock_does_not_wait', 'timeout_runs_the_body_in_the_calling_task',
          'race_decides_the_winner_in_one_claim', 'drain_within_waits_until_the_scope_has_no_task']:
    r('tasks::' + t, 'JT-10')
for t in ['the_seeded_runs_agree_with_the_sequential_run', 'the_task_counts_do_not_depend_on_the_schedule',
          'sleeps_registered_together_end_in_the_order_of_their_lengths']:
    r('tasks::' + t, 'JT-10', note='seeded, but reads only schedule-free fields (no `preemptions`)')
r('tasks::a_root_failure_names_main', 'JT-10', 'Y', note='[I] at risk of K2: the native `root_result` must name `main` as vm.md says the VM does')
r('tasks::await_raises_the_panic_of_the_task_again', 'JT-10', 'Y', note='its first half ends in the root failure; [I] same naming risk as `a_root_failure_names_main`')
for t in ['a_task_parked_on_a_job_lets_the_worker_run_other_tasks', 'a_cancel_reaches_a_task_parked_on_a_job_only_after_the_job']:
    r('tasks::' + t, 'JT-14', note='[I] unit: the program calls `Async.compute` (job rows, JT-14), later than the file\'s JT-10')
r('tasks::a_cancelled_compute_counts_one_park_and_one_cancel_under_every_schedule', 'JT-14', note='[I] unit as above; seeded, reads `parks` and `cancels` only')
r('tasks::exit_abandons_a_queued_job', 'JT-14', note='[I] unit as above; `exit` at one worker')

# ---- roots.rs (session roots)
for t in ['a_value_set_in_a_root_is_read_back', 'reading_an_empty_root_is_an_error']:
    l('roots::' + t, 'session roots through a merged `Machine` (`run_lir_merged`)')
for t in ['a_right_child_reads_a_root', 'a_par_after_a_child_error_reads_the_roots_again', 'a_root_shared_by_an_earlier_fork_is_read_again',
          'a_nested_right_child_reads_a_root', 'a_root_set_below_the_shared_ones_is_shared_at_the_next_fork']:
    l('roots::' + t, 'session roots, `extend` and recovery (`run_inputs`)')
nr('roots::root_primitives_name_their_root', 'a VM disassembly snapshot')

# ---- par.rs (every run at one worker)
for t in ['both_children_return_values', 'a_child_panic_is_caught_by_the_child_try_panic', 'nested_pars_return_nested_pairs',
          'a_transferred_mut_array_is_written_by_both', 'a_captured_value_the_parent_keeps_is_marked_and_shared',
          'a_lin_result_moves_back_to_the_parent']:
    r('par::' + t, 'JT-8')
r('par::an_uncaught_child_panic_is_a_runtime_error', 'JT-8', 'Y')
r('par::a_child_does_not_reach_the_handler_of_its_parent', 'JT-8', 'Y', note='[I] the native message for a missing evidence must be the VM\'s (`... in `fail7``)')
r('par::an_interrupt_stops_the_run_before_the_right_child_runs', 'JT-8', 'Y')
for t in ['a_right_depth_error_ends_the_run', 'a_left_depth_error_stops_at_once', 'one_of_two_failing_children_ends_the_run',
          'a_right_child_error_ends_the_run_with_its_own_child_unrun', 'recursion_through_par_hits_the_depth_limit',
          'source::a_left_panic_does_not_rescue_a_right_error']:
    nr('par::' + t, 'pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1)')
nr('par::a_child_that_leaks_fails_at_its_join', '[I] item 4: the join is a runtime entry, so the `TransferLeak` names `<native code>`; the test expects `main`')
nr('par::seeds_preempt_long_children_and_sequential_never_preempts', 'reads `preemptions` (`Seeded` preemption)')
nr('par::a_seed_reruns_the_same_schedule', 'compares whole `Finished` of two `Seeded` runs of a program built for preemption (`LONG`); `Seeded` preemption')
nr('par::the_run_stats_do_not_depend_on_the_schedule', 'its subject is that a preemption touches no RC (`Seeded` preemption); natively there is no preemption')

# ---- chan.rs
for t in ['send_waits_for_room_and_recv_waits_for_items', 'waiting_senders_are_woken_in_order', 'waiting_receivers_are_woken_in_order',
          'close_wakes_every_waiter', 'a_cancelled_waiting_sender_leaves_the_queue_and_frees_its_value',
          'a_woken_receiver_waits_again_when_the_item_was_taken', 'a_sender_woken_for_a_cancelled_receiver_waits_again',
          'a_woken_receiver_receives_before_its_cancellation_is_raised', 'a_refused_value_is_not_marked',
          'the_fast_paths_spend_the_budget', 'the_channels_left_at_the_end_are_swept']:
    r('chan::' + t, 'JT-11')
for t in ['producers_on_both_workers_feed_the_root_task', 'parked_receivers_on_both_workers_are_woken_by_the_root',
          'lin_items_cross_workers_and_come_back', 'receivers_cancelled_on_both_workers_leave_the_queue',
          'every_item_reaches_one_receiver_on_eight_workers', 'counters_add_atomically_across_workers']:
    r('chan::' + t, 'JT-17', n='N>1', note='reads `placed_tasks` (a `Counts` field, filled natively)')

# ---- io.rs
for t in ['a_write_counts_one_completion', 'a_read_at_the_peer_eof_returns_the_buffer_unchanged', 'a_listen_counts_one_completion',
          'an_accept_and_a_connect_count_three_completions', 'a_net_write_and_read_count_three_more_completions_than_setup',
          'a_timed_out_net_read_counts_one_completion_and_one_timer', 'a_buffered_read_line_counts_no_completion',
          'a_read_line_that_is_not_utf8_raises_not_utf8', 'write_bytes_returns_the_same_buffer',
          'a_fast_path_loop_yields_to_another_task_under_sequential', 'a_cancelled_fast_path_loop_stops_at_its_next_wait',
          'many_controls_spend_no_budget']:
    r('io::' + t, 'JT-13')
r('io::an_op_record_left_at_an_exit_does_not_leak', 'JT-13', note='`exit` at one worker')
for t in ['echo_counts_do_not_depend_on_the_seed', 'the_budget_runs_out_at_the_same_point_in_every_schedule']:
    r('io::' + t, 'JT-13', note='seeded, schedule-free fields only; [I] H-9: the item budget refills at the extra yields under a seed')
for t, site in [('a_cancelled_net_write_wait_raises_cancelled', '384'), ('a_read_cancelled_during_its_transfer_raises_cancelled', '436'),
                ('one_task_of_finished_ops_never_waits_on_the_driver', '610'), ('a_shutdown_and_nodelay_are_ops_that_end_at_submit', '660'),
                ('a_spent_budget_looks_at_the_os_and_goes_on_alone', '1001'),
                ('a_read_into_room_does_not_probe', '1065, 1071'), ('a_read_into_word_slack_probes_first', '1065, 1071'),
                ('a_read_into_empty_bytes_probes_first', '1065, 1071'), ('a_probe_done_at_submit_reads_at_once', '1065, 1071'),
                ('an_open_cancelled_while_it_waits_closes_its_file', '1794'), ('a_cancelled_reopening_task_leaves_no_file_open', '1794')]:
    r('io::' + t, 'JT-13', note='`with_driver` (site io.rs:%s), one merged worker' % site)
for t in ['a_forwarded_submit_is_settled_by_its_host', 'a_shutdown_on_worker_1_is_done_by_its_host',
          'a_forwarded_control_in_a_cancelled_scope_completes']:
    r('io::' + t, 'JT-17', n='N>1')
for t in ['a_stream_closed_on_worker_1_reaches_its_peer', 'a_stream_accepted_and_closed_on_worker_1_reaches_its_peer',
          'an_echo_between_two_workers_completes', 'an_accepted_stream_is_used_on_the_worker_of_its_first_task',
          'a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host', 'an_accepted_stream_closed_before_any_op_reaches_its_peer']:
    r('io::' + t, 'JT-17', n='N>1', real='Y')
r('io::a_stream_closed_by_its_busy_host_reaches_its_peer_on_worker_1', 'JT-17', n='N>1', real='Y',
  note='(i): restatable, `main` calls `Async.yield_now` every round')
r('io::an_accepted_stream_left_at_an_exit_is_closed', 'JT-17', 'Y', 'N>1', 'Y', note='`exit` at two workers')
r('io::child_main', 'JT-12', real='Y', note='not a test of its own: the child process of the `Std.Exec` tests (`--exact io::child_main`), restated with them under the same path')
for t in ['a_child_pipe_is_adopted_by_another_worker', 'a_wait_from_a_task_placed_on_worker_2_ends']:
    r('io::' + t, 'JT-17', n='N>1', real='Y', note='4 workers, `Std.Exec`')
r('io::a_cancelled_exec_wait_kills_the_child', 'JT-17', n='N>1', real='Y', note='runs at 1 and 4 workers, `Std.Exec`')

# ---- signal.rs
r('signal::a_relayed_signal_without_a_waiter_stops_the_run', 'JT-13', real='Y', note='[I] not fatal: the stop is taken by the idle loop')
r('signal::a_pending_signal_reaches_a_waiter_through_the_monitor', 'JT-13', real='Y', note='Sequential, Normal and Seeded(1); one worker')
r('signal::a_waiter_keeps_an_otherwise_idle_run_alive', 'JT-13', real='Y')
r('signal::an_unheard_scheduled_terminate_stops_the_run', 'JT-13', real='Y', note='[I] not fatal: the stop comes from the timer wheel while `main` sleeps')
nr('signal::a_busy_worker_collects_a_signal_and_a_second_one_stops_it', 'VM-only (JT-1 (i), 7.4.2 row 16): the VM collects at a safepoint inside a running task', real='Y')
r('signal::an_injected_driver_does_not_listen_for_os_signals', 'JT-13', real='Y', note='`with_driver` (site signal.rs:310), one merged worker; ends in `Deadlock` [I] not fatal')
for t in ['a_pending_signal_reaches_a_waiter_on_two_workers', 'a_pending_signal_reaches_a_waiter_on_worker_1']:
    r('signal::' + t, 'JT-17', n='N>1', real='Y')
for t in ['a_second_terminate_stops_a_run_on_two_workers', 'an_interrupt_stops_a_run_on_two_workers', 'the_memory_limit_wakes_a_worker_sleeping_on_a_long_deadline']:
    r('signal::' + t, 'JT-17', 'Y', 'N>1', 'Y')

# ---- pinned.rs (every run has worker 0 and the main worker: two threads)
for t in ['run_on_main_runs_on_the_caller_thread', 'a_pinned_timer_advances_the_virtual_clock', 'a_park_that_returns_at_once_changes_nothing',
          'a_holding_park_defers_the_deadlock_verdict_on_the_virtual_clock']:
    r('pinned::' + t, 'JT-15')
for t in ['a_pinned_timer_fires_on_the_real_clock', 'a_pinned_listener_serves_a_worker_0_client', 'a_socket_moves_from_a_pinned_task_to_worker_0',
          'a_pinned_task_closing_a_socket_wakes_a_sleeping_worker_0', 'a_main_park_runs_on_the_caller_thread',
          'a_holding_park_defers_the_deadlock_verdict', 'a_park_that_returns_at_its_timeout_collects_a_pinned_timer',
          'a_pinned_socket_read_completes_under_the_default_park', 'io_source::a_park_waiting_on_the_io_source_finishes_a_pinned_exchange',
          'io_source::a_wake_with_nothing_in_flight_does_not_leave_the_source_ready']:
    r('pinned::' + t, 'JT-15', real='Y')
for t in ['exit_in_a_pinned_task_ends_the_run', 'exit_in_main_ends_a_run_with_a_sleeping_pinned_task']:
    r('pinned::' + t, 'JT-15', 'Y', note='[I] fatal: `exit` with two threads (worker 0 and the main worker) running or parked; `Limits.workers` = 1')
r('pinned::an_error_in_main_ends_a_run_with_a_pinned_read_in_flight', 'JT-15', 'Y', real='Y', note='[I] fatal as above')
r('pinned::an_error_of_the_park_stops_the_run_as_a_park_failure', 'JT-15', 'Y', note='[I] fatal as above; the error is `eml_sched`\'s (`<main worker>`)')
for t in ['a_park_that_raises_holds_once_a_window_is_open_defers_the_verdict', 'a_park_that_raises_holds_before_run_defers_the_verdict',
          'a_window_opened_by_the_first_pinned_task_is_held']:
    r('pinned::' + t, 'JT-15', note='ends in `Deadlock`; [I] not fatal: the verdict is taken with every worker idle')
r('pinned::worker_panic::a_park_that_ignores_stopping_fails_in_debug_builds', 'JT-15', note='`#[should_panic]`, `cfg(debug_assertions)`: the main worker\'s check is `eml_sched`\'s; [I] not `fatal::` (a Rust panic, no `eml_fatal`)')
for t in ['children_of_a_pinned_task_stay_on_the_main_worker', 'spawn_off_main_from_a_pinned_task_runs_on_a_worker',
          'closing_a_pinned_scope_waits_for_an_unpinned_child', 'cancelling_a_pinned_scope_reaches_an_unpinned_child']:
    r('pinned::' + t, 'JT-17', n='N>1')
r('pinned::pinned_tasks_are_counted', 'JT-17', n='N>1', note='runs at 1 and 2 workers; reads `pinned_tasks` (a `Counts` field)')
r('pinned::par_in_a_pinned_task_is_placed_on_a_worker', 'JT-17', n='N>1', note='[I] reads `claims` in place of `placed`')
r('pinned::compute_in_a_pinned_task_is_placed_on_a_worker', 'JT-17', n='N>1', note='[I] reads what the job did (its thread) in place of `placed_jobs`')
r('pinned::a_park_that_never_runs_pending_still_ends_main', 'JT-17', n='N>1', real='Y')
r('pinned::an_interrupt_reaches_a_main_worker_in_a_custom_park', 'JT-17', 'Y', 'N>1', 'Y')
r('pinned::worker_panic::a_park_whose_drop_panics_ends_the_run', 'JT-17', n='N>1', note='a panic of the `Park` (`eml_sched`), re-raised by the run sequence')
nr('pinned::a_fatal_error_on_worker_1_ends_a_run_with_a_sleeping_pinned_task', 'pins `max_depth` = 4096 in a `compute` job (item 1)')
l('pinned::run_on_main_in_a_merged_machine_runs_on_worker_0', 'a merged `Machine` at 2 workers (the session seat)')

# ---- seat.rs
l('seat::a_separate_run_refuses_session_roots', 'session roots')
nr('seat::a_separate_machine_refuses_an_injected_driver', '[I] `Seat` internals: natively the seat follows from `with_driver` (5.3 H-1), so no separate run with an injected driver exists; JT-3\'s `run::an_injected_driver_at_two_workers_is_refused` is the native refusal')
r('seat::a_separate_machine_runs_twice', 'JT-15', real='Y', note='one `NativeMachine`, the same program run twice (not appending); [I] fatal: the second run is interrupted by a virtual signal while sleeping, not fatal')
r('seat::worker_0_is_a_spawned_thread_in_a_separate_run', 'JT-15')
nr('seat::worker_panic::a_panic_on_worker_0_ends_a_separate_run', '[I] a Host panic inside a row is caught by the native `shim` (native.md 「包みの本体」) and is not re-raised with its payload')
nr('seat::worker_panic::a_machine_refuses_use_after_a_run_panicked', 'VM `Machine` state after a panic (merged seat)')
nr('seat::worker_panic::a_panic_on_worker_1_reaches_the_caller_of_a_merged_run', 'merged seat at 2 workers; Host panic re-raised (as above)')
nr('seat::worker_panic::a_panicked_heap_runs_its_finalizers_when_the_machine_drops', '[I] needs the Host panic re-raised (as above)')
nr('seat::worker_panic::a_panicked_heap_on_worker_1_runs_its_finalizers_when_the_machine_drops', '[I] as above')

# ---- ffi.rs
for t in ['a_c_function_returns_an_int_in_both_modes', 'an_i32_argument_is_range_checked_before_the_call',
          'a_null_handle_raises_panic_and_allocates_nothing', 'a_handle_runs_its_dtor_once_when_dropped',
          'a_c_function_reads_and_writes_raw_arrays', 'strings_and_bytes_pass_their_payload_pointer']:
    r('ffi::' + t, 'JT-16', note='a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one')
r('ffi::an_uncaught_range_panic_is_a_runtime_error_at_the_call', 'JT-16', 'Y', note='synchronous C call')
l('ffi::loading_the_same_c_function_twice_keeps_one_entry', '`Machine::extend` (appending)')
l('ffi::a_redeclared_c_function_with_another_signature_is_a_mismatch', '`Machine::extend` (appending)')
l('ffi::two_loads_of_a_blocking_row_compare_equal', '`Machine::extend` (appending)')
nr('ffi::a_misaligned_linked_table_is_a_programming_error', 'the VM\'s `CodeBase::load` check (`should_panic`)')
nr('ffi::the_disassembly_names_the_c_function', 'a VM disassembly')
r('ffi::c_calls_on_two_workers', 'JT-17', n='N>1', note='[I] reads `claims` in place of `placed`')
for t in ['a_blocking_call_is_submitted_as_a_job', 'a_cancelled_task_submits_no_job', 'a_blocking_call_whose_job_cannot_run_fails_with_io',
          'a_blocking_range_panic_creates_no_record']:
    r('ffi::' + t, 'JT-16', note='`with_driver` (site ffi.rs:528, `run_counting`), one merged worker')
for t in ['a_cancelled_blocking_call_destroys_its_handle_result', 'a_blocking_null_handle_panics', 'a_blocking_call_copies_mixed_object_arguments',
          'a_job_dropped_at_the_cancellation_point_releases_its_pin']:
    r('ffi::' + t, 'JT-16')
for t in ['a_blocking_call_copies_mixed_object_arguments_on_the_pool', 'a_blocking_call_writes_an_array_on_the_pool',
          'another_task_runs_during_a_blocking_call', 'a_cancelled_blocking_call_resumes_after_its_job',
          'a_cancelled_blocking_call_writes_its_array_back', 'a_blocking_call_receives_a_large_array_itself',
          'a_blocking_call_receives_a_copy_of_a_small_array', 'a_blocking_call_fills_a_large_array_on_the_pool',
          'another_task_allocates_while_a_blocking_call_writes_a_large_array', 'a_blocking_call_reads_a_large_constant_string']:
    r('ffi::' + t, 'JT-16', real='Y')
r('ffi::a_failing_scope_waits_for_its_cancelled_blocking_call', 'JT-16', 'Y', real='Y', note='ends in the re-raised `Panic`')
for t in ['a_blocking_call_runs_on_the_driver_of_worker_one', 'a_blocking_call_reads_a_large_string_shared_with_another_worker']:
    r('ffi::' + t, 'JT-17', n='N>1', real='Y')

# ---- ffi_abandon.rs (real clock `Machine`)
for t in ['an_exit_during_a_blocking_call_keeps_its_code', 'a_handle_lent_to_an_abandoned_call_is_destroyed_after_it_returns',
          'an_array_lent_to_an_abandoned_call_is_written_to_a_copy', 'execute_keeps_the_exit_code_of_a_run_that_abandoned_a_job']:
    r('ffi_abandon::' + t, 'JT-16', real='Y', note='`exit` at one worker')
r('ffi_abandon::a_large_array_lent_to_an_abandoned_call_keeps_its_page', 'JT-16', real='Y',
  note='`exit` at one worker; [I] the nearest original of H-5\'s new `a_call_the_run_abandoned_still_reads_its_lent_argument`')
r('ffi_abandon::an_interrupt_during_a_blocking_call_recovers', 'JT-16', real='Y',
  note='one load, run and close; natively the `Unrecovered` check holds trivially; [I] not fatal (the interrupt is read while the task waits)')
for t in ['an_exit_during_a_blocking_call_keeps_its_code_on_worker_one', 'two_hung_workers_share_one_budget',
          'a_large_array_lent_on_worker_one_keeps_its_page']:
    r('ffi_abandon::' + t, 'JT-17', 'Y', 'N>1', 'Y', note='`exit` at 2 or 3 workers')
r('ffi_abandon::an_interrupt_during_a_blocking_call_recovers_on_worker_one', 'JT-17', 'Y', 'N>1', 'Y')
l('ffi_abandon::a_machine_that_abandoned_a_job_runs_again', '`Machine::extend` after recovery', real='Y')
l('ffi_abandon::a_large_string_lent_to_an_abandoned_call_is_read_after_recovery', '`Machine::extend` after recovery', real='Y')

# ---- workers.rs
for t in ['a_run_with_workers_starts_them_at_the_start', 'the_workers_exist_before_the_first_fork', 'the_first_start_places_on_worker_1',
          'a_timer_on_worker_1_advances_the_virtual_clock', 'handles_dropped_on_every_worker_are_freed_once',
          'the_fast_mode_runs_tasks_on_four_workers']:
    r('workers::' + t, 'JT-17', n='N>1')
for t in ['a_try_send_loop_takes_in_the_frees_of_its_receiver', 'a_spawn_loop_takes_in_the_frees_of_its_tasks']:
    r('workers::' + t, 'JT-17', n='N>1', note='[I] (i): holds if native code takes in remote frees at `share` as the VM does')
r('workers::tasks_on_other_workers_run_while_main_blocks_in_an_extern', 'JT-17', n='N>1', real='Y')
r('workers::a_timer_on_worker_1_fires_on_the_real_clock', 'JT-17', n='N>1', real='Y')
for t in ['an_interrupt_ends_a_run_with_idle_workers', 'an_interrupt_stops_a_child_on_another_worker',
          'an_interrupt_reaches_worker_0_parked_in_join_wait', 'an_interrupt_reaches_a_parked_worker_without_a_doorbell']:
    r('workers::' + t, 'JT-17', 'Y', 'N>1', 'Y')
for t in ['exit_abandons_a_child_on_another_worker', 'exit_in_a_task_on_another_worker']:
    r('workers::' + t, 'JT-17', 'Y', 'N>1', note='`exit` at 2 workers')
r('workers::exit_abandons_a_job_on_another_worker', 'JT-17', 'Y', 'N>1', note='`exit` at 3 workers; [I] reads what the job did in place of `placed_jobs`')
for t in ['a_child_runs_on_another_worker', 'a_timer_task_and_a_child_on_other_workers_agree',
          'the_fast_mode_runs_the_data_parallel_functions_on_four_workers']:
    r('workers::' + t, 'JT-17', n='N>1', note='[I] reads `claims` in place of `placed`')
r('workers::stats_at_two_workers_equal_one_worker', 'JT-17', n='N>1', note='[I] reads `claims` in place of `placed`; at risk of K2: 7.4.2 row 12 makes `shared_objects` and `reuses` schedule-dependent natively at N > 1')
for t in ['a_job_is_placed_on_an_idle_worker', 'a_cancelled_job_on_another_worker_counts_one_cancel']:
    r('workers::' + t, 'JT-17', n='N>1', note='[I] reads what the job did in place of `placed_jobs`')
nr('workers::nested_children_place_on_eight_workers', '[I] pins exactly 7 `placed` forks (the VM\'s placement rule); a native fork is placed only when another worker claims it')
nr('workers::a_heap_error_in_a_placed_child_ends_the_run', '[I] item 4: the checked audit names `<native code>`; the test expects `twice`')
for t in ['a_depth_error_in_a_placed_child_ends_the_run', 'a_depth_error_in_a_job_stops_the_run',
          'a_child_error_ends_the_run_while_the_other_child_runs', 'two_failing_children_on_two_workers_report_the_first_error',
          'the_first_error_written_wins_on_either_worker']:
    nr('workers::' + t, 'pins `max_depth` (item 1)')
l('workers::code_with_roots_starts_no_worker', 'session roots and `Machine::extend`')
l('workers::a_shown_result_from_a_child_is_released_before_the_checks', '`Machine::run_shown` (the REPL\'s shown result)')
for t in ['recovery_after_an_error_drops_n_heaps', 'recovery_after_a_child_error_on_another_worker']:
    l('workers::' + t, 'recovery of a `Machine`')

# ---- eml_rows/tests/gui.rs
for t in ['counter', 'two_sequential_runs_share_one_loop_and_one_holds_period', 'a_widget_from_an_earlier_gui_run_fails_not_found',
          'a_post_from_the_gui_task_fails_when_the_queue_is_full', 'a_run_cancelled_before_the_open_leaves_the_gui_usable',
          'native_events_come_before_posted_messages', 'quit_with_an_open_ui_requests_every_window_to_close',
          'a_second_concurrent_run_fails', 'without_the_gui_park_the_gui_is_not_available']:
    r('gui::' + t, 'JT-15')
for t in ['a_panicking_run_is_reaped_and_a_later_deadlock_is_reported', 'a_cancelled_run_is_reaped_and_a_later_deadlock_is_reported',
          'a_virtual_interrupt_ends_a_run_with_an_open_ui']:
    r('gui::' + t, 'JT-15', note='ends in `Deadlock` or a virtual interrupt with every worker idle; [I] not fatal')
r('gui::a_failed_backend_creation_fails_each_run_and_lowers_the_holds', 'JT-15', note='cfg: not `gui-native`; ends in `Deadlock` [I] not fatal')
for t, os in [('the_appkit_backend_is_made_only_when_a_run_asks_for_a_gui', 'macOS'), ('the_qt_backend_is_made_only_when_a_run_asks_for_a_gui', 'Linux'),
              ('the_winui_backend_is_made_only_when_a_run_asks_for_a_gui', 'Windows')]:
    r('gui::' + t, 'JT-15', note='cfg: `gui-native` on %s' % os)
r('gui::pinned_net_io_completes_inside_a_gui_run_on_the_real_clock', 'JT-15', real='Y')
for t in ['a_program_without_a_gui_runs_as_under_the_default_park', 'posts_from_other_tasks_wait_for_room_and_all_arrive',
          'progress_posts_from_off_main_work']:
    r('gui::' + t, 'JT-17', n='N>1')
r('gui::quit_after_the_run_returned_interrupts_the_program', 'JT-17', 'Y', 'N>1', 'Y')
