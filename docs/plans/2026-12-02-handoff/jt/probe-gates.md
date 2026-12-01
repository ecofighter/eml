# probe-gates (party: this machine)

## ASAN-nrt
exit: 0  wall: 32s  pre-check (pgrep): [ ]
```
test run::data_slots_hold_immortal_objects ... ok
test run::a_checked_run_reports_a_leak ... ok
test stub::a_thunk_returns_through_enter ... ok
test stub::the_stub_keeps_the_frame_record_chain ... ok
test run::the_census_reports_a_counted_object ... ok
test run::returns_and_finishes ... ok
test run::a_fast_run_counts_nothing ... ok
test services::a_notice_is_taken_and_the_run_continues ... ok
test run::the_stack_limit_is_three_mebibytes_above_the_base ... ok
test run::a_checked_run_returns_the_counters ... ok
test stub::a_thread_with_the_worker_stack_recurses ... ok
test run::the_worker_stack_is_reserved ... ok

test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 14 filtered out; finished in 0.02s

```

## TSAN-sched
exit: 0  wall: 31s  pre-check (pgrep): [ ]
```
test placement::the_pending_methods_are_one_catch ... ok
test placement::drive_is_called_only_by_the_sequence ... ok
test trust::the_files_with_unsafe_are_listed ... ok
test trust::no_source_file_has_a_raw_string ... ok
test trust::every_unsafe_block_has_its_reason ... ok
test placement::abort_has_one_site ... ok
test trust::every_unsafe_trait_method_states_its_promise ... ok
test placement::the_close_precedes_the_delivery ... ok
test placement::the_hooks_decide_nothing ... ok
test placement::the_post_implementer_is_private ... ok
test placement::clear_end_has_one_caller ... ok
test placement::the_new_files_name_no_token_wait ... ok

test result: ok. 254 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.96s

```

## X-win
exit: 0  wall: 17s  pre-check (pgrep): [ ]
```
    Checking eml_rt v0.1.0 (/home/arakaki/Projects/eml/crates/eml_rt)
    Checking eml_steps v0.1.0 (/home/arakaki/Projects/eml/crates/eml_steps)
    Checking eml_io v0.1.0 (/home/arakaki/Projects/eml/crates/eml_io)
    Checking eml_sched v0.1.0 (/home/arakaki/Projects/eml/crates/eml_sched)
    Checking eml_rows v0.1.0 (/home/arakaki/Projects/eml/crates/eml_rows)
    Checking eml_nrt v0.1.0 (/home/arakaki/Projects/eml/crates/eml_nrt)
    Checking eml_vm v0.1.0 (/home/arakaki/Projects/eml/crates/eml_vm)
    Checking cranelift-module v0.137.1
    Checking cranelift-native v0.137.1
    Checking cranelift-frontend v0.137.1
    Checking cranelift-jit v0.137.1
    Checking eml_clink v0.1.0 (/home/arakaki/Projects/eml/crates/eml_clink)
    Checking eml_native v0.1.0 (/home/arakaki/Projects/eml/crates/eml_native)
    Checking eml_test_support v0.1.0 (/home/arakaki/Projects/eml/crates/eml_test_support)
    Finished `dev` profile [optimized + debuginfo] target(s) in 16.09s
```

## X-linux
exit: 0  wall: 13s  pre-check (pgrep): [ ]
```
    Checking eml_types v0.1.0 (/home/arakaki/Projects/eml/crates/eml_types)
    Checking eml_core_ir v0.1.0 (/home/arakaki/Projects/eml/crates/eml_core_ir)
    Checking eml_io v0.1.0 (/home/arakaki/Projects/eml/crates/eml_io)
    Checking eml_sched v0.1.0 (/home/arakaki/Projects/eml/crates/eml_sched)
    Checking eml_rows v0.1.0 (/home/arakaki/Projects/eml/crates/eml_rows)
    Checking eml_nrt v0.1.0 (/home/arakaki/Projects/eml/crates/eml_nrt)
    Checking eml_vm v0.1.0 (/home/arakaki/Projects/eml/crates/eml_vm)
    Checking cranelift-module v0.137.1
    Checking cranelift-native v0.137.1
    Checking cranelift-frontend v0.137.1
    Checking cranelift-jit v0.137.1
    Checking eml_clink v0.1.0 (/home/arakaki/Projects/eml/crates/eml_clink)
    Checking eml_native v0.1.0 (/home/arakaki/Projects/eml/crates/eml_native)
    Checking eml_test_support v0.1.0 (/home/arakaki/Projects/eml/crates/eml_test_support)
    Finished `dev` profile [optimized + debuginfo] target(s) in 12.79s
```

## X-arm
exit: 0  wall: 12s  pre-check (pgrep): [ ]
```
    Checking eml_types v0.1.0 (/home/arakaki/Projects/eml/crates/eml_types)
    Checking eml_core_ir v0.1.0 (/home/arakaki/Projects/eml/crates/eml_core_ir)
    Checking eml_io v0.1.0 (/home/arakaki/Projects/eml/crates/eml_io)
    Checking eml_sched v0.1.0 (/home/arakaki/Projects/eml/crates/eml_sched)
    Checking eml_rows v0.1.0 (/home/arakaki/Projects/eml/crates/eml_rows)
    Checking eml_nrt v0.1.0 (/home/arakaki/Projects/eml/crates/eml_nrt)
    Checking eml_vm v0.1.0 (/home/arakaki/Projects/eml/crates/eml_vm)
    Checking cranelift-module v0.137.1
    Checking cranelift-native v0.137.1
    Checking cranelift-frontend v0.137.1
    Checking cranelift-jit v0.137.1
    Checking eml_clink v0.1.0 (/home/arakaki/Projects/eml/crates/eml_clink)
    Checking eml_native v0.1.0 (/home/arakaki/Projects/eml/crates/eml_native)
    Checking eml_test_support v0.1.0 (/home/arakaki/Projects/eml/crates/eml_test_support)
    Finished `dev` profile [optimized + debuginfo] target(s) in 12.34s
```

## V-steps
exit: 0  wall: 29s  pre-check (pgrep): [ ]
```
   Compiling equivalent v1.0.3
   Compiling hashbrown v0.17.1
   Compiling convert_case v0.4.0
   Compiling vstd v0.0.0-2026-10-25-0158
    Checking verus_builtin v0.0.0-2026-10-11-0230
   Compiling indexmap v2.14.2
   Compiling verus_syn v0.0.0-2026-09-06-0133
   Compiling syn v2.0.119
   Compiling synstructure v0.13.2
   Compiling verus_builtin_macros v0.0.0-2026-10-25-0158
   Compiling verus_state_machines_macros v0.0.0-2026-10-25-0158
verification results:: 2102 verified, 0 errors
    Checking eml_steps v0.1.0 (/home/arakaki/Projects/eml/crates/eml_steps)
verification results:: 55 verified, 0 errors
    Finished `dev` profile [optimized + debuginfo] target(s) in 27.04s
```

Commands: ran via /tmp driver script exactly as gates.md writes them (ASAN/TSAN via dev-miri.sh bash -c; X via dev-cross.sh with --target win/linux/arm; V-steps via dev.sh bash -c).
