# JT-1 part 1 report (branch, (h), (i), the two pins)

Tree state: branch `plan/jit-tasks` from f1f843d2 in the main working tree; staged, NOT committed. `git --no-pager diff --no-ext-diff --cached --name-status`:

```
M	crates/eml_native/tests/placement.rs
M	crates/eml_native/tests/rc.rs
```

## For the Architect (before JT-2)

- **(h) is "yes" for the code, but vm.md goes false.** The VM's K1-b change fits in `crates/eml_vm/src/lib.rs` alone (`Loaded` gains the start function's index, looked up by name in `CodeBase.index.functions`; `run_entry` starts the `Task` on the start function with `keep_result`; `entry_body` calls `vm::run` a second time on the entry with the handle in slot 0). Both root arms and `root_result` stay. But vm.md lines 68, 716, 800, 870 (last sentence) and 871 (and borderline 817) describe the entry function as the caller of `root_start` / `Std.Async.root`, which the split makes false, and JG-1 forbids editing vm.md; the `AsyncRootStart` arm's code comment in `vm.rs` goes stale too. This is a 9.6 item ("vm.md must change"). Written to `.git/nc-keep/jt/JT-1-question-root.md`.
- **H-11 / Y-15 wording**: "`root_result` waits by token as today" is inexact. On the VM the token wait is in the `root_start` arm (`WaitingCell(root)`); `root_result`'s `cells::take(.., Take::Run, ..)` does not wait. After the split the VM's `finish` runs at both `Finish`es of an `Async` run ([I] harmless: at the first one every task is finished, so `left_at_end` is false). Same file.

## For the user

Nothing new of kind 1 or kind 2 outside 7.4 from part 1. One test is VM-only by 7.4.2 row 16's rule: `signal::a_busy_worker_collects_a_signal_and_a_second_one_stops_it` (`crates/eml_vm/tests/signal.rs`); 7.4.2 row 16 already covers it by scope (it goes into 7.4.4's not-restated column).

## The pins (step 5)

Both added test-first in the sense of a pin: written, passing on the unchanged tree, then each mutant applied to `src/`, the pin run, `src/` restored with `git checkout -- <file>`. Script: `.git/nc-keep/jt/work/mutants.sh`, output `.git/nc-keep/jt/work/mutants.log`. After all mutants `git --no-pager diff --no-ext-diff --stat -- 'crates/*/src'` printed nothing. No `src/` change, no hook, nothing `pub`.

