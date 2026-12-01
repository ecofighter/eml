# JT-1 part 3 report: (c) to (g), the plan with section 13, D-23, the ledger, section 12, the roadmap, the baseline

Nothing remains: every step of part 3 is done. The tree is staged, not committed; `cmp docs/plans/2026-11-17-jit-tasks.md .git/nc-keep/jt-plan/jit-tasks-plan.md` is silent.

## For the Architect (all also in the plan's 13.10)

1. OPEN before JT-2: vm.md made false by the root split (lines 68, 716, 800, 870, 871; 817 borderline; the `vm.rs` `AsyncRootStart` comment). Part 3 adds vm.md line 1135 (`--native`の断り (E0004)), which turns false at JT-16. H-11's "`root_result` waits by token" is inexact. See `JT-1-question-root.md`.
2. PROPOSED P1 before JT-6: the ten park rows. UI files per unit, plan order: JT-8 24, JT-13 133, JT-14 9, JT-15 10, JT-16 7, every other unit 0. Under P1: JT-7 8, JT-8 24, JT-9 42, JT-11 14, JT-12 10, JT-13 59, JT-14 9, JT-15 10, JT-16 7. See `JT-1-question-order.md`. `AsyncCancelRaw` at JT-9 PROPOSED; order B is an option.
3. New in part 3, OPEN before JT-10 / JT-15: the restated tests need `eml_native` dev-deps the plan does not list: `eml_sched`, `eml_gui` and `libc` (cfg unix). None needs a `crate-graph.sh` row. The four `gui-native` tests of `gui.rs` need a feature `gui-native` declared by `eml_native` (9.6, a new feature), or they are not restated.
4. Wording: D-15's "four window messages" are three. The messages built on `verify.rs`'s `crosses` that name `prim yield_to` are M1 (the landing check), M2 and M3. Eleven `eml_lir` tests pin them; no `eml_vm` file does, so 7.4.6's JT-6 row is "none".

## For the user

No kind-1 or kind-2 test change outside 7.4. The baseline has no failure and no test over the 1 s rule at `-j 1`. The only tests over 2 s are the three directory tests `ui::run_native_checked` (2.604 s), `ui::run` (2.312 s) and `ui::run_native` (2.094 s), which fall under the per-file budget.

## Applied beyond the letter of the brief (for the reviewer)

- Ledger row 55 now has fate `changed`, citing D-23 (Y-14, A-2). The ledger's old design-level unit numbers are rewritten to this plan's units: rows 3, 13, 15, 18, 39, 69, 92, 93, 97, 101, 105, 111. Row 112 (DIR-14) is added.
- vm-retire's Kind 3 line said "restated at JT-6"; it now reads "`jit-tasks` JT-15" (Y-16). That sentence sits next to the section 12 edits.
- vm-retire D-VR-2 says there is no native `roots.rs` "while that table restates none", which points to 13.10.

## Deliverables

- (c) `c-frozen-items.md`: 63 rows, with every item of cp-a and cp-b "Freeze" plus A-1's two. No cell is empty. 5.6 holds the whole table, and 13.3 says so. Marked `[I]`: several consumers and test names inferred from Work lines.
- (d) `d-ledger.md`: the DIR-14 row and 13 rows mapped from old to new units. `[I]`: the test names of rows 39, 92 and 105.
- (e) `e-edges.md`: `eml_nrt -> eml_steps` (JT-4) and `eml_nrt -> eml_cabi` (JT-16), with the final EDGES row `eml_nrt: eml_cabi eml_extern eml_rows eml_rt eml_sched eml_steps`. `libc` and `windows-sys` get no row. Every edge is admitted by the strata rule. Re-export: `mem.rs` [I].
- (f) `f-lists.md`: 11 window-message tests; the `Async`-main texts; the 65 grep hits grouped by unit (raw output in `work/p3/e0004.txt`); 10 pinned-task UI files, none recursing deeply; the 7 `native: skip` files, all with the same reason, which names item 1 by content, not by number.
- (g) `g-open-items.md`: the 13 items and every [JT-1] tag.
- The plan: 7.4.4 (R/J/N counts per file and final names; the Unit column kept, differences pointed to 13.10), 7.4.6, 5.6, 10.1, and section 13 (13.1 to 13.10, the working files copied whole with their headings demoted). Builder: `work/p3/build_plan.py`.
- D-23 appended to §D. Section 12's edits: jit-repl (the received item, Y-12, A-6), vm-retire (the three clauses), native-prof (`Signs::stack`).
- Roadmap: one sentence was false ("「VMとの違い」は4つの項"). It now says five items and adds the collect item.

