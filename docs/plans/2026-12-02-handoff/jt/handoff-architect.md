# Handoff from the Architect (2026-12-03): what an orchestrator of jit-tasks must keep

Written at the end of the Architect / Steward / Critic arrangement, for an orchestrator with no memory of that session. From here the stage runs as plain orchestrated-execution: the main session orchestrates, Opus or Sonnet agents implement and review by tier, a Fable advisor is used only on soundness and with the user's OK, and every user-level item goes to the user. The standing rule "the Architect's recommendation is adopted" has ended.

Where things are:
- The plan: `docs/plans/2026-11-17-jit-tasks.md` on `plan/jit-tasks` (its section 13 holds JT-1's tables; 13.11 the displaced rows). A working copy with later amendments may be in `.git/nc-keep/jt-plan/jit-tasks-plan.md`; the Steward's handoff (`jt/handoff-steward.md`) says which is ahead.
- My rulings: `.git/nc-keep/jt-plan/JT-architect.md`. The part "Start on the second machine" has sections 1 to 18, cited below as §n. The deep dive is `jt-plan/JT-architect-deepdive.md`.
- Direction: `.git/nc-keep/direction.md` (DIR-1 to DIR-14, RA-1 to RA-18, the log).
- `.git/nc-keep/` is unversioned. The branch `handoff/jit-tasks` held a copy from 2026-12-01; refresh it from `.git/nc-keep/` at each checkpoint (a push of a `handoff/*` branch needs no approval). Records were already lost once this way (§2).
- State at this handoff: pushed up to JT-3b (d1e1da51) with three small commits before it; JT-3c committed locally and being amended by §18 (no stub emitted), then pushed; then `Read a failed bench gate by attribution`. My rulings end at §18. B for every bench gate of the stage is **3033068c** (JT-1b). Unit commits: 5 of 26 before JT-3c.

## 1. The direction to keep

direction.md is now a **frozen record**: nobody appends rulings to it. Its "End state" table and the DIR / RA rows are the design this stage and the next ones build toward; a change to one of them is a user decision. Read its section 1 (end state) and section 2 (DIR) once; they are short.

What binds JT-4 to JT-22, with the check that is cheap to run:

| Rule | In one line | Cheap check |
|---|---|---|
| DIR-1 | New files carry nothing that exists for the VM | review |
| DIR-2 (K1) | `crates/eml_vm` changes only as the plan's K1 table (7.4.6) lists; K1-d only for a soundness gap or a reproducible defect | `git --no-pager diff --no-ext-diff --stat 3033068c -- crates/eml_vm` against 7.4.6 |
| DIR-3 | `eml_sched` names no entry, stub, `Extern`, engine ABI type; no `extern "C" fn`, no `asm!` | `nix/crate-graph.sh --check`; `grep -rn 'eml_fatal\|extern "C" fn\|asm!' crates/eml_sched/src` empty |
| DIR-4 | One loop (`eml_sched::drive`), one run sequence; `eml_nrt` has no loop, starts no thread, has no `clear_end`; nothing is collected inside an item (RA-17) | `eml_nrt`'s placement test `the_run_path_starts_no_thread`; `eml_sched`'s `placement::` |
| DIR-5 | The listed decisions live in `eml_steps`; a new kernel or a third one-sided fact is a design change | `cargo verus verify -p eml_steps` if it is ever touched (not expected) |
| DIR-6 | Every `unsafe` has a contract clause or a trust row; a `WorkerCore` is handed out only under `sequence::run` | `trust` tests; `surface::` |
| DIR-7, DIR-8 | Hooks decide nothing; no test-only item, feature or policy; no duration decides a test | review; `grep -rn 'thread::sleep'` in the new test files |
| DIR-9 | No code without a consumer in this stage or the next | the plan's 5.6 table has no empty cell at the Close |
| DIR-10 | A word crosses threads only as `Marked`; every run-time `share`, `Registry::start` and publish follows `reclaim_if_due` on the same `Ctx` | `eml_sched`'s placement rules; review of every row unit |
| DIR-11 | One owner table per run; `eml_sched` drops no `Ctx`; no frame that owns a `Ctx` unwinds | review of `on_worker` |
| DIR-12 | Lock ranks; a row that holds the registry calls no core method that takes it | debug-build assertions fire in tests |
| DIR-13 (as amended, §8) | Docs state the present; a rule's `docs/spec/` text lands with its code; vm.md is edited only to correct a sentence a unit makes false, by the smallest edit | `citations::`; review |
| DIR-14 | A duplicate has a deletion date (the restated tests: VR-2) | the ledger `docs/plans/2026-11-17-runtime/02-ledger.md` |
| RA-16 | The engine opens a task item; native frames are the join stack; the pointer rule | §10.1, below |
| RA-17 | An item lowers NOTICE and collects nothing; `Seat::Separate` unless a driver is injected; the calling thread is measured only when a worker runs code on it | §12.2 |
| RA-18 | The root split keeps the `Task` handle as a value | done (JT-2) |

Frozen files of `eml_sched` (`cells.rs`, `park.rs`, the kernels of `eml_steps`, and every frozen item of `sc/cp-a.md` / `cp-b.md`): a need to change one is a stop for the user, with a Fable advisor first. Two amendments were made and are complete: A-1's two items arrive at JT-4 (`WorkerCore::set_stack`, `Signs::stack`); `sequence::run`'s `Control` sentence became a behavioural duty (§11.1, comment only).

For the stages after this one, direction.md says what each inherits (RA-12 for vm-retire, RA-13 for sched-proofs). Three notes of mine for `jit-repl`, to carry into its planning: `Std.Async.root` is deleted at its first unit by splitting the REPL's input entries as `main`'s was (deep dive C-3); a session measures its thread once, not per input (§12.2); a frozen item of `eml_sched` with no production caller at `Close jit-repl` is deleted there (A-6). Before `sched-proofs` is planned, the first machine's `.git/nc-keep/sc/`, `sc-plan/` and `vm-window-architect.md` should be copied over if it is reachable (§2).

## 2. The live rulings

### Durable rules (they apply to every remaining unit)

1. **Japanese** is written with the `natural-japanese` skill, no PLaMo (the user; §1). CLAUDE.md's other rules win over the skill's examples (plain style; no space between Japanese and Latin). An agent without the Skill tool reads the skill's `SKILL.md`.
2. **Code this machine does not build** (macOS, Windows): the unit is pushed and CI's jobs for that OS are green before the next unit is committed on it; a CI dispatch waits for the previous run on the branch (§3.1, §7.6). `.#cross` now type-checks macOS too.
3. **A unit is never reviewed only by the agent that drove it** (§7.6, S-1).
4. **How a failed bench gate is read: G-R** (§14.2). Scripts, rows, bounds unchanged. A row over the bound is attributed per function; *displacement* (no source change on the path; the body entered the same number of times; for a libc copy, compare or allocation routine the same number of calls from its callers; one independent sign) is recorded and not counted; everything else is *work* and is judged against the bound; more than 5 % unattributed is work. On the native gate a row carries at most +1.0 % of displacement, re-attributed at every checkpoint and the Close. Work that depends on allocator luck is removed at its exposure, not classified away. With the setup ended: **the orchestrator classifies only with the evidence files in hand and lists every displaced row in the unit's record; a row of work over the bound is a stop for the user.** The user adopted G-R; changing it is the user's.
5. **The shorter native gate** (§11.5): one pass of B and one of HEAD; three alternating pairs and then D-21 (f)'s 15 rounds only for a row over +0.5 %. Under valgrind one count per row (§7.3).
6. **The `empty` mark** (§12.1): each gated unit's record states the `empty` row's difference from B in instructions. It was +37,859 at JT-3b. Past 90,000 the cause is examined before the gate is read (the bound is about 120,000); a per-run constant is split into what nothing needs (removed) and what the design needs (stated, kept).
7. **The `unsafe fn` checklist line** (§16.1): each function, private ones included, whose `unsafe` block relies on a parameter or on state the caller sets up is an `unsafe fn` with a `# Safety` (architecture.md 「公開の面と`unsafe`」). Put it in every review brief of a unit that adds `unsafe`.
8. **A unit that adds a test with more than one worker adds, in the same commit, the sanitizer line that runs it** (§17.1). The defect of §17 was invisible because no Miri or TSan line ran the lib tests.
9. **The pointer rule** (plan 5.3 H-2; §10.1): everything of a worker is reached through pointers derived from the one `*mut NativeExec`; `ctx.runtime` is published from a raw place; nothing derived from it is used across an entry; the owner is not named while published; `Worker` and `Ctx` do not contain each other; a task or job item's `argv` is words in `enter`'s frame (§17.1). Its Miri test `exec::with_then_an_entry_then_with` must keep killing two mutants under both borrow models (a pointer published through a reference; `this` taken from `&mut self` with the owner written by name). `enter`'s side is held by the placement tests and review, not by Miri. No `cfg(miri)` stand-in for `eml_enter`.
10. **The settle table** (plan 5.3 H-6 as amended; §11.2, §10.3): success only with no kept driver and every worker `Ok`; otherwise an internal error with no heap read; a kept driver leaks every `Ctx`; a panicked worker's `Ctx` is leaked, never dropped; heaps are read or dropped from `Retired.ran` and `driver_kept` alone, never from `Outcome.stop` or `.exit` alone. A new row of the table is a stop.
11. **The naming rule** (§11.3): the first recorded stop decides which stop ends the run; for a stop-bit stop (interrupted, terminated, the memory limit) the place is that of the lowest-numbered worker that halted in code, else `<native code>`. Signal tests expect the function's name, deterministically.
12. **The flush rule** (§12.5, §15): the run flushes its host once at every end through `HostRef::flush`; no `Ctx` is used for it.
13. **The lazy stack query** (§12.2): only the merged seat measures at the start; the main worker measures at its first item (JT-15 writes this).
14. **Contracts at `run`** (§17.2): K-1 to K-4 of `eml_nrt::run`'s `# Safety` are what every thunk and row relies on; a new `unsafe` call in `enter` names which clause or which engine state discharges it.
15. **Docs and expected values**: a changed expected value outside the plan's 7.4 lists is a stop for the user (kind 1 or 2); nothing is added to code to keep an expected value; a restated test that needs another value natively is a fault of native code or a VM-only fact, never a second expectation.
16. **`eml_rt`** was changed twice for JT-3b under its full gate (§12.3, §15). Any further change is a stop for the user.

### Decisions already taken that later units implement

| Unit | What | Where |
|---|---|---|
| JT-4 | `limits.rs`; A-1's two items; the main worker's pair is "not yet measured" | plan JT-4; §12.2 |
| JT-6 | the two `Std.Atomic` UI files run at JT-7; D-15's window messages are three; the two placement pins are revisited (13.10 item 13) | §8.2, §8.4, §8.5 |
| JT-7 | all ten park rows land here with stand-in tests (P1); the native check of a rooted program's arities; **the task doors** (see "The doors" below); whether a `finish_ok` value must already be shared (K-3); it may be split in two commits (the user approved 26) | §8.2, §9.2, §17.2, §18.2 |
| JT-9, JT-11, JT-12 | the seed budget also forces the yields std already has: `AsyncSpendBudget`; `ChanReserveSend` / `Recv` answer 3 before they reserve; `AsyncOpReady` only if it changes nothing `cells` counts (the user approved) | deep dive A-1 as corrected; §7.1 |
| JT-8 | `par`: the frame record, the `evv` saved before `fork`; `SAFETY` cites object-model.md 「evidence の3つの物体」; **the job door** (see "The doors" below) | plan H-3; "Before Start" §2; §18.2 |
| JT-15 | the main worker's measurement and SC-4's error; `eml_native` feature `gui-native` for its tests, with the `FEATURES` row and a CI line | §12.2, §8.3 |
| JT-16 | vm.md line 1135 corrected when no form is refused | §8.1 |
| JT-18 | `cli::native_runs_a_deep_pinned_task` also on macOS; `cli::native_clamps_the_first_thread_under_an_unlimited_stack` in the Linux `gui-native` job; the Windows manual GUI check, whose failure stops for the user | §3.2, §10.8 |
| JT-20 | the two `rt.sh` rows far over their budgets (`slice-short`, `read-all-bytes`) examined; `bench/net` compared on one machine | §9.5, §3.3 item 5 |
| vm-retire | `task_rows!` merges into `extern_rows!`; the rest of RA-12 | deep dive A-4 |

### The doors (§18): how a task or job item enters compiled code

The plan's first design had the code generator emit three stubs that applied a closure or a continuation directly. That was wrong and was removed before it landed (§18.2): a started closure would run under no `Async` handler, and a continuation would receive a raw `Wake` tag where it expects a boxed value. It also cost about 600,000 instructions on every load. What holds now:

- `Entrances.start`, `.resume`, `.job` are `Option<Door>`, like `root_result`. A door is present only when the program holds the code it enters; `enter` refuses an item whose door is absent with an internal error. This is the final shape, not an interim one. At JT-3c the machine supplies none.
- **JT-7 supplies the task doors as thunks over the standard library's own entries**, the functions `Std.Async` keeps monomorphic for the runtime to call by name, as the VM does: `start` over `Std.Async.start_task` (`argv[0]` the closure), `resume` over `Std.Async.resume_task` (`argv[0]` the continuation, `argv[1]` the wake), and a third door `resume_io` over `Std.Async.resume_io` (plus `argv[2]`, the operation number). `enter` routes `Resume` to `resume` and `ResumeIo` to `resume_io`. Each word of `argv` reaches compiled code in the Repr of the parameter that receives it (a thunk is made for the function's signature); nothing in `eml_nrt` boxes a wake.
- Tests JT-7 must have: a compiled cancelled task whose resume receives `Cancelled`; a compiled task whose first operation is an `Async` operation; a compiled `ResumeIo` whose continuation reads the operation number.
- **JT-8 decides the job door** by the same test: what compiled code a job's closure is entered through, with argument and result in that code's Reprs. No hand-emitted stub comes back without that shown against a compiled job.
- Cost: a thunk is a function Cranelift compiles, about 200,000 instructions each on the bench instrument. Doors exist only in programs that load `Std.Async` (or use `par` / `compute`); `empty` must not move. One thunk per signature per machine; the unit's record states the cost on the rows that have tasks.