- `placement::heap_stores_have_three_sites` (`crates/eml_native/tests/placement.rs`). The tree has the three sites of docs/spec/native.md 「検査モード」's table: the inline count store (`mem::store_rc`, called once, `lower/rc.rs` `counted`), the field stores of a fresh `con` / closure (`alloc_con`), and the field stores of a reused `con` (both through `lower/data.rs`'s `store`, the one caller of `mem::store_field`). The test pins: store instructions (`ins().store(`, `ins().istore`) only in `mem.rs` (2: one in `store_field`, one in `store_rc`) and `thunk.rs` (1, into `argv`); `mem::store_rc(` once in `lower/rc.rs`, `mem::store_field(` once in `lower/data.rs` inside `fn store`; `self.store(` twice, in `lower/data.rs`, one of them in `alloc_con`. `spill`'s `stack_store` (a stack slot) is excluded on purpose; so are atomics (`memory_is_touched_only_in_mem_and_thunk` already keeps `ins().atomic_` out of every file but `mem.rs` / `thunk.rs`; JT-6's atomic lowering will change that existing test, and a counter-table store is not a heap store).
- `rc::the_inline_store_is_dominated_by_the_local_range_compare` (`crates/eml_native/tests/rc.rs`, one test over both lowerings: `clif` and `clif_checked` of `dup_tobj`, `dup_obj`, `decref_tobj`, `decref_obj` from the file's `TEXT`). It parses the CLIF and checks every `store`: its block has exactly one predecessor; that predecessor ends in `brif` whose true target is the store's block; the condition is an `icmp ult` in that predecessor of the `load.i32` count (directly or through one `iadd`) read from the same address the store writes; the stored value is an `iadd` of that count. A CLIF without a store fails ("no store"), so the checked half is not vacuous: it passed on the unchanged tree with stores found in every checked CLIF. Placed in `rc.rs` because the plan names it `rc::`; the existing snapshot `clif::inline_dup_and_decref` pins the same shape only implicitly (fast mode only).

Mutants (K-5), each killed by an assertion failure (no hang):

| Mutant | File | Killed by |
|---|---|---|
| D1 the fast branch swapped (store on the false edge of the compare) | `src/lower/rc.rs` | `rc::the_inline_store_is_dominated_by_the_local_range_compare` |
| D2 the slow block's zero test jumps into the store block (second predecessor) | `src/lower/rc.rs` | same |
| D3 the local-range compare signed (`SignedLessThan`) | `src/mem.rs` `in_span` | same |
| D4 a constant stored instead of the adjusted count | `src/lower/rc.rs` | same |
| D5 a store before the compare | `src/lower/rc.rs` | same |
| P1 a fourth field-store site (second `self.store` in `alloc_con`) | `src/lower/data.rs` | `placement::heap_stores_have_three_sites` |
| P2 a new store helper `store_meta` in `mem.rs` | `src/mem.rs` | same |
| P3 a second `mem::store_rc` call | `src/lower/rc.rs` | same |
| P4 the thunk stores outside `argv` | `src/thunk.rs` | same |
| P5 the reuse field-store site removed | `src/lower/data.rs` | same |

Not this pin's job: an off-by-one in the span constants (the differential test `rc::inline_dup_and_decref_agree_with_the_heap` covers the stuck and shared classes).

## Commands (through `.git/nc-keep/jt/dev.sh`)

1. `cargo build`: exit 0 (`Finished dev profile`). Log `.git/nc-keep/jt/work/part1-build.log`.
2. `cargo nextest run -p eml_native`: exit 0, 250 tests run: 250 passed, 1 skipped; nextest summary 0.819 s, wall 1.95 s (warm). The full workspace run is part 3's.
3. `cargo clippy --all-targets -- -D warnings`: exit 0 (one finding on my code, `manual_pattern_char_comparison` in `rc.rs`, fixed; mutants re-run after the fix, all killed again). `cargo fmt --check`: exit 0 (my two files were formatted with rustfmt).
7. `cargo nextest run --profile timing -j 1 -p eml_native --test integration -E 'test(placement::heap_stores_have_three_sites) | test(rc::the_inline_store_is_dominated_by_the_local_range_compare)'`: exit 0; `placement::heap_stores_have_three_sites` 0.007 s, `rc::the_inline_store_is_dominated_by_the_local_range_compare` 0.016 s; 2 passed, 244 skipped.
8. `cargo nextest list -p eml_native`: lists `eml_native::integration placement::heap_stores_have_three_sites` and `eml_native::integration rc::the_inline_store_is_dominated_by_the_local_range_compare`.
9. `bash .git/nc-keep/sc/ja-space.sh` on the staged diff: no line, exit 0.
- Not run by part 1 (part 3's): 4, 5, 6, 10, the full `cargo nextest run`, the baseline. Every wrapper call printed `warning: Git tree ... is dirty` (harmless).

## Deliverables

- (h) `.git/nc-keep/jt/h-root-split.md`: the answer (yes for code, no for vm.md), the run-entry path by item name, the K1-b change by item (all `lib.rs`), what it relies on [I], the vm.md sentences made false, the kind-2 list of 7.4.2 row 1: `r#async::an_async_main_is_wrapped_in_root` (`eml_core_ir/tests/async.rs`, inline snapshot), `miri::a_blocking_call_runs_on_the_test_driver` with `crates/eml_vm/tests/miri/blocking.lir` (the LIR copy is checked against the pipeline's output, so it is rewritten at JT-2; under `crates/eml_vm`, K1-a expected value: the 7.4.6 row "tests whose dumps print the entry of an `Async` main" is this file), `lowering::every_program_lowers_to_the_same_text` (no pinned text). No VM disassembly prints an `Async` main's entry. For 7.4.6: K1-b file = `crates/eml_vm/src/lib.rs`. `[I]`: that the double `finish` and the `peak_stack` are unaffected; not run.
- (i) `.git/nc-keep/jt/i-rows.md`: 101 rows, one unit each (JT-6 4, JT-7 12, JT-9 15, JT-11 8, JT-12 29, JT-13 23, JT-14 3, JT-15 7); `AsyncCancelRaw` is named by no list and is placed at JT-9, PROPOSED; JT-7's set awaits part 2's matrix. H-9's names are the exact variants `ChanReserveSend`, `ChanReserveRecv`, `AsyncOpReady` (and `AsyncSpendBudget`), with the `std/` lines: `std/Chan.em` 87-89 / 99-101 (answer 3 -> `Async.yield_now ()`, retry with `yields = true`), 91 / 103 (retry after a wake with `False`), entries `send`/`recv` pass `True`, `try_send`/`try_recv` pass `False`; `std/Async.em` 323-325 / 341-343 (answer 2 -> `reschedule ()`, no retry, returns `(Woke, op)`; `op_ready` has no `yields` argument, its second argument is the deadline). VM-only for the collect: one test (above); the rest of the search and what was searched are listed. `[I]`: the restatability of the others (not run natively).

## The 13 items of 10.1 (part 1's share)

1. The "101 rows -> unit" half: answered in `i-rows.md`; the classification and file names are part 2's.
2. Part 2.
3. Part 3.
4. Answered: `crates/eml_vm/src/lib.rs` only; the code question "yes"; vm.md "no" -> Architect (`JT-1-question-root.md`).
5. Part 3.
6. Part 3.
7. Part 3.
8. Part 3.
9. Part 3.
10. Part 3.
11. Part 3.
12. The second half answered: one test pins the VM's collect inside a task (`signal::a_busy_worker_collects_a_signal_and_a_second_one_stops_it`), VM-only. The pinned-task half is part 3's.
13. Part 3.

## Japanese

Written under the natural-japanese skill, loaded by reading `/home/arakaki/.claude/plugins/cache/natural-japanese/natural-japanese/2.0.0/skills/natural-japanese/SKILL.md` in full (no Skill tool). Plain style, the files' vocabulary (下ろし方, 所, 欄, 監査, 固定), no space between Japanese and Latin or inline code. Lint (`ja-lint.sh` on `.git/nc-keep/jt/work/part1-comments.md`, the extracted comment lines): first run 1 finding, `wago_nominalization`「確かめ」in "`guarded`の確かめを`?`でつなぐ" -> changed to「確認」; second run: 0 findings. The sentences written are the comment lines of the two test files (all of them in `part1-comments.md`); the two doc comments of the tests:
- placement: 「生成したコードがヒープの物体へ書く所は3つである。インラインの`dup`と`decref`の数のストア (`lower/rc.rs`)、割り当てた直後の`con`とクロージャの欄のストア (`alloc_con`)、reuseした`con`の欄のストア (`lower/data.rs`) である (docs/spec/native.mdの「検査モード」)。ストアの命令の数と、それを出す補助を呼ぶ所の数を両方固定するので、4つ目の所を足すとこのテストが落ちる。」
- rc: 「インラインの数のストアは、数が局所の数のときだけ書く。ストアのブロックに入る道は、ロードした数の符号なしの比較が真の枝1つだけなので、どのストアもその比較に支配される。速いモードと検査モードの両方の下ろし方で確かめる (docs/spec/native.mdの「RC」、docs/spec/object-model.mdの「局所の速い道」)。共有の数と張り付いた数は、生成したコードからは書かない。」
Citations are only `docs/spec/` (the crate's `code_cites_only_spec_and_implementation` forbids `docs/future/`, so the roadmap's review condition is not cited).

## Files, deviations, open questions

- Changed (staged): `crates/eml_native/tests/placement.rs` (helper `fn_body`, test `heap_stores_have_three_sites`), `crates/eml_native/tests/rc.rs` (CLIF parsing helpers, test `the_inline_store_is_dominated_by_the_local_range_compare`, import of `clif` / `clif_checked`). Working files: `h-root-split.md`, `i-rows.md`, `JT-1-question-root.md`, `work/mutants.sh`, `work/mutants.log`, `work/part1-*.log`, `work/part1-comments.md`.
- Deviations: none from the brief. One choice: the dominance pin is one test over both modes, in `rc.rs`.
- Open: the Architect's answer on vm.md before JT-2; `AsyncCancelRaw`'s unit (PROPOSED JT-9); part 2's matrix may move rows between JT-7 and JT-9.
- No background task left; `ps aux | grep -E '[c]argo|[n]extest|[r]ustc'` shows no cargo, nextest or rustc process.
