# The Steward's final amendment set for `Start jit-tasks` on the second machine (2026-12-01)

This replaces the first version of this file. Inputs since then: the Architect's rulings "Start on the second machine" (sections 1 to 6, with section 5 replacing 3.3) and its deep dive (`jt-plan/JT-architect-deepdive.md`, A-1 to A-5, and section 5 on supervision); the user's decisions in `jt-plan/JT-decisions.md` (Japanese without PLaMo; benchmarks ported to Linux; deep-dive A-1 yes; the bench port design approved; the chain of supervision). The plan file is not edited yet: a fresh Critic examines this set first; then I apply it to `jt-plan/jit-tasks-plan.md` and JT-1 commits that text.

Classes, as the Architect's supervision asks: **(t)** tooling or wording; **(d)** touches section 5, 7.4, 7.5 or a JG-n; **(u)** touches section 11 or 9.7. Every (d) and (u) item below already has its ruling or decision, named in the item. Three items differ from the Architect's text and are marked **differs**; they go back to the Architect with this file.

## 0. Facts behind the set (checked here, read-only)

- `main` = f1f843d2 = `<base>`; tree clean; the plan copy equals the handoff branch's. PR #41 open, draft.
- `bench/rt-gate.sh` checks out BASE and runs **that commit's** `bench/rt.sh`. JT-1's commit has the macOS-only scripts, so a dry run "with B = HEAD's parent" (the Architect's 5.5 text) fails at B on Linux. It also needs a clean committed tree, which a staged, uncommitted unit does not have (item 14).
- `eml_rt` exports a type `Launch` (`Fault::Launch`'s payload), and `eml_nrt` is on its path. `image::Launch` therefore breaks the Architect's own condition for the new name; `Entrances` is free in `eml_nrt`, `eml_native`, `eml_sched`, `eml_rt`, `eml_lir`, `eml_core_ir` (item 17).
- The skill's `scripts/lint.py` needs `uv` (or `sudachipy`); neither is on this machine, so the lint the Architect's F-1 text asks for does not run until a wrapper provides `uv` (section 4, step 1).
- `bench/native.sh` kills a run after 60 s; under valgrind (tens of times slower) rows will hit it, and one pass of 35 programs in four modes, three runs each, may take hours, with the native gate needing six passes. The Architect's "expected minutes" is unchecked. JT-1b's brief measures it and stops over 45 minutes a pass (item 14, and "For the Architect" at the end).
- macOS code has no local check here (`.#cross` has Windows and the two Linux targets); CI's `macos-15` legs are the check.

## 1. Rulings that are not plan text

- **The plan stands** in its design and unit list. The set adds one unit (JT-1b), widens H-9 by the user's yes, renames one type, moves JT-1's tables into the plan, and rewrites section 9 for the Steward driving.
- **A-5 (optional split of JT-3b): my call is a conditional yes.** Default: no split. JT-3b is split into JT-3b and JT-3c (both Fable) only if the implementer's staged diff exceeds about 1,500 changed lines outside tests, or the Fable reviewer reports it cannot check H-2 point by point in one pass. The split is then made before the review, at the line the Architect drew (root items and the swap; then the `Entry` and `Job` arms, the stubs, the RA-16 tests). That is 25 of 25 unit commits, so nothing else may become a row: the macOS type check for `.#cross` rides as a follow-up commit of JT-1b (item 7), and a split of JT-7 or JT-13 (section 10's risk row) would then stop for the user. Item 20.
- **The `.#cross` Apple target:** tried once, as a follow-up commit after JT-1b and before JT-3a (`Check macOS code from Linux`: `aarch64-apple-darwin` `rust-std` in `.#cross`, its clippy line, the sentences of testing.md and architecture.md 「リポジトリ」). If it does not check from Linux in one attempt it is dropped and CI alone is the check. Not a row.
- **F-5:** nothing to delete on `plan/jit-tasks`. `handoff/jit-tasks` is kept until `Close jit-tasks` and refreshed from `.git/nc-keep/` at JT-1 and at each checkpoint (a `handoff/*` push is within the standing rules). PR #41 is never merged; closing it is the user's.
- **Agents and Japanese:** implementers stay `ecoskills:implementer` (no Skill tool): the brief has them Read the skill's `SKILL.md` and run its lint through a wrapper. Reviewers with the Skill tool invoke it.

## 2. The amendment set (exact text; applied in this order)

### Header and environment

**1. (t) Header, the "Language" bullet** [A, F-1; the user]. Replace the bullet with:

> - Language: this plan is English. `docs/`, code comments and CLAUDE.md prose are Japanese. On the second machine PLaMo is not available and the user decided (2026-12-01) that Japanese is written with the `natural-japanese:natural-japanese` skill and without PLaMo (CLAUDE.md's fallback): the skill is invoked before writing and its rules are applied to every Japanese sentence; an agent without the `Skill` tool reads the skill's `SKILL.md` and runs its `scripts/lint.py` (through `.git/nc-keep/jt/ja-lint.sh`) on what it wrote. CLAUDE.md's other rules hold and win over the skill's examples: the plain style, the documents' vocabulary, no space between Japanese and Latin characters or inline code. Text marked `EN:` is the source of the Japanese paragraph, which says what the draft says and no more. A unit's report states that it used the skill, with the lint's result, in place of the PLaMo calls.

**2. (t) Header, the "Base" bullet.** Append: "`<base>` = f1f843d2. For bench comparisons B is JT-1b's commit (section 11, Benchmarks)."

**3. (t) A new section "This machine"**, inserted after "## Revision 2" and before "## 1.":

> ## This machine
>
> The stage runs on a second machine (Linux, WSL2, x86_64, 24 cores) from JT-1 on. Where this section and a later one differ, this one wins.
>
> - Commands. There is no direnv: every cargo command runs as `bash .git/nc-keep/jt/dev.sh <command>` (the default devShell), `bash .git/nc-keep/jt/dev-miri.sh <command>` (`.#miri`: Miri and the sanitizers) or `bash .git/nc-keep/jt/dev-cross.sh <command>` (`.#cross`). `awk` and valgrind exist only inside the shells.
> - The commands this plan calls "CLAUDE.md's" (the ASan and TSan commands, the feature-combination clippy lines, the cross-target clippy lines) are in docs/implementation/testing.md 「よく使うコマンド」 and 「feature の組み合わせの確認」.
> - No gate is waived because this machine cannot run it [A]. macOS code is built and run only by CI here, and Windows code is run only by CI: the gate record of a unit names which party (this machine, or which CI job) ran which line. The first machine's rule "the `eml_sched` TSan step runs with `--test-threads=1`" does not apply.
> - A test that exists at `<base>` and exceeds the 1 s rule here is recorded with its time and goes to the Steward; it is not re-run to pass, and `#[ignore]` on it is a kind 1 change. A test this stage adds meets the rule here and in CI [A].
> - Records. `.git/nc-keep/` is unversioned. `sc/` holds only `cp-a.md`, `cp-b.md` and `ja-space.sh` (a heuristic: a hit on a Japanese line is fixed; a hit judged false is dismissed in the gate record by file and line, and the script is not weakened [A]). The other records of sched-core stayed on the first machine; a question that would need one is a new question to the Architect, ruled from the tree, and nobody cites a missing ruling from memory [A]. The branch `handoff/jit-tasks` is the copy of `.git/nc-keep/` outside this machine: it is never merged, kept until the Close, and refreshed at JT-1 and at each checkpoint.

**4. (t) Section 4, the "Tools" bullet.** Replace with: "- Tools: the devShell (with valgrind from JT-1b), `.#miri`, `.#cross`, each through its wrapper ("This machine")."

**5. (t) The prototype** [A, 2.1]. Section 3, replace the bullet beginning "- The consumer prototype of sched-core's CP-A" with:

> - The consumer prototype of sched-core's CP-A built `NativeExec`, the factory, `settle`, three `par` shims and one task row with no forced change to `eml_sched` [the record: `.git/nc-keep/execution-log.md`, CP-A step 1; the prototype itself stayed on the first machine and is not used: its `Worker` shape is the one H-2 forbids].

7.2 JT-3b, Work, last sentence becomes: "Item kinds `Entry` and `Job` are implemented and tested with Rust stand-ins."

### Gates on code this machine does not build

**6. (t) 7.3.1 item 8** [A, 3.1; the command source corrected to testing.md]. Replace with:

> 8. From JT-3 on, when a file with per-OS code or a `build.rs` changed: the cross-target clippy lines of testing.md 「よく使うコマンド」 through `.#cross` for every target that devShell carries; and the unit is pushed and CI's `test` jobs (and `asan` where the code is on its lines) for each OS this machine does not build are green on the commit before the next unit is committed. Two rounds of CI that do not explain a failure seen on one OS only stop for the user. Under 9.3's fallback, a commit held unpushed owes its CI run together with its ruling.

**7. (t) 7.2, after JT-1b's entry**, one line:

> Follow-up of JT-1b, not a unit: `Check macOS code from Linux` (`aarch64-apple-darwin` `rust-std` in `.#cross`, its clippy line with the Windows line's flags, the target lists of testing.md and architecture.md 「リポジトリ」), tried once before JT-3a and dropped if it does not check from Linux [A].

**8. (d) The macOS `-stack_size` confirmation** [A, 3.2]. 5.3 H-1, in the bullet "- The started thread has `Options.stack`.", replace the bracket with:

> **[JT-1: the value, default 64 MiB; where the flag is set, default `crates/eml_cli/build.rs`. That `pthread_get_stacksize_np` reports it on the first thread is held by `cli::native_runs_a_deep_pinned_task` on macOS in CI, at the CLI unit]**

7.2 JT-18, Tests, replace the parenthesis after `cli::native_runs_a_deep_pinned_task` (up to and including "where the first thread keeps the run)") with:

> (a pinned task recursing past 8 MiB and well under the macOS linked stack passes under `eml run --native --gui stub`: on Linux and Windows it takes the started thread in any build; on macOS the first thread keeps the run and the test holds the `-stack_size` flag and the stack query; a failure on macOS whose cause is the flag or the query stops for the user)

10.1 item 7, replace with:

> 7. The macOS `-stack_size` value and where the flag is set (on paper); the Windows first-thread default (for the docs only). That the query reports the linked size is a test of the CLI unit, run by CI on macOS.

**9. (t) 9.2.** Replace "(about 24 minutes, alone on the machine)" with "(alone on the machine; its time here is the one JT-1 records in `.git/nc-keep/jt/log.md`)".

### The bench port (the user's decision; the Architect's section 5)

**10. (u) Section 11, under "Decided 2026-12-01", two lines added:**

> - Benchmarks (2026-12-01, second machine): the scripts are ported to Linux, this machine is the one of record, D-21 (f) is restated (D-23), every table is re-measured at JT-1b. The restatement, verbatim in D-23: "D-21 (f) is restated (user, 2026-12-01, the second machine). The native gate's measure is valgrind's instruction count (`Ir`, cachegrind without cache or branch simulation) on Linux, as `bench/native.sh` reads it, in place of macOS's `instructions retired`; the bench scripts run on Linux only. The machine of record of docs/implementation/benchmarks.md is the Linux x86_64 development machine, and every table of 「今の数値」 and 「ネイティブの数値」 is re-measured on it by `jit-tasks` JT-1b. In `jit-tasks`, B is JT-1b's commit, whose `crates/*/src` and `std/` are the stage base's; from the next stage on B is the stage's base. The pairs, the rounds and the +0.5 % bound stand, as do `bench/rt-gate.sh`'s."
> - Japanese (2026-12-01, second machine): written with the natural-japanese skill, without PLaMo.

**11. (u) 7.1 and 9.7.** 7.1, a row after JT-1: `| JT-1b | `Measure instructions with valgrind on Linux` | Opus | Opus, then Steward |`. The paragraph under the table, replace "they count as one of the 22 units and as two of 9.7's 25 commits" with "they count as one of the 22 units and as two of 9.7's 25 commits; with JT-1b the stage has 24 unit commits". 9.7, replace "more than 25 unit commits (7.1's rows; fix and checkpoint follow-ups do not count)" with "more than 25 unit commits (7.1's rows, 24 with JT-1b, 25 if JT-3b is split by 7.2's rule; fix and checkpoint follow-ups do not count)".

**12. (t) Header, the "Units" bullet.** Replace "Units are JT-1 to JT-22." with "Units are JT-1 to JT-22, and JT-1b (the bench port, added at Start on the second machine)."

**13. (t) 7.2 JT-1.** Work item 5, replace "`bench/native.sh`; the `nrt_bench` rows;" with "(the bench tables are JT-1b's);". Work item 2, after "one sentence per row of 5.2, the user's decisions of section 11," insert "the restatement of D-21 (f) verbatim (section 11, Benchmarks),".

**14. (u, differs) 7.2, a new entry after JT-1** [A, 5.5 with its addendum; two changes of mine, marked]:

> #### JT-1b: `Measure instructions with valgrind on Linux`
>
> - Work: valgrind in the default devShell and `.#base`; one sourced file under `bench/` holds the count (`valgrind --tool=cachegrind --cache-sim=no`, the `I refs` line), the real time and the peak resident size of a run without valgrind (GNU `time -v` from the flake, or `getrusage` through the shell), and the environment lines (machine and CPU, kernel and distribution, `rustc -V`, `valgrind --version`, the commit with its dirty mark); `run.sh`, `rt.sh`, `native.sh`, `scripts.sh` use it and lose their macOS leg; they exit with a message unless the OS is Linux and valgrind is found; a per-run time limit that a run under valgrind would hit is scaled for those runs; `rt-gate.sh` unchanged but for what follows from that. No file under `crates/` or `std/` changes. Every table of benchmarks.md 「今の数値」 and 「ネイティブの数値」 is measured on this unit's tree and replaced.
> - Tests: none added (the scripts are not under test today). The report gives, per row of `native.sh` and `rt.sh`, the spread of three runs on one tree, names every row over 0.05 %, and gives the wall time of one pass of each script. A pass of `native.sh` or `run.sh` over 45 minutes, a row over 0.1 %, or a leg that cannot run here stops the unit for the Architect; no row or column is dropped to pass.
> - Docs: benchmarks.md: the head (the count and the machine), 「測り方」, 「命令の数の測り方」 (valgrind, why not `perf`: no counter under WSL2; the per-real-time caution; the unread rows with their measured spread), 「スクリプトの計測」 where it names `time -l`, the four tables with their environment lines, the sentence at the head of 「所見」 (a finding states its machine and its measure; an `instructions retired` value of the arm64 Mac is not compared with an `Ir` value of the tables); roadmap.md where it names `instructions retired` or `time -l` (the resident size's source among them); architecture.md 「リポジトリ」 (the devShell's contents); testing.md 「よく使うコマンド」 where a bench line says macOS.
> - Gates: G items 1 and 3 to 6; `git --no-pager diff --no-ext-diff --stat <base> HEAD -- 'crates/*/src' std` empty; both devShells build and have valgrind.
> - After the commit and before the push (the two procedures need a clean committed tree, and `rt-gate.sh` runs the script of the commit it checks out, so no commit before this one can be a side): `bench/rt-gate.sh` and the native gate's alternating pairs are each run once as a dry run with this commit on both sides; every row's median difference must lie within the report's spread. A fault found there is fixed by amending the unpushed commit.
> - Review: Opus, then the Steward: that one tree measured twice agrees within the report's spread; that no number of the first machine is left in a table; that the findings are untouched but for the named machine and measure. Completion: B for the stage's bench gates is this commit, written into `.git/nc-keep/jt/log.md`. Under 9.3's fallback JT-1b may be committed with the Steward's ruling owed, but no unit that reads the gate (JT-3a on) starts before that ruling.

Differs from the Architect's 5.5 text in: (i) the dry run's sides and time (his "B = HEAD's parent" cannot run: the parent's scripts are macOS-only; and a staged tree is not clean); (ii) the stop rule on the pass time and the scaled limit (the 60 s limit in `native.sh`; the unchecked "minutes").

**15. (t) 7.3.3.** Replace the native gate row with: `| native gate | JT-3 on, units that change native code or a run path | 00 §D D-21 (f) as restated by D-23: `Ir` under valgrind, B = JT-1b's commit |`; the `eml_rt` gate row's command with "`bench/rt-gate.sh <JT-1b>`". 7.2 JT-3b, Gates: after "`bench/native.sh` and `nrt_bench` before and after, in the commit message [A]" insert "; the spread of three runs per row, a row over 0.1 % going to the Architect before the gate is read". Section 8, benchmarks.md's row: sections "the measure and all tables; 「ネイティブの数値」", units "JT-1b; JT-20, JT-22". Section 1 S-1: no change (it reads `bench/native.sh`'s rows, whatever the count).

### The deep dive

**16. (u) A-1: H-9 and section 11 item 7** [A; the user: yes]. 5.3 H-9, replace the first bullet with:

> - Every spending row calls `WorkerCore::spend()` once, before it borrows the driver. A row whose answer std already turns into a yield gives that answer also when `spend()` answered true: `AsyncSpendBudget` answers "the cell's budget ran out, or `core.spend()`"; `ChanReserveSend` and `ChanReserveRecv` (the rows behind `reserve_send` and `reserve_recv`; JT-1 (i) confirms the names), when `core.spend()` answered true and the row's `yields` argument is true, answer 3 without calling `cells` (no reservation is held: `cells` itself decides 3 before it reserves); `AsyncOpReady` answers 2 in place of 0 under the same condition only if JT-12 shows that this changes nothing `cells` counts for the wait, and is otherwise left as it is, with the reason in native.md. Every other spending row drops the answer. The retry after such a yield passes `yields = false` [std's own rule], so a spent budget cannot make a row answer 3 twice in a row. Under `InOrder` the item budget never runs out, so a run without a seed is unchanged. JT-11 and JT-12 read the VM's arms around answers 3 and 2 before they write the rows; a surprise there goes to the Architect (9.6).

In the second bullet, replace "native seed coverage is the ready-queue order plus the checkpoints a program writes" with "native seed coverage is the ready-queue order, the channel fast paths, the `Std.Net` waits if JT-12 keeps them, and the checkpoints a program writes; under a seed the task budget of stdlib.md 「操作の予算」 is refilled at the extra yields, so its positions differ from the unseeded run, which stdlib.md says in one sentence (JT-11)".

7.2 JT-11: Work, append "; H-9's answer 3 on a spent item budget"; Tests, append "; `chan::a_spent_budget_answers_three_before_it_reserves` (stand-in, seeded; the mutant "answer 3 after the reservation" is killed)"; Docs becomes "native.md 「タスク」; stdlib.md 「操作の予算」 (the sentence on seeded runs)". 7.2 JT-12: Work, append "; H-9's answer 2 at `AsyncOpReady` if it changes nothing `cells` counts for the wait, else the reason in native.md 「VMとの違い」 item 2". 7.2 JT-9: unchanged (`AsyncSpendBudget` is already its row).

Section 11, "Decisions the user approves with the plan", replace item 7 with:

> 7. **The seed budget natively (H-9; reworded on the user's yes to the Architect's deep-dive A-1, 2026-12-01):** native seed runs cover the ready-queue order, the yields std already has on a row's answer (the channel fast paths at `reserve_send` / `reserve_recv`, and the `Std.Net` waits at `op_ready` if JT-12 finds it changes nothing `cells` counts), and the checkpoints a program writes itself; a run without a seed is unchanged; the VM's preemption inside an entry has no native counterpart.

**17. (d, differs) A-2: `image::Start` is renamed `Entrances`, not `Program`** [A-2; the name is mine: the Architect's suggestion `Launch` is a public type of `eml_rt`]. Replace:
- 5.3 H-2 Shape: "`program: *const Program }`" with "`entrances: *const Entrances }`".
- 5.3 H-2: "- `Program` (today's `image::Start`, renamed):" with "- `Entrances` (today's `image::Start`, renamed; `Start` is `eml_sched`'s, `Program` is `eml_core_ir`'s and `eml_lir`'s, `Launch` is `eml_rt`'s):". In the same bullet and in the next, "`Program.root`" stays: it is the LIR program's field.
- 5.4, the row of `worker.rs`, `mode.rs`, `image.rs`, `services.rs`: "`Program`;" with "`Entrances`;".
- 5.5: "`Image` / `Program`" with "`Image` / `Entrances`".
- 7.2 JT-3a: "`image::Start` renamed `Program` with the stub fields" with "`image::Start` renamed `Entrances` with the stub fields".
- 7.2 JT-7, Docs: "(`Program`'s stubs)" with "(`Entrances`' stubs)".

**18. (d) A-3: JT-1's tables are appendices of the plan** [A-3]. 7.2 JT-1, Work item 3, replace its first sentence ("Deliverables, each a table in `.git/nc-keep/jt/` and, where marked, in this plan by amendment.") with:

> Deliverables. Every table a later unit's Work, Tests or Completion line reads is committed in this plan, in a last section "13. Appendices (JT-1's tables)" with one subsection per deliverable (and 7.4.4, 7.4.6, 5.6 and 10.1 amended in place); `.git/nc-keep/jt/` keeps only working files (briefs, reviews, gate outputs, the throwaway harness).

9.5, first sentence, replace "Briefs, reviews, checkpoint records, gate outputs, JT-1's tables: `.git/nc-keep/jt/`." with "Briefs, reviews, checkpoint records, gate outputs, the digest: `.git/nc-keep/jt/`. JT-1's tables are section 13 of this plan." 7.2's opening paragraph and the row units: "JT-1's matrix" reads "section 13.2".

**19. (d) A-4: one row syntax** [A-4]. 5.3 H-4, after the first bullet's sentence ending "and the row's mark.", insert:

> A row of `task_rows!` is written as a row of `extern_rows!` is (`fn Variant(cx, a: kind, ..) -> kind { body }`, the same kind tokens, the entry made by the same helper macros of `rows.rs` and `entries.rs`); the `spends` mark is the only addition, so that at `vm-retire`, when `eml_rows` merges into `eml_nrt`, the task rows move into the shared list's `task` group as text [A].

Section 12, the `2026-11-17-vm-retire.md` row, append: "; `task_rows!`'s rows move into `extern_rows!`'s `task` group when `eml_rows` merges into `eml_nrt` (RA-12)".

**20. (u) A-5: the conditional split of JT-3b** (my call; it can use the 25th commit). 7.2 JT-3, at the end of the JT-3a paragraph, add:

> JT-3b is split only if its staged diff exceeds about 1,500 changed lines outside tests or its Fable reviewer cannot check H-2 point by point in one pass: JT-3b `Run native code on the scheduler's run sequence` (root items only; every existing test green; the gates) and JT-3c `Enter task and job items` (the `Entry` and `Job` arms, the three stubs, the RA-16 mutation tests), both Fable. That is the 25th unit commit; after it a further split of any unit stops for the user (9.7).

Section 10's risk row "JT-7 or JT-13 exceeds a reviewable diff": its default gains "; if JT-3b was split, this stops for the user".

### Section 9, rewritten for the Steward driving execution (the user's chain of supervision)

**21. (u) Header, the "Roles" bullet.** Replace with:

> - Roles (the user, 2026-12-01): the Architect keeps the long-term direction consistent (DIR-n, RA-n of `.git/nc-keep/direction.md`, carried here as JG-n) and supervises the Steward; the Steward owns this plan and drives its execution through Opus and Sonnet agents, which it supervises; the Critic is a fresh adversarial examiner; the orchestrator relays between the Steward, the Architect, the Critic and the user, launches the Architect and the Critic, and keeps the program log. Only the user decides a change to a user decision, a merge and a push to `main`.

**22. (u) 9.1 to 9.5 replaced whole** (9.6 and 9.7 keep their text, with item 11's count and the additions of item 23):

> ### 9.1 Per unit (the Steward drives)
>
> 1. The Steward writes `.git/nc-keep/jt/JT-<n>-brief.md` from 7.2 (work, tests, docs, completion, the JG-n in force, section 6, the unit's soundness points of 7.5, "This machine"). A brief for a Fable-marked unit that differs from the plan's Work line in more than tooling goes to the Architect first. The Steward checks `ps` for cargo, `git status` and `git stash list`, then starts one implementer in the main working tree: `ecoskills:implementer` on Opus. One agent that builds at a time.
> 2. The implementer works test-first, runs G items 1 to 3 and the unit's own lines, stages, and reports: the red step, commands with results, the mutation list, that the Japanese was written with the `natural-japanese` skill (and the lint's result), every place it wanted something `eml_sched` does not give, open questions. It does not commit.
> 3. Gates: a gate runner (`general-purpose` on Sonnet; it runs and records, and fixes nothing) runs G in full and the standing checks through the wrappers and writes `.git/nc-keep/jt/JT-<n>-gates.md`: each command, its exit status and totals, and the party that ran it (this machine, or the CI job). The Steward reads it; a line that cannot run here is run by CI and named so, never waived.
> 4. Review on the staged diff by a fresh agent that is given the diff, the plan sections and the brief, and not the Steward's conclusion: `ecoskills:reviewer` on Opus for 7.1's "Opus" units, `ecoskills:reviewer` on Fable for the Fable-marked units, the Steward itself for JT-1 and JT-20. Findings go to `.git/nc-keep/jt/JT-<n>-review.md`; the Steward judges each (accept, modify, reject with the reason). A soundness finding of any reviewer, accepted or rejected, goes to the Architect at once, and no fix for it is settled before a Fable advisor (`ecoskills:advisor` on Fable) or the Architect has answered. Accepted findings are fixed by a fresh implementer (Opus; Sonnet only when the fix is specified exactly) and the review is repeated on the fix only. A soundness finding the Steward rejects stays in the file marked `rejected`; the Critic and the Architect read every such entry at the next checkpoint.
> 5. The Steward commits (`git commit -F`, the session's trailers), adds the row to `log.md`, and pushes `plan/jit-tasks` after a Fable-marked unit or one that 7.3.1 item 8 names, dispatches CI (`gh workflow run CI --ref plan/jit-tasks`) and reads its jobs. The Steward never pushes or merges `main`.
> 6. The Steward appends the unit's digest to `.git/nc-keep/jt/digest.md` (at most a page): the unit and its commit; the reviewer's findings with the verdict on each, every rejected one with its reason; every place the implementer wanted something `eml_sched` does not give; every new `unsafe` block's contract clause; files touched outside 5.4; the gates, by whom, with results; the count of unit commits against 25; what is owed (`owed.md`); the amendments applied since the last digest. The orchestrator relays it to the Architect, who answers "no objection" or a ruling before the next Fable-marked unit starts.
>
> Sonnet is used only for work a brief specifies exactly: gate runs, mechanical renames, a restatement checked against its original, table filling, applying an amendment's exact text. A unit of 7.1 is never implemented by Sonnet and never reviewed by Sonnet.
>
> The Steward's state is in files (`log.md`, `digest.md`, `owed.md`, `amendments.md`, the briefs, reviews and gate records), so a fresh Steward resumes from them and this plan.
>
> ### 9.2 Checkpoints
>
> CP-0 after JT-8, CP-A after JT-15, CP-B after JT-17, the Close at JT-22. Order: fixes, the Critic, fixes, the full G and CI, then the Architect on that tip. The Steward prepares the tip and the record; the orchestrator launches the Critic and the Architect and relays their findings; the Steward answers each finding and has the accepted ones fixed as in 9.1. The full G of a checkpoint: `cargo nextest run --no-fail-fast` (alone on the machine; its time here is the one JT-1 records in `.git/nc-keep/jt/log.md`); every Miri line in both settings; every TSan and ASan line; `cargo verus verify` of `eml_rt` and `eml_steps` after `cargo clean -p` (a cached run prints only "Finished"); the stress line once it exists; the native gate against JT-1b; the ledger pass. Each writes `.git/nc-keep/jt/cp-<x>.md`, and `handoff/jit-tasks` is refreshed from `.git/nc-keep/`.
>
> ### 9.3 Review cadence
>
> - Fresh Fable on the staged diff: the 14 Fable-marked units of 7.1 (15 if JT-3b is split).
> - Opus on the staged diff, then the Steward: JT-1b, JT-3a, JT-5, JT-10, JT-18, JT-19, JT-21. The Steward alone: JT-1, JT-20.
> - The Critic: this plan's amendment set at Start, CP-0, CP-A, CP-B, JT-22 (whole branch).
> - The Architect: every digest; CP-0, CP-A, CP-B, JT-22; 9.6; its own sampling of the `unsafe` of JT-3b, JT-8 and one unit between each later pair of checkpoints.
> - Fable limit (user, Q-3 (a), with the Architect's detail; the Steward, the Critic and the Architect are all Fable). While the Steward is out the orchestrator, an Opus session, carries on under these rules and no others:
>   - (i) "A unit whose review column has no Fable mark may be committed on its Opus review with the Steward's ruling owed. It is committed locally and not pushed; the owed ruling is a listed item; at most two units are outstanding that way; the Steward's findings land as follow-up commits. A unit marked Fable does not start." The list is `.git/nc-keep/jt/owed.md`.
>   - (ii) "Only the next unit in order runs. No unit runs ahead of an unfinished one, and no partial unit is left in the tree."
>   - (iii) "No checkpoint (CP-0, CP-A, CP-B, Close) passes while a ruling is owed or while its Critic or Architect is out, and no unit after a checkpoint starts before it has passed."
>   - Gate runs continue. Opus never reviews in place of Fable (CLAUDE.md's soundness rule). In practice the fallback covers JT-1b, JT-3a, JT-5, JT-10 and JT-18 to JT-21, each only when it is the next unit; no unit that reads the bench gate starts before JT-1b's owed ruling.
>
> ### 9.4 Mid-stage re-examination and amendments
>
> At CP-0 the Steward re-reads JT-9 to JT-15 against section 13 and what JT-3 to JT-8 built; at CP-A, JT-16 to JT-22. Every amendment to this plan is listed in `.git/nc-keep/jt/amendments.md` before it is applied: the section, the old and new text, and its class: (t) tooling or wording, (d) touching section 5, 7.4, 7.5 or a JG-n, (u) touching section 11 or 9.7. A (t) item is applied and listed; a (d) item is applied after the Architect's answer; a (u) item after the Architect's answer and the user's. A (t) item the Architect finds to be (d) is reverted until ruled.
>
> ### 9.5 Artefacts
>
> Briefs, reviews, checkpoint records, gate outputs, the digest: `.git/nc-keep/jt/`. JT-1's tables are section 13 of this plan. Planning records stay in `.git/nc-keep/jt-plan/`; the copy of this plan there is kept `cmp`-equal to the committed file. The Steward runs `git stash list` and `git status` before starting the next agent and never starts two agents that build. One cargo, Miri, sanitizer, Verus, valgrind or bench process on the machine at a time; no `docs/` edit while a full run is going (tests read `docs/`). `git diff --no-ext-diff` always; `command ls`.

**23. (u) 9.6 and 9.7, additions.** 9.6, first sentence, replace "(stop the unit; write the question to `.git/nc-keep/jt/`)" with "(stop the unit; the Steward writes the question to `.git/nc-keep/jt/` and the orchestrator relays it)", and append to its list: "; a soundness finding of any reviewer; a gate that cannot run here and that no CI job runs; a unit about to be split, merged or reordered; a bench row whose spread passes 0.1 %; a question that would need a record left on the first machine". 9.7, append: "; two rounds of CI that do not explain a failure seen on one OS only; `cli::native_runs_a_deep_pinned_task` failing on macOS because of the flag or the query; a disagreement between the Architect and the Steward after one exchange".

**24. (t) Section 6.** The bullet "A soundness question goes to a Fable advisor before the fix is settled (CLAUDE.md); 9.6 says who." becomes "A soundness question goes to the Architect at once and to a Fable advisor before the fix is settled (CLAUDE.md); 9.1 step 4 and 9.6 say how." K-4 (7.3.2): append "; a hit judged false is dismissed in the gate record by file and line".

## 3. The briefs

- `/home/arakaki/Projects/eml/.git/nc-keep/jt/JT-1-brief.md`: revised to this set (the tables also go into the plan's section 13; no bench baseline; D-23 carries the restated D-21 (f); the row names behind `reserve_send` / `reserve_recv` / `op_ready` confirmed in (i); item 7 on paper; the 1 s record; the lint; the Steward commits).
- `/home/arakaki/Projects/eml/.git/nc-keep/jt/JT-1b-brief.md`: new.
Both assume section 4's steps 1 and 2. JT-1 writes Japanese only in the comments of its two tests (the Architect's "JT-1 writes no Japanese" overlooked them; the brief covers it).

## 4. Before JT-1, in order

1. Wrappers beside `dev.sh` (the orchestrator, or I at Start; four lines each):
   - `jt/dev-miri.sh` and `jt/dev-cross.sh`: as `dev.sh`, with `develop .#miri -c "$@"` and `develop .#cross -c "$@"`. Try each once with `cargo --version`.
   - `jt/ja-lint.sh`: `exec nix --extra-experimental-features 'nix-command flakes' shell nixpkgs#uv -c uv run /home/arakaki/.claude/plugins/cache/natural-japanese/natural-japanese/2.0.0/skills/natural-japanese/scripts/lint.py "$@"`. Try it once on a Japanese file; it downloads `uv` and `sudachipy`. If it cannot run, the lint clause is reported "not runnable" and the Architect is told (it asked for the lint).
2. A fresh Critic examines this file with the two briefs; I answer its findings; the three **differs** items (14, 17, and the lint wrapper of 1) go to the Architect with it.
3. I apply items 1 to 24 to `jt-plan/jit-tasks-plan.md`, list them in `jt/amendments.md`, and start JT-1 under 9.1.
4. During JT-1 or right after it, never beside another cargo: one Miri line (JT-1's baseline does), one ASan and one TSan line, the cross clippy lines, `cargo verus verify -p eml_steps`, and after JT-1's push one `gh workflow run CI --ref plan/jit-tasks`, to learn which lines run here. A line that cannot run here is recorded with the party that runs it instead.
5. After JT-1's commit: push `plan/jit-tasks`; refresh `handoff/jit-tasks` from `.git/nc-keep/`; then JT-1b.

## For the Architect (with the Critic's findings)

1. Item 14's dry run: same commit on both sides, after the commit; your text's "B = HEAD's parent" cannot run.
2. The cost of the gate under valgrind is unmeasured: `native.sh` has a 60 s limit per run and about 35 programs in four modes, three runs each; D-21 (f) needs six passes. JT-1b reports the time of one pass and stops over 45 minutes. If it stops, the choices are yours and then the user's (the procedure is in D-21 (f)): for instance one valgrind run per count where the measured spread is under 0.05 %, or a gate pass that measures only the native whole-process column. I propose nothing until the number is known.
3. Item 17's name: `Entrances`, because `eml_rt` exports `Launch`.
4. The lint needs `uv` from nixpkgs through `nix shell` (a download outside the flake's lock); say if that is not wanted.

## For the user

1. Closing PR #41 unmerged, after JT-1 is pushed, is yours to do or allow; the branch `handoff/jit-tasks` is kept and refreshed as the backup.
2. Information: the bench gate's running time under valgrind is not yet known (hours are possible); JT-1b measures it, and if it is too long the procedure of the gate you decided may come back to you once more.
3. Information: with JT-1b the stage has 24 of 25 unit commits; if the swap unit JT-3b has to be split it is 25 of 25, and any further split stops for you.
4. The Architect's request stands: when the first machine is reachable, copy its `.git/nc-keep/sc/`, `sc-plan/` and `vm-window-architect.md` here; nothing in jit-tasks waits for it.
