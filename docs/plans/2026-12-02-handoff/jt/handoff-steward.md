# Handoff from the Steward (2026-12-03): the state of jit-tasks and how to carry it on

For an orchestrator with no memory of the session. Read `jt/handoff-architect.md` first: it holds the direction, the durable rules (its section 2, rules 1 to 16), the checkpoint checklists (section 3), the risk order of the units (section 4) and the table of what replaces the old arrangement (section 5). This file adds the exact state, the mechanics of running a unit on this machine, and what the Steward knows that is in neither that file nor the plan. Paths without a root are under `/home/arakaki/Projects/eml/.git/nc-keep/`.

## 1. State

**The stage is at the clean break: JT-3c and the bench-script commit are pushed, and nothing is in progress. JT-4 is the next unit and is not started.**

- Branch `plan/jit-tasks`; local tip = `origin/plan/jit-tasks` = **d6ff5eae**. The working tree is clean, no stash, `main` untouched.
- Pushed commits, in order: 7ec4d345 `Start jit-tasks` (JT-1); 3033068c `Measure instructions with valgrind on Linux` (JT-1b; **B of every bench gate**); 11a5f318 `Check macOS code from Linux` (tooling); 6aac4481 (JT-1b review fix); 5a5cbee4 (JT-2); 403a6d05 (JT-3a); 20bef471 `Reserve a page's block list before filling it`; 6b0540e6 `Keep the pin path live in the runtime benches`; 4b463c56 `Let a HostRef flush its host`; d1e1da51 (JT-3b); **7c6840eb `Enter task and job items` (JT-3c)**; **d6ff5eae `Read a failed bench gate by attribution`** (not a unit). Unit commits: **6 of 26**.
- CI (`gh run list --branch plan/jit-tasks`), all success: 46693891755 (JT-1), 46713497677 (JT-1b), 46772803572 (JT-2), 46777687701 (JT-3a), 47002531764 (JT-3b), **47139912231 (JT-3c, every job)**, **47142640272 (d6ff5eae, every job)**.
- A defect in the record: 7c6840eb's message carries the literal line `@@BENCH@@` where its bench paragraph should be, and says "the stub left" once for "the door left" (a script of the Steward's failed and the amend ran anyway; it is pushed, and a force-push is not allowed). d6ff5eae's message carries the missing paragraph.
- JT-3c as pushed: `NativeExec` opens task and job items; a per-item `argv` in `enter`'s frame; `Entrances.start`, `.resume`, `.job` are `Option<Door>` and the machine passes `None`; **the code generator emits no stub** (Architect §18: the first version's three stubs cost about 600,000 instructions per load and failed the gate, and their shape was wrong for compiled items); `enter` refuses an item whose door is absent with an internal error; K-1 to K-4 in `run`'s `# Safety`; CI's seventh TSan step. Records: one Opus implementer and three Opus fix rounds; four Fable review passes (`jt/JT-3c-review.md`, `-review-2.md`, `-review-3.md`, `-review-4.md`; the last: ready, nits only); two Fable advisors (`jt/JT-3c-advice.md`, `-advice-2.md`); the Architect's §16, §17, §18. No finding was rejected. Open nits, for JT-7 (it rewrites the same paragraphs): I-1 (one `resume` door serves `Resume` and `ResumeIo` and is not told which; the split into `resume` and `resume_io` is JT-7's) and I-4 (the comment at the `ARGV_WORDS` assertion names a document that does not say "3語"), both in `jt/JT-3c-review-4.md`.
- Gates of JT-3c on this machine, all green (`jt/JT-3c-gates-4/`, `.out`): 5660 passed and 45 skipped; clippy, fmt, crate graph, surface and citations; timing; Miri on `eml_nrt`'s lib in both models; ASan on `eml_nrt`, `eml_native`, `eml_sched`; TSan on `eml_sched`, `eml_nrt` and the new lib line; the four cross clippy lines. After that run only comments, one native.md phrase and the plan changed; `cargo fmt --check` and the `exec::`, `citations::`, `surface::` tests were re-run, and the full `run-gates.sh` (G1 to G6) ran again on the tree of d6ff5eae (`jt/GR-gates/`).
- **Bench at JT-3c** (`jt/JT-3c-bench-2/`): `native-gate.sh 3033068c 1` exit 0, no row over; **`empty` +32,949 (+0.138 %)** against B; `list` -0.14 %, `orders` -0.22 %. Displaced rows: none on the native gate; the two `rt-gate` rows of plan 13.11 are unchanged. The failed first attempt is in `jt/JT-3c-bench/` (`empty` +642,849; the per-function diff `cg.diff.txt`).
- **What the user was told of** (Architect §18.2, §18.3): H-2's approved stub shape would have run a started task under no `Async` handler and handed a continuation the raw `Wake` tag (a cancelled task would read `Woke`). It was caught by the second Fable review before any program could reach it, and the stubs never landed. JT-7 enters tasks through the compiled `Std.Async.start_task`, `resume_task` and `resume_io`, with three compiled tests (plan JT-7 Work and Review).
- Other refs: the branch `handoff/jit-tasks` (a copy of `.git/nc-keep/`, last refreshed after JT-1b: **refresh it now**; a push of a `handoff/*` branch needs no approval). PR #41 is closed unmerged. Local branches `jt3b-local`, `rtres-local`, `pin-local`, if they still exist, are superseded and can be deleted.

