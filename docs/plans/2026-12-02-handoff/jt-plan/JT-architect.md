# jit-tasks: the Architect's rulings on the re-examination (A-1 to A-6, section 4)

2026-12-01, tree at 07743df6 (`Close sched-core` on `plan/sched-core`; the merge to `main` waits for the user). Read: `jt-plan/JT-reexam.md` whole; `eml_rt` `Ctx::heap_mut`'s `# Safety`; `eml_sched/src/fork.rs` `fork`'s `# Safety`; lir.md R-16; direction.md RA-16, DIR-4, DIR-7, DIR-9. No cargo run, nothing in the repository touched. Tags: [V] read by me today, [S] the re-examination's reading, [I] inferred.

Nothing here is a question for the user. Q-1 to Q-3 of the re-examination are the user's; my view on Q-1 is (a), one stage.

## A-1 `WorkerCore::set_stack` and `Signs::stack`: accepted, additive

- Added to the frozen types in U-4: `WorkerCore::set_stack(&self, base: usize, top: usize)` and `Signs::stack(&self, k: u32)`, which returns the pair and lets a reader tell "not set" (an `Option`, or the form `current` uses for "no item"; the Steward picks one and it freezes at CP-0).
- Class: safe. They store and read two integers; no `unsafe` operation in or under `eml_sched` relies on them.
- DIR-7 applies as to `current` and `phase`: no scheduling decision reads the pair. The accessor joins the placement test `the_hooks_decide_nothing`.
- DIR-9: the reader is `native-prof`, more than one stage away. It is admitted as a hook of the approved design (01 section 11.1, G-22, the approved plan's JT-3), beside H-2 and H-8; DIR-9's exception list names it (direction.md). The test that reads it from another thread (G-22) lands in U-4.
- Nothing else of the freeze record changes. `sc/cp-b.md`'s record is not edited; the jit-tasks plan lists the two items as "added at U-4 by `jt-plan/JT-architect.md`".

## A-2 An item lowers NOTICE at a safepoint; nothing is collected inside an item: accepted

Why it loses nothing [S, consistent with the rule ruled at SC-6 S-1 and SC-11]: the loop's inbox fact is NOTICE, or a notice in the worker's own inbox, or "this worker ran an item and the mail has an item". A send puts the notice in the inbox before it raises the bit; the relay pushes the mail before the bits; and the item that lowered the bit is itself what makes its worker owe the mail a look. So after the item the loop takes `Inbox` whether or not the bit is still up.

Why "no collect inside an item" is the rule and not a shortcut: `drive` is the one loop and `WorkerCore::collect` is its private step (DIR-4); an entry that collected would run completions, and with them ready-queue pushes and host rings, under native frames, which is a second place where the loop's steps happen.

runtime.md 「workerのループ」, one paragraph (English draft, through PLaMo; written in the unit that lowers the bit, U-3):

> An item may lower its worker's `NOTICE` at a safepoint, and it collects nothing. The loop does not need the bit after an item: a notice is in the inbox before its bit is raised, and a worker that has run an item looks at the mail. Inside one item no completion is collected, no operation another worker forwarded to this worker is submitted, and no relayed signal is delivered by this worker; they wait for the worker's next `Inbox`. A long item therefore delays the I/O its worker hosts.

native.md says the same from the engine's side where it describes the safepoint.

One duty for U-1 (not a condition of the ruling): state whether vm.md gives the VM a collect inside a running task. If it does, native.md 「VMとの違い」 names the difference in that sentence, and any UI file whose output depends on it is listed for the user as a kind 2 item.

## A-3 Swap the `evv` out before `fork`: accepted, with what the swap does not do

Order: `eml_nrt_fork` first saves the parent's `evv` into the frame record with `switch_task((), parent)` (the ID stays the parent's, which `fork` requires [V: its `# Safety`: "under the forking parent's ID"]), then calls `fork`. At the `share` the `Ctx` holds only `()`, so no word the `Ctx` holds is in play, and the left child needs the empty `evv` anyway.

What the swap does not discharge. `Ctx::heap_mut`'s `# Safety` names the objects that must not be shared "until they are done with": the evidence that `ev_take_state` / `ev_set_state` use and the entry table of `ev_set_clause`, which need a positive rc [V]. The parent uses its `evv` again after the join. So `fork`'s clause "`g` reaches no object that `heap_mut`'s `# Safety` keeps from `share`" is a fact about what the child's closure can reach, and it is exactly as true with the `evv` in the record as in the `Ctx`. lir.md R-16 is about the timing of `share`, not about this [V]; I did not find the sentence that states why a `par` child's closure reaches no such evidence.

Required of U-12 (the `par` unit), before its code is reviewed:
1. It cites the rule the VM's `par` rests on for this fact (the LIR is the same for both engines, so the ground is the same), by section.
2. If no document states it, the unit stops and the question comes back to me with the VM's fork path; it is then a soundness question about `par` on both engines, not a native one.
3. native.md 「`par`」 gets one sentence: the `evv` is saved in the frame record before the fork and put back after the join; the record owns that reference; on the fatal path the record is cut with its frame and the reference is not released.

## A-4 The settle table's row 3 (`exit` under a task or a job): accepted as written

`Stopped { Cause::Halt }` with no error in that worker's `Retired` and `Outcome.exit == Some(n)` is a finished run with exit code `n`, no end check, as the scheduler's own `end::exit_from_a_peer` has it. It is the same rule as a run whose `main` ended with `exit` (ledger row 2: abandoned, nothing swept, the end slot holds the code). The first recorded stop decides: an error another worker records later is not reported, and an error recorded earlier wins over a later `exit`.

The whole table is the engine's and goes into native.md 「実行の始めと終わり」 in U-3. Its fourth row (a `Halt` with neither an error nor an exit code) stays an internal error; it is the row a wrong `NativeExec::enter` would reach.

## A-5 One policy type, `Seat::Separate` for every native run of this stage: accepted

- `WorkerCore<Standard>` is the engine's only core type. `Standard` already selects in-order or seeded from the configuration (RA-6); no policy type is added in `eml_nrt`, and none for tests (the re-examination's T-2 is right: interleavings are scheduler rules and are tested in `eml_sched/tests`).
- Every native run of this stage is `Seat::Separate`, as `eml_vm::execute` is. The forcing is in one place on the engine's side of `eml_nrt::run`; `eml_nrt::run` itself honours `config.seat`, so `jit-repl` opens the merged seat by not forcing it, with no change to `eml_nrt::run`. A branch in `eml_nrt` that exists only to refuse the merged seat is not written.
- If the forcing site needs `Seat` named in `eml_native`, `eml_nrt` re-exports it as a type of its public signature; `nix/crate-graph.sh`'s table follows in that unit.

## A-6 DIR-9 for the frozen items: the list is made at U-1 and confirmed at CP-0

U-1 writes the table "frozen item of `eml_sched` -> consumer (unit) -> test", for every row of the freeze record. Rules:
- An item whose consumer is this stage has a production caller in `eml_nrt` by `Close jit-tasks`.
- `Scripts::lending`, `Workers::session` and the merged seat are `jit-repl`'s. `Start.driver` is this stage's (the restated tests on an injected driver at one worker pass it through the native helper).
- An item with no production caller at `Close jit-repl` is deleted at that Close. It is not carried further.
I confirm the table at CP-0's direction check.

## Section 4, as far as direction goes

