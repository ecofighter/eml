# JT-1 of stage jit-tasks: `Start jit-tasks`

You implement one unit, JT-1, of the stage jit-tasks. It is mostly reading and tabulating: it commits the stage's plan, answers the plan's open items from the tree, and adds two pins. You stage your work and do NOT commit.

## Parts

JT-1 is one unit and one commit, done by three implementers in sequence on the one staged tree. Your prompt names your part; do only that part, and leave the tree staged (`git add -A`) and green for the next one.

- **Part 1**: Work step 1 (the branch), step 2 ((h) and (i)), step 5 (the two pins). Completion commands 1 to 3 and 7 to 9 for what you touched.
- **Part 2**: step 3 (a) and (b). No tracked file changes (the throwaway harness is removed before you finish; `git status --short` shows only part 1's staged files).
- **Part 3**: step 3 (c) to (g), step 4 (the plan with its section 13 built from all working files of parts 1 and 2, D-23, the ledger, section 12's edits), step 6 (the baseline), step 7 (the roadmap). The whole Completion list.

Parts 2 and 3: the branch `plan/jit-tasks` exists and has staged changes from the earlier parts; "`git status --short` empty" below does not apply to you; do not unstage or rewrite the earlier parts' work, and read their working files under `.git/nc-keep/jt/` first.

## Where and how

- Repository `/home/arakaki/Projects/eml` (Linux, WSL2, x86_64). Work in the main working tree. No worktrees.
- Branch: create `plan/jit-tasks` from `main` = f1f843d2 (`git switch -c plan/jit-tasks`; check `git rev-parse --short HEAD` prints `f1f843d2` first). f1f843d2 is the plan's `<base>`.
- Before starting: `git status --short` empty, `git stash list` empty, and `ps aux | grep -E '[c]argo|[n]extest|[r]ustc'` prints nothing. One cargo / nextest / Miri / sanitizer / Verus process on the machine at a time, never two test binaries at once; kill a stuck test binary before anything else.
- This machine has no direnv. Every cargo or nix-shell command goes through a wrapper (they `cd` to the repository themselves):
  - `bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh <command...>`: the default devShell (cargo, nextest, clippy, insta, Verus, awk).
  - `bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev-miri.sh <command...>`: the `.#miri` shell (Miri, the sanitizers).
  - `bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev-cross.sh <command...>`: the `.#cross` shell (not needed in JT-1).
  - Where a document writes `cargo ...`, run `bash .../dev.sh cargo ...`; where it writes `nix develop .#miri -c X`, run `bash .../dev-miri.sh X`. For a pipeline or an environment variable inside the shell use `bash .../dev.sh bash -c '...'`.
- Outside the wrapper there is no `awk`; use `perl`, `sed`, `grep`, or run the script inside `dev.sh`. In Bash use `command ls` (bare `ls` can hang), `git --no-pager diff --no-ext-diff`, GNU `sed -i`.
- MEMORY RULE: run any eml program (`eml run`, `cargo run -p eml_cli -- run`, a probe) under `timeout 20`, one at a time, with small inputs. Do not use `ulimit -v`: a run reserves 1 GiB of address space per worker stack. A Bash call that exceeds its timeout is moved to the background, not killed: stop every such task (or wait for it) before you finish.
- The `bench/*.sh` scripts run only on macOS at this commit and exit at once here. The next unit, JT-1b, ports them; JT-1 does not run or edit them.

## Read first

1. `CLAUDE.md` (the rules; note the Testing section).
2. The plan: `/home/arakaki/Projects/eml/.git/nc-keep/jt-plan/jit-tasks-plan.md`. Read all of: the header, sections 1 to 6, JT-1 in 7.2 (and skim JT-2 to JT-22 there: your tables feed them), 7.3, 7.4, 7.5, 9.6, 9.7, 10.1, 11, 12. The section "This machine" at its head overrides what later sections say about commands and records. Unit JT-1b (after yours) is in 7.2; H-9 is in its amended form (the user's decision on the seed budget).
3. `/home/arakaki/Projects/eml/.git/nc-keep/direction.md` (DIR-n, RA-n; the plan's JG-n carry them).
4. `/home/arakaki/Projects/eml/.git/nc-keep/sc/cp-a.md` and `cp-b.md` (the frozen `eml_sched` API; input of deliverable (c)).
5. `docs/plans/2026-11-17-runtime/00-decisions.md` (§D, D-21 to D-22 for the form of an entry; K1 and K2 are in D-21) and `02-ledger.md`.
6. `docs/implementation/testing.md` 「テストの変更の運用」 and 「よく使うコマンド」 (the commands the plan calls "CLAUDE.md's" are there now).

Not on this machine: `.git/nc-keep/sc/proto/` and the other `sc/` records the plan's section 3 cites. You do not need them.

## Work (the plan's JT-1, items 1 to 6)

Do them in this order. Write every table to its working file under `.git/nc-keep/jt/` as soon as it is finished, so that the work can be resumed by another agent if you run out of room: say so in your report rather than hurrying a table. The working files are not the record: `.git/nc-keep/` is unversioned, so every table a later unit reads is also committed as an appendix of the plan file (step 4).

1. Branch as above. `.git/nc-keep/jt/` exists already.

2. Read-only deliverables that gate JT-2, first:
   - **(h)** `jt/h-root-split.md`: the `crates/eml_vm/src` files the K1-b change touches, by name (where the VM's run enters the entry function and how it would call the start function `Program.root` names and pass its result to the entry); a yes or no, with the code read, to "the VM's run entry alone changes; `root_result` and both VM root arms stay as they are"; the kind-2 list of 7.4.2 row 1 (every test or snapshot that prints the Core IR or LIR of a program whose `main` has `Async`, and any VM dump that prints the entry). If the answer is no, write the question for the Architect to `jt/JT-1-question-root.md`, go on with the rest, and say so at the top of your report.
   - **(i)** `jt/i-rows.md`: the table "each of the 101 task rows -> unit" from `crates/eml_rows/src/rows.rs` and the row lists in the plan's JT-6 to JT-16 (`AsyncParkDrain`, `AsyncClaimScope`, `AsyncCancelMembers` included; every row has exactly one unit; a row the plan's lists do not place is marked and proposed). In the same table, the exact names of the rows behind std's `reserve_send`, `reserve_recv` and `op_ready` (the plan's H-9 calls them `ChanReserveSend`, `ChanReserveRecv`, `AsyncOpReady`), with the `std/` lines where std turns answer 3 or answer 2 into a yield, and what `yields` each retry passes. And: every `cli::`, UI or `signal` / `io` VM test whose expected value depends on the VM collecting at a safepoint inside a running task (vm.md 「タスクとスケジュール」): listed VM-only with that reason, or "none found" with what you searched.

3. The other deliverables, each a file under `/home/arakaki/Projects/eml/.git/nc-keep/jt/`:
   - **(a)** `a-classification.md`: all 322 VM tests (301 in the 13 files of `crates/eml_vm/tests` listed in the plan's 7.4.4, 21 in `crates/eml_rows/tests/gui.rs`), one row each: file, test name, class (restated: unit, native file and module path, `fatal::` or not, one worker or N > 1 | later stage `jit-repl` | not restated: reason), real-time in the original or not. Rule by construct as the plan's JT-1 (a) states. Check the count per file against the plan's table and against `cargo nextest list -p eml_vm` / `-p eml_rows`; a count that differs is reported, not adjusted. Propose the final native file names (they must not collide with the existing `crates/eml_native/tests/*.rs`).
   - **(b)** `b-matrix.md`: for each of the 183 UI files native code refuses today (the two native count snapshots under `crates/eml_cli/tests/snapshots/` and the harness in `crates/eml_cli/tests/ui.rs` say which), the task-row groups, `par` and blocking C its compiled program reaches. Get it from the compiled programs, not from reading the sources: a throwaway test or script kept under `.git/nc-keep/jt/` (if it must sit inside the workspace to build, remove it before staging and show `git status --short` afterwards). From it: the UI files each of JT-6 to JT-16 turns on; the smallest row set that turns a first UI file on (JT-7's set); whether the entry wrapper or a std wrapper reaches a later group's row; a confirmation or a proposed reordering of JT-9 to JT-15 (`par` stays JT-8). You propose; the Steward decides the order.
   - **(c)** `c-frozen-items.md`: the 5.6 table in full: every frozen item of `eml_sched` in `sc/cp-a.md` and `cp-b.md` -> its consuming unit -> the test; an item with no consumer in this stage is marked with the stage that has it (`jit-repl`, `native-prof`) per the rules quoted in 5.6. No empty cell.
   - **(d)** `d-ledger.md`: the DIR-14 ledger row for the restated tests (deleted at VR-2), and every row of `02-ledger.md` whose test is "at jit-tasks" with the unit that discharges it.
   - **(e)** `e-edges.md`: the edges and dev-edges the stage adds (`eml_nrt -> eml_steps`, `eml_nrt -> eml_cabi`, `libc`, `windows-sys`; `eml_native`'s dev-dependencies for the restatements: `eml_io`'s test driver, `eml_rows` with `gui`), each with the row it needs in `nix/crate-graph.sh`'s tables and whether the three strata rule of architecture.md 「crate の依存関係」 admits it.
   - **(f)** `f-lists.md`: the tests that pin one of the verifier's four window messages (with file and the message); the Core IR / LIR text tests of `Async` mains (shared with (h)); the output of `grep -rn 'E0004\|unsupported\|compile_native'` over `crates/*/tests`, `bench/`, `docs/`, grouped by the unit that will change each hit; the UI files that run pinned tasks; the 7 `-- native: skip` files, each with its stated reason and whether it names item 1 of native.md 「VMとの違い」.
   - **(g)** `g-open-items.md`: every **[JT-1]** tag of the plan and the 13 items of 10.1, each answered with the evidence (file and item name, or the command and its output), or "default kept" with why it could not be decided now. Notes for this machine:
     - Item 7 (macOS `-stack_size`): on paper only: the value and where the flag is set (the linker's documented limit, `crates/eml_cli/build.rs` or its absence, how `nix build` links), and the Windows first-thread default from the linker's documentation (for the docs). No run. That the query reports the linked size is a test of JT-18 run by CI on macOS; do not try to confirm it.
     - Item 12: also say how deep a pinned task must recurse to pass 8 MiB and what depth stays well under 64 MiB less H-1's margins (JT-18's `cli::native_runs_a_deep_pinned_task` runs on macOS too); an estimate marked `[I]` is enough.
     - Item 13 (E0004 before a `link`ed library is opened, with `--load-only` too): by reading the order in `eml_cli` and, if cheap, one run under `timeout 20`.
     - Item 3 (`yield_now` in `RunStats.parks`): by reading and one small run.
     - Item 5 (the window rule against today's passes): by reading the passes and the LIR snapshots for a row that would "read an address" inside a window; state how sure the answer is.

4. The plan and the appendix (Work item 2 of the plan):
   - Replace `docs/plans/2026-11-17-jit-tasks.md` with the content of `.git/nc-keep/jt-plan/jit-tasks-plan.md`, then amend it there: 7.4.4 (the three counts per file in place of the "Split" column, and the final native file names), 7.4.6 (the K1 rows marked [JT-1 (h)] and [JT-1 (f)]), 5.6 (the full table), 10.1 (each item answered in one line), and a new last section `## 13. Appendices (JT-1's tables)` with one subsection per deliverable, the tables copied whole from your working files: 13.1 the classification (a), 13.2 the matrix (b) with the UI files per unit, 13.3 the frozen items if 5.6 does not hold them all, 13.4 the ledger rows (d), 13.5 the edges (e), 13.6 the lists (f), 13.7 the open items' evidence (g), 13.8 the root split (h), 13.9 the 101 rows (i). A unit order or row set that (b) proposes is written in 13.2 marked `PROPOSED`; 7.2 itself is not reordered. The throwaway harness and command outputs stay in `.git/nc-keep/jt/`. Do not change a decision of section 5 or section 11, and do not add a kind-1 or kind-2 test change that 7.4 does not already cover by scope: if your tables show one, list it at the top of your report (it goes to the user) and leave 7.4 as it is.
   - At the end copy the file back: `cp docs/plans/2026-11-17-jit-tasks.md .git/nc-keep/jt-plan/jit-tasks-plan.md` and show `cmp` is silent.
   - Append D-23 to §D of `docs/plans/2026-11-17-runtime/00-decisions.md`, in the form of D-21 and D-22: one sentence per row of the plan's 5.2 (Y-1 to Y-17), the user's decisions of section 11 (Q-1 to Q-3, the seven approved items with item 7 as reworded, and the benchmarks line), the Architect's rulings by reference to the plan's 5.3, and, verbatim, the restatement of D-21 (f) that the plan's section 11 quotes ("D-21 (f) is restated ..."). English, as the file is.
   - `02-ledger.md`: the rows of (d).
   - Section 12's edits to `docs/plans/2026-11-17-jit-repl.md`, `2026-11-17-vm-retire.md`, `2026-11-22-native-prof.md`, as its table states. `2026-11-17-sched-proofs.md` is not edited.

5. The pins that hold today, added as tests (Work item 4), test-first in the sense that fits a pin: write the test, show it passes on the unchanged tree, then show the mutant that breaks it (K-5):
   - `placement::heap_stores_have_three_sites` in `crates/eml_native/tests/placement.rs`: the source scan that pins the three sites where generated code stores to the heap (01 §11.8; read `docs/spec/native.md` and the lowering to find what the three are; if the tree has another number, stop and report).
   - `rc::the_inline_store_is_dominated_by_the_local_range_compare`, in the fast and in the checked lowering (two tests, or one over both modes), in `crates/eml_native/tests/rc.rs` unless the existing CLIF pins of that fact live in another file; the plan's Completion allows two test files in all.
   - No change under `src/`. If a pin cannot be written without a hook or a `pub` item, stop and report.

6. Baseline into `/home/arakaki/Projects/eml/.git/nc-keep/jt/log.md` (Work item 5), on the tree before your test additions or after them, stated which:
   - `cargo nextest run --no-fail-fast`: the totals and the wall time on this machine (this is the stage's reference for "the full run");
   - after it, once: `cargo nextest run --profile timing -j 1 --no-fail-fast` over the whole workspace (it is long; run it in the background on purpose and wait): the totals, the wall time, and every failure with its test name and time. Do not re-run a failure to pass and change no test;
   - the two native UI count snapshots (their lines, copied);
   - the `user` time of the existing `eml_nrt` Miri line (testing.md 「よく使うコマンド」: `cargo miri test -p eml_nrt --lib -- entries:: census:: constants::`, both borrow models), through `dev-miri.sh`;
   - the bench tables are JT-1b's: nothing of `bench/` is run or recorded here.

7. `docs/future/roadmap.md`: read the `jit-tasks` item (and the items that cite it) against the plan; edit only a sentence that is now false. The default is no edit.

Docs: none other.

## Rules

- Implement only JT-1. No edit outside: the plan file, `00-decisions.md`, `02-ledger.md`, the three plans of section 12, the two test files of item 5, `docs/future/roadmap.md` (only under item 7), and files under `.git/nc-keep/jt/`. Nothing under any `src/`, nothing under `crates/eml_vm`, no snapshot.
- No test change other than the tests you add. Never add a test-only hook, back door or design contortion to make a test reachable.
- A fact you could not verify is written as not verified, with what you tried. Do not fill a table cell by inference without marking it `[I]`.
- Stop and report (staged or not, uncommitted) rather than guess; stop at once on anything the plan's 9.6 or 9.7 lists.
- Code and `docs/` never cite `docs/plans/`; the plan files may cite anything.
- Japanese: code comments (and `docs/` outside `docs/plans/`) are Japanese; the plan files and the tables are English. On this machine Japanese is written under the `natural-japanese:natural-japanese` skill, with no PLaMo (the user's decision): before writing any Japanese sentence, invoke the skill with the Skill tool if you have it, else Read `/home/arakaki/.claude/plugins/cache/natural-japanese/natural-japanese/2.0.0/skills/natural-japanese/SKILL.md` in full and follow it. Then run the skill's lint on what you wrote: `bash /home/arakaki/Projects/eml/.git/nc-keep/jt/ja-lint.sh <file>` (for code comments, put the comment text in a scratch file under `.git/nc-keep/jt/`); report its result, and say so if the wrapper does not run. CLAUDE.md's rules win over the skill's own examples (the skill's text writes spaces around Latin words; the documents do not). Draft the sentence in English first, write it in the plain style and in the vocabulary of the file you edit, keep identifiers and section names as they are, put no space between Japanese and Latin characters or inline code, and remove such spaces from any paragraph you edit. Comments say why, not what, and cite `docs/` sections. In JT-1 this applies to the comments of the tests of item 5 and to roadmap.md if item 7 edits it.

## Completion

Run, through the wrapper, and report the actual output of each:

1. `cargo build`.
2. `cargo nextest run -p eml_native` (the crate the tests are added to), and the full `cargo nextest run --no-fail-fast` of item 6.
3. `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`.
4. `bash nix/crate-graph.sh --check`.
5. `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`.
6. `git status --porcelain | grep '\.snap'`: nothing.
7. `cargo nextest run --profile timing -j 1 -p eml_native --test integration -E 'test(placement::heap_stores_have_three_sites) | test(rc::the_inline_store_is_dominated_by_the_local_range_compare)'` (widen the filter to the names you added).
8. `cargo nextest list -p eml_native` shows the new names.
9. `bash /home/arakaki/Projects/eml/.git/nc-keep/sc/ja-space.sh` on the staged diff: no line (it is a heuristic; explain any line it prints that is not a fault).
10. `git --no-pager diff --no-ext-diff --stat f1f843d2 -- crates/eml_vm crates/eml_sched/src`: nothing.

Then `git add -A` and show `git --no-pager diff --no-ext-diff --cached --name-status`. It must list exactly: `M docs/plans/2026-11-17-jit-tasks.md`, `M docs/plans/2026-11-17-runtime/00-decisions.md`, `M docs/plans/2026-11-17-runtime/02-ledger.md`, `M` the three plans of section 12, `M` the two test files of item 5, and `M docs/future/roadmap.md` only if item 7 changed it. DO NOT COMMIT: a gate runner re-runs the gates, a fresh reviewer and then the Steward review the staged diff and the tables, and the Steward commits as `Start jit-tasks`.

## Report

- At the top: anything that must go to the Architect (the root-split answer if "no"; the window rule if today's passes break it; a reordering of JT-9 to JT-15) or to the user (a kind-1 or kind-2 test change 7.4 does not cover).
- The pins: the passing run and, per pin, the mutants tried and whether each is killed.
- Every command with its result (totals, times); the full run's wall time.
- Per deliverable (a) to (i): the file, the counts, what is `[I]` or not verified.
- The 13 items of 10.1, one line each.
- That Japanese was written under the natural-japanese skill (which way you loaded it), the lint's result, and the sentences written.
- The files changed; deviations from this brief; open questions.
- Confirm no background task is left and `ps aux | grep -E '[c]argo|[n]extest|[r]ustc'` is empty.
