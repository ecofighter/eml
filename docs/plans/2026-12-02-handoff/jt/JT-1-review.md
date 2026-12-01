# JT-1 review (`Start jit-tasks`, staged on `plan/jit-tasks`, base f1f843d2)

Reviewer: fresh Opus, adversarial, read-only. Staged diff: 9 files (`git diff --cached --name-status`: the two test files, roadmap.md, six plan files). Nothing under any `src/`, nothing under `crates/eml_vm`, no snapshot; `cmp` of the plan with `.git/nc-keep/jt-plan/jit-tasks-plan.md` is silent.

## Findings

### F-1 (should-fix) 13.1 restates ten tests by swapping the field they assert, which 7.5 T-3 and K2 forbid
- Where: plan 13.1, the per-test rows marked "[I] reads `claims` in place of `placed`" or "reads what the job did in place of `placed_jobs`": `pinned::par_in_a_pinned_task_is_placed_on_a_worker`, `pinned::compute_in_a_pinned_task_is_placed_on_a_worker`, `ffi::c_calls_on_two_workers`, `workers::{a_child_runs_on_another_worker, stats_at_two_workers_equal_one_worker, a_job_is_placed_on_an_idle_worker, fatal::exit_abandons_a_job_on_another_worker, a_cancelled_job_on_another_worker_counts_one_cancel, a_timer_task_and_a_child_on_other_workers_agree, the_fast_mode_runs_the_data_parallel_functions_on_four_workers}`. Also the ledger row 112 count (254) and 7.4.4's R column, which include them.
- What: the originals assert `finished.placed >= 1` (`crates/eml_vm/tests/pinned.rs:135`, `workers.rs:197, 225, 260`) or `placed_jobs == 1` (`pinned.rs:151`, `workers.rs:502, 536`). The planned restatement asserts `claims >= 1`, or which thread ran the job. Plan 7.5 T-3: "refused in review: asserting which worker ran a job; `claims > 0` on a compiled program". K2 (7.4.4, D-21 (b)): restated "with the same expectations"; "the two copies never carry different values". 13.1's note 8 lists these tests only as "[I] K2 risk". It does not say that the planned form is one the plan's own review rule refuses.
- Consequence: JT-15 and JT-17 would write ten restatements that their review must refuse. On compiled programs a native claim happens only when an idle worker takes the job in time, so the claims-based form also depends on timing.
- Fix: classify the ten as not restated, with the reason "asserts the VM's placement (`placed` / `placed_jobs`); 7.5 T-3". The other choice is to restate each one with the placement assertion dropped and every other assertion kept, but that changes the restated value, which is a K2 stop. Correct the counts (R 254 -> 244 if all ten go, N 48 -> 58, and 7.4.4 and ledger row 112 to match), or record the point in 13.10 for the Steward before JT-15.

### F-2 (should-fix) Ledger row 105 now names the wrong unit
- Where: `02-ledger.md` row 105; plan 13.4 row 105.
- What: the row's rule is "a job wait is not unparked by a cancellation; the cancellation arrives after the job ends (`woke_from_job`)". `woke_from_job` is set only for `Wait::Job` on a compute job cell (`crates/eml_sched/src/cells.rs` around 2105-2125, where `job_mut(target)` checks the `submitter`, and around 2965-2976, the job's end). vm.md line 1017 says the same. Blocking C waits through an op record and `AsyncParkIo` (H-5), not `Wait::Job`. JT-1 rewrote the old "JT-6" (the design-level plan's task-rows-and-`Done::Cell` unit, that is, compute) as "`jit-tasks` JT-16 (T16's rules; `run/async/blocking_fixture_cancelled.em` natively)", tagged [I].
- Consequence: the ledger names a discharging unit and a test that do not exercise `woke_from_job`.
- Fix: name JT-14 (`AsyncTakeJob` / the `Done::Cell` wait), with the restated `tasks::a_cancel_reaches_a_task_parked_on_a_job_only_after_the_job` and `run/async/compute_cancelled.em`. Keep JT-16 as a second discharger if the Steward reads the existing SC-14 citation (`pool::a_cancelled_take_drops_the_value`) as covering blocking jobs too.