| # | Proposal | Ruling |
|---|---|---|
| R-1 | The swap first: one unit replaces `eml_nrt::run`'s body by the factory over `sequence::run` | **Accepted, and it is the reading of DIR-4 I want**: no second run path exists for any unit. Conditions: the unit records `bench/native.sh` and the `nrt_bench` rows before and after (every native run now starts a worker thread and, in the separate seat, a monitor thread); the native gate of 00 D-21 (f) applies; a Fable review, because `NativeExec`'s call around `eml_enter` (the re-examination's S-1) is checked by no tool |
| R-2 | Vertical slices per row group, acceptance driven by `lowering` | **Accepted.** Each slice is DIR-9 in small: bodies, entries, lowering, the UI files it turns on, its restated tests. One predicate decides acceptance (M-3); no second list |
| R-3 | `Worker` not generic, no child stack, `TaskCx<'a, M>` | Accepted; it is RA-16 |
| R-4 | "N workers" is a test wave, not code | Accepted. If the wave needs a change in `eml_sched`, that is an escalation, not a fix in the unit |
| R-5, R-6 | `Std.Atomic` and the root split as their own early units | Accepted. The root split touches `eml_vm` under K1-b and is the only unit that does so for an IR change |
| R-7 | Each sanitizer line in the unit that adds its tests | Accepted |
| R-8 | `Session::compile_native` deleted if it only forwards | Accepted (DIR-9: no pass-through) |
| R-9 | One table macro for the task rows | Accepted, under `eml_nrt`'s standing invariants: the macro emits each entry and its descriptor row as `entries!` does; nothing on the run path dispatches over the table; no `#[used]`; `Checked` is named only in `mode.rs`; the "spends" mark is on the row, so fast and checked code spend at the same rows |

### One change to the order: `par` before the I/O row groups

U-12 (`par`) moves to directly after the first `Async` slice (after U-7, or after U-8 if the Steward wants the channel rows first). The test `par::a_join_wait_with_a_compute_and_a_task` moves to the later of that unit and U-10.

Why: `par` is where the native frames are the join stack (RA-16), where A-3's question lives, and where the fatal path crosses an open join. Its review can change `NativeExec`'s call and the frame-record convention, which every later slice builds on; found after eleven units, such a change is paid eleven times. It depends only on job items, which the swap already has. CP-A's definition (every task row lowered at one worker) is unaffected; `par` at one worker simply arrives before it.

If the Steward finds a dependency that prevents this, the plan states it and keeps U-12 where it is; no further ruling is needed for that.

## Other points of the re-examination I looked at

- H-9 (a spending row drops `spend()`'s answer; the budget row reports it): the engine's, consistent with runtime.md. No ruling needed.
- H-6 (`Halt::Panicked` does not flush): right; a heap that may be mid-operation is not read (RA-3).
- S-3 (nothing fallible in `on_worker` outside `run`): right, and it is DIR-11's abort rule seen from the engine.
- S-5 (`Engine::end` over every retired heap in one call): required by DIR-11 R2; the one-heap form goes.
- H-5: as my rulings of SC-14, CP-B and SC-17; the condition "an object with no scanned field" for a job that writes through a pin is accepted into JT-10's contract.

## direction.md

DIR-9's exception list; RA-17 (new: no collect inside an item; an item lowers NOTICE); RA-16 gains the `evv` order; one log line.

## Additional checks

- [V] `Ctx::heap_mut`'s `# Safety` (which objects stay unshared, and that the `Ctx`'s words are not released or rewritten); `fork`'s `# Safety`; lir.md R-16's text.
- Not checked: `eml_sched/src/run.rs` and `core.rs` for the inbox fact as cited (I rely on my SC-6 and SC-11 rulings and the re-examination's line numbers); the VM's fork path; what a `par` child's closure can capture under evidence passing; the re-examination's sections 5 and 6 beyond the order of units.

---

# After the Critic (`jt-plan/JT-critic.md`): B-1, B-2, S-8, S-11

2026-12-01. Read: the Critic's B-1, B-2, S-1, S-8, S-11 and nits; `eml_sched/src/sequence.rs` 186-200 (the two refusals). No cargo run. Tags as above.

## B-1: accepted. A-5 is replaced; A-6's sentence on `Start.driver` stands because of it

The Critic is right and I accepted two things that cannot both hold: `sequence::run` refuses an injected driver unless the run has one worker and the merged seat [V], and I ruled every native run separate while calling `Start.driver` this stage's.

**A-5, replaced:**

- `WorkerCore<Standard>` is the engine's only core type; no policy type in `eml_nrt`, none for tests. (Unchanged.)
- A native run of this stage is `Seat::Separate`, **except a run with an injected driver, which is one worker in the merged seat**. The seat is chosen in one place on the engine's side of `eml_nrt::run` (separate, unless the caller came through the native `with_driver`, which is an `unsafe fn` under lir.md R-3). `eml_nrt::run` honours `config.seat` and has no branch on why.
- In the merged seat the calling thread is worker 0. `eml_nrt::run` measures the calling thread's stack before it calls `sequence::run` and gives that worker its limit from the measured pair; the same measurement serves the main worker in the separate seat. So the calling-thread query is needed from the swap on: it moves into U-3 (the Critic's S-1), and U-4 keeps the rest of `stack.rs` and the limit classes.
- The native test helper runs injected-driver tests on its own sized thread. A test of "the calling thread's stack is too small" sizes its own thread (N-5).
- What stays `jit-repl`'s: a session (`Workers::session`, `Scripts::lending`, a caller's `Ctx`). The merged seat itself is no longer deferred; it exists in this stage for exactly one case and is tested through it.

**A-6:** unchanged. `Start.driver`'s consumer is this stage: U-1 lists the 13 `with_driver` sites by test (`api.rs` 2, `ffi.rs` 1, `io.rs` 8, `signal.rs` 1, `seat.rs` 1 [S: the Critic's grep]) with the unit that restates each; the `HoldingDriver` tests land with the I/O rows (U-9), since they are the lent-memory tests of those rows.

`eml_nrt/tests/run.rs`'s 14 tests call with the default (merged) configuration [S]. They stay merged and run on a thread the test sizes; that change and the fate of the two stack tests are listed by name in U-1 (the Critic's S-1).

direction.md RA-17 is corrected to match.

## B-2: accepted as the Critic states it. The shape (V) as written is not built

`ctx.runtime` is a raw pointer taken once; a later `&mut worker.core` made through the owner (a `Box` deref, or `&mut` of the struct that holds it) is a fresh unique borrow that invalidates that pointer under Stacked Borrows, and the next entry then uses a dead pointer. My acceptance of R-3 and of "a Fable review of the one function around `eml_enter`" looked at `enter` only; the conflicting borrow is made in `with`.

Rule for U-3 (in the plan, and reviewed by Fable):

1. Every access to the `Worker`, its core and the `Ctx`, by `Exec::with`, by `Exec::enter` and by every entry, goes through a pointer derived from the one `*mut NativeExec` the `run` callback received. `ctx.runtime` is set from a pointer derived from that same pointer (`addr_of_mut!`), once, before the first item, and cleared by a guard when `run` returns.
2. While `ctx.runtime` is set, no reference to the owner exists: no `Box` deref, no `&mut NativeExec`, no `&mut` to the struct that contains the `Worker`. If the `Worker` is boxed, the box is turned into a raw pointer (`Box::into_raw`) before the pointer is published and rebuilt only after it is cleared.
3. `with` makes its two `&mut` (the core, the `Ctx`) from field places of the raw pointer and they end when the closure returns. `enter` holds no reference at all across `eml_enter`.
4. The `Worker` does not contain the `Ctx`, and the `Ctx` does not contain the `Worker`: the entry's `&mut Worker` (from `ctx.runtime`) and its `&mut Ctx` never overlap.
5. Placement test in `eml_nrt`: in the file that implements `Exec` for `NativeExec`, `&mut *this` and `&*this` do not occur, `eml_enter` has one caller, and `set_runtime` has one setter site and one clearing site.

Test, in U-3, under Miri in both borrow models (a line of `eml_nrt`, with its budget): on a real `NativeExec`, `with`; then an entry function that succeeds (`plain`, and a `shim` whose body returns `Ok`), called directly with the `Ctx` pointer as generated code would pass it; then `with` again; then a second entry. Miri cannot run `eml_enter`, and it does not need to: the borrow pattern is the same without the stub. The re-examination's D-17 becomes "Miri runs the row bodies and the entries that do not fail".

The mutation that proves the test: `with` implemented as a reborrow through the owner (the shape (V) as first written) must fail under Miri. The unit report shows it.

## S-8: accepted

U-6 (`Std.Atomic`: fast code uses a word as an address), U-8 (`Chan`: values cross workers) and U-10 (`compute`: `fork_cell`, `transfer_back`, `Done::Cell`) are Fable-reviewed. A unit marked Fable is not committed on another review alone.

## S-11: for the user's Q-2, not mine to decide

Q-2 gains option (d) (the `eml` binary starts one large-stack thread to be the calling thread on the systems whose toolkit does not need the process's first thread; no link flag; `eml_nrt` still starts no thread) with its cost stated (macOS still needs the first thread), and the question tells the user that a pinned task gets a few MiB of stack on every OS where a worker gets 1 GiB, so a program that recurses deeply under `start_on_main` and passes on the VM can fail natively. Direction has no objection to (d): the thread is the artifact's, outside the runtime closure.

## Nits

- N-1: the stop condition of A-3 (cite the rule or stop) is carried into the executable plan's `par` unit verbatim.
- N-3: the `Finished` literal in `eml_vm/src/lib.rs` is a K1-a follow-up; the plan names the clause.
- N-7: the restated tests are a DIR-14 duplicate; U-1 names the ledger row with VR-2 as the deletion date.

## direction.md

RA-17 corrected (the seat), RA-16 gains the pointer rule, one log line.

---

# Before Start: rulings on the plan Critic's items (`jt-plan/JT-plan-critic.md`)

2026-12-01. Read: the Critic's B-2, S-1, S-7, S-8, S-13; `std/Async.em` 352-380; 00 section D D-10 in full; object-model.md 190-198 and line 1041; vm.md lines 447, 448, 602, 633, 980; `eml_cli/src/interrupt/mod.rs:93`; `eml_sched/src/fork.rs` (`fork_cell`'s `# Safety`); runtime.md SM-5. No cargo run. Tags as above.

## 1. The root split (the Critic's B-2): the handle is a value; the rows do not change

**Design.**

- `root$main : Unit -> <IO> Task a`, `root$main () = root_start (bottom main)`. It is the function `Program.root` names. It returns the root's `Task` handle.
- `entry$main : Task a -> <IO, Panic> a`, `entry$main t = <after> (root_result t)`. The entry has one parameter when `Program.root` is set, none otherwise.
- The rows `root_start` and `root_result` keep their signatures. `eml_extern`'s table, `std/Async.em`'s externs, the held-argument list of stdlib.md 「extern の境界」 and its count, and core-ir.md's row table do not change.
- `Std.Async.root` stays as it is, `root f = root_result (root_start (bottom f))`, and `entry$input$N` keeps calling it until the REPL's entries are split. The old and the new use of the rows share nothing but the rows.
- The engine calls the start function, owns its result (one reference to the handle, a `Lin` value produced once and consumed once), runs until the root scope has closed, and calls the entry with the handle. Between the two calls the handle is the engine's, exactly as an entry's result is the engine's before it is shown or released. On every path that does not reach the entry (a stop, an `exit`, a failure) it is abandoned with the heap, like every other word of a failed run; no end check runs on those paths.
  - Natively: worker 0's `Worker` holds the word between `Item::Root(Main)` and `Item::Root(Result)`, under worker 0's home ID; it never crosses a thread (DIR-10). The native `root_result` finds the scope closed, takes the result and does not wait; a root that is not closed there is an internal error.
  - The VM (K1-b, and nothing wider): its run entry calls the start function and passes the result to the entry; `root_result` waits by token as today. Both VM arms are unchanged.
- LIR: `Program.root` in the text form; a verifier rule: when `root` is set it names a function of no parameter whose result is one `obj`, and the entry has exactly one `obj` parameter; when it is not set the entry has none.