## The 13 items of 10.1

1. 254/20/48; 13 files; 101 rows.
2. Ten park rows; P1 PROPOSED; order confirmed, B an option.
3. Yes: `yield_now.em` gives `parks=15`.
4. `eml_vm/src/lib.rs`; vm.md question.
5. No rejected LIR. High confidence by reading, not run.
6. Default `obj`.
7. 64 MiB in `eml_cli/build.rs`; MSVC default 1 MB.
8. Default SC-4 text.
9. Default; TSan filter proposed; stress test in `eml_cli`.
10. Kept; the `exit` stats match row 3 (`exit_in_task.em`, `run_on_main_exit.em`).
11. No `crate-graph` rows; three more dev-deps; `mem.rs`.
12. 10 files, none deep; about 500,000 levels [I]; one VM-only collect test.
13. Yes, read and run.

## Commands (through the wrappers, one at a time)

1. `cargo build`: exit 0.
2. `cargo nextest run -p eml_native`: 250 passed, 1 skipped (0.855 s). Full `cargo nextest run --no-fail-fast`: exit 0, 5593 passed (1 slow), 45 skipped, nextest 15.674 s, wall 53.1 s.
3. `cargo clippy --all-targets -- -D warnings`: exit 0. `cargo fmt --check`: exit 0, no output.
4. `bash nix/crate-graph.sh --check`: exit 0.
5. surface and citations: 8 passed, 263 skipped. Re-run after the last vm-retire edit: same.
6. `git status --porcelain | grep '\.snap'`: nothing (grep exit 1).
7. Timing run of the two pins: `placement::heap_stores_have_three_sites` 0.006 s, `rc::the_inline_store_is_dominated_by_the_local_range_compare` 0.015 s; 2 passed.
8. `cargo nextest list -p eml_native`: both names are listed.
9. `ja-space.sh`: 14 lines, all dismissed as false. They are in English plan text that quotes vm.md's section names as vm.md spells them, with a space: `` `Async` のタスク `` and `` `par` の fork と join ``. They sit in ledger rows 15, 92, 93, 97, 101, 105 and 111 and in their copies in 13.4. The other hit is the old plan sentence on 見直す条件. None is Japanese that JT-1 wrote.
10. `git diff --stat f1f843d2 -- crates/eml_vm crates/eml_sched/src`: nothing.
- Baseline timing run: `cargo nextest run --profile timing -j 1 --no-fail-fast` exit 0, 5593 passed, 45 skipped, 72.894 s, wall 73.2 s, no failures.
- Miri, warm build: `user` 9.307 s (strict provenance) and 12.075 s (tree borrows), 59 passed each.
- Count snapshots: in `log.md`.
- Small runs for (g): `eml run --stats yield_now.em` and `eml run [--native] --load-only --link fixture=/nonexistent/libnope.so blocking_fixture_add.em`.

## Japanese

Written under the natural-japanese skill, loaded by reading its `SKILL.md` in full (I had no Skill tool). The only sentence I wrote is in roadmap.md line 32: 「…位置のないfaultが`<native code>`を名指しうること、走っているタスクの中の安全点で、VMは知らせを集め、ネイティブのコードは集めないことである。」, together with 「4つ」 changed to 「5つ」. The vocabulary (知らせを集める, 安全点) is vm.md's. `ja-lint.sh` reported 0 findings, and the paragraph check found nothing.

## Files

Staged:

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

Working files: `c-frozen-items.md`, `d-ledger.md`, `e-edges.md`, `f-lists.md`, `g-open-items.md`, `log.md` (Baseline), `work/p3/*`.

## Deviations and other notes

- The inline [JT-1] tags in 5.3, 5.5, 7.2, 7.3.3 and 7.4.1 stay as they were. Their answers are in 10.1 and 13.7, since the brief names only 7.4.4, 7.4.6, 5.6 and 10.1 for in-place edits.
- No background task is left. `ps aux | grep -E '[c]argo|[n]extest|[r]ustc'` shows no cargo, nextest or rustc process.