### F-3 (should-fix) `placement::heap_stores_have_three_sites` misses a fourth site added inside `mem.rs`
- Where: `crates/eml_native/tests/placement.rs`, `heap_stores_have_three_sites`.
- What: the test counts `ins().store(` / `ins().istore` per file. It pins one store in each of `mem::store_field` and `mem::store_rc`, and counts callers only as the text `mem::store_rc(` / `mem::store_field(` (plus `self.store(` in `lower/data.rs`). Two mutants that `work/mutants.sh` does not list get through every assertion:
  (a) a new helper in `mem.rs` that calls `store_field(..)` or `store_rc(..)` by its bare name (same module), called from any lowering file as `mem::new_helper(..)`. `mem.rs` still has 2 store instructions, and `mem::store_field(` still occurs once;
  (b) `use crate::mem::store_field;` in another lowering file and a bare `store_field(..)` call there.
  `memory_is_touched_only_in_mem_and_thunk` catches neither, because `mem.rs` is allowed.
- Consequence: a fourth heap-store site, which is what S-9 / 01 §11.8 want pinned, passes the pin.
- Fix: count `store_field` and `store_rc` as whole words over all sources, `mem.rs` included. Each must occur exactly twice (the definition and the one known call), in `["lower/data.rs", "mem.rs"]` and `["lower/rc.rs", "mem.rs"]`. Show the two mutants killed.

### F-4 (nit) `rc::the_inline_store_is_dominated_by_the_local_range_compare` checks the shape of the branch, not the local range
- Where: `crates/eml_native/tests/rc.rs`, `guarded`.
- What: the test accepts any `icmp ult` of the loaded, biased count. It does not check the comparand constant: in fast CLIF this is `v20 = 0x7fff_fffd` (`crates/eml_native/tests/clif.rs`, `inline_dup_and_decref`, line 492), which comes from `mem::in_span`'s `DUP_FAST_SPAN` / `DECREF_FAST_SPAN`. It also accepts `brif c, blockS, blockS`, where both edges go to the store block (one predecessor, first target the store block). Unlisted mutants: (a) the span widened to `u32::MAX`, or the bias set to 0, which writes shared or pinned counts inline; (b) both edges into the fast block. The clif snapshot (fast only) and the rc behaviour tests probably kill (a), but this pin, whose name is the claim, does not.
- Fix: also require that the branch's other target is not the store block, and that the compare's second operand is an `iconst` equal to the expected span (from `LOCAL_MAX`, already imported in `rc.rs`, or from the two constants).

### F-5 (should-fix) A seeded restatement that H-9 itself makes differ natively is not on the K2-risk list
- Where: plan 13.1 io.rs row 19 (`io::the_budget_runs_out_at_the_same_point_in_every_schedule`, JT-13); 13.1 note 8 and 13.10 item 6 (the K2-risk list).
- What: the original asserts that `parks` is equal under `Sequential`, `Seeded(1)`, `Seeded(2)` and `Seeded(7)` (`crates/eml_vm/tests/io.rs`, around lines 917-972). Its loop calls `Async.check_cancelled`, so its `parks` depend on where `AsyncSpendBudget` answers true. H-9 says that natively `AsyncSpendBudget` answers "the cell's budget ran out, or `core.spend()`", and that "under a seed the task budget ... is refilled at the extra yields, so its positions differ from the unseeded run". The row carries only "[I] H-9: ..." and is missing from the seven-test K2-risk list. (`echo_counts_do_not_depend_on_the_seed` has no `check_cancelled` and is not affected.)
- Consequence: JT-13 meets a K2 stop that the plan already predicts.
- Fix: add it to 13.1 note 8 and 13.10 item 6, or classify it not restated with H-9 as the reason (a plan-level native difference, for the Steward to rule).