**Why not `root_result ()` with the handle gone** (00 D-10 (b)'s sketch read literally): it changes two row signatures, `std`, the held-argument list, two VM arms and their tests, and it replaces the type link through `Task a` by a second unchecked link at the entry, to remove one word that is passed once. The sketch said "JT-1 confirms this default"; this is the confirmation with the handle kept.

**00 section D D-10 (b)**, the sentence from "`jit-tasks` JT-5 splits the wrapper" to "at the head of the entry", restated (the plan's approval covers it; it is listed among the decisions the user approves with the plan):

> `jit-tasks` splits the wrapper at the wait into a start function the engine calls first (`root$main () = root_start (bottom main)`, named by a new `Program.root`, returning the root's `Task`) and the entry, which takes that `Task` (`entry$main t = <after> (root_result t)`); the engine keeps the handle between the two calls; natively the loop runs between them, and the VM follows by calling the start function at the head of its run and passing its result to the entry. The rows keep their signatures.

**What JT-1 delivers before JT-2 starts** (read-only, in the plan): the `eml_vm/src` files of the K1-b change by name; the kind-2 list (Core IR and LIR texts of programs whose `main` has `Async`; the text form; the verifier's tests); the docs that change: core-ir.md (the translate rule of the entry wrapper and the sentences at its lines 327, 337, 436), lir.md (`Program`'s text form and the verifier rule), stdlib.md 「`Std.Async`」 (the sentence "the entry function passes `main` or the input function to `root`; only the entry function calls `root`" becomes: `main`'s wrapper is the start function and the entry; `root` is called only by the entry of a REPL input). vm.md is not edited. If JT-1 finds that the VM cannot pass the start function's result to the entry without changing more than its run entry, the question returns to me before JT-2.

**Review of JT-2:** Fable. It is small, but it fixes who owns a `Lin` word between two engine calls on both engines, and every root item of JT-3 and JT-7 builds on it.

## 2. The rule A-3 asked for exists (the Critic's S-8): the stop condition is discharged

I did not find it; the Critic did, and it is exactly the rule [V]: object-model.md 「evidence の3つの物体」: a value (a closure, data, a root) reaches only retired evidence; this is a verifier rule (no closure captures a running evidence or a list); "because of this invariant, the `share` that a `par` fork calls on a value does not reach an object whose precondition asks for a positive rc", naming the evidence of `ev_take_state`, `ev_take_evv`, `ev_set_state` and the entry table of `ev_set_clause`; and "a new basic operation that publishes a value also relies on this invariant". The same is in 「基本操作の契約」 and in vm.md 「`par` の fork と join」 step 3.

Confirmed for all three words, since each is a value:
- `g` of `fork` (JT-8),
- `g` of `fork_cell` (JT-14; the same clause in its `# Safety` [V]),
- the end a `Done::Join` job item leaves with `set_end` (SM-5's clause [V]).

The plan's H-3 carries this citation in place of the stop condition; P-8 and the review lines of JT-8 and JT-14 name the three words with that section. One sentence is added to native.md 「`par`」 beside the one I ruled: "the frame record is one of the places a running `evv` is reached from, as the VM's join node is" (object-model.md's list names the VM's join node; the native record is its counterpart and is not a value).

## 3. Q-2's large-stack calling thread (the Critic's S-7)

Direction's constraints on whatever the user chooses for Q-2:

- (a) **Native only.** The VM's `eml run` stays on the process's first thread, so vm.md stays true and no VM behaviour changes (K1, DIR-13). The branch is in `eml_cli`, on the engine, and goes with the VM at VR-3.
- (b) **Default where a toolkit is involved:** the run moves to a started thread only when no native GUI backend will run on it, or when the toolkit documents that it may: never on macOS; on Linux not with the native Qt backend (the first thread keeps the run, with its smaller stack, and the docs say so); on Windows with the native backend only after the manual check of testing.md 「GUIの手での確認」 at the CLI unit, and a failure there stops for the user. With the stub backend or no GUI the started thread is used on Linux and Windows.
- (c) Accepted as the Critic states it: the first thread, which then only joins, blocks SIGINT and SIGTERM for the join; the started thread is masked as the VM's run thread is; `spawns.rs` gains both sites (K1-a, an expected value of a VM test file, listed).

Q-2's text tells the user (a) to (c) with the option.

## 4. A-2 against the VM (the Critic's S-13 item 4): yes, a difference; A-2 stands

The VM does collect inside a running task: at a safepoint that reads NOTICE it lowers the bit, runs a collect point and continues the same task [V: vm.md 「タスクとスケジュール」 lines 447, 448, 602]. Native code does not (A-2). So:

- A worker inside one item does not take forwarded operations, completions or a relayed signal until the item ends. With another worker asleep, that worker is woken and collects (the relay wakes every worker). With one worker, or with every worker inside an item, they wait.
- For signals this stays bounded in what the user can do: the CLI's handler ends the process on a second signal of a kind whose first is still pending or whose stop bit is up [V: `interrupt/mod.rs:93`]. On the VM the first signal would have reached its waiter at a safepoint and a second would stop the run through the unheard-signal rule; natively, during one long item at one worker, the second signal ends the process at once (buffered output is lost, as stdlib.md already says of that exit).
- For I/O the difference is latency: a task whose stream is hosted by a worker that is inside a long item waits for that item.

Why A-2 is not reopened: a collect under native frames is a second place where the loop's steps run (DIR-4, RA-17), and it would need `collect` given to the engine.

What follows:
- native.md 「VMとの違い」 gains an item in the unit that lowers NOTICE (JT-3), with the three bullets above in the document's own words.
- The plan lists it among the behaviours the user approves with the plan (it is user-visible: Ctrl-C with a signal waiter during a long computation, and I/O latency under a busy host), with the alternative named and why it is not taken.
- It is a kind-2 item only if a test pins the VM's behaviour: JT-1 names any `cli::`, UI or restated `signal` / `io` test whose expected value differs natively because of it; such a test is not restated with another value (K2's stop rule) but listed as VM-only with this reason.

Also from S-13: vm.md is not edited for `Finished`'s three new fields (`claims`, `join_waits`, `reorders`); runtime.md and native.md describe them and say the VM reports zeros. JT-3 does not stop on that.

## 5. The fallback while Fable is out (the Critic's S-1): my view

- (i) A unit whose review column has no Fable mark may be committed on its Opus review with the Steward's ruling owed. It is committed locally and not pushed; the owed ruling is a listed item; at most two units are outstanding that way; the Steward's findings land as follow-up commits. A unit marked Fable does not start.
- (ii) Only the next unit in order runs. No unit runs ahead of an unfinished one, and no partial unit is left in the tree.
- (iii) No. No checkpoint (CP-0, CP-A, CP-B, Close) passes while a ruling is owed or while its Critic or Architect is out, and no unit after a checkpoint starts before it has passed.

This is for the user's Q-3; (c) of that question (Opus reviewing Fable-marked units) conflicts with CLAUDE.md's soundness rule and should say so.

## direction.md

RA-16 (the citation for the three words), RA-17 (the VM difference), a new RA-18 (the root split's shape), one log line.

## Additional checks

- [V] the texts cited in sections 2 and 4; `root`, `root_start`, `root_result` in `std/Async.em`; D-10 (b)'s wording.
- Not checked: the VM's run entry and its two root arms (JT-1's deliverable); translate's entry wrapper code; whether a test pins the VM's collect inside a task; Qt's and WinUI's threading rules (stated as defaults, to be checked by hand).

---

# Start on the second machine (2026-12-01)

A fresh Architect, on the second machine (Linux, WSL2, x86_64); `main` = f1f843d2 = `<base>`. Input: `jt/start-questions.md` (F-1..F-6). Read: direction.md whole; this file; the plan's header, sections 3, 4, 7.2 (JT-1, JT-3b, the CLI unit), 7.3, 9, 10.1, 12; the handoff README; `.github/workflows/ci.yml` (jobs and runners); testing.md lines 684-690 and 919-920; 00 section D D-21 (f); benchmarks.md's head and 「ネイティブの数値」; the heads of `bench/*.sh`. No cargo run; nothing in the repository touched. Tags: [V] read by me today, [O] the orchestrator's fact, [I] inferred.

No DIR or RA text changes. Plan texts below are for the Steward to apply (the plan is the Steward's); where a text replaces one of my own earlier conditions, it says so.

## 1. F-1 Japanese without PLaMo: decided by the user; recorded

**The user's decision (2026-12-01, relayed by the orchestrator, `execution-log.md` row "decision"):** the `natural-japanese:natural-japanese` skill is installed on this machine, and "Write Japanese with the natural-japanese skill, without plamo."

**Ruling.** On this machine every Japanese sentence of the stage (`docs/`, code comments) is written by following that skill: it is invoked before writing and its rules are applied to everything written. No PLaMo call is made and none is owed later; text committed here is not re-translated when a PLaMo machine is available again. This is CLAUDE.md's own fallback clause ("Only where neither `plamo-translate` tool is available ... follow the `natural-japanese:natural-japanese` skill instead") [V: no `plamo-translate` on `PATH`; the skill is at `~/.claude/plugins/marketplaces/natural-japanese/skills/natural-japanese/`], so **no CLAUDE.md edit and no further user input** is needed. Direction has no language rule; nothing in direction.md changes.

What stays in force from CLAUDE.md, and wins over the skill's own examples where they differ: the plain style of the documents and their vocabulary; no space between Japanese and Latin characters or inline code (the skill's own text writes such spaces; K-4 still decides); comments say why, not what, and cite `docs/` sections; a rule's `docs/spec/` text lands in the commit that implements it. The plan's `EN:` drafts are the source material: the skill's first rule (add nothing that is not in the source) applies to them, so a Japanese paragraph says what its `EN:` draft says and no more.

One fact for the Steward's brief (F-7, [V: the agent type's tool list]): the implementer agent type (`ecoskills:implementer`) has no `Skill` tool. For such an agent "invoke the skill" means: read the skill's `SKILL.md` before writing, and run its `scripts/lint.py` on the Japanese it wrote, as the skill's quick mode asks. A reviewer with the `Skill` tool invokes it. The brief gives the path.

**Plan text (replacements).**

Header, the "Language" bullet:

> - Language: this plan is English. `docs/`, code comments and CLAUDE.md prose are Japanese. On the second machine PLaMo is not available and the user decided (2026-12-01) that Japanese is written with the `natural-japanese:natural-japanese` skill and without PLaMo (CLAUDE.md's fallback): the skill is invoked before writing and its rules are applied to every Japanese sentence; an agent without the `Skill` tool reads the skill's `SKILL.md` and runs its `scripts/lint.py` on what it wrote. CLAUDE.md's other rules hold and win over the skill's examples: the plain style, the documents' vocabulary, no space between Japanese and Latin characters or inline code. Text marked `EN:` is the source of the Japanese paragraph, which says what the draft says and no more. A unit's report states that it used the skill, in place of the PLaMo calls.

9.1 step 2, "the PLaMo calls" becomes "that the Japanese was written with the `natural-japanese` skill (and the lint's result)". The same replacement in the unit brief derived from `briefs/sched-core-unit-brief.md` (its lines on PLaMo and on the report).

Where this file says "through PLaMo" (A-2's paragraph for runtime.md): read "written under the plan's Language rule".

JT-1 writes no Japanese (the plan, 00 section D, three other plans and the tables in `.git/nc-keep/jt/` are English), so nothing of JT-1 depended on this.

## 2. F-2 The records left on the first machine

Missing here [V: `command ls`]: `sc/` other than `cp-a.md`, `cp-b.md` (so every `sc/*-architect*.md`, `sc/proto/`, the Steward's and the Critic's records), the whole of `sc-plan/` (A1 to A3, C1, `other-plan-edits.md`), and `vm-window-architect.md`. direction.md cites all three.

**2.1 The prototype (`sc/proto/`): nothing changes; it is not needed and is not to be copied from.**

- Its role ended at CP-A: it was the evidence that a consumer needs no change to `eml_sched`, and that evidence is in the freeze (`cp-a.md`, `cp-b.md`, restored) and in the log (`execution-log.md`, CP-A step 1: "no forced change; 11 desirable").
- Its shape is the one my B-2 ruling forbids (the boxed `Worker` reached through its owner). Code taken from it would have to be rewritten under the pointer rule anyway. If the directory is ever restored, it is read for test ideas only.
- JT-3b's tests are named in 5.3 and in the unit's Tests line; "the starting point" was a convenience, not a requirement.

Plan text. Section 3, the fifth bullet:

> - The consumer prototype of sched-core's CP-A built `NativeExec`, the factory, `settle`, three `par` shims and one task row with no forced change to `eml_sched` [the record: `.git/nc-keep/execution-log.md`, CP-A step 1; the prototype itself stayed on the first machine and is not used: its `Worker` shape is the one H-2 forbids].

JT-3b, Work, last sentence: "Item kinds `Entry` and `Job` are implemented and tested with Rust stand-ins." (the parenthesis is deleted).

**2.2 My earlier rulings (`sc/*architect*.md`, `sc-plan/A*.md`, `vm-window-architect.md`): no decision changes.**

- What is in force is what direction.md states (DIR-n, RA-n, sections 4 and 5, the log) together with what the tree states (runtime.md, testing.md's gap list and matrix, the `# Safety` texts, the placement tests, the freeze records). Each ruling's result was written into those when it was made; the `sc/` paths in direction.md are provenance. A fresh Architect was always meant to start from direction.md alone (its first line).
- A question whose answer would need the reasoning of a missing file comes to me as a new question (9.6) and is ruled from the tree. Nobody reconstructs a missing ruling from memory or from a summary and cites it as that ruling.
- For jit-tasks the plan cites none of the missing files except the prototype [V: grep of the plan for `sc/`, `sc-plan/`, `vm-window`]; this file (JT-architect.md) carries every ruling of this stage.
- Two places where the missing text would be wanted, neither in this stage's path: the K1-d fix for the Known VM item (direction.md section 5 gives its shape: an `owed` word in `Run`, read at (d) after `running`; if the item is ever seen, I rule the fix again from that line and the VM's code), and `sched-proofs` planning (the explorer's matrix and the reasons for its gaps; testing.md and the `explore::` tests state the matrix, the reasons are in SC-3, SC-6, SC-13).

`sc-plan/other-plan-edits.md`: its items for jit-tasks were mirrored into this plan before the handoff (the re-examination's brief names it as an input; SC-17's fix brief mirrored the last ones). Nothing is owed from it.

**For the user (a request, not a decision; it blocks nothing in jit-tasks):** when the first machine is reachable, copy its `.git/nc-keep/sc/`, `.git/nc-keep/sc-plan/` and `.git/nc-keep/vm-window-architect.md` here (through the `handoff/jit-tasks` branch or any other way). Wanted before `sched-proofs` is planned.

**2.3 `sc/ja-space.sh` rewritten as a heuristic.** K-4's rule is CLAUDE.md's; the script is an aid. A hit on a Japanese line is fixed. A hit the orchestrator judges false (English prose that quotes Japanese) is dismissed in the gate record by file and line; the script is not weakened to silence it. The Steward's gate otherwise.

## 3. F-4 Platform-bound confirmations and gates

Principle: no gate is waived because this machine cannot run it. Each such gate is run by the party that can: CI's job for that OS, or the first machine. The gate record of a unit names which party ran which line. A number measured on one machine is never compared with a number measured on the other.

**3.1 Code that this machine does not build (macOS, Windows).**

- Facts: CI's `test` job runs on `ubuntu-24.04`, `ubuntu-24.04-arm`, `macos-15`, `windows-2025`; `asan` has a `macos-15` row [V: `ci.yml`]. `.#cross` carries `rust-std` for `x86_64-pc-windows-msvc` and the two Linux targets only [V: testing.md 688]; it has no Apple target, because the development machine was the Mac. So from here macOS-only code gets no local check at all, and Windows-only code gets clippy only (as before).
- Ruling: a unit whose diff adds or changes code under a `cfg` that this machine does not build is pushed, and CI's jobs for that OS are read green on that commit, before the unit counts as complete and before a later unit is committed on top of it. This extends 7.3.1 item 9 from the Fable-marked units to these (JT-3a is the first: `stack.rs`). A red job is fixed by a follow-up commit, never a retry (unchanged). Two rounds of CI that do not explain a failure seen on macOS only stop for the user (the first machine is then the debugger).
- Under the Fable-limit fallback, a commit that 9.3 (i) holds unpushed owes its CI run together with its ruling.
- Allowed, and I recommend it to the Steward, as a commit of its own before JT-3a: add `aarch64-apple-darwin` `rust-std` to `.#cross` with its clippy line (the Windows line's flags; no `gui-native` unless it checks without the SDK) and the sentence of testing.md and architecture.md 「リポジトリ」 that lists the targets. It gives macOS-only code a type check before the push. It is a tool change that touches no direction and no CLAUDE.md rule; if it does not work from Linux in one attempt, it is dropped and CI alone is the check. Plan section 4's "Tools" line follows whichever holds.

7.3.1 item 8, replaced:

> 8. From JT-3 on, when a file with per-OS code changed: CLAUDE.md's cross-target clippy lines through `.#cross` for every target that devShell carries; and the unit is pushed and CI's `test` jobs (and `asan` where the code is on its lines) for each OS this machine does not build are green on the commit before the next unit is committed.

**3.2 [JT-1] item 7 (the macOS `-stack_size`).** The by-hand confirmation becomes a test that CI runs; it is a better holder than a reading taken once.

- At JT-1, on paper: the value (default 64 MiB) and where the flag is set (default `crates/eml_cli/build.rs`, for the binary only). No run is needed for these.
- "That `pthread_get_stacksize_np` reports it on the first thread" is confirmed at the CLI unit by `cli::native_runs_a_deep_pinned_task` **run on macOS too**: there the first thread keeps the run, so a pinned task that recurses past 8 MiB passes only if the flag took effect and the query reports the linked size. The test's depth is chosen above 8 MiB and well under the linked size less the margins of H-1. One test on every OS; no macOS-only test is added.
- If CI's macOS job fails on it and the cause is that the flag or the query does not behave as Q-2 (d) assumed, the unit stops for the user (Q-2 is the user's).
- The Windows first-thread default is for the docs only; it is taken from the linker's documentation, with no run.

Plan text. 5.3 H-1, the bracket in the "started thread" bullet:

> **[JT-1: the value, default 64 MiB; where the flag is set, default `crates/eml_cli/build.rs`. That `pthread_get_stacksize_np` reports it on the first thread is held by `cli::native_runs_a_deep_pinned_task` on macOS in CI, at the CLI unit]**

The CLI unit's Tests, the parenthesis after `cli::native_runs_a_deep_pinned_task`:

> (a pinned task recursing past 8 MiB and well under the macOS linked stack passes under `eml run --native --gui stub`: on Linux and Windows it takes the started thread in any build; on macOS the first thread keeps the run and the test holds the `-stack_size` flag and the stack query)

10.1 item 7:

> 7. The macOS `-stack_size` value and where the flag is set (on paper); the Windows first-thread default (for the docs only). That the query reports the linked size is a test of the CLI unit, run by CI on macOS.

**3.3 The bench scripts and the native gate: a fact the questions did not list, and the one item of F-4 that needs the user.**

- Fact [V]: `bench/native.sh`, `bench/rt.sh`, `bench/run.sh` and `bench/scripts.sh` exit at once unless `uname -s` is `Darwin`; they read `instructions retired` from macOS's `/usr/bin/time -l`. So on this machine none of these can run: JT-1's baseline item 5 (`bench/native.sh`, the `nrt_bench` rows), my R-1 condition on the swap (before and after, in the commit message), the native gate of 00 section D D-21 (f) (a user decision), `bench/rt-gate.sh`, and the Close's tables in benchmarks.md (CLAUDE.md's Close rule; benchmarks.md asks for the same machine).
- What the user decision asks [V: D-21 (f)]: every *stage* that changes native code measures `bench/native.sh` against B, the stage's base, in alternating pairs of B and HEAD. B is a commit, so the baseline is not lost by not measuring it now, and the per-unit placement of the gate is the plan's, not the decision's.
- Ruling, in force unless the user chooses otherwise:
  1. The measure and the machine do not change. The native gate, the `nrt_bench` rows and the Close's tables are measured on the first machine, on a pushed commit of `plan/jit-tasks` against `<base>`. No number from this machine enters a commit message as a gate result or enters benchmarks.md.
  2. Measure points: after JT-3b (the swap; this replaces my R-1 condition "in the commit message" by "recorded in `.git/nc-keep/jt/` and in the next checkpoint's record"), and at CP-0, CP-A, CP-B and the Close on the checkpoint's tip. A unit's "the native gate" line is owed to the next measure point and listed in `.git/nc-keep/jt/owed.md`.
  3. No checkpoint passes with the gate unmeasured on its tip. Units between measure points proceed. A row that fails is bisected on the first machine over the units since the last measure, and its fix is a follow-up commit.
  4. JT-1's baseline item 5 keeps what this machine can give (`cargo nextest run` totals, the two count snapshots, the Miri `user` time) and marks `bench/native.sh` and `nrt_bench` "first machine, at `<base>`, with the first measure".
  5. JT-20's `bench/net` reading compares two readings from one machine, whichever machine that is.
  6. `bench/rt-gate.sh` was already an escalation if needed; it then also needs the first machine.
- Why not a port to Linux now: it changes the measure of a user-decided gate and the machine of every table and finding in benchmarks.md, it edits `bench/` inside a stage whose plan does not, and hardware instruction counters are often absent under WSL2 (not checked).

**For the user (needs an answer before CP-0, and preferably before JT-3b is pushed):**

> The benchmark scripts run on macOS only, so this machine cannot run the native gate you decided on 2026-11-28 (00 D-21 (f)), nor measure the bench tables the Close replaces.
> - (a) The first machine measures: after the swap unit (JT-3b), at the three checkpoints and at the Close, each on the pushed branch against the stage's base; you (or a session there) run `bench/native.sh` and `bench/rt.sh` as the gate describes. Units go on in between; no checkpoint passes unmeasured. **Recommended**: the decision, the measure and the documented machine all stay as they are.
> - (b) Port the scripts to Linux (`perf stat` instruction counts, if this machine exposes them) and make this machine the one of record: D-21 (f)'s measure is restated, every table of benchmarks.md is re-measured here at the Close, the findings there keep their old machine. Costs a unit outside the plan and may not be possible under WSL2.
> - (c) Suspend the native gate until the work returns to a Mac. Changes your decision; a regression from the swap would be found a stage late. Not recommended.
> Until answered: (a), with the first measure owed.

**3.4 The rest of F-4.**

- The standing rule "on macOS the `eml_sched` TSan step runs with `--test-threads=1`" is a rule of that machine; here the TSan lines run as testing.md writes them. If a line needs a different form here, the Steward records the form and the reason; that is not a direction matter.
- The full run's time is measured at JT-1 and replaces "about 24 minutes" in 9.2.
- The 1 s rule is independent of machine speed by its own text. A test that exists at `<base>` and exceeds it here is recorded with the time and goes to the Steward; it is not re-run to pass, and marking it `#[ignore]` is a kind 1 change (the user). A test this stage adds must meet the rule here and in CI.
- The manual GUI check on Windows with the native backend was never the first machine's; unchanged (a failure stops for the user).

## 4. F-3, F-5, F-6: as far as direction goes

- F-3: the lines not yet checked on this machine (`.#miri`, `.#cross`, the TSan and ASan lines, Verus, `gh workflow run`) are checked at JT-1, each before the first unit that needs it. A line that cannot run here falls under section 3's principle (CI or the first machine runs it, the record says so); it is not dropped. If Verus cannot run here, no unit that changes `eml_rt` or `eml_steps` starts, which this stage does not plan anyway (an escalation by 9.6).
- F-5: the handoff directory is not a stage plan and never reaches `main`; the README's "delete this handoff directory in the same branch" has no object on `plan/jit-tasks` and is void. JT-1's Completion does not mention it. `handoff/jit-tasks` is not merged. I ask that the branch be kept, not deleted, at least until `Close jit-tasks`: `.git/nc-keep/` is unversioned, and that branch is the only copy of direction.md and of this file outside this machine; refreshing it from `.git/nc-keep/` at each checkpoint (a push of a `handoff/*` branch is within the standing rules) keeps that true. Closing PR #41 unmerged is the user's to do or to allow; it changes nothing in the tree.
- F-6: `<base>` = f1f843d2. Nothing to rule.

## Items for the user

1. **The native gate and the bench tables (3.3): a choice, (a) recommended**, fallback (a). Needs the first machine, or a decision to change D-21 (f).
2. A request: copy `sc/`, `sc-plan/` and `vm-window-architect.md` from the first machine when it is reachable (2.2). Blocks nothing now.
3. Told, not asked: F-1 is recorded as decided (no CLAUDE.md edit); macOS-only and Windows-only code is checked by CI before the next unit builds on it (3.1); the `-stack_size` confirmation is a CI test instead of a reading by hand (3.2); PR #41 stays unmerged and its branch is kept as the backup of `.git/nc-keep/` (section 4), and closing the PR is the user's.

## Additional checks

- [V] `ci.yml`'s runners per job; testing.md 684-690, 919-920; D-21 (f)'s text; the `Darwin` test at the head of the four bench scripts; benchmarks.md's head; that the plan cites no missing `sc/` file but the prototype; the skill's location; the implementer agent type's tools.
- Not checked: whether `perf stat` counts instructions under this WSL2 kernel; whether `.#cross` can take an Apple target from Linux; whether `bench/net` runs on Linux; the first machine's availability; the plan's 5.3 H-1 beyond the lines quoted; the depth a pinned task needs for `native_runs_a_deep_pinned_task` against the margins.

## 5. The bench port to Linux (the user's answer to 3.3: (b)); this replaces 3.3's ruling

**The user's decision (2026-12-01, `jt-plan/JT-decisions.md` 「Benchmarks on Linux」):** port the scripts to Linux and make this machine the one of record; 00 section D D-21 (f) is restated and every benchmarks.md table is re-measured. 3.3's fallback (a) is withdrawn: nothing is measured on the first machine, and no gate is "owed" to it.

Probes [V, today, read-only, one process at a time]:
- `perf stat -e instructions:u` (nixpkgs `perf`): "The instructions:u event is not supported". `/sys/bus/event_source/devices/` has no `cpu` device (i7-13700K under WSL2 6.18.58.1). **`perf` cannot measure here.**
- valgrind 3.27.1 (nixpkgs), `--tool=cachegrind --cache-sim=no`: runs; a shell loop gave the same `I refs` twice (501,223,188).
- The same on the `eml` binary found in `target/debug` (an older build; it has `--native` and the 1 GiB run thread), `EML_WORKERS=1`, `bench/fib.em`, twice each: VM 184,263,649 and 184,263,649; `--native` 56,373,430 and 56,374,105 (0.0012 %); `--native --load-only` 42,949,255 and 42,947,801 (0.0034 %). So valgrind follows Cranelift's code and the large-stack thread, and the spread is two orders under the gate's bound.

### 5.1 What measures

- The count is valgrind's `Ir` (instructions executed, all threads of the process), read from cachegrind with cache and branch simulation off. callgrind gives the same number and is not used: nothing reads its call graph.
- valgrind comes from the flake (the default devShell and `.#base`), so its version is pinned with the lock. The scripts print its version in the environment lines.
- The real-time column is taken from runs without valgrind (a run under valgrind is tens of times slower and its time means nothing).
- `EML_WORKERS=1` stays. valgrind runs one thread at a time, so the count is the sum over threads, as `instructions retired` was.
- One caution, written into benchmarks.md: work a process does per unit of real time (a monitor's tick, a timer) is counted more often under valgrind because the run lasts longer. Today's spread says it does not matter; JT-3b, which gives every native run a worker thread and a monitor thread, reports the spread of three runs per row again, and a row whose spread passes 0.1 % comes back to me before the gate is read.

### 5.2 macOS support is replaced, not kept beside

The four scripts (`run.sh`, `rt.sh`, `native.sh`, `scripts.sh`) and `rt-gate.sh` run on Linux (x86_64 and aarch64) and exit with a message elsewhere. The `/usr/bin/time -l` leg is deleted.

Why: benchmarks.md describes one measure and one machine; a second leg would produce numbers that may enter no table and no comparison, could not be run or reviewed here, and would be the compatibility path CLAUDE.md tells us not to keep. The deterministic count is also the better instrument (benchmarks.md already says callgrind was not used only because valgrind does not run on arm64 macOS). If work returns to a Mac, the scripts run there in a Linux VM or the leg is written then, by a ruling.

The valgrind call, the parse of its count and the environment lines are written once (a file the scripts source), not four times.

Told to the user, with a way to object: after this the bench scripts do not run on macOS natively.

### 5.3 Where the port sits: a new unit JT-1b, directly after JT-1 and before JT-2

- JT-1 must be the stage's first commit (the plan). JT-2 changes code (`eml_core_ir`, `eml_lir`, `eml_vm`). The port goes between them so that its commit has exactly the base's code: `git --no-pager diff --no-ext-diff --stat <base> <JT-1b> -- 'crates/*/src' std` is empty (JT-1 adds only plans and two test files).
- **B for every bench comparison of this stage is JT-1b's commit**, not `<base>`: the scripts at `<base>` do not run on Linux, and `rt-gate.sh` runs the script of the commit it checks out. Because the code is the base's, this is D-21 (f)'s "B, the stage's base" in substance. From the next stage on B is the stage's base again.
- JT-1b replaces **every** table of benchmarks.md 「今の数値」 (`bench/run.sh`, `bench/rt.sh`, `bench/scripts.sh`) and 「ネイティブの数値」 with what it measured on its own commit, with the machine, OS, rustc, valgrind and commit lines. benchmarks.md's rule "not replaced inside a stage" is about numbers of unfinished code; here the code is the last Close's, so the tables are the between-stage numbers on the new measure, and the document is true from that commit on (DIR-13). These tables are also JT-1's bench baseline (Work item 5).
- After JT-1b the usual rules apply unchanged: the Close (JT-22) replaces `bench/rt.sh` and the native tables; the VM's two tables keep JT-1b's values until VR-8 (N-7), each naming its commit.
- 「所見」 and 「ネットワークの計測」 are not re-measured: by benchmarks.md's own rule a finding is independent of the tables and states its machine and commit. JT-1b adds one sentence at the head of 「所見」: a finding states its machine and its measure, and an `instructions retired` value of the arm64 Mac is not compared with an `Ir` value of the tables. A finding that names no machine or measure gets them named (they are all the first machine's). JT-20's `bench/net` reading measures both sides here.
- Unit: **JT-1b `Measure instructions with valgrind on Linux`**. Implementer: Opus (`ecoskills:implementer`). Review: Opus on the staged diff, then the Steward (no `unsafe`, no code under `crates/`; not Fable-marked). It is a row of 7.1, so it **counts** toward 9.7's 25: the stage has 24 unit commits with it. If the Steward makes my optional `.#cross` Apple-target commit (3.1) a row as well, that is 25, at the limit and not over it; I would rather it ride as a follow-up of JT-1b's flake change than use the last row.
- Under the Fable-limit fallback JT-1b may be committed with the Steward's ruling owed, but no unit that reads the gate (JT-3b on) starts before that ruling.

### 5.4 The thresholds and the gate procedures: unchanged

- D-21 (f): 3 alternating pairs of B and HEAD, a row over +0.5 % on the median re-measured over 15 alternating rounds, fails if it stays over. Kept as written. With a count this stable the 15 rounds will almost always confirm the 3 pairs; that is no reason to change a user-decided bound in the unit that changes the instrument.
- `bench/rt-gate.sh`: +0.1 %, 5 pairs, the list of rows it does not read (`empty`, `println-*`, `read-*`, `stdout-*`, the native rows). Kept. JT-1b reports each row's spread over three runs on one tree; whether the unread list can shrink is a question for the Close, not for this unit.
- The plan's per-unit gate lines stand as written, measured here against JT-1b.

### 5.5 Texts

**00 section D, D-23 (JT-1 writes it with its other sentences):**

> D-21 (f) is restated (user, 2026-12-01, the second machine). The native gate's measure is valgrind's instruction count (`Ir`, cachegrind without cache or branch simulation) on Linux, as `bench/native.sh` reads it, in place of macOS's `instructions retired`; the bench scripts run on Linux only. The machine of record of docs/implementation/benchmarks.md is the Linux x86_64 development machine, and every table of 「今の数値」 and 「ネイティブの数値」 is re-measured on it by `jit-tasks` JT-1b. In `jit-tasks`, B is JT-1b's commit, whose `crates/*/src` and `std/` are the stage base's; from the next stage on B is the stage's base. The pairs, the rounds and the +0.5 % bound stand, as do `bench/rt-gate.sh`'s.

**Plan 7.1, a row after JT-1:** `| JT-1b | Measure instructions with valgrind on Linux | - | Opus, Steward |` (columns as the table has them).

**Plan 7.2, after JT-1:**

> #### JT-1b: `Measure instructions with valgrind on Linux`
>
> - Work: valgrind in the default devShell and `.#base`; one sourced file under `bench/` holds the count (`valgrind --tool=cachegrind --cache-sim=no`, the `I refs` line), the real time of a run without valgrind, and the environment lines (machine and CPU, kernel and distribution, `rustc -V`, `valgrind --version`, the commit with its dirty mark); `run.sh`, `rt.sh`, `native.sh`, `scripts.sh` use it and lose their macOS leg; they exit with a message unless the OS is Linux and valgrind is found; `rt-gate.sh` unchanged but for what follows from that. No file under `crates/` or `std/` changes. Every table of benchmarks.md 「今の数値」 and 「ネイティブの数値」 is measured on this commit's tree and replaced. The two alternating-pair procedures (D-21 (f)'s and `rt-gate.sh`'s) are run once with B = HEAD's parent as a dry run.
> - Tests: none added (the scripts are not under test today). The report gives, per row of `native.sh` and `rt.sh`, the spread of three runs on one tree, and names every row over 0.05 %.
> - Docs: benchmarks.md: the head (the count and the machine), 「測り方」, 「命令の数の測り方」 (valgrind, why not `perf`: no counter under WSL2; the per-real-time caution; the unread rows with their measured spread), 「スクリプトの計測」 where it names `time -l`, the four tables with their environment lines, the sentence at the head of 「所見」; roadmap.md where it names `instructions retired` or `time -l`; architecture.md 「リポジトリ」 (the devShell's contents); testing.md 「よく使うコマンド」 if it lists a bench line.
> - Gates: G items 1 and 3 to 6; `git --no-pager diff --no-ext-diff --stat <base> HEAD -- 'crates/*/src' std` empty; `nix flake check` or the build of both devShells.
> - Review: Opus, then the Steward: that one tree measured twice agrees within the report's spread; that no number of the first machine is left in a table; that the findings are untouched but for the named machine and measure. Completion: B for the stage's bench gates is this commit, written into `.git/nc-keep/jt/log.md`.

**JT-1, Work item 5:** "`bench/native.sh`; the `nrt_bench` rows" becomes "(the bench tables are JT-1b's)".

**7.3.3, the native gate row:** `| native gate | JT-3 on, units that change native code or a run path | 00 §D D-21 (f) as restated by D-23: `Ir` under valgrind, B = JT-1b's commit |`; the `eml_rt` gate row: "`bench/rt-gate.sh <JT-1b>`".

**JT-3b, Gates:** after "`bench/native.sh` and `nrt_bench` before and after, in the commit message [A]" add "; the spread of three runs per row, a row over 0.1 % going to the Architect before the gate is read".

**9.7:** "more than 25 unit commits (7.1's rows, 24 with JT-1b; ...)".

**Section 11, a line under the user's decisions:** "Benchmarks (2026-12-01): the scripts are ported to Linux, this machine is the one of record, D-21 (f) is restated (D-23), every table is re-measured at JT-1b."

**Section 8,** benchmarks.md's row: "the measure and all tables: JT-1b; 「ネイティブの数値」: JT-20, JT-22".

Section 3.3 above: its "Ruling, in force unless the user chooses otherwise" (items 1 to 6) is void; item 5's rule (two readings of `bench/net` from one machine) stands.

### 5.6 For the user

Nothing is asked. Told: `perf` cannot count on this machine, so the measure is valgrind's instruction count; the scripts stop running on macOS natively (say so if a macOS leg should be kept: it could serve the gate there, never the tables); the tables are replaced once at JT-1b (the base's code) and again at the Close; the bounds of both gates are unchanged; the unit count is 24 of 25.

Not checked: the scripts' running time under valgrind (expected minutes); `bench/scripts.sh`'s Python and Rust legs on this machine; valgrind on the `nrt_bench` rows (the entry stubs); that the devShell's valgrind build is the probe's version.

Addendum to 5.5 (JT-1b, Work): `bench/scripts.sh` also reads the peak resident size from `/usr/bin/time -l` (roadmap.md's multicore item cites it); on Linux it is read from a run without valgrind (GNU `time -v`'s maximum resident set size, from the flake, or `getrusage` through the shell), and roadmap.md's sentence names that source.

## 6. The deep dive and the supervision of the Steward

Asked by the user after the bench ruling. Delivered as `jt-plan/JT-architect-deepdive.md`: no redesign needed; amendments A-1 (for the user) to A-5; how I supervise the Steward (its section 5).

## 7. After the start Critic (`jt-plan/JT-start-critic.md`), 2026-12-02

Read: the Critic's file whole; `std/Chan.em` 80-100 again. No cargo run. User facts since section 6: A-1 approved ("a spent budget also forces the yields std already has"); PR #41 is closed after JT-1 is pushed; the conditional split JT-3b / JT-3c is approved (25 of 25); the supervision chain is in `JT-decisions.md`.

### 7.1 B-1: accepted; the sentence was mine and it was false

[V] `send_loop` and `recv_loop` retry with `True` after `Async.yield_now ()` and with `False` only after a wake. I wrote the opposite in the deep dive's A-1 and drew "never twice in a row" from it. The Critic's replacement is the text, verbatim:

> After answer 3 std yields and retries with `yields = true` in a new item, whose budget is drawn anew; the row can answer 3 again only if that item's budget is spent at its first `spend()`. The retry after a wake passes `yields = false` [std/Chan.em `send_loop`, `recv_loop`] and is never answered 3 for the item budget.

It goes into 5.3 H-9 (the Steward's item 16) and replaces the clause in the JT-1 brief, deliverable (i), by "the `std/` lines where std turns answer 3 or answer 2 into a yield, and what `yields` each retry passes". The deep dive is corrected in place with a note. A repeated answer 3 is harmless: each yield ends the item and lets other items run, and the draws are a fixed sequence per seed. No test asserts "never twice in a row"; JT-11's test stays "a spent item budget answers 3 before the row reserves" with its mutant. What the user approved is unchanged.

### 7.2 The three disagreements: the Steward is right in all three

1. **JT-1b's dry run.** My "B = HEAD's parent" cannot run: `rt-gate.sh` runs the script of the commit it checks out, and the parent's script exits on Linux; a tree with changes is refused. The dry run takes the same commit on both sides, after the commit and before the push, one pair of each procedure (the Critic's S-6). The tables name JT-1's commit, whose `crates/*/src` and `std/` are what was measured, and the commit message says that this commit's scripts measured its parent's code (S-5); that satisfies benchmarks.md's rule, which is about the code measured. JT-1b is pushed after the dry run and the Steward's ruling, and "B is pushed" joins its Completion. B for the stage's gates is still JT-1b's commit.
2. **The name.** `eml_rt` exports `Launch` [the Critic's V], so my suggestion broke my own condition. `Entrances` stands. The Steward may take `Ingress` instead (N-1) without asking; no further ruling.
3. **The lint wrapper** through `nix shell nixpkgs#uv`: an aid, kept in `.git/nc-keep/`, never a gate, and no unit depends on it. Accepted.

### 7.3 S-9, the gate's cost: the frequency and the user's procedure stay; each pass takes one count per row

- The Critic's estimate: a pass of `native.sh` is about 492 valgrind runs, 15 to 20 minutes; D-21 (f)'s procedure is about 2 hours a unit and 35 to 40 hours over the stage.
- A third of those runs is the scripts' own "three runs, take the median" inside one pass. That repetition was for a counter that moves by a percent; valgrind's count moves by a few thousandths of a percent [V: section 5's probe], and D-21 (f)'s three pairs already give three values per side, of which the gate takes the median.
- Ruling (a detail of the port, JT-1b; it is not in D-21 (f)'s text): under valgrind a pass takes **one count per row**. The real-time column stays the median of three runs without valgrind, which cost seconds. The tables of benchmarks.md are likewise one count per row, and 「命令の数の測り方」 says so with the measured spread. JT-1b's spread report (three counts per row, once) is the evidence; if a row a gate reads spreads more than 0.05 % there, that row keeps three counts and the Steward tells me.
- D-21 (f) is untouched: 3 alternating pairs, +0.5 % on the median, 15 rounds for a row that stays over; and the plan's per-unit gate lines stay as approved. Expected cost after this: about 40 minutes a gated unit, about 12 hours over the stage [I, a third of the Critic's totals]. That is acceptable against fourteen Fable reviews.
- JT-1b's report states the pass time and the stage total as measured. If the total is still over a day, it comes back to me before JT-3b, and the options then (the gate at JT-3b and the checkpoints only, with a one-pass screen in between; or fewer pairs) go to the user, because the second changes D-21 (f) and the first changes when the approved plan reads it.
- The 0.1 % stop of 5.1 applies only to rows a gate reads (`native.sh`'s native column, `rt.sh`'s gated rows); the unread rows are reported (the Critic's S-9, last sentence). Accepted.
- For the Close, not now: with a deterministic count the alternation of D-21 (f) guards against nothing that one B and one HEAD pass would not show. I will put a restated procedure to the user at the Close with the stage's own numbers; until then the decision stands as written.

### 7.4 S-10: the native gate's procedure is a script in the tree, written at JT-1b

D-21 (f)'s pairs have no script today, and the Critic proposes one kept in `.git/nc-keep/jt/`. A gate the user decided must be runnable from the repository, and this stage has already lost unversioned records once (F-2). Ruling: JT-1b adds `bench/native-gate.sh` in `rt-gate.sh`'s shape (the checkouts, the trap that restores the branch, the medians, the +0.5 % bound, the 15-round re-measure of a row that is over), and benchmarks.md 「ネイティブの数値」 names it where it states the gate. The JT-1b brief's "no new script under `bench/`" gives way for this one file. Its first use is JT-1b's dry run. This is what makes the restated gate runnable here, so it is inside JT-1b's purpose.

### 7.5 S-11: the Apple `.#cross` target stays a commit of its own, outside the rows, and the user is told

I do not fold it into JT-1b: that unit's diff must be readable as "the measure changed and nothing else", its Completion proves the code is the base's, and the Apple target is tried once and dropped if it does not check, which should not put the bench unit at risk. So: one commit `Check macOS code from Linux` before JT-3a, reviewed as a tooling change by the Steward, not a row of 7.1. Section 6 of the plan gains the third kind of commit outside the rows by name ("a tooling commit the Architect ruled"), so the count's rule stays exact. **The user is told in one line**: with JT-1b and the approved JT-3c the stage has 25 unit commits, and beside them one tooling commit that lets this machine type-check macOS-only code. If the user wants it counted, it is folded into JT-1b after all; nothing else changes.

### 7.6 The other findings, where they touch direction or the supervision chain

- **S-1 accepted, and it is the chain's own rule**: JT-1 and JT-20 get a fresh Opus reviewer on the staged diff before the Steward, sampling the tables against the tree. A unit is never reviewed only by the agent that drove it; 7.1's column for both becomes "Opus, then Steward".
- **S-3 accepted**: the whole-workspace `--profile timing -j 1` run at JT-1, its failures taken to the user before JT-2 (my 3.4: such a test is not re-run to pass, and `#[ignore]` is kind 1).
- **S-7 accepted**: valgrind and GNU `time` enter the flake under the Linux guard only, so the macOS devShell still evaluates; section 5.1's "the default devShell and `.#base`" is read with that guard.
- **S-12 accepted**: a CI dispatch waits for the previous run on the branch; under the fallback a unit with per-OS code is not followed by another unit while its CI run is owed. This tightens my 3.1.
- **S-2, S-4, S-5, S-6, S-8, S-13 and the nits** are the Steward's and I have no objection. On N-2: a fix to `unsafe` code or to a soundness finding is reviewed by Fable whatever the unit's class, as CLAUDE.md asks. On N-6: for the units that are mostly Japanese prose, a pass by an agent that has the `Skill` tool is the plainer reading of the user's decision; the Steward adopts it.
- No finding changes a DIR or an RA.

### 7.7 For the user

Nothing is asked. Told:
1. The bench gate under valgrind: each pass takes one count per row (the count repeats to a few thousandths of a percent), which brings the gate to about 40 minutes a unit and about 12 hours over the stage by estimate; your gate's procedure and bound are unchanged. JT-1b reports the measured total, and a total over a day comes back to you with options.
2. One tooling commit outside the 25 unit commits adds the macOS type check to `.#cross` (say so if it should be counted; it is then folded into JT-1b).
3. A sentence of mine in the seed-budget amendment was false (which retry may yield again); it is corrected, and what you approved is unchanged.
4. The native gate gets its own script in `bench/`, so it runs from the repository.

## 8. JT-1's questions and its digest (2026-12-02; tip 3033068c, JT-1 = 7ec4d345)

Read: `jt/JT-1-question-root.md`, `jt/JT-1-question-order.md`, `jt/h-root-split.md` (to the kind-2 list), `jt/e-edges.md` (the dev-edges and the open point), `jt/digest.md`; vm.md lines 68, 716, 800, 817, 870, 871, 1135; 00's K1 (UJ-19 (4), D-21 (a)); `eml_rows/tests/gui.rs` 612-745; `git diff --stat f1f843d2 7ec4d345`. No cargo, nix or valgrind run.

### 8.1 The root split and vm.md (before JT-2)

**(a) "The run entry only": yes.** One file, `crates/eml_vm/src/lib.rs` (`Loaded`, `load` / `extend`, `run_recovering` / `run_entry`, `entry_body`), neither root arm, no other file: that is what my condition in H-11 meant. The question does not return.

**(b) vm.md is corrected; my "vm.md is not edited" was wrong as a rule.** It rested on the one line the Critic checked (343). K1, the user's decision, freezes `crates/eml_vm`; it says nothing of vm.md. The rule on vm.md is DIR-13, mine, and its purpose was that no rule of the new scheduler is restated in the VM's document, not that the document may become false: CLAUDE.md makes `docs/` the source of truth, and vm.md is read for three more stages. DIR-13 is amended (direction.md): *until vm-retire vm.md is edited only to correct a sentence that a unit's change makes false, in that unit's commit and by the smallest edit, and no rule of this scheduler is written there.*

For JT-2: the sentences at lines 68, 716, 800, 870 (its last sentence) and 871 are corrected; 817 only if the Steward reads it as false once the others name the start function (I read "the cell-less `Task` of the run" as still true). Each edit replaces "the entry function calls `root_start` / goes through `Std.Async.root`" by what is now so (the start function calls `root_start`; the entry calls `root_result` with the handle; `Machine::run` runs the start function first when the program has one), using core-ir.md's word for the start function. No sentence is added beyond that; line 343 stays.

The same rule, later units: JT-16 corrects line 1135's "`--native`の断り (E0004)" when no form is refused any more; JT-3a adds `Finished`'s three fields to vm.md's list only if that list reads as complete (then with "the VM reports 0"), which replaces my earlier "not edited [A]" for that list.

**(c) The stale comment in `vm.rs`** (the `AsyncRootStart` arm: "translate calls it only from the entry function") is corrected in JT-2, comment only. It is inside K1-b's subject (the call of the root start function); the K1 table gains the line, and JT-2's review checks that `vm.rs`'s diff has no code line. The user is told (K1's list is theirs); I do not read it as a change of the decision.

**(d) H-11's wording.** The VM's token wait is in the `root_start` arm, and `root_result` takes without waiting [the implementer's V, `h-root-split.md`]. So after the split the wait sits inside the start function on the VM, and `root_result` behaves the same on both engines. The design and Y-15 (D-23's sentence) are unchanged and still true.

Plan text:

- 5.1 JG-1: "The VM is frozen: `crates/eml_vm` changes only as the K1 table (7.4.6) lists; vm.md is edited only to correct a sentence that a unit's change makes false, in that unit's commit and by the smallest edit | DIR-2, DIR-13 | S-15 at every unit".
- 5.3 H-11, the VM bullet: "The VM (K1-b, and nothing wider): its run entry (`crates/eml_vm/src/lib.rs`: `Loaded`, `load` / `extend`, `run_recovering` / `run_entry`, `entry_body`) calls the start function, whose `root_start` arm waits for the root scope by token as today, and passes its result to the entry; `root_result` takes without waiting, as today and as natively. Both VM arms are unchanged."
- 5.3 H-11, the docs bullet, last sentence: "vm.md: JT-2 corrects the sentences the split makes false (lines 68, 716, 800, 870, 871 at the base; 817 if it reads false), each by the smallest edit [A]; line 343 stays true [C]."
- 7.4.6, K1-b: "`crates/eml_vm/src/lib.rs`; `crates/eml_vm/src/vm.rs`: one comment at the `AsyncRootStart` arm, no code line."
- JT-2, Docs: "... as H-11 lists; vm.md: the sentences H-11 names." JT-2, Review, added: "the first `Finish`: `finish`'s end checks answer at the end of the start function as they do today at the end of the entry, and why; both `vm::run` calls are one run (one registry, the same workers, one `Finished`); `RunStats` unchanged, `peak_stack` included; an error or `exit` in the first part never reaches the entry; `Task.entry` is the entry in the second part (vm.md 343); `vm.rs`'s diff is one comment."
- If JT-2 finds that the two `vm::run` calls cannot be one run without a change outside `lib.rs`, or that a `RunStats` value of a UI file changes, it stops and the question returns to me (the second would be kind 2 outside 7.4).

### 8.2 The order of the park rows (before JT-6)

**P1 is adopted, in the Steward's narrower form. JG-12 is not weakened.** `start_task`'s handler is one function and its clauses are the whole set of ways a task parks; "a task runs natively" is true of no compiled program until all of them lower. A predicate by reachability or by function would make acceptance depend on more than the rows a program holds, and a row that lowers to a trap would be a second acceptance state; neither is taken. That the matrix shows this before any row is written is what JT-1 was for.

Plan text:

- JT-7, Work, the row list becomes: "every row that `start_task`'s handler and `io_wait` hold: `AsyncPark`, `AsyncReady`, `AsyncParkTime`, `AsyncParkDrain`, `AsyncParkSend`, `AsyncParkRecv`, `AsyncParkIo`, `AsyncParkIoUntil`, `AsyncOpReady`, `AsyncParkSignal`; and of start, finish, take and the root (`AsyncStartRaw`, `AsyncStartInRaw`, `AsyncRootStart`, `AsyncRootResult`, `AsyncFinishOk`, `AsyncFinishIo`, `AsyncFinishPanic`, `AsyncTaskCell`, `AsyncTakeResult`, `AsyncDetach`) the rows that the eight UI files of 13.2 need; the others of that second list move to JT-9 (the Steward fixes the two lists from the matrix before JT-7's brief)."
- JT-7, Tests, added: "each park row lands with a stand-in test in which the task parks, the matching `cells` call wakes it and the resume receives that wake; `AsyncParkSignal` calls `Registry::watch` in the registering section, with `tasks::the_watched_word_has_the_kind_after_a_signal_park` (moved from JT-13); `tests/ui/run/std/std_atomic.em` and `tests/ui/run/async/counter.em` natively, fast and checked (moved from JT-6)."
- JT-7, Review, added: "the eight moved rows by the row checklist of 7.5, as code that lands here."
- JT-9, JT-11, JT-12, JT-13, each: the park rows leave Work; added: "its park rows (written at JT-7) with real waits: the Miri row script, TSan where the unit has it, the restated tests and the UI files; the unit's Fable reviewer re-reads those rows against the group's rules, and a change to one of them is part of this unit's diff." JT-12 keeps A-1's question on `AsyncOpReady`'s answer 2. JT-9 gains `AsyncCancelRaw`.
- JT-6: Tests lose "`std_atomic.em` natively"; added: "the four rows run in compiled fast and checked code in a program that loads no `Std.Async`, if `Std.Atomic` can be used without it (a test in `eml_native/tests`); if it cannot, the first compiled run of the rows is JT-7's and JT-6's Completion says so." JT-6 and JT-7 are not swapped: the verifier's window rule and `TypeRow.address` do not depend on tasks, and their review is better alone. S-13 (a criterion of the Close) is unchanged.
- 13.2: P1 from `PROPOSED` to adopted, with the per-unit UI counts as the question gives them; the "101 rows -> unit" table follows.
- CP-0 is unchanged in place and content; with P1 it examines task code that compiled programs have run, which is the point.

Size. JT-7 is the stage's largest Fable-reviewed unit after this. Moving the unneeded start and take rows to JT-9 is the first relief. If the staged diff is still too large to review against the checklist, it is split as JT-3 may be: JT-7a `Run a task natively` (the rows, `enter`'s use of them, the stand-ins, the Miri line), JT-7b `Lower the task rows` (the lowering, the stubs reached by compiled code, the UI files). With JT-3c also used that is a 26th unit commit, over the user's limit: **the user is asked now, so that the stage does not stop for it later.**

Nothing here touches 7.4's kinds (no test changes its expected value or its pass/fail; UI files turn on in other units than first listed) or section 11.

### 8.3 The dev-dependencies and the feature (before JT-10 and JT-15)

- **Dev-edges admitted:** `eml_native` dev -> `eml_sched` (JT-10 first), `eml_gui` (JT-15), `libc` on unix (JT-13 / JT-15), beside the plan's `eml_io` and `eml_rows` with `gui`. They point from an engine's tests down into the runtime closure and to an external crate; the strata rule forbids only the other direction, and `nix/crate-graph.sh` does not list dev-edges. Plan 7.2 JT-1 (e)'s list and 13's table follow; no further ruling.
- **The feature is admitted:** `eml_native` declares `gui-native = ["eml_rows/gui-native"]` at JT-15, for the `cfg`s of its `tests/gui.rs` and nothing in `src/` (architecture.md's rule allows a feature for a `cfg` in a crate's own tests; DIR-7's ban is on feature-gated items in the new `src/` files). With it: the `FEATURES` row in `nix/crate-graph.sh`, the sentence of architecture.md that lists which crates declare features, and a line of CI's `gui-native` job that runs `eml_native`'s tests with the feature on the three OSes. All 21 `gui` tests are restated, as 13.1 has it. Why not leave the four on the VM: they would lose their home at VR-2, and the backend-creation path off the main thread is then tested by no engine. When `eml_rows` is merged into `eml_nrt` the feature forwards to `eml_nrt`'s.
- No user decision is touched (features and edges change with their commit and the script's tables, as CLAUDE.md says).

### 8.4 The smaller items

`AsyncCancelRaw` at JT-9: yes (8.2). D-15's "four window messages" are three in the tree: H-10 and JT-6 say three and name them; 00's D-15 is not edited (D-23's sentence for Y-items is where the plan's corrections are recorded; the Steward adds half a sentence at the next 00 edit, JT-22 at the latest). The ten `placed` / `placed_jobs` restatements (F-1): the Steward's at CP-0 by my classification rule ("read `claims` and what the job did, or not restated"); any that would be dropped beyond 7.4.4's list is kind 1 and goes to the user.

### 8.5 My digest check of JT-1

- [V] `git diff --stat f1f843d2 7ec4d345`: two test files of `eml_native`, five plan files, one roadmap sentence; nothing under any `src/`, `std/`, `crates/eml_vm` or `crates/eml_sched`. DIR-2, DIR-3, DIR-4 and K-3 hold trivially.
- Delegation as ruled: three Opus implementers in sequence, fresh Opus reviewers before the Steward (S-1), Sonnet for gate runs only. The Steward's note that the Sonnet runner's prose misreported the file list while its raw output was right is the right lesson: raw outputs are the record.
- Amendments: `jt/amendments.md` holds the start set as one row. From now on it lists each amendment on its own line with its class, as my supervision section asks; the amendments of this section are class (d), ruled here.
- Rejected findings. R-2 (the dominance pin does not check the store's offset or the written delta) and Q-1 (a memset-style helper inside `mem.rs` passes both placement tests): accepted as rejections for JT-1, whose task was to pin what holds today. They are not closed: both pins guard 01 section 11.8's rule that native code writes a count inline only to an object it has shown to be local, which is what keeps N workers free of data races on counts. JT-6 revisits both tests (13.10 item 13); I read the two pins against that rule myself at CP-0, before JT-17's stress test leans on them, and a pin that a wrong store can pass is then a finding for CP-0's fixes.
- Gates owed before JT-3a (ASan, TSan, cross clippy, Verus on this machine): noted; no unit that needs one starts before it has run here or CI has run it.
- No objection to JT-1. JT-1b's digest is read when it is written.

### 8.6 For the user

1. **Asked (a yes or no):** may JT-7 be two commits (rows, then lowering) if its diff is too large to review whole? It grew by eight rows that every task program needs before any can run. If the approved JT-3c split is also used, the stage would then have 26 unit commits against your limit of 25. On no, JT-7 stays one commit and its review takes the time it takes.
2. Told: vm.md is corrected in the few sentences the root split makes false (my earlier rule that it is never edited was wrong: it would have left the VM's specification false until vm-retire), and one comment line in the VM's source is corrected with it; no VM code beyond the approved run-entry change.
3. Told: the ten rows through which a task parks all land in the first task unit (JT-7), because the standard library's task handler holds them all; the later units keep their tests with real waits. No test changes its expected value.
4. Told: `eml_native` gains test-only dependencies and a `gui-native` feature for its tests, so all 21 GUI tests are restated natively.