## 2. Owed

Nothing is owed in the sense of the plan's 9.3 (`jt/owed.md`: "None."). What is open:

Before CP-0 passes (also listed in `handoff-architect.md` section 2, "Pending"):
- The one-code-generation-unit measurement of both gates between 3033068c and the tip, with build times (Architect §14.5); the result goes to the user with a recommendation. Not started.
- `Script` tests in `crates/eml_sched/tests` of a foreign END and of a foreign exit code with a task suspended, with their Miri and TSan lines (§11.1; §16 allowed them as a CP-0 fix commit). Not started. They add tests only; if they need a change in `crates/eml_sched/src`, that is a stop.
- Whether `eml_sched` should offer a way to build a `WorkerCore` in unit tests. Today `eml_nrt`'s test modules use `worker::tests::with_core`. The Architect leans to changing nothing.
- The ten `placed` / `placed_jobs` restatements (plan 13.10 item 12; F-1 of JT-1's review) are decided at CP-0's re-read; a drop beyond 7.4.4 is kind 1.

Carried to a named unit:
- JT-4: the limit class of a task or job item is unset. `Current.kind` (`Running::{Root, Task(CellRef), Job}`, `crates/eml_nrt/src/worker.rs`) is the fact `limits` reads at an item's open.
- JT-6: plan 13.10 item 13 (where `ins().atomic_` may appear against the two placement pins).
- JT-7: the three task doors as thunks over `Std.Async.start_task`, `resume_task`, `resume_io` with their three compiled tests (plan JT-7 Work and Review; Architect §18.2), and whether a value given to `finish_ok` must already be shared (§17.2); the native check of a rooted program's arities; the ten park rows (P1); restore lir.md's R-17 wording if the unit makes the present sentence false. Three mutants of JT-3c survive because no stand-in can observe them: `resumed(.., false)` for `ResumeIo`; `set_end` followed by Halt for an `exit` in a job; the absent-door check moved after the `cells` calls (held by reading only). JT-7 (compiled `ResumeIo`) and JT-8 or JT-14 (a compiled job that exits) must kill them with compiled programs.
- JT-22 at the latest, at the next edit of `docs/plans/2026-11-17-runtime/00-*`: D-23 gains the sentences on G-R and the shorter gate; D-15 says three window messages.
- JT-20: the two `rt.sh` rows far over their budgets (`slice-short`, `read-all-bytes`).

Noted without action (not defects): the placement source scans in `eml_nrt` can be evaded by an alias, so review holds `enter`'s side; `placement::enter_holds_no_reference_across_eml_enter` fails on any `&` in `enter` before `eml_enter`, which is why the local `argv`'s address is taken with `std::ptr::addr_of_mut!` (it expands to `&raw mut` and makes no reference); a host whose `flush` panics unwinds out of `run`, which is sound because every `Ctx` stays in `ManuallyDrop`.

## 3. Live rules, with pointers

The rules themselves are in `handoff-architect.md` section 2 (G-R is rule 4, the shorter gate rule 5, the `empty` mark rule 6, the `unsafe fn` line rule 7, the sanitizer-line rule 8). Here is where each lives and how to run it.

- **G-R**: plan 7.3.2 (the rule) and 13.11 (the list of displaced rows; add a row there in the unit's commit). Architect §14.2. Evidence for a classification is a per-function diff of two `cg_annotate` outputs kept under `jt/<unit>-bench*/`; the two existing cases are `jt/RT-reserve-bench/` and `jt/RT-pin-bench/`. The scripts take `--displaced 'row=instructions ...'`; the native gate refuses more than +1.0 % of a row.
- **The shorter native gate**: `bash jt/dev.sh bench/native-gate.sh 3033068c` on a clean committed tree (about 13 minutes). No pair count: the script measures each side once, re-measures a row over the bound in three pairs and then in 15 rounds (d6ff5eae). A row over +0.5 % is re-measured in three alternating pairs and then D-21 (f)'s 15 rounds before it is read. `bash jt/dev.sh bench/rt-gate.sh <previous commit>` (about 4 minutes, bound +0.1 %) only for a commit that touches `eml_rt` or what its benches build.
- **The `empty` mark**: the unit's record states `empty`'s difference from 3033068c. It was +37,859 at JT-3b (d1e1da51) and is +32,949 at JT-3c (7c6840eb). Past 90,000 the cause is examined before the gate is read.
- **The `unsafe fn` checklist line**: plan 7.5 (last line) and `jt/unit-brief-common.md`; put it in every review brief of a unit that adds `unsafe`. Every reviewer so far was also asked for a discharge table (each `unsafe` call, the clause that discharges it); `jt/JT-3c-advice.md` has the model.
- **Sanitizer line with a multi-worker test**: plan 7.3.3. The line added at JT-3c is CI's seventh TSan step, `-p eml_nrt --lib -- exec::tasks::`.
- **Wrappers** (no direnv on this machine; outside them there is no `awk`): `bash jt/dev.sh <cmd>` (default devShell), `jt/dev-miri.sh` (`.#miri`: Miri, sanitizers), `jt/dev-cross.sh` (`.#cross`: clippy for the Windows, Linux and macOS targets), `jt/ja-lint.sh` (the Japanese lint; informational), `sc/ja-space.sh` (K-4: no space between Japanese and Latin in changed lines).
- **Gate lines**: `jt/gates.md` holds every line as the exact string that runs here. `jt/run-gates.sh <out-dir> ["timing=<nextest args>"] [miri-vm miri-nrt asan-nrt asan-native asan-sched tsan-sched tsan-nrt tsan-nrt-lib cross]` runs G1 to G6 on the tree as it stands, then the named extras and the K checks, prints one line per gate and keeps raw outputs in `jt/<out-dir>/`. It refuses to start while cargo or rustc runs. A full run with every extra takes about 25 minutes. Read the raw files, not an agent's summary (a summary was wrong twice). Verus lines (`cargo verus verify -p eml_rt`, `-p eml_steps`, after `cargo clean -p`) are not in the script; run them through `dev.sh` when `eml_rt` or `eml_steps` changes and at checkpoints.
- **Process rules (plan 9.5)**: one cargo, nextest, Miri, sanitizer, Verus, valgrind or bench process on the machine at a time; never two agents that build; no `docs/` edit while a test run is going; `git stash list` and `git status` before each agent; `command ls`; `git --no-pager diff --no-ext-diff`; commits by `git commit -F <file>`, wrapped at 72; never push `main`, no force-push, amend only unpushed commits; the plan copy is `cmp`-equal to the committed plan at every commit; a CI dispatch (`gh workflow run CI --ref plan/jit-tasks`) waits for the previous run on the branch to end; `.em` programs under `timeout 20`.
- **The trailer**: every commit from 11a5f318 on ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` by the coordinator's instruction; the first two pushed commits carry a Fable 5.2 trailer and stay. The harness now suggests the Fable 5.2 line again; the user decides which the new mode uses.
- **Briefs**: `jt/unit-brief-common.md` is given to every implementer with its unit brief (`jt/JT-<n>-brief.md`). An implementer stages and does not commit, and writes its report to `jt/JT-<n>-report.md` and an empty `.done` beside it; wait for the marker with a backgrounded `until` loop.

## 4. The plan and its amendments

- The pushed plan (`docs/plans/2026-11-17-jit-tasks.md` at d6ff5eae) and the copy `jt-plan/jit-tasks-plan.md` are `cmp`-equal and carry S-1 to S-44 and 13.11. Neither is ahead. `jt-plan/jit-tasks-plan.r2.md` is the plan as approved, before any amendment.
- `jt/amendments.md` lists every amendment with its class and text; the scripts that applied them are `jt/work/apply*.py`.

| Amendments | From | Committed with |
|---|---|---|
| S-1 to S-24 | the start set (Critic, Architect §1 to §7, the user) | JT-1 |
| S-25 | JT-1b's docs | JT-1b |
| S-26 to S-29 | Architect §8, the user | JT-2 |
| S-30 | §9 | JT-2 |
| S-31 | JT-2's docs | JT-2 |
| S-32, S-33 | JT-3a (S-32 was applied before its ruling; ruled in §10) | JT-3a |
| S-34 to S-40 | §10 to §15: the settle table, the naming rule, the lazy stack query, the flush, G-R (7.3.2, 13.11), `HostRef::flush` | JT-3b |
| S-41 | §16: the `unsafe fn` line in 7.5; the gate scripts as their own commit; the `Script` tests at CP-0 | JT-3c |
| S-42 | §17: H-2's sentence on a per-item `argv`; kind 2 row 9d; 7.3.3's TSan row and the same-commit rule; JT-7's lines on the two doors | JT-3c |
| S-43 | a Fable advisor's text under §17.3, accepted in content by §18.2: H-2's Shape (`entrances: Entrances` by value); the emitted `start` and `resume` stubs are a correct entrance of no compiled task item; JT-7 Work and Review (the wake's box, the `Async` handler, a compiled cancelled-resume test); JT-8 Review (the `job` stub's Reprs) | JT-3c |
| S-44 | §18: no stub is emitted; `Entrances`' three task and job doors are `Option<Door>` (supersedes S-33 and the stub sentences of S-42 and S-43); 7.4.2 row 9d withdrawn; JT-7's three task doors over the compiled `Std.Async` entry functions and their three compiled tests; JT-8's job door | JT-3c |

No amendment is pending. Under the new mode, the classes change as `handoff-architect.md` section 5 says: (t) is applied and listed by the orchestrator; (d) and (u) are stops for the user.

## 5. The remaining units: what the plan does not say

`handoff-architect.md` section 2 ("Decisions already taken that later units implement") and section 4 (risks) come first. Added here:

- **Every unit.** Commit only after the previous push's CI is green when the unit touches macOS or Windows code. Read the bench gate on the committed, clean tree (the script checks out both sides), then amend the unpushed message with the numbers. A unit took one implementer and two to four review passes so far; plan for a fix round after every Fable or soundness-minded review.
- **JT-4.** `WorkerCore::set_stack` and `Signs::stack` are A-1's two admitted items in `crates/eml_sched/src` (`core.rs`, `run.rs`, `config.rs`); nothing else there may change. The separate seat's main worker has the pair "not yet measured" and opens no item until JT-15. `stack::caller()` on the process's first thread costs about 129,000 instructions (glibc reads `/proc/self/maps`): it must stay out of every path a run without a merged seat takes, or `empty` passes the mark.
- **JT-5.** No note beyond the plan.
- **JT-6.** The two `Std.Atomic` UI files run only at JT-7 (§8.2). Settle 13.10 item 13 in the unit's brief before the code.
- **JT-7.** May be two commits (JT-7a, JT-7b; the limit of 26 allows it). The first compiled program reaches the doors here: re-read `enter`'s discharge table (`jt/JT-3c-review-2.md`, re-walked in `-review-3.md` and `-review-4.md`) against the real rows. `enter` routes `Resume` and `ResumeIo` to one `resume` door today; §18.2 asks for a third door `resume_io`. A thunk is a function Cranelift compiles, about 200,000 instructions each under valgrind: `empty` loads no `Std.Async` and must not move, and a program with tasks pays for the three, stated in the unit's record. `lower::program` panics on a task row or `Par` (`rows::lowering` returns `None`); the `SAFETY` comment at `run_in` in `crates/eml_native/src/jit.rs` rests on that and on the machine passing no door, and becomes false at this unit.
- **JT-8.** Ask for the advisor on the design of the three entries before the code (`handoff-architect.md` section 4). The `Job` arm of `enter` exists since JT-3c with stand-in tests only; the job door is this unit's (§18.2: what compiled code a job's closure is entered through, with its Reprs shown against a compiled job).
- **CP-0.** The items of section 2 above, then `handoff-architect.md` section 3's checklist. Refresh the branch `handoff/jit-tasks` from `.git/nc-keep/`.
- **JT-9, JT-11, JT-12.** The seed budget's forced yields (deep dive A-1 as corrected). `rows::the_rows_are_partitioned` changes its counts at every row unit: that is in 7.4's lists.
- **JT-10.** Plan 13.10 item 6 lists where the restatement per file differs from 7.4.4 (no native `roots.rs`; `run.rs`'s 14 tests; the 12 `max_depth` tests not restated; six tests with a K2 risk). Item 8 (dev-edges of `eml_native` on `eml_sched`, `eml_gui`, `libc`) needs a ruling before this unit: under the new mode, the user's.
- **JT-13.** The injected driver exists (`NativeMachine::with_driver`, `pub unsafe fn`); a run with it is one worker merged on the calling thread.
- **JT-15.** The main worker measures its stack at its first item. `eml_native` gets a feature `gui-native` for its tests, with the `FEATURES` row of `nix/crate-graph.sh` and a CI line.
- **JT-16.** vm.md line 1135 is corrected when no form is refused (§8.1).
- **JT-17.** No production code is expected. Revisit 13.10 item 12's readers.
- **JT-18.** `cli::native_clamps_the_first_thread_under_an_unlimited_stack` in the Linux `gui-native` job; `cli::native_runs_a_deep_pinned_task` also on macOS; the Windows manual GUI check is the user's.
- **JT-19.** No note beyond the plan.
- **JT-20.** benchmarks.md's tables are re-measured on this machine; the two over-budget `rt.sh` rows are examined; the whole-stage table goes beside the displaced rows.
- **JT-21, JT-22.** The Close items of `handoff-architect.md` section 2; the plan file is deleted; no document outside `docs/plans` and `docs/reports` names the stage.

Traps of this machine and this history:
- A leftover background wait loop or cargo process blocks `run-gates.sh` and skews a bench; `pgrep -af 'cargo|rustc|valgrind'` before each.
- valgrind counts are stable to about 0.014 % across passes here; a row that moves more has a cause.
- A change that only moves code can move a bench row (the two displaced rows). Do not chase it in the source before the per-function diff says it is work.
- The Miri line of `eml_nrt`'s lib takes filters by module (`entries:: census:: constants:: stack:: exec:: rows:: worker:: scripts::`); a new module with `unsafe` must be added to the line in `ci.yml`, `gates.md`, `run-gates.sh` and testing.md together.
- Tests must not use `StdHost` in `eml_rt`'s trusted tests (use the memory host).

## 6. What the plan assumes of the three roles, and what replaces it

`handoff-architect.md` section 5 has the table (7.1's Fable column, 9.1, 9.2, 9.3, 9.4, 9.6, 9.7, JT-22, the standing rule, the digest, G-R point 4). I agree with every row and add the mechanics only:

- **9.1 steps 3 and 5 and 6** name the Steward as the reader of gates, the committer and the digest's writer: the orchestrator does all three. Keep `jt/digest.md`, `jt/log.md` and `execution-log.md` in their present forms. Step 3's Sonnet gate runner is replaced by `jt/run-gates.sh`, run by the orchestrator.
- **9.1 step 1** "a brief for a Fable-marked unit that differs from the plan's Work line goes to the Architect first": such a difference is a (d) amendment, so a stop for the user.
- **9.1 step 4** "the fix is reviewed by Fable for any fix to `unsafe`": ask the user, per unit, as the Architect's table says for 7.1's column; where the answer is no, two independent Opus reviews with the contracts in hand.
- **9.3 (i) to (iii)** (the Fable-limit fallback) and `jt/owed.md`: void. Delete neither file nor section before the Close; the plan is deleted there.
- **9.4** "at CP-0 the Steward re-reads JT-9 to JT-15; at CP-A, JT-16 to JT-22": the orchestrator does the re-read, or a fresh Opus planner given section 13 and the tip, and its amendments are classed as above.
- **9.2** "the Steward prepares the tip and the record; the Critic; the Architect": the orchestrator prepares `jt/cp-<x>.md`; one fresh reviewer runs the checklist of `handoff-architect.md` section 3; the result goes to the user before the next unit starts.
- The plan needs no rewrite for this: one amendment of class (u) that replaces section 9's role names by the table of `handoff-architect.md` section 5 is enough, and it is the user's to approve. Until then the two handoff files are the reading of section 9.
