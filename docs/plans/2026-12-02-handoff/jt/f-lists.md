# JT-1 (f): the lists 7.4 leaves to JT-1

Read at f1f843d2 (branch `plan/jit-tasks`, JT-1 part 3). Tags: [V] read or grepped; [I] inferred.

## 1. Tests that pin one of the verifier's window messages (7.4.2 row 7, 7.4.6 row 5)

The messages that name `` `prim yield_to` `` are three, all in `crates/eml_lir/src/verify.rs` [V]: (M1) line 1989 `` {..} it runs an unwind point or `prim yield_to` before `prim yield_finish` `` (the landing check, `Landed::Crosses`); (M2) line 2020 `` {what} may yield, but an unwind point or `prim yield_to` follows it before `prim yielding()` ``; (M3) line 2058 `` the slow path after {what} runs an unwind point or `prim yield_to`, or does not return ``. All three use the one predicate `crosses` (`verify.rs` line 510: `unwind::point(stmt, ..)` or `prim yield_to`), which D-15's rule widens. docs/spec/lir.md 「verifier」 lists four messages of the yieldable-call check (lines 738 to 741); two of them (M2, M3) name `prim yield_to`, and the other two (`.. its block ends with neither ..`, `the `prim yielding()` after .. is not the last statement ..`) do not. D-15's "the four messages gain ', or a row that reads an address' after '`prim yield_to`'" therefore reads as: the messages built on `crosses`, M1 to M3 (three, not four). Recorded in 13.10 as wording, not a change of scope.

| Test | File | Message |
|---|---|---|
| `verify::yield_point_followed_by_a_faulting_row_is_refused` | `crates/eml_lir/tests/verify.rs` (line 3463) | M2 |
| `verify::yield_point_followed_by_a_call_is_refused` | same (3472) | M2 |
| `verify::yield_point_followed_by_yield_to_is_refused` | same (3481) | M2 |
| `verify::yield_point_whose_slow_path_runs_a_row_is_refused` | same (3510) | M3 |
| `verify::yield_point_is_found_for_apply_clause_and_multi_value_let` | same (3528) | M2 |
| `verify::yield_point_is_checked_at_every_level` | same (3584) | M2 |
| `verify::a_landing_enters_a_call_before_the_status_is_refused` | same (3690, through the helper `crossing_before_finish`, 3635) | M1 |
| `verify::a_landing_enters_a_row_before_yield_finish_is_refused` | same (3700, through `crossing_before_finish`) | M1 |
| `verify::a_landing_enters_a_function_that_returns_in_flight_only_when_it_is_marked_yields` | same (3673) | M2 |
| `verify::a_landing_enters_yield_to_on_the_default_path_is_refused` | same (3725) | M1 |
| `verify::a_landing_enters_a_bad_function_at_every_level` | same (3768) | M1 |

Searched: `grep -rln 'prim yield_to`' crates/*/tests docs tests` (hits: `crates/eml_lir/tests/verify.rs`, `docs/spec/lir.md`, `docs/spec/core-ir.md`, the plan) and `grep -rn 'unwind point' crates/*/tests`. Under `crates/eml_vm`: `tests/structs.rs` line 298 and `tests/miri/blocking.lir` contain `prim yield_to` statements, not messages; no VM test pins a window message. So 7.4.6's row "tests that pin one of the verifier's four window messages (`tests/structs.rs`, `tests/miri/blocking.lir` if they do)" has no file: K1 lists nothing for JT-6. Docs that quote the messages: lir.md lines 736, 738, 741 (JT-6 edits them with the rule).

## 2. Core IR / LIR texts of `Async` mains (shared with (h), 7.4.2 row 1, 7.4.6 row 2)

| Test | File | Change at JT-2 | K1 |
|---|---|---|---|
| `r#async::an_async_main_is_wrapped_in_root` | `crates/eml_core_ir/tests/async.rs` (inline snapshot) | the split pair `root$main` / `entry$main t` | no |
| `miri::a_blocking_call_runs_on_the_test_driver`, `miri::a_blocking_call_lends_a_large_array_on_the_test_driver` | `crates/eml_vm/tests/miri/blocking.lir` (checked against the pipeline by `crates/eml_vm/tests/miri.rs`, `BLOCKING_LIR`) | `entry$main` (lines 142 to 144) rewritten from the pipeline's output, with the `root` line | yes: K1-a expected value (7.4.6 row 2) |
| `lowering::every_program_lowers_to_the_same_text` | `crates/eml_core_ir/tests/lowering.rs` | none pinned (both printers print `root` alike) | no |

No VM disassembly prints an `Async` main's entry [V, (h)].

## 3. `grep -rn 'E0004\|unsupported\|compile_native'` over `crates/*/tests`, `bench/`, `docs/`, by the unit that changes each hit