### Pending, with no owner once the setup ends (assign them)

- **Before CP-0 passes:** `Script` tests in `eml_sched/tests` of a foreign END and a foreign exit code with a task suspended, under Miri and TSan (§11.1); the one-code-generation-unit measurement of both gates between 3033068c and the tip, with build times (§14.5), put to the user with a recommendation; whether `eml_sched` should offer anything for building a `Worker` in unit tests, or `Worker`'s cold part should not need a core (§10.7; my leaning: change nothing in `eml_sched`).
- **At JT-8:** read `par.rs` for the §16.1 shape (safe functions that dereference a raw pointer), and read its `unsafe` independently of the unit's reviewer (the second sampled read).
- **Before JT-17 leans on them:** the two pins of JT-1 (`placement::heap_stores_have_three_sites`, the dominance pin) read against 01 section 11.8's rule that native code writes a count inline only to an object shown to be local; the review of JT-1 rejected two findings on their strength (R-2, Q-1), not closed (§8.5).
- **At the Close:** roadmap notes: `park` kept out of line saves 7 instructions per large free (§13.3); D-15's count corrected in 00; D-23 gains the sentences on the shorter gate and on G-R; the whole stage's measured bench table beside the displaced rows; benchmarks.md's tables re-measured on this machine; the ten `placed` / `placed_jobs` restatements decided at CP-0's re-read (any drop beyond 7.4.4 is kind 1, the user).

