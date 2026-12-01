# JT-1 review fixes (F-1 to F-10): report

All staged, nothing committed. `git diff --cached --name-status`: the same nine files (2 tests, roadmap.md, 6 plan files). No `src/` change.

## Per finding

- **F-3** `crates/eml_native/tests/placement.rs`, `heap_stores_have_three_sites`: new loop after the call-count assertion. It counts `store_rc` and `store_field` as whole words (`count(.., true)`, comments and strings blanked) over every source of `eml_native/src`, `mem.rs` included. Each must give `(2, [caller, "mem.rs"])`, with callers `lower/rc.rs` and `lower/data.rs`. Earlier assertions unchanged.
- **F-4** `crates/eml_native/tests/rc.rs`: new helper `constant` (reads an `iconst.i32`, hex or decimal, as `u32`). `guarded` takes `(bias, span)`. The branch must be `brif c, S, O` with `O != S`. The compare must be `icmp ult biased, K` with `K == span`. `biased` must be `iadd count, B` with `B == bias.wrapping_neg()`. The bias `iadd` is now required; before, the bare count was also accepted. The test derives the ranges from `LOCAL_MAX`: dup `(1, LOCAL_MAX-1)`, decref `(2, LOCAL_MAX-2)`.
- **F-1** plan 13.1: the ten rows (pinned 3, 4; ffi 11; workers 5, 6, 15, 16, 17, 23, 33) each end with "OPEN: 7.5 T-3 refuses this form and K2 wants the same expected values; the Steward rules (13.10 item 12)". 13.10 has a new item 12: "OPEN, the Steward, at CP-0's re-read, before JT-15 and JT-17", with the ten names and the brief's wording. It says the counts of 7.4.4 (R 254, N 48), 13.1's totals and ledger row 112 stand. No count changed.
- **F-2**: the evidence holds. `woke_from_job` is set only in `park_job` (`Wait::Job`, with the `submitter` check) and in `finish_job` (`cells.rs` 2116 and 2976). Job cells come only from `new_job`, whose one caller is `fork.rs` `fork_cell`; blocking C goes through `submit_job` and an op record. Ledger row 105 (`02-ledger.md`) and plan 13.4 row 105 now name JT-14 (`AsyncTakeJob`, the `Done::Cell` wait), the restated `tasks::a_cancel_reaches_a_task_parked_on_a_job_only_after_the_job` and `run/async/compute_cancelled.em` natively. The JT-16 / blocking text is gone (the Steward said JT-14), and SC-14's `pool::` citation is kept.
- **F-5** 13.10 item 6: one sentence added after the K2-risk list for `io::the_budget_runs_out_at_the_same_point_in_every_schedule` (JT-13). The reason is from H-9: the loop calls `check_cancelled`, `parks` is asserted equal over Sequential and Seeded 1, 2 and 7, and under a seed the budget is refilled at the extra yields. Checked against `io.rs` lines 945-966 and plan lines 225-226. 13.1 note 8 is left as it was ("Seven"), since the brief named only 13.10's list. The two lists now differ by this one test.
- **F-6** 5.6 row 61: "`std_atomic.em` natively (JT-13 in the plan's order, where it holds `AsyncParkSignal` (13.2); JT-7 under P1; 13.10 item 3)".
- **F-7** 13.6 section 3: the JT-21 row gains `docs/future/native.md:169`, with the line quoted verbatim, spaces included. The "another meaning" row's `docs/spec/diagnostics.md:29` becomes `:29, 168, 172, 173` (the syntax E0004).
- **F-8**:
  - 7.4.1's last row now reads "13.1's class column ("not restated"; counted in 7.4.4's column N)". 13.1's closing sentence quoted the old cell, so I updated that quote too.
  - 5.6 rows 41 and 43: the dangling `[V: 5.6 ...]` tags are now `[I: no unit's Work in 7.2 names it; read from the rows that host I/O / read a deadline]`.
  - vm-retire D-VR-5: "the shared list `extern_rows!`" now reads "the one list `rows!`", and "as an `extern_rows!` row is" now reads "as a `rows!` row is".
  - vm-retire Kind 3: `roots.rs` stays in the list. The file's own rule covers it: D-VR-1 (j) counts restatements by `jit-tasks` and `jit-repl`, and 7 of its 8 tests are `jit-repl`'s. It is now annotated "(its tests are `jit-repl`'s or not restated; `jit-tasks` restates none of it natively, D-VR-2)".
- **F-9** D-23 (`00-decisions.md`): the opening now says "restates 01 §11, the design-level plan and the items of 00 that Y-14 to Y-16 name (§B A-47, §D D-10 (b), §D D-21)". The D-21 (f) text, from "D-21 (f) is restated ..." to "... as do `bench/rt-gate.sh`'s.", is now in quotation marks, the same span section 11 quotes.
- **F-10** 13.8 "Answer": it now says one file, `crates/eml_vm/src/lib.rs`, and names its items: `Loaded`, `Machine::load` / `extend` / `loaded`, `run_recovering` / `run_entry` and `entry_body`. It adds "OPEN, the Architect, before JT-2, with 13.10 item 1", which asks whether this set is the "run entry" of H-11's "The VM (K1-b, and nothing wider): its run entry calls the start function ...". `JT-1-question-root.md` already had the Steward's line asking this, so I did not change it.

## Mutants

Script: `.git/nc-keep/jt/work/mutants-fix.sh`. Each mutant is applied to `src/`, the pin runs, and `git checkout` restores the file.

First run, against the earlier pins (the index versions of the two test files, swapped in and then restored from scratch copies; log `work/mutants-fix-old-pins.log`). All five new mutants PASS, so they survived the earlier pins:
- P6: a helper `store_rc_again` in `mem.rs` calls `store_rc` without `mem::`, and `lower/rc.rs` calls it.
- P7: `use crate::mem::store_field;` in `lower/rc.rs`, plus a bare `store_field(..)` call there.
- D6: the span widened to `u32::MAX`.
- D7: the bias set to 0.
- D8: `brif is_local, fast, fast`.

Second run, against the new pins (log `work/mutants-fix.log`). All 15 mutants FAIL by assertion:
- P6 and P7 fail at "store_rc / store_field is named only by its definition and its one call".
- D6, D7 and D8 fail on the bad-store list. I re-ran D8 and D6 alone and both print `dup_tobj (fast): ["block4: store notrap aligned v24, v1"]`.
- D1 to D5 and P1 to P5 still fail.

After every run, `git diff --stat -- 'crates/*/src'` printed nothing.

## Commands (through dev.sh)

- `cp` of the plan to `.git/nc-keep/jt-plan/jit-tasks-plan.md`: `cmp` was silent (exit 0).
- `cargo build`: exit 0.
- `cargo nextest run -p eml_native`: 250 passed, 1 skipped.
- `cargo clippy --all-targets -- -D warnings`: exit 0. I re-ran it after touching `rc.rs`, to make sure the `eml_native` tests were checked.
- `cargo fmt --check`: exit 0.
- `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`: 8 passed.
- `git diff --stat -- 'crates/*/src'`: empty.
- `git add -A`, then `git diff --cached --name-status`: the same nine files.
- No cargo, nextest or rustc process is left running.

## Japanese

I read the natural-japanese `SKILL.md` in full. New comment lines: one comment in `placement.rs`; in `rc.rs`, the `constant` doc, two sentences added to the `guarded` doc, and one comment in the test. `ja-lint.sh` on `work/fix-comments.md` found 0 issues; per-paragraph check: none. `sc/ja-space.sh` flags only the existing Japanese section names in ledger and 13.4 rows, which part 3 already had, and the verbatim native.md quote added under F-7.

## Second round

Verdicts applied: R-1 accepted, R-2 rejected (nothing done), R-3 accepted, plus 13.10 item 13.

- R-1, `crates/eml_native/tests/placement.rs`: `heap_stores_have_three_sites`'s census is now `["ins().store(", "ins().istore", "ins().atomic_"]` (expected values unchanged: `[("mem.rs", 2), ("thunk.rs", 1)]`; comment extended: atomics are counted because they can write the heap even inside `mem.rs`). `memory_is_touched_only_in_mem_and_thunk` gains `"emit_small_mem"` and `"call_mem"` (cranelift-frontend 0.137.1 has `call_memcpy`, `call_memset`, `call_memmove`, `call_memcmp`, `emit_small_memory_copy`, `emit_small_memset`, `emit_small_memory_compare`), so they are refused outside `mem.rs` / `thunk.rs`; comment extended. `grep -rn -E "emit_small_mem|call_mem|atomic_" crates/eml_native/src`: no hit before the change.
- Mutant 1 (a `mem.rs` helper `store_header_atomic` emitting `b.ins().atomic_store(..)`, called from `lower/data.rs` as `crate::mem::store_header_atomic`; compiled): `heap_stores_have_three_sites` FAILS ("store instructions are emitted in [("mem.rs", 3), ("thunk.rs", 1)]"); killed. (`memory_is_touched_only_in_mem_and_thunk` passes, as expected: mem.rs is exempt.)
- Mutant 2 (`b.call_memcpy(config, dest, src, size)` in a new fn in `lower/data.rs`; compiled): `memory_is_touched_only_in_mem_and_thunk` FAILS ("memory is loaded or stored in ["lower/data.rs"]"); killed.
- `src/` restored from copies; `git diff --stat -- 'crates/*/src'` empty; both pins pass on the restored tree (in the full `-p eml_native` run below, and before the mutants: 2 passed).
- Japanese: two comment edits, written under the natural-japanese skill (SKILL.md read in full); `ja-lint.sh` on `.git/nc-keep/jt/r1-comments.txt`: 検出件数 0; per-paragraph check: 1 なし, 2 なし.
- R-3, plan: 13.1 note 8 now lists `io::the_budget_runs_out_at_the_same_point_in_every_schedule` (pointing at 13.10 item 6) and says the ten `placed` / `placed_jobs` readers are not a K2 risk but the ten of 13.10's OPEN item 12 (7.5 T-3 refuses the form); 13.10 item 6 says the same of the readers; the io row 19 of 13.1 gains "at risk of K2 ... (note 8, 13.10 item 6)". No count changed (note: "Seven" stays, as instructed, although the lists now name five tests plus the io test).
- 13.10 item 13 added: OPEN (JT-6), S-13's `lower/rows.rs` grep vs `memory_is_touched_only_in_mem_and_thunk` and `heap_stores_have_three_sites` (`ins().atomic_` at zero); JT-6 changes one (kind 2, 7.4.2 row 4) and says which in its brief.
- Commands: `cp` plan to `.git/nc-keep/jt-plan/jit-tasks-plan.md`, `cmp` silent (rc 0). `cargo build`: Finished. `cargo nextest run -p eml_native`: 250 passed, 1 skipped. `cargo clippy --all-targets -- -D warnings`: Finished, no warnings. `cargo fmt --check`: rc 0. `git diff --stat -- 'crates/*/src'`: empty. `git add -A`; cached name-status: the same nine files (M placement.rs, rc.rs, roadmap.md, jit-repl.md, jit-tasks.md, 00-decisions.md, 02-ledger.md, vm-retire.md, native-prof.md). Not committed. No cargo process left.