### F-6 (nit) 5.6 row 61's test cell contradicts 13.2
- Where: plan 5.6 row 61 ("`run/std/std_atomic.em` natively (JT-6 in the plan; JT-7 under P1, 13.10)").
- What: 13.2 shows that `std_atomic.em` holds `AsyncParkSignal` and turns on at JT-13 in the plan's order. That is consistent with `std/Atomic.em` line 5 `import Async` and with `start_task`'s nine park clauses plus `io_wait`'s `op_ready` (`std/Async.em` lines 49-61 and 319-326, which I read).
- Fix: "JT-13 in the plan's order; JT-7 under P1".

### F-7 (nit) The (f) grep table misses four hits
- Where: plan 13.6 section 3.
- What: running the stated grep gives 65 lines, as the plan says, but the table does not place `docs/future/native.md:169` ("段階的に進める道は扱わない形をE0004で断ることで得る", false once JT-16 lands; it belongs with JT-21's `docs/future` pruning) or `docs/spec/diagnostics.md:168, 172, 173` (the syntax E0004, "another meaning").
- Fix: add the first under JT-21 and the other three under "none (another meaning)".

### F-8 (nit) Stale pointers left by JT-1's own table edits
- 7.4.1's last row still says "7.4.4's third column" for the tests not restated. In the amended 7.4.4 the third column is "Native file (final)"; the not-restated count is column N, and the tests are listed in 13.1.
- 5.6 rows 41 and 43 are tagged "[V: 5.6 "JT-9, JT-12"]" / "[V: 5.6]". They cite the pre-JT-1 "Known rows" table that this commit replaced, so the evidence no longer exists in the file.
- `2026-11-17-vm-retire.md` D-VR-5's added sentence calls the merged list "the shared list `extern_rows!`". The same file calls the merged list `rows!` (line 14, VR-6). Section 12 uses `extern_rows!`, so this is wording; align it with the file.
- vm-retire's Kind 3 line still lists `roots.rs` among "VM file[s] whose tests were restated", although 13.1 now restates none of `roots.rs`. D-VR-2's new parenthesis notes this, so the two lines of the same file disagree.

### F-9 (nit) D-23's form
- The D-21 (f) restatement is reproduced word for word (checked against section 11), but without quotation marks, so a reader cannot tell where the verbatim text starts and ends. Section 11 quotes it.
- "the plan's section 5.2 restates 01 §11 and the design-level plan": Y-14, Y-15 and Y-16 restate 00 §B A-47, 00 §D D-10 (b) and D-21, not 01 or the design-level plan. Say "01, 00 and the design-level plan".
- Every other sentence matches 5.2 Y-1..Y-17, section 11 (Q-1..Q-3, Japanese, the chain of supervision, the JT-3c split, the seven approved items with item 7 as reworded, the benchmarks line) and the by-reference clause for 5.3. I found nothing that the plan does not say.

### F-10 (nit) 13.8 answers "the run entry alone" without putting the scope to the Architect
- Where: plan 13.8 "Answer"; `JT-1-question-root.md`.
- What: the K1-b change touches the `Loaded` struct and its fill in `Machine::load` / `extend` / `loaded`, `run_recovering` / `run_entry` and `entry_body` (`crates/eml_vm/src/lib.rs` lines 104, 400, 486, 1137). H-11 asks for "its run entry ... and nothing wider". 13.8 says yes because it is one file. The question file asks about vm.md and the H-11 wording, but not whether this set of items is "the run entry".
- Fix: add one line to the question so the Architect rules on the scope together with vm.md before JT-2.

## What I sampled, and what I found

1. (a) Counts: `grep -c '#[test]'` per file gives run 20, api 33, tasks 29, roots 8, par 19, chan 17, io 41, signal 11, pinned 34, seat 9, ffi 34, ffi_abandon 12, workers 34, and `eml_rows/tests/gui.rs` 21, which is 322. They match 7.4.4 and 13.1. The column sums of 13.1 (R 254, J 20, N 48, N>1 70, `fatal::` 32, real-time 84) add up. The 13 `with_driver` sites match the grep (api 449, 552; ffi 528; io 384, 436, 610, 660, 1001, 1065, 1071, 1794; signal 310; seat 68). I re-derived more than ten rows from the test bodies:
   - `par.rs` rows 6-10 and 19: `max_depth` is 1000 through `run_deep`, so not restated is right.
   - All of `par.rs` runs at `Limits::default()` (`workers: 1`, `eml_rt/src/control.rs:38`), so N = 1 is right.
   - pinned 7: `workers: 2, max_depth: 4096`, not restated, right.
   - signal 5 (VM-only) matches its doc comment and its `poke`.
   - io 30: `main` calls `yield_now` every round, so it is restatable.
   - tasks 26-29 call `Async.compute`, so JT-14 is right.
   - gui 2, 6, 13 and 20 run at 2 workers and gui 1 at 1, as classified.
   - api 12 and run 8 are not restated for reasons I could check.
   The one class of error I found is F-1; F-5 is a missing risk.
2. (b) The claim "every program that loads `Std.Async` holds ten park rows from five units" holds by source: `start_task`'s handler has nine park clauses (`std/Async.em` lines 49-61), and `io_wait` calls `op_ready` (lines 319-326). `io_wait` is `RuntimeEntry::IoWait`, a root of `retain_reachable` (vm.md 1105, `eml_extern` line 2412), and `Std.Atomic` and `Std.Exec` load `Async`. I sampled the matrix rows of `std_atomic`, `try_io_pipe_stderr_on_proc`, `signal_repeat`, `cancel_persists`, `await_cancelled`, `chan_send_recv`, `compute_value`, `exit_in_task`, `net_echo`, `run_on_main_returns`, `stream_read_file`, `timeout`, `gui/counter`, `http/post`, `par/both` and `blocking_fixture_add` against the sources and the unit map: all are consistent. The unit totals add up to 183 under both orders. The consequence (JT-6's `std_atomic.em` test and S-13 at JT-6 cannot hold; nothing turns on before JT-13) is correctly escalated as PROPOSED P1 in 13.10 and `JT-1-question-order.md`. It blocks JT-6 and JT-7, not this commit.
3. (i) The 101 rows: I extracted the `task { .. }` group of `crates/eml_rows/src/rows.rs` and the 13.9 table. They are identical in order, there is no duplicate, and there are 101 rows. Per unit: JT-6 4, JT-7 12, JT-9 15, JT-11 8, JT-12 29, JT-13 23, JT-14 3, JT-15 7, which matches 13.9 and 7.2's JT-7 and JT-9 lists. `AsyncCancelRaw` is unplaced by the plan and proposed at JT-9, which is right.
4. (c) 5.6 against cp-a.md and cp-b.md, item by item: `exec.rs` (Halt, Place, Env x5, Exec, Workers incl. stack and session), `job.rs` (Root, EntryKind, Entry, Done, Job, Item, Marked::into_word), `run.rs` (Stopped, Cause; Signs, Phase, NO_CELL, JOB_TAG), `sequence.rs` (Start, driver, Retiree, all eight Counts fields, Outcome, run), the eight CP-A and eleven CP-B core methods, `fork.rs` x5, `policy.rs` (pick, budget, at, Point, ShellPoint, InOrder, Seeded, Standard), `pool.rs`, `script.rs` (Enter, Script, Scripts::new, lending), `counters.rs`, and `eml_steps` limit and kernels. Nothing is missing and no cell is empty. Defects: F-6 and F-8 (the dangling tags).
5. (h) Confirmed in `crates/eml_vm/src/lib.rs` (`Loaded` 104, `run_recovering` 400, `run_entry` 486 with `Task::new`, `entry_body` 1137, `execute` 81 through `AnyMachine::run`). vm.md lines 68 and 871 do become false (read). This is escalated as OPEN item 1. See F-10.
6. (f) Window messages: verify.rs 1989, 2020 and 2058 are the three messages that name `prim yield_to`, as stated. The E0004 grep gives 65 lines (F-7). `native: skip`: 7 files, all with the stated reason. Pinned UI files: the grep gives the same 10 files.
7. The pins: see F-3 and F-4. Both are source scans or CLIF pins in the style of their neighbours. They add no hook, no `pub` item and no `src/` change. The Japanese comments cite existing `docs/` sections (native.md 「検査モード」 at line 386 and 「RC」 at 322, object-model.md 「局所の速い道」 at 308), cite no `docs/plans/`, and have no space between Japanese and Latin or code. The `heap_stores` doc comment says what the test pins more than why three sites matter (01 §11.8's concurrency reason). Minor; not raised as a finding.
8. Sections 1-12 against the pre-JT-1 amended plan: I copied `apply.py` to the scratchpad with its output redirected, rebuilt the text and diffed it against the staged plan. Only 5.6, 7.4.4, 7.4.6 and 10.1 differ, plus the appended section 13. No decision of section 5 or 11 changed, and 7.2, 5.3, 7.4.1 and 7.4.2 are untouched.
9. The changes beyond the letter of the brief:
   - Ledger row 55 `kept` -> `changed`: correct, follows from D-23 Y-14.
   - Old unit numbers rewritten: necessary, because the design-level units are gone. Correct except row 105 (F-2).
   - The DIR-14 row 112: required by (d).
   - vm-retire "restated at JT-6" -> "`jit-tasks` JT-15": correct by Y-16.
   - roadmap "4つの項" -> 5, with the fifth item: correct by Y-14, and the sentence was false.
   All of these are within JT-1's scope; keep them.
10. Section 12's edits to jit-repl, vm-retire and native-prof do what the table says (the nits are in F-8).
11. Kind-1 or kind-2 changes outside 7.4: none added by the diff. F-1 would become a K2 violation at JT-15 and JT-17 if executed as tabled. The `gui-native` feature for four gui tests is correctly escalated (13.10 item 8).

## Not checked

- I did not run the suite or the pins (the gate record `JT-1-gates.md` is green), so the mutants of F-3 and F-4 are not executed. They are reasoned from the test code and from the CLIF in `clif.rs`'s snapshot.
- 13.2's per-file rows came from the throwaway harness's compiled programs. I checked them against sources and std only, not by recompiling.
- The `ffi.rs`, `ffi_abandon.rs`, `workers.rs` (beyond the `placed` readers) and `chan.rs` rows of 13.1 one by one; the real-time column beyond the sums and the io.rs rows.
- 13.5 (e) beyond the dev-dependency list of `eml_native` and `eml_sched`'s `libc`; 13.7 items 7 and 12 (on paper; ld64 facts unverified).
- The baseline in `log.md`.

## Verdict

Acceptable to commit after the should-fix items, or with them recorded:
- F-1: reclassify the ten `placed` readers, or record them in 13.10 before JT-15.
- F-2: ledger row 105.
- F-3: strengthen the placement pin and show the two mutants killed.
- F-5: add the io K2 risk.

Nothing is blocking. The open items that matter most (vm.md false after JT-2; P1 before JT-6) are correctly escalated and do not block this commit.

---

## The Steward's verdicts (2026-12-02)

| Finding | Verdict | Action |
|---|---|---|
| F-1 ten restatements against T-3 / K2 | accept, as a recorded conflict | 13.1 marks the ten rows; 13.10 gains an OPEN item: the Steward decides at CP-0's re-read (before JT-15 and JT-17) between "not restated" and a restatement on schedule-free facts only; the counts of 7.4.4 are not changed now |
| F-2 ledger row 105's unit | accept | JT-14 with its test, in `02-ledger.md` and 13.4 |
| F-3 the heap-store pin lets a fourth site through | accept | word-count `store_field` and `store_rc` over all sources of `eml_native/src`, `mem.rs` included; the two mutants shown killed |
| F-4 the dominance pin (range constant; a `brif` with both edges to the store) | accept | both checked, both mutants shown killed |
| F-5 a predictable K2 stop | accept | added to 13.10's K2-risk list |
| F-6 5.6 row 61 | accept | points to 13.10 |
| F-7 E0004 grep table | accept | the two entries added |
| F-8 stale pointers | accept | fixed; vm-retire says `rows!`; `roots.rs` noted as restating nothing |
| F-9 D-23's quotation and opening | accept | quotation marks; the opening names 00's items too |
| F-10 "the run entry alone" | accept | 13.8 names the items of `lib.rs`; the question to the Architect asks whether that counts |

---

## Review of the fixes

Reviewer: fresh Opus, read-only; no cargo run (the fixer's mutant logs were not re-executed). Scope check: the pre-fix staged plan is still in the object store as an unreachable blob (`29cff495`). Its diff against the staged plan touches only 5.6 rows 41, 43, 61; 7.4.1's last row; 13.1's closing sentence and its ten rows; 13.4 row 105; 13.6's JT-21 and "another meaning" rows; 13.8 "Answer"; 13.10 item 6; and the new item 12. Nothing else changed. `cmp` with `.git/nc-keep/jt-plan/jit-tasks-plan.md` is silent. The vm-retire and D-23 diffs are as the verdict table says.

### R-1 (should-fix, small) `heap_stores_have_three_sites` still lets a fourth site through as an atomic store or a builder memory helper
- Where: `crates/eml_native/tests/placement.rs`, `heap_stores_have_three_sites`: `let stores = ["ins().store(", "ins().istore"];`.
- What: the F-3 fix does kill both named mutants. The word count of `store_rc` / `store_field` over all sources catches bare calls, `self::` calls, `crate::mem::` calls and `use` imports. But the store-instruction census leaves out the write forms that `memory_is_touched_only_in_mem_and_thunk` itself lists, `"ins().atomic_"` (atomic_store / atomic_rmw / atomic_cas). That test exempts `mem.rs`, so a new `mem.rs` helper that writes a header or field with `b.ins().atomic_store(..)` or `atomic_rmw(..)`, called from a lowering file as `mem::new_helper(..)`, passes both tests. That mutant fits this stage, which adds atomics (S-13, D-15) and concurrency (S-9's reason for the pin). Neither test lists FunctionBuilder's `emit_small_memset` / `emit_small_memory_copy` / `call_memset` / `call_memcpy`, so those pass from any file.
- Fix: add `"ins().atomic_"` to `stores`, and expect it to occur 0 times (or pin wherever S-13's atomic rows legitimately put it). Add `"emit_small_mem"` and `"call_mem"` to the census, or to `memory_is_touched_only_in_mem_and_thunk`'s list. Aside, outside the fixes and unverified against the plan's own text: plan line 63 (S-13) expects `atomic_rmw|atomic_load|atomic_store` only in `lower/rows.rs`, but `memory_is_touched_only_in_mem_and_thunk` forbids `ins().atomic_` outside `mem.rs` / `thunk.rs`. One of the two must give way at JT-6.

### R-2 (nit) The dominance pin ignores store and load offsets and the written delta, and is shape-fitted in places
- Where: `crates/eml_native/tests/rc.rs`, `guarded` / `operands`.
- What: the F-4 fix kills D6 (span), D7 (bias) and D8 (`brif c, S, S`), and a swapped `icmp` fails too. But `operands` strips `+N`, so `operands(load) == [address]` compares only base values. Two mutants still pass: a store of the count to a different offset of the same object (for example a field), and a write of `count + 2`, because `written` is checked only as `iadd` whose first operand is `count`. Over-fit: the pin needs the store directly in the `brif`'s then-block, the load in the `brif`'s block, `iadd` plus `iconst` for the bias, and `icmp ult` against an `iconst`. So an `isub` / `icmp_imm` spelling, or a checked-mode audit call that splits the block between the load and the compare, fails although dominance still holds. All of these match today's `mem::in_span` / `lower/rc.rs` and the doc's "one unsigned compare", so this is acceptable for a pin.
- Fix (optional): keep the `+N` offset in the store/load address comparison, and check that the written value's second operand is the `iconst` ±1.

### R-3 (nit) 13.1 and 13.10 now disagree on the K2-risk list
- Where: plan 13.1 note 8 (line 943), 13.1 io row 19 (line 1300), 13.10 item 6 (line 2220).
- What: 13.10 item 6 adds `io::the_budget_runs_out_at_the_same_point_in_every_schedule` after the "Seven" list. 13.1 note 8 does not list it, and row 19 carries only "[I] H-9: ..." with no K2-risk mark. Both lists still name "every `placed` reader re-pointed to `claims` [I]" as a K2 *risk*, although item 12 now records that form as one that 7.5 T-3 refuses. Item 12 says "before JT-15 and JT-17", but all ten rows are JT-17. That is harmless and follows the verdict text.
- Fix: add the io test to note 8 (or point note 8 at 13.10 item 6). In both lists, replace the `placed`-reader clause with "see 13.10 item 12".

### Checked and fine
- F-2: `woke_from_job` is set only in `park_job` (`cells.rs` 2116, `Wait::Job` at 2125) and `finish_job` (2976). `new_job`'s only non-test caller is `fork.rs:141` `fork_cell`. The test (`crates/eml_vm/tests/tasks.rs:633`, 13.1 tasks row 27 = JT-14) and `tests/ui/run/async/compute_cancelled.em` (13.2 row 28, JT-14 / JT-14) exist. Ledger row 105 and 13.4 row 105 agree.
- F-1 (ten rows and item 12), F-5, F-6, F-7 (`native.md:169` and `diagnostics.md:168, 172, 173` read), F-8 (7.4.1 and line 947; rows 41 and 43 now `[I: ...]`, and no 7.2 Work names `host` or `now_floor`; vm-retire `rows!` and `roots.rs`, consistent with D-VR-2), F-9 (the quoted span equals section 11's quote; the opening names §B A-47, §D D-10 (b) and §D D-21), F-10 (13.8 names the `lib.rs` items and is marked OPEN; the question file has the Steward's line): done as the table states.
- Japanese comments in both tests: they say why (the F-3 comment explains the word count), cite `docs/spec/native.md` 「検査モード」 / 「RC」 and `docs/spec/object-model.md` 「局所の速い道」, cite no `docs/plans/`, and leave no space between Japanese and Latin or code.

### Verdict
Fixes accepted. R-1 should be closed (one list entry) before the commit or recorded for JT-6. R-2 and R-3 are nits.

## Review of the second fix round

Reviewer: fresh Opus, read-only; no cargo run (the fixer's mutant results were not re-executed). Checked: the staged diff of `crates/eml_native/tests/placement.rs` against `f1f843d2`, cranelift-frontend 0.137.1's source in the cargo home, a grep of `crates/eml_native/src`, and plan 13.1 note 8, row io 19, and 13.10 items 6, 12 and 13.

### Q-1 (nit) Builder memory helpers are refused outside `mem.rs` / `thunk.rs`, but neither test counts them inside those files
- Where: `placement.rs`. `memory_is_touched_only_in_mem_and_thunk` lists `"emit_small_mem"` and `"call_mem"`. `heap_stores_have_three_sites`'s census is `["ins().store(", "ins().istore", "ins().atomic_"]`.
- What: a new `mem.rs` helper that writes a heap object with `b.call_memset(..)` or `b.emit_small_memory_copy(..)`, called from a lowering file as `mem::helper(..)`, passes both tests. The first test exempts `mem.rs`, and the census leaves out the builder helpers. This is the R-1 hole moved from atomics to the builder helpers. R-1 offered "census or list", and the fixer chose the list only. A raw libcall (`ExternalName::LibCall(LibCall::Memcpy)` through `ins().call`) also escapes both tests from any file. No such use exists today: grep for `LibCall|memcpy|memset` finds only a comment in `lower/rows.rs:40`.
- Fix (optional): add `"emit_small_mem"` and `"call_mem"` to the census, with the expected values unchanged.

### Q-2 (nit) Note 8 and item 6 still say "Seven" but name six tests
- Where: plan line 943 (13.1 note 8) and line 2220 (13.10 item 6).
- What: both lists name five tests plus the io test. The old 7th entry, "every `placed` reader", is now explicitly excluded, so "Seven" was already off before this round and is still wrong. The fixer kept it on instruction ("no count changed"). Changing it to "Six" is a wording fix, not a count of tests, and no total depends on it.

### Checked and fine
- The added check is correct and non-vacuous. Every memory method of cranelift-frontend 0.137.1's `FunctionBuilder` matches one of the two substrings: `call_memcpy`, `call_memset`, `call_memmove` and `call_memcmp` match `call_mem`; `emit_small_memory_copy`, `emit_small_memset` and `emit_small_memory_compare` match `emit_small_mem` (`frontend.rs` 841 to 1117). The match is a plain substring (`word = false`) on squeezed code, so it also catches the UFCS form `FunctionBuilder::call_memcpy(&mut b, ..)`. Grep of `crates/eml_native/src` for `call_mem|emit_small_mem|atomic_` gives no hit. The nearest name is `module.free_memory()` (`jit.rs:711`), which does not match. No other crate is scanned.
- The pre-existing test: compared with `f1f843d2`, only the two list entries and the comment's tail changed. The `mem.rs`-positive assertion and the `found.is_empty()` assertion are unchanged. `heap_stores_have_three_sites` and `fn_body` are new in this unit (absent at `f1f843d2`), and the census expectation is still `[("mem.rs", 2), ("thunk.rs", 1)]`.
- Japanese comments: they say why (the builder helpers touch memory; atomics can write the heap inside `mem.rs`), cite no `docs/plans/`, and leave no space between Japanese and code. ` (` before a parenthetical follows the file's existing style.
- Plan: note 8 and item 6 now agree. Both list the io test and both refer the ten `placed` / `placed_jobs` readers to item 12. Row io 19 carries "at risk of K2 ... (note 8, 13.10 item 6)". Item 12's counts (R 254, N 48, ledger row 112's 254) are unchanged. Item 13 is accurate: S-13 line 63 expects atomics only in `lower/rows.rs`, the first test allows `ins().atomic_` only in `mem.rs` / `thunk.rs`, and the census holds zero atomics today. 7.4.2 row 4 ("`eml_native/tests/placement.rs` lists") covers the kind-2 change. One caveat: if JT-6 keeps S-13's grep, `heap_stores_have_three_sites` needs more than a list edit. Its expected tuple and its doc comment's "three sites" (citing native.md 「検査モード」) would have to admit or exclude a `lower/rows.rs` atomic write, so JT-6's brief should say which.
- `cmp docs/plans/2026-11-17-jit-tasks.md .git/nc-keep/jt-plan/jit-tasks-plan.md`: silent (rc 0).

### Verdict
Round accepted. R-1 and R-3 are closed as ruled. Q-1 and Q-2 are optional nits and can be recorded or fixed in one line each.

## The Steward's verdicts on the fix rounds (2026-12-02)

- R-1 accept (done, second round). R-2 reject: the pin is a shape pin of today's lowering and the spec's "one unsigned compare"; the offset and delta mutants are noted here, not chased. R-3 accept (done).
- Q-1 reject for now: a memset-style helper inside `mem.rs` is recorded for JT-6's brief (13.10 item 13 already makes JT-6 revisit both placement tests). Q-2 accept: "Seven" reads "Six" in 13.1 note 8 and 13.10 item 6 (the Steward's one-word edit; no count moves).
- No soundness finding in any round. Final gates: `jt/JT-1-gates-3/` (run by the Steward; all exit 0; 5593 passed, 45 skipped).