## 3. The checkpoints, as checklists

Each can be run by a fresh reviewer given this file, the plan and the tip. "Read" means read the code, not the unit's report.

### At every unit (what I read in a digest)

- The reviewer's findings and the verdict on each; every **rejected** finding with its reason (a rejected soundness finding goes to the user).
- New `unsafe`: each block's `SAFETY` names a clause; the §16.1 line holds.
- `git --no-pager diff --no-ext-diff --stat <previous unit> -- crates/eml_vm crates/eml_sched/src crates/eml_rt/src crates/eml_steps`: only what the plan lists.
- The unit's `docs/spec/` text is in its commit.
- Gates: which ran here, which in CI; the sanitizer line for any new multi-worker test.
- Bench: no row over, or the G-R record; `empty`'s difference from B.
- Unit commits against 26.

### CP-0 (after JT-8): the unsafe core

1. Every pending item of section 2 above marked "before CP-0".
2. `exec.rs`: the pointer rule point by point; the Miri test and its two mutants still fail as stated; `enter`'s new arms hold nothing across `eml_enter`.
3. `par.rs`: the record `{ id, serial, parent, evv, class }` is a stack slot; `evv` saved before `fork` and restored after the join; no yield at a child boundary (every-build assert); a stop during `wait_join` ends as the fatal `Stopped`; the three entries are `shim`s; `fork`'s `g` and a job's `set_end` cite object-model.md 「evidence の3つの物体」; `reclaim_if_due` before every `share`, `Registry::start` and publish.
4. The task rows written so far against the row checklist of the plan's 7.5: `here()` and `own_driver()` only to `cells` functions; no core method that takes the registry while a row holds it; `spend()` before the driver borrow; no row waits by token; a signal park calls `Registry::watch` in the registering section.
5. The settle table against `settle`'s code, row by row; one test per row.
6. The 5.6 table: every frozen item whose consumer is this stage has its unit; the form of `Signs::stack`'s "not set" is fixed here.
7. Every `rejected` entry of every review file since JT-1; a pattern of rejections on one ground is a finding.
8. The displaced-rows list re-attributed (one per-function diff per carried row); the cap.
9. DIR-2, DIR-3, DIR-4 greps of section 1; K-3: `crates/eml_sched/src` differs from the base only in `config.rs`, `core.rs`, `run.rs` (A-1) and `sequence.rs` (one doc comment).
10. The implementers' lists of "what I wanted that `eml_sched` does not give": this is the last cheap point for such a request, and each one is a stop for the user.
11. Full gates: `cargo nextest run --no-fail-fast`; every Miri line in both models; every TSan and ASan line; `cargo verus verify` of `eml_rt` and `eml_steps` after `cargo clean -p`; CI green on the tip.

