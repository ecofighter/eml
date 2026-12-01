# jit-tasks: the Architect's deep dive before Start (2026-12-01, second machine)

Asked by the user: dig into the design where it is worthwhile and say whether any part needs redesign; and set out how I supervise the Steward. Tree: `main` = f1f843d2. Read-only; no cargo run.

Read for this: the plan's sections 1 to 5.7, 7.1, 7.2, 7.3, 9, 10.1, 11 (titles), 12; direction.md whole; `eml_sched/src/exec.rs` whole (`Exec`, `Workers`, `Env`, `Halt`); `eml_nrt/src/worker.rs`, `enter.rs` whole, `run.rs` (signature and head), `rows.rs` (head), `image.rs` (`Start`); `eml_rows/src/rows.rs` (head, the list's syntax, the `task` group, `defs`); `eml_sched/src/cells.rs` (`spend`, `reserve_send`, `reserve_recv`); `eml_sched/src/core.rs` (`spend`'s doc); `std/Async.em` 120-145, 305-390; `std/Chan.em` 74-104; stdlib.md 「操作の予算」; runtime.md 「操作の予算」; native.md 「VMとの違い」; the three crates' `Cargo.toml` edges; the planning Critic's S-3 and the re-examination's answer to it.
Not read: the row bodies of the VM (`eml_vm`), `eml_native/src/lower/`, `eml_sched/src/sequence.rs`, `drive.rs`, `fork.rs` beyond what earlier rulings cite, 7.4 and 7.5 in detail. Where a verdict rests on something I did not read, it says so. Tags: [V] read today, [I] inferred.

## 1. Verdict

**No part of the stage needs a redesign.** The architecture the plan builds (one loop and one run sequence in `eml_sched`; the engine as a factory and an `Exec`; tasks that park by handing a continuation to a row and returning to the loop, so no stack is kept or switched; native frames as the join stack; rows as `shim` entries over `cells`) is the one direction.md describes for the end state after vm-retire, and each piece has its consumer in this stage or the next. I looked for a simpler whole and did not find one; the candidates I weighed and rejected are in section 4.

**Five amendments**, none of which moves a unit boundary by force. One of them (A-1, the seed budget) changes the wording of an item the user approved with the plan, so the user decides it; one (A-5) is optional and uses the last unit commit under the user's limit of 25.

| Area | Verdict | Note |
|---|---|---|
| 5.1 JG-1 to JG-14 | keep | They are DIR-n restated with checks; no gap against direction.md |
| 5.2 Y-1 to Y-17 | keep | |
| H-1 stacks, the seat, the calling thread | keep | The thread layering of Q-2 (d) is heavy but is the user's choice and is confined to `eml_cli`; section 4, C-2 |
| H-2 `NativeExec`, the pointer rule | keep; **A-2** (a name) | The rule matches `Exec`'s contract as written in `exec.rs` [V] |
| H-3 `par` | keep | |
| H-4 task rows, `task_rows!` | keep; **A-4** (one syntax with `extern_rows!`) | |
| H-5 blocking C | keep | Not re-derived from the VM's arms (not read) |
| H-6 the settle table | keep | |
| H-7 the main worker | keep | |
| H-8 limits at the safepoint | keep | |
| H-9 the operation budget | **amend: A-1** | The planning record's premise "a row cannot yield; std yields only in `check_cancelled`" is incomplete |
| H-10 `Std.Atomic` | keep | |
| H-11 the root split | keep | `Std.Async.root` goes at `jit-repl`'s first unit, not later; section 4, C-3 |
| 5.4 file map, 5.5 surface, 5.6 table | keep | |
| 7.2 the unit split | keep; **A-3** (JT-1's tables), **A-5** (optional split of JT-3b) | |
| Direction toward vm-retire | keep; one RA extension (A-4) and one watch item (A-1's reason) | |

## 2. Amendments

### A-1 (H-9) The item budget is honoured wherever std already yields on a row's answer. For the user.

**Finding.** H-9 has every spending row call `WorkerCore::spend()` and drop the answer, with `AsyncSpendBudget` the one exception, because "a row cannot yield; std yields only in `check_cancelled`, which no std function calls" (the re-examination's D-10, answering the Critic's S-3). The second half is not so. std yields on a row's answer in three places [V]:

- `check_cancelled`: `spend_budget ()` true, then `yield_now ()` (`std/Async.em` 139-141). No std function calls it.
- `Std.Chan`'s `send_loop` and `recv_loop`: `reserve_send` / `reserve_recv` answer 3, then `Async.yield_now ()` and a retry that may not yield again (`std/Chan.em` 80-100). Every `send` and `recv` passes here.
- `io_wait` and `io_wait_until`: `op_ready` answers 2, then `reschedule ()` (`std/Async.em` 319-343). Every `Std.Net` wait passes here.

In `cells`, answer 3 is decided before any reservation is made (`reserve_send`: `if self.spend(me, yields)? { return Ok(3) }`, then the reservation) [V], so a row that answers 3 for another reason, before it calls `cells`, holds nothing.

**Why it matters.** Under H-9 as written, a native seed changes the schedule only through `Policy::pick` and through checkpoints a program writes by hand; the Critic's S-3 said so and the plan accepted it as a stated limit (section 11 item 7). At vm-retire the VM's preemption goes, and the native seed runs become the only schedule exploration the `async/` tests have. Channels and socket waits are where the interleavings that matter are; they should not be left out when std already has the yield there.

**Amendment.** H-9's first bullet becomes:

> - Every spending row calls `WorkerCore::spend()` once, before it borrows the driver. A row whose answer std already turns into a yield gives that answer also when `spend()` answered true: `AsyncSpendBudget` answers "the cell's budget ran out, or `core.spend()`"; `ChanReserveSend` and `ChanReserveRecv` (the rows behind `reserve_send` and `reserve_recv`), when `core.spend()` answered true and the row's `yields` argument is true, answer 3 without calling `cells` (no reservation is held: `cells` itself decides 3 before it reserves); `AsyncOpReady` answers 2 in place of 0 under the same condition only if JT-12 shows that this changes nothing `cells` counts for the wait, and is otherwise left as it is, with the reason in native.md. Every other spending row drops the answer. After answer 3 std yields and retries with `yields = true` in a new item, whose budget is drawn anew; the row can answer 3 again only if that item's budget is spent at its first `spend()`. The retry after a wake passes `yields = false` [std/Chan.em `send_loop`, `recv_loop`] and is never answered 3 for the item budget. (Corrected 2026-12-02 on the start Critic's B-1: the first form of this sentence said the retry after a yield passes `false`, which std does not do.)

and its second bullet: "native seed coverage is the ready-queue order, the channel fast paths, (the `Std.Net` waits if JT-12 keeps them,) and the checkpoints a program writes."

No std file, no row signature, no `cells.rs` line and no frozen item changes; under `InOrder` the item budget never runs out, so every run without a seed is byte-identical to the plan's. Units: none added (JT-9, JT-11, JT-12 each carry their row). Tests: `ui::a_seed_reorders_two_ready_tasks` stays; JT-11 adds one stand-in test that a seeded budget makes `reserve_send` answer 3 before it reserves, with the mutant "answer 3 after the reservation" killed.

Cost to state: under a seed the task budget of stdlib.md 「操作の予算」 is refilled at the extra yields, so its positions differ from the unseeded run (the Critic's S-3 objection to joining the two budgets). That is a property of seeded runs only, and stdlib.md says it in one sentence at JT-11.

**What it changes among the approved items:** section 11 item 7's wording ("native seed runs cover the ready-queue order and the checkpoints a program writes itself") gains the channel fast paths; "the VM's preemption inside an entry has no native counterpart" stays true. 7.4 is not touched: seeded runs are compared on schedule-free fields only. **The user says yes or no; on no, H-9 stands as approved.** Not verified by me: the names of the rows behind `reserve_send` / `reserve_recv` and `op_ready`, and what the VM's arm does around answer 2 (JT-11 and JT-12 read the arms before they write the rows; a surprise there comes back to me).

### A-2 (H-2, 5.4) `image::Start` is not renamed `Program`

`Program` is already the public name of the Core IR program and of the LIR program (`eml_core_ir::Program`, `eml_lir::Program`) [V], and this very stage adds `Program.root` to both. `eml_native` names the LIR type and would name the `eml_nrt` one in the same files; the plan itself writes "with `Program.root` set, `main` is the start function" a line after "`Program` (today's `image::Start`, renamed)". The rename is needed (the scheduler has `sequence::Start` [V]); the new name must not be one another crate on the engine's path already exports. I suggest `image::Launch`; the Steward may pick another free name. Mechanical in the plan and in native.md 「`Image`」; no unit moves. Nothing for the user.

### A-3 (JT-1) The tables later units read are committed, not kept only in `.git/nc-keep/jt/`

JT-1's deliverables decide what JT-6 to JT-17 do: the per-test classification (322 tests), the UI-file-to-row-group matrix (183 files), the "101 rows to unit" table, the K1-b file list. The plan puts 7.4.4's classification into the plan by amendment and leaves the rest as tables in `.git/nc-keep/jt/`, an unversioned directory on one machine. This stage has just lost the sched-core records that way (F-2).

Amendment: every JT-1 table that a later unit's Work, Tests or Completion line reads is an appendix section of the plan file itself, in JT-1's commit (the plan is deleted at the Close, so nothing outlives the stage). `.git/nc-keep/jt/` keeps only working files: briefs, reviews, gate outputs, the throwaway harness. JT-1's Completion line is unchanged in its file list. Nothing for the user.

### A-4 (H-4) `task_rows!` takes its rows in `extern_rows!`'s syntax; direction: the two lists become one at vm-retire

Today the shared list `extern_rows!` in `eml_rows` holds every row's body in one text for both engines, and its `task` group is names only, because the VM runs those rows as its own arms [V: `eml_rows/src/rows.rs` head and line 580 on]. The plan's `task_rows!` in `eml_nrt` is then a second list. That is right for now: the native bodies need `eml_nrt`'s `TaskCx`, and `eml_rows` must not name it. At vm-retire `eml_rows` is merged into `eml_nrt` (direction.md section 1), and two row lists in one crate would be the leftover.

Amendment to H-4, one sentence: "A row of `task_rows!` is written as a row of `extern_rows!` is (`fn Variant(cx, a: kind, ..) -> kind { body }`, the same kind tokens, the entry made by the same helper macros of `rows.rs` and `entries.rs`); the `spends` mark is the only addition." Then the merge at vm-retire is a move of text into the `task` group. direction.md RA-12 gains that item. Nothing for the user.

### A-5 (JT-3b) Optional: split the swap from the task and job items

JT-3b carries, in one Fable-reviewed commit: the swap of the run path onto `sequence::run` (the seat, the pointer rule, the settle table, the deletions, the bench gate), and `enter`'s duties for `Item::Entry` and `Item::Job` with their stand-in tests and the three stubs. The first half is what every existing native test and the bench gate judge; the second half has no compiled consumer until JT-7 and JT-8. If the staged diff of JT-3b is too large to review point by point against H-2 (the Steward judges that when the implementer reports), it is split: JT-3b `Run native code on the scheduler's run sequence` (root items only; every existing test green; the gate), JT-3c `Enter task and job items` (the `Entry` and `Job` arms, the stubs, the RA-16 mutation tests), both Fable. Cost: one more unit commit. With JT-1b that is 25, the user's limit and not over it; it leaves no room for another row, so the `.#cross` Apple target then rides as a follow-up, not a row. Default: no split, as the plan has it. For the user only as information (the count).

## 3. The direction toward vm-retire, checked against this plan

- DIR-1 (native only): the one VM-shaped name the stage adds is the test helper `eml_native/tests/common/vm_names.rs`; it is a test file with a deletion date (VR-2, in section 12). Accepted.
- DIR-4, DIR-9, DIR-11: as the plan's JG-2, JG-11 and the settle table; nothing to add.
- DIR-14: the restated tests are one ledger row with VR-2; the native task rows duplicate the VM's arms until VR-4, which the ledger's rule rows cover.
- RA-12 (vm-retire's list) gains A-4's merge.
- Watch item for `jit-repl` and vm-retire, from A-1: after vm-retire the seeded native runs are the only schedule exploration of `async/`. JT-22's per-seed counts are the first measure of what they reach; if they are thin even with A-1, the answer is more yield answers in std (a std change with kind 2 consequences), decided at `jit-repl`'s planning, not here.
- The bench port (my ruling of today, section 5 of the start rulings) moves the machine of record; nothing in the direction depends on the machine.

## 4. Redesign candidates weighed and not proposed

- **C-1 Put the native task bodies into `eml_rows`' shared list now** (one row list from this stage on). Rejected: `eml_rows` would hold 101 bodies that only one engine can expand and that name `eml_nrt`'s types, and the VM's `defs` would have to skip them; A-4 gets the same end state at the point where the crates merge anyway.
- **C-2 Choose the seat by the program** (a run whose code reaches no pinned start and no `Gui` row runs merged, with the calling thread as worker 0, saving the idle main worker). Rejected: the run's shape would depend on a whole-program fact, two shapes would need the whole N-worker test wave, and Q-2's large-stack thread would still be needed for worker 0. The idle main worker costs one parked thread.
- **C-3 Split the REPL's input entries in JT-2 as well and delete `Std.Async.root` now.** It would leave one mechanism instead of two, and it removes a function that cannot work natively (the native `root_result` does not wait). Not proposed for this stage: it widens the K1-b change from the VM's run entry to its REPL path and adds a kind 2 list over the transcripts, for a consumer (the native REPL) that is the next stage. Direction: it is `jit-repl`'s first unit, and `Std.Async.root` is deleted there, not kept beside the split.
- **C-4 Collect inside an item after all** (undo A-2 of the planning rulings, to match the VM). Rejected again: collected completions only make tasks ready, and no task runs before the item ends on either engine; what differs is forwarded submissions and the unheard-signal rule, both stated in native.md, against a second place where the loop's steps run.
- **C-5 Move the N-worker wave (JT-17) earlier.** Not needed: the second worker is already exercised where it first matters, with stand-ins (JT-8 `par::a_taken_child` under TSan, JT-11's value crossing two heaps under Miri and TSan, JT-3's `end::` rows); JT-17 is the wave over compiled programs.

## 5. Supervising the Steward

The user's chain: the Architect keeps the direction consistent across the program and supervises the Steward; the Steward drives the plan and supervises the Opus and Sonnet agents that carry out units. The orchestrator relays. What follows is beyond the checkpoints (CP-0, CP-A, CP-B, the Close) and the 9.6 escalations, which stand.

**What the Steward brings to me, and when.**

1. *Every plan amendment, before it is applied.* One line each: the section, the old and new text, and its class: (t) tooling or wording, (d) touches section 5, 7.4, 7.5 or a JG-n, (u) touches section 11 or 9.7. I answer (d) and (u) before they are applied; (t) is applied and listed, and I read the list at the next digest. An amendment the Steward classed (t) that I find is (d) is reverted until ruled.
2. *A digest after every unit commit*, at most a page, written to `.git/nc-keep/jt/digest.md` (appended): the unit and its commit; the reviewer's findings with the Steward's verdict on each, every **rejected** finding with the reason; every place the implementer wanted something `eml_sched` does not give; every new `unsafe` block's contract clause; files touched outside 5.4; gates run, by whom (this machine or CI) and their results; the count of unit commits against 25; what is owed (`owed.md`).
3. *At once, without waiting for the digest:* a soundness finding of any reviewer, accepted or rejected (CLAUDE.md: not decided on the implementer's or a reviewer's judgment alone); a restated test that needs another expected value; a gate that cannot run or that was replaced by another party's run; a unit that is about to be split, merged or reordered; a disagreement with a reviewer the Steward cannot settle; anything that would be told to the user.
4. *Before each Fable-marked unit starts:* the brief, if it differs from the plan's Work line in more than tooling. I do not approve briefs as a rule; I read the ones that differ.

**What I check, and when.**

- *At each digest* (so after every unit, before the next Fable-marked unit starts): the rejected findings and their reasons; the amendments list; the DIR greps that are cheap on the tip (DIR-2's `eml_vm` diff against the K1 table, DIR-3 and DIR-4's greps, K-3's `eml_sched/src` diff); that the unit's docs landed in its commit (DIR-13). I answer "no objection" or a ruling in `JT-architect.md`; silence is not consent for a (d) or (u) item.
- *Sampling:* for two units before CP-0 (JT-3b and JT-8) and one between each later pair of checkpoints, I read the staged diff's `unsafe` and its `# Safety` texts myself, independently of the unit's Fable reviewer, and compare with the review. A divergence is a finding about the review, not only about the code.
- *The Steward's delegation:* that each unit went to one implementer with the plan's reviewer class (no Fable-marked unit committed on an Opus review; Sonnet only for work the brief specifies exactly: mechanical renames, restating a test against its original, table filling), that reviewers were fresh agents given the diff and not the Steward's conclusion, and that no two agents built at once. The digest's gate and review lines show this.
- *Direction drift:* at each checkpoint, as before, plus a re-read of direction.md's "End state" against the tree; a drift found between checkpoints through a digest opens a ruling at once and does not wait.
- *The Steward's own rulings:* at CP-0 I read every review file's `rejected` entries (the Critic does too); a pattern of rejections on one ground is a question to the Steward.

**What I do not do.** I do not review every unit, write briefs, judge ordinary review findings or run gates; those are the Steward's and the orchestrator's. I do not change the plan's text myself; I rule, and the Steward applies. When the Steward and I disagree after one exchange, it goes to the user (9.7), with both positions in a few lines each.

**Standing answers the Steward may rely on without asking:** today's rulings (F-1 to F-6, the bench port), A-2 to A-4 above, and every [A] line of the plan. A-1 waits for the user; A-5 is the Steward's call.

## 6. For the user

1. **A-1, a yes or no:** let a native seed also force a yield at the channel fast paths (and the socket waits if they fit), where the standard library already yields on a spent budget. It strengthens the schedule exploration that will be the only one left after the VM is removed; it changes one sentence of section 11 item 7 and nothing in a run without a seed. On no, the plan stands as approved.
2. Information: no redesign is needed. Four small amendments go to the Steward (a type name, JT-1's tables committed in the plan, one row syntax for the two row lists with their merge at vm-retire, and an optional split of the swap unit that would bring the unit commits to 25 of 25).
