# JT-1 gates (base f1f843d2)

| ID | command | exit | wall | result | party |
|---|---|---|---|---|---|
|G1 |`bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh cargo build`| rc=0 | 0s |    Finished `dev` profile [optimized + debuginfo] target(s) in 0.09s |party: this machine|
|G2-full |`bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh cargo nextest run --no-fail-fast`| rc=0 | 16s |     Summary [  15.575s] 5593 tests run: 5593 passed, 45 skipped|party: this machine|
|G3a |`bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh cargo clippy --all-targets -- -D warnings`| rc=0 | 0s |    Finished `dev` profile [optimized + debuginfo] target(s) in 0.06s |party: this machine|
|G3b |`bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh cargo fmt --check`| rc=0 | 2s |(no output)|party: this machine|
|G4 |`bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh bash nix/crate-graph.sh --check`| rc=0 | 2s |(no output)|party: this machine|
|G5 |`bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) \| test(/^citations::/)'`| rc=0 | 0s |     Summary [   0.174s] 8 tests run: 8 passed, 263 skipped|party: this machine|
|G6 |`git -C /home/arakaki/Projects/eml status --porcelain \| grep '\.snap'`| rc=1 | 0s |(no output)|party: this machine|
|G7 |`bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh cargo nextest run --profile timing -j 1 -p eml_native --test integration -E 'test(placement::heap_stores_have_three_sites) \| test(rc::the_inline_store_is_dominated_by_the_local_range_compare)'`| rc=0 | 0s |     Summary [   0.024s] 2 tests run: 2 passed, 244 skipped|party: this machine|
|K1 |`git -C /home/arakaki/Projects/eml --no-pager diff --no-ext-diff --stat f1f843d2 -- crates/eml_vm`| rc=0 | 0s |(no output)|party: this machine|
|K2c |`grep -rn 'rows::call\\|#\[used\]' /home/arakaki/Projects/eml/crates/eml_nrt/src`| rc=1 | 0s |(no output)|party: this machine|
|K3 |`git -C /home/arakaki/Projects/eml --no-pager diff --no-ext-diff --stat f1f843d2 -- crates/eml_sched/src`| rc=0 | 0s |(no output)|party: this machine|
|K4 |`bash /home/arakaki/Projects/eml/.git/nc-keep/sc/ja-space.sh`| rc=0 | 1s |docs/plans/2026-11-17-jit-tasks.md: - Roadmap handling: the `jit-tasks` item is deleted at the Close; the `rt-concurrent|party: this machine|
|SRC |`git -C /home/arakaki/Projects/eml --no-pager diff --no-ext-diff --stat f1f843d2 -- 'crates/*/src' std`| rc=0 | 0s |(no output)|party: this machine|
|NAMES |`git -C /home/arakaki/Projects/eml --no-pager diff --no-ext-diff --cached --name-status`| rc=0 | 0s |M	crates/eml_native/tests/placement.rs M	crates/eml_native/tests/rc.rs |party: this machine|
|CMP |`cmp /home/arakaki/Projects/eml/docs/plans/2026-11-17-jit-tasks.md /home/arakaki/Projects/eml/.git/nc-keep/jt-plan/jit-tasks-plan.md`| rc=0 | 0s |(no output)|party: this machine|
|STATUS |`git -C /home/arakaki/Projects/eml status --short`| rc=0 | 0s |M  crates/eml_native/tests/placement.rs M  crates/eml_native/tests/rc.rs |party: this machine|
|STASH |`git -C /home/arakaki/Projects/eml stash list`| rc=0 | 0s |(no output)|party: this machine|
|MIRI-nrt |`bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev-miri.sh env MIRIFLAGS=-Zmiri-strict-provenance cargo miri test -p eml_nrt --lib -- entries:: census:: constants::`| rc=0 | 9s |test result: ok. 59 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 18.54s|party: this machine|
|MIRI-nrt-tb |`bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev-miri.sh env MIRIFLAGS='-Zmiri-strict-provenance -Zmiri-tree-borrows' cargo miri test -p eml_nrt --lib -- entries:: census:: constants::`| rc=0 | 12s |test result: ok. 59 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 18.85s|party: this machine|

## K4 output (every line)
```
docs/plans/2026-11-17-jit-tasks.md: - Roadmap handling: the `jit-tasks` item is deleted at the Close; the `rt-concurrent-proofs` condition is re-read; for the CAS claim and help-on-join, a condition found met schedules no stage: the item gets the number and its 見直す条件 becomes "Decided by the design of `par-direct` (「段の列」)"; a condition not met stays; the numbers are cited in benchmarks.md either way.
docs/plans/2026-11-17-jit-tasks.md: | 15 | 上限と割り込み; `Async` のタスク (タスクの上限) | "...; JT-3" | JT-4 (the safepoint's `limit::hit`, `limits.rs`) | `limits::a_task_over_real_raises`, `limits::fatal::a_job_over_real_stops` [V] | `jit-tasks` JT-4 (`limits::a_task_over_real_raises`, `limits::fatal::a_job_over_real_stops`) |
docs/plans/2026-11-17-jit-tasks.md: | 92 | `par` の fork と join | "JT-8 (native `par` errors)" | JT-8 | restated `par::` and `par::fatal::a_failing_taken_child_ends_the_run` [I: which test pins the function and position] | `jit-tasks` JT-8 (native `par` errors; the restated `par::` tests) |
docs/plans/2026-11-17-jit-tasks.md: | 93 | `par` の fork と join | "...; JT-3" | JT-4 (`limits::set` at `NativeExec::enter` and the three `par` entries, H-8) | `limits::fatal::a_job_over_real_stops` [V] | `jit-tasks` JT-4 (the class set at `enter` and the `par` entries; `limits::fatal::a_job_over_real_stops`) |
docs/plans/2026-11-17-jit-tasks.md: | 97 | `par` の fork と join (`compute` の仕事) | "JT-6 (the take row)" | JT-14 (`AsyncTakeJob`) | `tasks::compute_` stand-ins [V] | `jit-tasks` JT-14 (`AsyncTakeJob`; `tasks::compute_`) |
docs/plans/2026-11-17-jit-tasks.md: | 101 | `Async` のタスク (終わり) | "JT-6 (the task rows' bottom)" | JT-3 (`enter` calls `cells::finish` with `Current`'s outcome and schedules what it wakes, H-2) and JT-7 (the `finish_*` rows deposit in `Current`) | `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled` (JT-3), `tasks::` stand-ins (JT-7) [V] | `jit-tasks` JT-3 (`enter` hands the end to `cells::finish`; `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled`) and JT-7 (the `finish_*` rows) |
docs/plans/2026-11-17-jit-tasks.md: | 105 | `Async` のタスク (取り消しの届け方) | "...; JT-6" | JT-16 (T16's second rule, H-5) | restated `ffi::` / `ffi_abandon::` cancel tests; `run/async/blocking_fixture_cancelled.em` natively [I for the test names] | `jit-tasks` JT-16 (T16's rules; `run/async/blocking_fixture_cancelled.em` natively) |
docs/plans/2026-11-17-jit-tasks.md: | 111 | `Async` のタスク (セルと登録表) | "the rows are JT-6's" | JT-6 (same number in this plan) | `tasks::a_counter_word_outside_the_table_is_an_internal_error`, `atomic::checked_calls_the_entry` [V] | the rows are `jit-tasks` JT-6's (`tasks::a_counter_word_outside_the_table_is_an_internal_error`) |
docs/plans/2026-11-17-runtime/02-ledger.md: | 15 | 上限と割り込み; `Async` のタスク (タスクの上限) | Exceeding the depth limit inside an `Async` task raises a `ResourceLimit` IO failure in that task; outside tasks, in a `par` child or a `compute` job it stops the run; `limit_hit` decides from the class (`Stops`, `Task`, `Aborting` with `LIMIT_HEADROOM`), the yield state and the entry row, and the class is reapplied after every switch | changed | X-4: `eml_steps::limit::hit` decides, `Hit::Raise` has no payload, `eml_nrt`'s safepoint calls it and the class is set from the item's kind at `enter`; `limit::tests::the_three_rows_of_the_spec_table` (SC-2); `jit-tasks` JT-4 (`limits::a_task_over_real_raises`, `limits::fatal::a_job_over_real_stops`) | vm-retire |
docs/plans/2026-11-17-runtime/02-ledger.md: | 92 | `par` の fork と join | An error at the join or at the safepoint after it, and one entering an unstarted right child, carries the `par` instruction's function and position | kept | `jit-tasks` JT-8 (native `par` errors; the restated `par::` tests) | vm-retire |
docs/plans/2026-11-17-runtime/02-ledger.md: | 93 | `par` の fork と join | A right child's depth counts from the parent's depth at the fork (`depth_offset`), and every child runs with the class `Stops` | changed | SG-1 (every `depth_offset` is `0`) and X-4 (the class is set from the item's kind); `jit-tasks` JT-4 (the class set at `enter` and the `par` entries; `limits::fatal::a_job_over_real_stops`) | vm-retire |
docs/plans/2026-11-17-runtime/02-ledger.md: | 97 | `par` の fork と join (`compute` の仕事) | `take_job` and `drop_job` take the end under the registry lock (another task's job, or one not ended, is internal), then `transfer_back(end, id)`, `retire_worker(id)` and `reclaim_if_due` | kept | H-1's table; `jit-tasks` JT-14 (`AsyncTakeJob`; `tasks::compute_`) | vm-retire |
docs/plans/2026-11-17-runtime/02-ledger.md: | 101 | `Async` のタスク (終わり) | The entry `Task`'s `Finish` without an exit releases the `evv` under the task's ID, hands the end to the core's `finish` and queues the returned work; native code calls the same core entries, a `Cancelled` resume included | kept | `jit-tasks` JT-3 (`enter` hands the end to `cells::finish`; `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled`) and JT-7 (the `finish_*` rows) | vm-retire |
docs/plans/2026-11-17-runtime/02-ledger.md: | 105 | `Async` のタスク (取り消しの届け方) | A job wait is not unparked by a cancellation; the cancellation arrives after the job ends (`woke_from_job`) | kept | `pool::a_cancelled_take_drops_the_value` (SC-14); `jit-tasks` JT-16 (T16's rules; `run/async/blocking_fixture_cancelled.em` natively) | vm-retire |
docs/plans/2026-11-17-runtime/02-ledger.md: | 111 | `Async` のタスク (セルと登録表) | The `Std.Atomic.Counter` table is outside the registry, owned by the `Machine` and handed to the run; a `Counter` is the immediate index of its slot; the table is buckets of `AtomicI64` (bucket b has `64 << b` slots) made once and never moved; a full table is the run's error | changed | 00 §D D-15 (a), (b), (e): one process-wide `static` table in `eml_sched/src/counters.rs`, a `Counter` word is the slot's address, checked code goes through `find`; `counters::tests::{push_hands_out_distinct_slots, find_accepts_only_handed_out_words, add_wraps_around, a_slot_keeps_its_value_while_buckets_grow, concurrent_pushes_and_adds_agree, the_static_table_hands_out_counters}` (SC-15); the rows are `jit-tasks` JT-6's (`tasks::a_counter_word_outside_the_table_is_an_internal_error`) | vm-retire |
```

## NAMES
```
M	crates/eml_native/tests/placement.rs
M	crates/eml_native/tests/rc.rs
M	docs/future/roadmap.md
M	docs/plans/2026-11-17-jit-repl.md
M	docs/plans/2026-11-17-jit-tasks.md
M	docs/plans/2026-11-17-runtime/00-decisions.md
M	docs/plans/2026-11-17-runtime/02-ledger.md
M	docs/plans/2026-11-17-vm-retire.md
M	docs/plans/2026-11-22-native-prof.md
```
stash list: empty. status --short: the six staged docs/plans files only. cmp: silent.