### CP-A (after JT-15): every row at one worker

1. `rows::the_rows_are_partitioned` has its final counts; no row is refused but blocking C.
2. Each row group against C1 to C4 of `cells` and JG-6 / JG-7: values crossing workers (`Chan`), lent memory (`Stream`, `Net`: the buffer outlives the operation; `RawBuf`), `compute` (`fork_cell`, `transfer_back` and `retire_worker` under the task's ID), pinned starts and the gate (`open_gate` / `release_gate` with no registry guard held).
3. The seed budget: the three yield answers behave as section 2 says; `ui::a_seed_reorders_two_ready_tasks`.
4. The main worker: measured at its first item; a too-small thread is SC-4's error; `GateHost`'s implementer drops its driver borrow at once.
5. Restated tests: each against its VM original (same name, same expectation); none restated with another value.
6. 「VMとの違い」 in native.md has exactly five items; every `-- native: skip` mark names item 1.
7. Items 7 to 11 of CP-0 again. The unsafe sample: one row unit's `unsafe` read independently (take `Chan` or `Stream`).

### CP-B (after JT-17): N workers and the end of a run

1. Adversarial on concurrency: what two workers can touch at once in `eml_nrt` (the `argv` defect of §17 is the model: look for any other state reached through a shared structure such as `Entrances`, `Tables`, `Image` that is written during a run).
2. A stop at N workers: every running worker is cut through `eml_fatal`; no frame with a destructor is crossed; the naming rule; the flush.
3. `exit` under a task and under a job at N workers; a panicked entry at N workers (only that worker's `Ctx` is leaked).
4. The stress test `stress::par_at_eight_workers_checked` on its CI line; census over every heap.
5. TSan in full on the native task tests; compiled-program tests assert schedule-free facts only.
6. Blocking C (JT-16): T16's two rules; pins taken before `pool::submit` and dropped by the job after C returns; a job writes through a pin only an object no root reaches and with no scanned field; the abandoned-call test under ASan.
7. Items 7 to 11 of CP-0 again. The unsafe sample: `rows/blocking.rs`.

### The Close (JT-22)

1. The plan's S-1 to S-19, each by its command.
2. A fresh whole-branch review for soundness (the plan asks for Fable: with the user's OK), its findings closed or recorded as roadmap items.
3. 5.6 has no empty cell; `git diff --stat 3033068c -- crates/eml_vm` equals the K1 table; the ledger has no unclassified row.
4. Bench: tables re-measured here; the whole-stage table and the displaced rows in the Close message; `empty`'s final difference.
5. The Close's roadmap notes of section 2; the per-seed counts of H-9 (fewer than half of the `run/async/` files with `reorders > 0` is reported to the user before the Close).
6. The plan file deleted; the stage's name in no document outside `docs/plans` and `docs/reports`; `handoff/jit-tasks` refreshed.
7. The merge to `main` and its push are the user's.

## 4. The riskiest units, and where a Fable advisor is most likely to be needed

Ordered by how much unchecked `unsafe` reasoning each carries.

1. **JT-8 `par`.** The native frames become the join stack; the fatal path crosses an open join; `evv` ownership sits in a frame record that a `longjmp` cuts. No tool checks the generated sequence (TSan does not see generated code). Ask for a Fable advisor on the design of the three entries before the code, not only on the diff.
2. **JT-7 `Run a task natively`.** The largest unit: `enter`'s duties meet real rows for the first time, ten park rows land at once, and compiled code first enters a task through the doors (section 2, "The doors": the plan's first stub design was wrong in two ways that only a compiled task shows). Split it if the diff cannot be reviewed against the row checklist. A Fable review is worth asking for.
3. **JT-16 blocking C.** Memory lent to a pool thread through `PagePin`, with a task that can be cancelled meanwhile and a run that can be abandoned. My rulings at sched-core (SC-14, CP-B, SC-17) are in direction.md's log; the conditions are in the plan's H-5.
4. **JT-11 channels and JT-14 `compute`.** Words cross heaps: `share`, `reclaim_if_due`, `transfer_back`, `retire_worker` under the right ID. A mistake here is a use of an object under the wrong owner, which only the checked mode's audits and Miri scripts catch.
5. **JT-12 / JT-13 I/O rows.** Lent buffers and `own_driver` (an `unsafe fn` whose borrow may reach the driver only through `cells`).
6. **JT-4 limits.** The stack limit has one writer and three classes; a wrong class turns a catchable `ResourceLimit` into a stop or the reverse; the margins against the guard page (the reviewer of JT-3b stated what bounds a frame: Cranelift's inline probestack, rustc's probes, the largest frame about 1.5 MB).
7. **JT-17.** No production code is expected. If the wave needs a change in `eml_sched`, that is a stop for the user.
8. **JT-18.** Per-OS thread and signal-mask code that this machine cannot run: CI is the only executor for macOS and Windows.

What this stage's history says about where defects were found: none by an implementer's own tests; most by a fresh reviewer reading contracts against callers (`settle` reading heaps a driver might hold; the shared `argv`; an unstated premise of `Trusted::new`), two by the bench gate. Keep reviewers fresh and give them the diff and the contracts, not the implementer's conclusion.

## 5. What in the plan assumes the old arrangement, and what to do instead

| Plan text | Assumes | Replacement |
|---|---|---|
| 7.1's column "Fable" on 14 units; "a unit marked Fable is not committed on another review alone" | a Fable reviewer per unit | The user's new mode has Opus reviewers by tier. For the units of section 4 (JT-4, JT-7, JT-8, JT-11, JT-12, JT-13, JT-14, JT-16) ask the user, unit by unit, for a Fable review of the staged diff, because CLAUDE.md's soundness rule still asks for a strong advisor before a soundness fix is settled. Where the user says no: two independent Opus reviews, each given the contracts (`# Safety` texts, the plan's 7.5) and this file's checklists, and the unit's `unsafe` listed for the user in its record |
| 9.1 "the Steward judges each finding" | a Steward | The orchestrator judges; a soundness finding it would reject goes to the user with the reviewer's text |
| 9.3 the Fable-limit fallback | Fable roles | void |
| 9.4, 9.6 "escalate to the Architect"; amendments classed (t), (d), (u) | an Architect | (t) tooling and wording: the orchestrator applies and lists them. Everything 9.6 names (a JG or S that cannot be met; a frozen item of `eml_sched`; `cells.rs`, `park.rs`, a kernel; a restated test needing another value; a new trust row, crate edge, feature, `unsafe impl` or `surface.rs` reason; a file entering or leaving 5.4; `eml_vm` beyond K1; vm.md beyond a false sentence; `eml_rt`; a ledger row "dropped"; a new settle row) is a **stop for the user**, with the question written as a short file and, for soundness, a Fable advisor asked for with it |
| 9.2 checkpoints "the Critic; the Architect" | both | section 3's checklists, run by a fresh reviewer (Fable with the user's OK, else Opus), and the result shown to the user before the next unit starts |
| 9.7 "a disagreement between the Architect and the Steward" | both | void; the rest of 9.7 stands (a push or merge of `main`, kind 1 or 2 outside 7.4, a major soundness problem, more than 26 unit commits, the Windows GUI check) |
| JT-22 "Critic; Architect; Steward" | all three | the Close checklist of section 3; S-19's whole-branch review with the user's OK |
| "adopted per the user's standing rule" | the standing rule | ended; such items go to the user |
| "the digest" for the Architect | an Architect | keep the per-unit record in `jt/digest.md` in the same form; it is what a checkpoint reviewer and the user read |
| G-R point 4 "the Steward classifies, the Architect reads the list" | both | section 2, rule 4 |

Two habits worth keeping from the arrangement: a question is written to a file before anyone rules on it, with what was verified and what was only inferred marked apart; and no gate is passed without its raw output kept beside the record (a summary by the agent that ran it was wrong twice).