Run: `grep -rn 'E0004\|unsupported\|compile_native' crates/*/tests bench/ docs/ --exclude-dir=plans` (65 lines; `docs/plans/` excluded: the plan files are this stage's own and may name anything). Raw output: `.git/nc-keep/jt/work/p3/e0004.txt`.

| Unit | Hits |
|---|---|
| JT-7 / JT-8 / JT-16 (7.4.1) | `crates/eml_native/tests/unsupported.rs:3, 8, 88` (the file: three tests deleted at JT-7, `par_is_rejected` at JT-8, the file at JT-16); `crates/eml_native/tests/main.rs:18` (`mod unsupported;`, JT-16) |
| JT-8 (program re-pointed to a blocking C call, 7.4.2 row 9), deleted JT-16 | `crates/eml_cli/tests/cli.rs:1923, 1931` (`native_rejects_with_e0004_and_exit_1`), `cli.rs:1987, 1995` (`load_only_with_native_still_rejects_with_e0004`); `crates/eml_cli/tests/api.rs:1360, 1363, 1365, 1368` (`compile_native_reports_each_rejected_form_once`) |
| JT-16 (`compile_native` deleted; harness and bench stop reading `unsupported`, 7.4.2 row 11) | `crates/eml_cli/tests/api.rs:1399, 1401` (`compile_native_keeps_an_accepted_program`, 7.4.1); `crates/eml_cli/tests/ui.rs:843, 867`; `crates/eml_native/tests/common/native.rs:473` (`run_source_stats` asserts `unsupported` is empty: the assertion goes [I: 7.4 does not name this helper; it is a kind-3 follow-up of the deletion, no expected value changes]); `bench/native.sh:79, 92`; docs: `docs/spec/native.md:421` (「断る形」 deleted), `docs/spec/lir.md:958`, `docs/spec/diagnostics.md:56, 170, 174` (E0004's native use), `docs/implementation/architecture.md:125` (the files that may match `ExternRef::C*`: `unsupported.rs` leaves), `:454` (`unsupported.rs`), `:571`, `:581`, `:582` (`compile_native`), `docs/implementation/testing.md:588`, `docs/implementation/benchmarks.md:445` (`rejected`) |
| JT-18 (`--native` accepts workers and the GUI) | `crates/eml_cli/tests/cli.rs:2072` (inside `native_refuses_workers_other_than_one_and_gui`, deleted, 7.4.1); `docs/implementation/architecture.md:571` (its "1つのworker" clause) |
| JT-21 | `docs/implementation/status.md:46`; `docs/future/native.md:22, 161` |
| JT-22 | `docs/future/roadmap.md:32` (the `jit-tasks` item, deleted at the Close) |
| none (vm.md is not edited, JG-1) | `docs/spec/vm.md:1135` ("`--native`の断り (E0004) はそのまま終了コード1で終わる"): false from JT-16; recorded in 13.10 with the root-split sentences |
| none (another meaning of the word) | `crates/eml_cli/tests/surface.rs:85` (`eml_nrt/src/arch/unsupported.rs`, the unsupported-ISA stub); `docs/implementation/architecture.md:484` (same); the syntax E0004 of `crates/eml_hir/tests/{data, item_tree, lower}.rs`, `crates/eml_syntax/tests/corpus.rs:46`, the three `check_fail` snapshots, `docs/spec/{declarations, types, grammar}.md`, `docs/spec/diagnostics.md:29`, `docs/implementation/{diagnostics, status:59-60, testing:541, architecture:230}.md`, `docs/README.md:79`, `docs/future/roadmap.md:90` |

## 4. UI files that run pinned tasks

From the compiled programs (b's harness output `work/p2/b-files.json`: the files whose program holds `AsyncStartMainRaw` or `AsyncStartOffMainRaw`) and `grep -rln 'run_on_main\|start_on_main\|start_off_main\|spawn_off_main\|Gui\.' tests/ui`, which agree [V]: 10 files.

| File | Marks | Pinned call | Deep recursion in the pinned task |
|---|---|---|---|
| `run/async/run_on_main_exit.em` | | `Async.start_on_main` | no (`spin 40` is a tail call) |
| `run/async/run_on_main_nested_start.em` | | `Async.start_on_main` | no |
| `run/async/run_on_main_returns.em` | | `Async.run_on_main` | no |
| `run-fail/async/run_on_main_panics.em` | | `Async.run_on_main` | no |
| `run/async/exec_child_signals_unblocked.em` | `windows: skip`, `clock: real` | `Async.start_on_main` | no |
| `run/gui/counter.em` | `gui: stub` | `Gui.run` (`start_main_raw`) | no [I: GUI loops are tail calls] |
| `run/gui/form.em` | `gui: stub` | same | no [I] |
| `run/gui/progress.em` | `gui: stub` | same, and `Async.spawn_off_main` | no: its only non-tail recursion, `chunk 1000`, runs in a `compute` job |
| `run/gui/twice.em` | `gui: stub` | same | no [I] |
| `run-fail/gui/wait_without_window.em` | `gui: stub` | same | no [I] |

No UI file recurses deeply in a pinned task (10.1 item 12; JT-18's `cli::native_runs_a_deep_pinned_task` needs its own program).

## 5. The 7 `-- native: skip` files

`grep -rn 'native: skip' tests/ui` [V]: 7 files, every one with the same stated reason "the depth limit is the thread's stack, not a word count".

| File | Reason | Names item 1 of native.md 「VMとの違い」 |
|---|---|---|
| `run-fail/async/limit_depth_uncaught.em` | the depth limit is the thread's stack, not a word count | yes, by content (item 1: 「深さの上限はコードを走らせるスレッドのスタック」); not by number |
| `run-fail/async/limit_depth_par_child.em` | same | same |
| `run/async/limit_depth_repeated.em` | same | same |
| `run/async/limit_depth_fails_scope.em` | same | same |
| `run/async/limit_depth_after_cancel.em` | same | same |
| `run/async/limit_depth_caught.em` | same | same |
| `run/async/limit_depth_in_shield.em` | same | same |

All seven pin `max_depth` (`-- max-depth:` files run natively only by JT-19's `ui::limit_depth_native`). S-4's "every `-- native: skip` mark names item 1" holds by content today; JT-16 re-reads them (7.2).
