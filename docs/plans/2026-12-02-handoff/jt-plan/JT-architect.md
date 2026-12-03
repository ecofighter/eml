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

## 9. JT-2's stop: the entry's parameters, an old soundness gap, and JT-1b's bench items (2026-12-02; tip 11a5f318)

Read: `jt/JT-2-question-entry.md`; the Fable advisor's `jt/JT-2-advice.md` whole; the digests of JT-1b, the tooling commit and JT-2's stop; and, to check the advice's evidence myself: `eml_native/src/jit.rs` 476-490 (the refusal `the entry function takes parameters`), `eml_vm/src/vm.rs` `Task::new` (every slot starts as `Word::UNIT`) and `Op::SwitchObj` (`Heap::meta` on the word, under a comment that the word is a pointer), `eml_vm/src/lib.rs` 402-416 (`run_recovering`'s refusal of another machine's `Loaded`, whose comment names this very hazard); 00 section D D-21 (a)'s K1-d. No cargo run. This is a soundness matter: a Fable advisor examined it and this is my ruling, as CLAUDE.md asks.

### 9.1 The gap, and the course: the advisor's option E

**The gap is real and old [V].** The VM runs an entry with `()` in every parameter slot; an `obj` parameter read as an object is then a read through address 1 in fast mode. It is behind `unsafe fn Trusted::new`, whose premises (lir.md 「実行の前提」) do not say what the entry's parameters hold, so it is an unstated precondition with undefined behaviour behind it. Translate never emits such an entry; only hand-written texts could, and no existing test runs one. Native code refuses. It is the state at the base; this stage did not make it.

**My rule for H-11 was wrong in its second half.** "Without `root` the entry has no parameter" as a verifier rule judges, in 372 texts, a first function that is never an entry in any run: the text form cannot say "this program has no entry". What I wanted (the engine and the entry agree on the arguments) is a property of running a program, and it belongs where a program is run. Native code already has it there.

**Ruling: option E.**

1. The verifier keeps only the half that holds when `root` is set, with the advisor's addition that the entry's parameter is owned.
2. Both engines refuse, in every build and before any code of the program runs, a program whose entry or start function does not take what the engine passes. The VM gains that refusal in `run_recovering`, beside the refusal of another machine's `Loaded`, with native code's words.
3. With that, `Trusted::new` needs no new premise: the hole is closed by a check, not by a promise of the caller.

Not taken: A (leave the gap as a premise on paper: a found gap is closed, and the check costs one comparison); B and C (hundreds of texts changed to state a rule about functions that are not entries); D1 (unsound), D2 (still breaks most texts).

### 9.2 Texts

**5.3 H-11, the LIR bullet, replaced:**

> "LIR: `Program.root` in the text form (the text form names the root and not the entry: the entry is `entry$main`, else the first function). Verifier rule: when `root` is set it names a function of no parameter whose result is one `obj`, and the entry has exactly one `obj` parameter, which is not borrowed. The verifier has no rule on the parameters of an entry when `root` is not set. Engines: each refuses, in every build and before any code of the program runs, a program whose entry or start function does not take what the engine passes: without `root` the entry takes no parameter; with `root` the start function takes none and the entry takes one."

**lir.md 「エンジンの約束」, a new promise (the Steward numbers it), `EN:`**

> An engine passes the entry no argument when the program has no `root`, and the result of the start function when it has one. Each engine checks this before it runs any code of the program, in every build: without `root`, an entry that takes a parameter is refused with the internal error `the entry function takes parameters`; with `root`, a start function that takes a parameter or an entry that does not take exactly one is refused. This is the engine's check and not a premise of `Trusted::new`.

lir.md's verifier section gets the one-sided rule and the sentence on the text form; 「実行の前提」 is not changed. core-ir.md says that `entry$main` has one parameter exactly when `main`'s row has `Async`, which depends on `main`'s type only (so "same name, same code" holds). vm.md 「追記」 (line 68, already edited by 8.1) says what `Machine::run` refuses.

**The tests of JT-2:**

- `verify::an_entry_without_a_root_takes_none` leaves the list (it was never written; no kind applies).
- `verify::an_entry_with_a_root_is_not_borrowed` joins `verify::an_entry_with_a_root_takes_one_obj` and `verify::a_root_takes_no_parameter_and_returns_one_obj`.
- `machine::an_entry_with_parameters_is_refused_without_a_root`, in the existing `crates/eml_vm/tests/machine.rs`, fast and checked: the program is refused with native code's message, nothing ran, and the machine is usable afterwards. **The test program's entry takes an `obj` parameter and its body does not read it as an object**, so the mutant "the refusal removed" runs a harmless body and fails the assertion; no mutant of this test may execute the undefined behaviour it guards against. The unit report shows the mutant.
- `machine::a_root_with_other_arities_is_refused`, on a program built with `Trusted::unverified` (a start function with a parameter; an entry with two), if the VM's test helpers can build one; else the Steward says why not in the digest. Same care with the mutant.
- Native code's existing refusal keeps its tests. JT-7, Work, gains: "where `NativeExec` builds `Root(Main)` and `Root(Result)` it makes the same check for a program with `root`, in every build, with a stand-in test".

**7.4.6, a K1-d row:** "`crates/eml_vm/src/lib.rs` (`run_recovering`: the refusal of an entry whose parameters are not what the run passes; a soundness gap behind `Trusted::new`, found at JT-2, decided by a Fable advisor and the Architect) and `crates/eml_vm/tests/machine.rs` (its regression tests), JT-2."

### 9.3 K1: K1-d covers it; the user is told, not asked

K1-d, in the user's own list, is "to fix a defect of the VM (a wrong result, a hang, a soundness gap), with its regression test where the defect shows: a UI file or a transcript, else a test in an existing VM file" [V: 00 D-21 (a)]. This is a soundness gap of the VM, its fix is one refusal in the file K1-b already opens, and its test is in an existing VM file because no UI file can show it (translate never emits the shape). DIR-2's condition for K1-d (a memory-safety or soundness gap) is met, and the user's standing rule is that a soundness gap is fixed in the stage that finds it. So no decision of the user changes. The K1 table gains the row above and the user is told what was found.

### 9.4 The three flags for JT-2's review: what stops, what is allowed

The rule for all three is CLAUDE.md's: the design is not bent to keep an expected value. JT-2 writes the split as designed; if a value moves, that is a stop with the measured scope, not something to compensate for in code.

1. **A fault in the first part named `root$main` where today's output names `entry$main` or `Std.Async.root`.**
   - Stop: any UI output, transcript or test value that changes. The stop brings me the list of files and the old and new name.
   - Not allowed: any device that prints another name than the function the fault is in (making `root$main` display as `entry$main`, keeping the fault's `pc` attributed to the entry, naming the start function so that a prefix is stripped).
   - Allowed without asking: nothing changes if no existing output names the function, which is the expected case for the deadlock (unnamed) and for a failure `root_result` re-raises (named from the entry in the second part).
   - My view if it stops: the honest name is the right output, and the changed files go to the user as a kind 2 scope ("a fault raised while the entry waits for the root is named by the start function").
2. **`RunStats` counters moving** (one call of `Std.Async.root` fewer, one engine entry more).
   - Stop: any counter of any UI file or test that changes, `peak_stack` included. The implementer's baseline over the 145 files is the check; the stop brings me the fields and the differences.
   - Not allowed: keeping a call or a frame only so that a counter stays (for instance still routing through `Std.Async.root`'s shape).
   - If it stops and the differences are one constant per field over the files with an `Async` main, that is one kind 2 scope for the user, and I will recommend it.
3. **The second `vm::run`.**
   - Required: it sits directly after the first, inside the same `catch_unwind` closure and before `sched.run.record`, so that the run has one scheduler, one registry, the same workers, one `record`, one settle and one `Finished`; no instruction and no safepoint runs between the two calls; the order is the advisor's (read the handle from slot 0; `note_depth`; `Task::new` on the entry; copy `worker`; set `keep_result` to what the caller asked; write the handle into the entry's slot 0; replace the task); the second part is skipped when the first returned an error or `task.exit` is set.
   - Stop: a need to change anything in `vm.rs` other than the one comment (for instance making `ROOT_BASE` or `header` visible), or anything after `record`.
   - The reviewer also checks the advisor's points 4 to 7 (the first `finish`'s checks; every pass that special-cases `program.entry` also carries and renumbers `root`, and none removes or rewrites `root$main`; the text form's asymmetry stated in lir.md).
4. One more, from my reading of `jit.rs`: native code's `prepare` checks the entry's parameters before it calls `supported`. From JT-2 until JT-7 an `Async` main has an entry with one parameter. If any native test or UI count reaches `prepare` with such a program, its error changes from the refusal of the form to `the entry function takes parameters`. Expected: none does, because those programs are refused when compiled. If one does, it is a stop like the others; the order of the two checks in `prepare` is not swapped to hide it.

### 9.5 JT-1b's bench items

- **`slice-short` 1.91 against a budget of 1.0 (0.77 on the old measure) and `read-all-bytes` 24.81 against 1.3 (2.00 on the old measure, so already over).** No code changed, so neither is a regression of this stage, and no gate reads these budgets (`rt-gate.sh` compares B and HEAD). But a ratio 19 times its budget is not accepted on the argument "the measure changed" without looking. Two things can produce it and they call for opposite answers: valgrind counts user-space instructions only (a row whose reference does its work in the kernel loses its denominator) and counts a repeated string instruction once per repetition; or the x86_64 code of these paths is really that much worse than the reference.
  - Now, as a follow-up commit to JT-1b (`Fix ... (JT-1b review)`; not a unit): benchmarks.md says, at the sentence that states the two budgets, that both rows are over on the present measure and that the cause is not yet examined, and at 「大きさ」 that `https-get` takes 0.45 s on this machine. A document that states a budget beside a number 19 times over it, without a word, is false by omission (DIR-13).
  - At JT-20 (the bench unit), added to its Work: the two rows are examined on this machine (the real-time ratio against the reference without valgrind, and where the instructions are). The result comes to me. Then either the budget is restated for the measure with the reason written into benchmarks.md, or the cost is real and becomes a roadmap item with its number. No budget is changed before that.
- **`https-get` 0.45 s against the 400 ms ceiling of 「大きさ」:** not resized. N-7 (the user's) makes no resize commit before VR-8; the sentence above records it, and VR-8 resizes on the machine of record.
- **The comment at `crates/eml_vm/src/vm.rs:1537`** (a figure with no machine or commit): left. K1; it goes with the VM.
- **The unread rows of `rt-gate.sh`, and D-21 (f)'s alternation:** JT-1b measured a spread of 0 on `rt.sh` and at most 0.0062 % on `native.sh`'s native column, and a gate at about 40 minutes a unit, 14.1 hours over the stage. I said I would put a restated procedure to the user at the Close. With these numbers the sensible point is earlier: **after JT-3b**, whose report repeats the spread once every native run has a worker thread and a monitor thread. If the spread is still under 0.05 %, I put to the user then: one pass of B and one of HEAD (about 13 minutes a unit), the bound unchanged, a row over the bound re-measured in three alternating pairs. Until the user answers, D-21 (f) runs as written.

### 9.6 My digest check of JT-1b and the tooling commit

- JT-1b: no objection. The blocking finding B1 (a failed measurement made `native-gate.sh` skip the row and pass) is exactly the kind of defect a gate script must not have; fixed before the commit. The diff has no file under `crates/*/src` or `std/` (the unit's own gate). Two files outside its first list were edited under amendment S-25: one sentence of native.md and the platform note of `crates/eml_rt/CLAUDE.md`. A CLAUDE.md file changed, so the user is told: the note says where the `eml_rt` gate runs, which the port changed; no rule changed. The two rejected nits (pinning Python; SIGTERM to the gate's PID alone) are reasonable rejections.
- The tooling commit 11a5f318: as ruled; the Apple target checks from Linux, with `eml_cli/gui-native` too. From JT-3a on, macOS-only code is type-checked here before the push.
- `jt/amendments.md` now lists amendments singly with their class; S-26 to S-28 are mine (section 8), S-29 the user's. This section's texts are class (d), ruled here.
- Unit commits: 2 of 26. The gates owed before JT-3a (ASan, TSan, Verus on this machine) are still owed.

### 9.7 For the user

Nothing is asked. Told:
1. **A soundness gap of the VM, old, found at JT-2 and fixed there:** the VM would run a program whose entry function takes parameters with `()` in their place, which is undefined behaviour in fast mode if such a parameter is read as an object. Only a hand-written LIR text passed through an `unsafe` constructor could reach it; the compiler never emits it and no test does. The VM now refuses such a program, as native code already does. This uses K1-d of your list (a soundness gap of the VM, with its regression test); a Fable advisor and I decided the fix.
2. My rule for the root split's verifier was wrong in one half and is restated; no existing test changes.
3. JT-2 may still stop once more: if splitting the entry changes a function name in an error message or a `RunStats` count of an existing test, that is an expected-value change outside the approved list and comes to you with its scope. Nothing is bent to hide it.
4. Two rows of `bench/rt.sh` are far over their stated budgets on the new measure (no code changed); the document says so now and they are examined at JT-20. `https-get` is over its 400 ms sizing ceiling on this machine and is not resized before VR-8.
5. After JT-3b I expect to ask you for a shorter native gate (one pass each side, about 13 minutes instead of 40), since the count repeats to a few thousandths of a percent.
6. `crates/eml_rt/CLAUDE.md`'s note on where the `eml_rt` gate runs was updated with the port (a pointer, not a rule).

## 10. JT-3b's stop, my read of the `unsafe` code, and JT-2's notes (2026-12-02; HEAD 403a6d05, the first half staged)

Read: `jt/JT-3b-question.md`; the Fable advisor's `jt/JT-3b-advice.md` whole; the digests of JT-2, JT-3a and the stop; amendments S-30 to S-33; and, as my own read: `crates/eml_nrt/src/stack.rs` whole (committed, 403a6d05), the staged `crates/eml_nrt/src/exec.rs` (everything outside its tests) and the staged `run.rs` (`run`, `NativeWorkers`, `on_worker`, `Retired`, `settle`, `fill_data`). No cargo run. Soundness items here were examined by a Fable advisor first and are ruled by me (CLAUDE.md).

### 10.1 H-2's Miri test (item 1)

**My mutant was the wrong one.** At B-2 I asked that "`with` implemented as a reborrow through the owner" fail under Miri. What I had in mind was the first shape, where `with` reached the `Worker` through the owning value (a `Box`, or the struct by name). In the code as built, `with` has only the raw pointer, and `&mut *this` used and ended between two entries is legal in both borrow models [the advisor's M1, run]. So that mutant can never fail, and a sentence that says it does would be a false claim in the plan.

**Ruling.** H-2's five points stand as written: they are the discipline. What they protect is stated beside them, as the advisor classifies it: sound in both models requires (a) one raw pointer, with `ctx.runtime` set from a raw place of it (point 1); (b) nothing derived from it used across an entry, and the owner not named while published (the real content of points 2 and 3); (c) `Worker` and `Ctx` not containing each other (point 4). "No `&mut *this` at all" and the placement test are how (b) is made checkable by grep; the plan says so instead of claiming Miri catches it.

**The mutants the test must kill, both under both models** (the advisor ran them): A, `Published::new` publishes a pointer made through a reference; B, `run` takes `this` from `&mut self` and writes the owner by name while published. B is my B-2 intent in the built shape. The test's `with` closures write a core byte (`set_end`) so that A is caught under Tree Borrows too. The variant of B with `&raw mut self` fails under Stacked Borrows only and is recorded as such in the report; it is not a required kill, and the code does not lean on Tree Borrows accepting it.

**`enter`'s side** (nothing held across `eml_enter`) is not reachable by Miri, which cannot run the stub. It is held by the placement test and by the Fable review of `exec.rs`, and the plan says that. No `cfg(miri)` or test-only stand-in for `eml_enter` is added.

H-2, the Tests sentence, replaced (the advisor's text, accepted verbatim):

> "Miri (both models) `exec::with_then_an_entry_then_with` on a real `NativeExec`: `with` (the closure writes the core), a `plain` entry and a `shim` (both write the `Worker` through `ctx.runtime`), `with` again (writes the core), a second entry. Two mutants fail under both models and the unit report shows them: `Published::new` publishes a pointer made through a reference; `run` takes `this` from `&mut self` and writes the owner by name while published. A reborrow of `this` that ends inside `with` is not undefined behaviour in either model; it is forbidden by the placement test so that 'no reference across an entry' can be checked by grep. `enter`'s side of point 3 is held by the placement test and review; Miri does not run `eml_enter`."

**The `ManuallyDrop` fix in `on_worker`: accepted, in this unit.** I read the staged `on_worker`: the `Ctx` is a bare local from `Ctx::for_worker` through `set_stack_limit`, `attach`, `take_core`, `Worker::new` and `M::stats`; an unwind there would drop a heap while other workers run, which SM-9 forbids. The `Ctx` is wrapped at creation and `NativeExec::new` takes the wrapped value. `worker::of`'s `# Safety` gains "the caller does not replace `tables`"; `Worker.tables` as `&Tables` (not `*const`) is accepted.

### 10.2 The kind 2 change (item 2): for the user, with my recommendation to accept

`eml_native` `machine::fatal::a_stop_bit_stops_at_the_next_entry` expects `interrupted in entry$main` and now gets `interrupted in <native code>`.

Why the new value is the design's: the stop bit is set before the run; the scheduler's loop reads it before it opens the root item, so no code of the program ran; native.md names a function only where the runtime knows a code address (a safepoint, an arithmetic fault) and names `<native code>` for errors the run itself makes. Before the swap the run entered `entry$main` first and its entry safepoint saw the bit. Keeping the old value would need `settle` to invent the entry as the place of a fault it did not have, a special case that exists for one test. CLAUDE.md rules that out.

**Recommendation: accept.** Plan text, a new row of 7.4.2 (kind 2):

> | 9c | `eml_native` `machine::fatal::a_stop_bit_stops_at_the_next_entry` | `crates/eml_native/tests/machine.rs` | JT-3b | the expected message `interrupted in entry$main` becomes `interrupted in <native code>`, and the test is renamed `a_stop_bit_set_before_the_run_stops_it_before_any_code`: the loop takes a stop before it opens the root item, no code has run, and native code names a function only where it knows a code address (native.md 「VMとの違い」 item 4). Approved by the user on <date>. |

With it, in JT-3b:
- native.md 「VMとの違い」 item 4's sentence on what names `<native code>` gains "and a stop the loop reads before it opens an item".
- A new test keeps what the old one also covered, with compiled code: `machine::fatal::an_interrupt_during_the_run_names_the_function_at_its_safepoint`. The program prints and then calls a function; the test's host raises the interrupt from its write (no timing); the next function-entry safepoint stops the run and the message names that function. If the test helpers cannot inject a host that way, the Steward says so and the service-level test of `eml_nrt/tests/services.rs` stays the only cover.

The question for the user, as I would put it:

> One native test changes its expected message, outside the approved list. A stop requested before the run starts used to be reported as `interrupted in entry$main`; with the scheduler's loop in charge it is seen before any code runs and is reported as `interrupted in <native code>`. (a) Accept the new message and rename the test; a new test covers an interrupt that arrives while code runs, which still names its function. **Recommended.** (b) Keep the old message: the run would have to pretend the stop happened inside the entry function; not recommended.

Until answered the test stays failing in the staged tree and JT-3b is not committed.

### 10.3 A panicked worker's `Ctx` is leaked (item 3): accepted

`Heap`'s drop reclaims, walks every block and runs `Foreign` destructors, and requires a well-formed heap [the advisor's V]. H-6's "dropped only after every thread joined" was the VM's rule, which rests on object-model.md T7's list of places a panic may come from. A native shim catches a panic wherever the entry body raised it, so the engine cannot know the heap is well formed; runtime.md 「panic」 and `Halt::Panicked`'s own doc already say such a heap is not dropped, followed or recovered. Leaking is sound without conditions. The cost (that heap's memory and its `Foreign` destructors: unflushed buffers, unreaped children) falls on a run that already ends in the internal error `a runtime entry panicked`.

I also considered leaking every worker's `Ctx` when any worker panicked, as for `driver_kept`. Not taken: another worker's heap is written from the panicking thread only by single atomic steps (a shared object's count, a push onto the remote sink) [I, from the advisor's reading of `Heap::drop` and the DIR-10 rules], so a panic on one thread leaves the other heaps between operations; and dropping them runs their destructors, which is what the user wants from a failed run. The staged `settle` does exactly this [V].

Texts (the advisor's, accepted verbatim):
- 5.3 H-6: "After `Halt::Panicked`: the `Ctx` is detached and wrapped and then leaked by `settle`: never flushed, read, checked, recovered or dropped (docs/spec/runtime.md 「panic」: a shim catches a panic wherever the entry body raised it, so the heap may be mid-operation, and dropping a heap walks it). Every other worker's `Ctx` is dropped by `settle` after `sequence::run` returned, that is after every thread joined."
- 7.5 P-6: "a panicked worker's heap is never read or dropped | `end::fatal::an_entry_panic_reads_nothing` (nothing is flushed, and a `Foreign` object left in that heap never has its destructor run)". The destructor count is what kills the mutant "`settle` drops it".
- native.md 「実行の始めと終わり」, `EN:` "A worker whose entry panicked leaves its `Ctx` to the run's end, which leaks it: it does not drop it, follow it or check it, because dropping a heap walks its blocks and the panic may have stopped a heap operation halfway (docs/spec/runtime.md 「panic」). The destructors of the `Foreign` objects in that heap do not run, and its memory stays until the process ends. The other workers' heaps are dropped after every thread joined."
- object-model.md's sentence on the VM (a panicked worker's `Ctx` dropped after the join) is true of the VM and is not edited.

### 10.4 The public `enter` wrapper (item 4): deleted

No objection; it is what the plan's rule asks. After the swap its only callers are tests and the bench, and a `pub` item kept for tests is not kept. Its callers call `eml_enter` (already public, with the same `# Safety`); the decode of the packed word is one safe function the run path uses too (`Fatal::of(packed) -> Option<Fatal>` or the Steward's name). `placement::eml_enter_has_one_caller` states the literal rule: one call site in `crates/eml_nrt/src` outside test modules, in `exec.rs`. The test edits keep every expected value: kind 3. `surface.rs` follows.

### 10.5 S-32 and S-33 (item 5)

- **S-32, the content: accepted, with one requirement.** DIR-4's check on `eml_nrt` is about the run path; a sized thread in a `#[cfg(test)]` module of `stack.rs` starts no production thread, and the test needs `caller`, which must stay `pub(crate)`. But "the grep does not count lines inside `#[cfg(test)]` modules" is not a grep any more, and a criterion nobody can run is not a check. So S-5's line for `eml_nrt` becomes a placement test of `eml_nrt` that scans `src/` as `trust.rs` does and skips test modules (`placement::the_run_path_starts_no_thread`: no `thread::Builder`, `thread::scope`, `thread::spawn`, `clear_end`), added in JT-3b. direction.md DIR-4's check is reworded to match.
- **S-32, the procedure.** It is class (d) and was applied before I had ruled, "at the coordinator's word". The coordinator relays; it does not rule. When a (d) item is needed and I have not answered, the unit waits, or the work is shaped so that the rule as written holds (here: the test could have waited one unit). No harm was done this time; the rule of my supervision section stands.
- **S-33: accepted.** Stub fields as `Option<Door>` in JT-3a would have been a shape that exists only for the interim; they arrive as plain `Door` with the stubs. With the split below that is JT-3c. `Door { thunk, code }` is a good name.

### 10.6 The split (item 6): no objection

JT-3b `Run native code on the scheduler's run sequence`: the swap with root items only, as staged, plus this section's fixes; every existing native test green but the one of 10.2; the bench gate and the spread of three passes per row (my 5.1: a gated row over 0.1 % comes to me before the gate is read). JT-3c `Enter task and job items`: the `Entry` and `Job` arms, the three stubs as `Door`s, the RA-16 mutation tests, `run::a_seed_reaches_the_policy`. Both Fable. JT-3b's docs describe what is true at its commit: native code runs root items on the scheduler and refuses task and job items when compiling, as before. This is the split the user approved; the count is 26 at most.

After JT-3b's spread report I put the shorter gate to the user (9.5).

### 10.7 The test helper that builds a `Worker` (item 7)

`worker::tests::with_core` (a one-worker `sequence::run` whose factory takes the core and never calls `run`) is accepted for now, on two conditions I ask the Fable reviewer of JT-3b to confirm: the test body runs inside `on_worker` and the core is dropped there, so no `WorkerCore` leaves `sequence::run` (DIR-6: a core is handed out only under it); and the helper is in `#[cfg(test)]` modules only, with nothing `pub` and no `unsafe impl`. Its Miri time is measured in JT-3b and, if it breaks the line's budget, comes to me. At CP-0 I decide whether `eml_sched` should offer anything; my leaning is that it should not, and that tests which only need the cold part of a `Worker` should not need a core at all (a question about `Worker`'s shape, for CP-0).

### 10.8 My read of the `unsafe` code

**`stack.rs` (403a6d05).** No soundness finding. Every FFI call has only local out-pointers or the thread's own handle; `pthread_getattr_np`'s attribute is read only after success and destroyed once on both paths; `caller` is rightly a safe function (class 1). A wrong pair cannot make native code memory-unsafe by itself: the pair only places the limits, and a limit placed too low turns a depth error into the OS's stack fault at the guard, provided no single frame steps over the guard. That last proviso is not new (every worker thread has relied on it since native code existed) but nobody states it; JT-3b's Fable reviewer states, in native.md 「安全点」 or the review, what bounds a native frame and a runtime entry's frame against the guard (Rust's probes; Cranelift's setting [not checked by me]).

The Linux first thread:
- glibc computes the size as the rlimit less what lies above the initial stack pointer, then cuts it at the previous mapping; with an unlimited rlimit that gives a base far below anything usable, and one that may lie inside the kernel's guard gap [I, from glibc's source as I recall it; the Steward's "28 TB" agrees]. `base.max(top - 8 MiB)` is safe in every case I can construct: a finite rlimit below 8 MiB wins through `max`; a default rlimit gives the reported base; an unlimited or larger rlimit is cut to 8 MiB below the stack pointer at the run's start.
- What it gives up: a user who raises `ulimit -s` above 8 MiB gets no more depth for pinned tasks on the first thread. Accepted (it is H-1's formula, and Q-2 already says the first thread has the smaller stack), and native.md 「安全点」 says it in JT-3b: "on Linux the first thread's range is at most 8 MiB below the stack pointer at the run's start, whatever the limit".
- The margin: the calling thread's `hard` is `base + 2 MiB`, above the default guard gap of 1 MiB. On a kernel with larger pages the gap is larger, but the reported base is used only when it is above `top - 8 MiB`, that is when the rlimit is finite and no mapping was cut into; there the base is exact. So the margin holds [I].
- **The branch has no test, and it gets one, at JT-18** (the CLI unit), where a first thread that keeps the run exists in a test: in the `gui-native` job on Linux, `cli::native_clamps_the_first_thread_under_an_unlimited_stack`: `sh -c 'ulimit -s unlimited; exec eml run --native <file>'` with a pinned task that recurses past 8 MiB ends with the depth error's exit code and message, not with a signal. Until JT-15 no code runs on the calling thread in a separate run, and no test thread is a first thread, so the scratch check stands until then. JT-18's Tests line gains it; if the job cannot run it (no shell limit change allowed on the runner), the Steward tells me.
- macOS and Windows arms: read, no finding; they ran green in CI.

**The staged `exec.rs` and `run.rs`.** No soundness finding beyond the advisor's `ManuallyDrop` note, which I confirm from the code. What I checked: `run` takes `&raw mut self` and does not name `self` until the guard has dropped; `Published::new` derives the runtime pointer from a raw place; `with` makes two borrows of disjoint fields that end with the closure; `enter` copies `Entrances` out by a raw place, holds nothing across `eml_enter`, and re-derives every borrow after it; `fatal` writes only the `Worker` for `FATAL_PANICKED`; on an unwind out of `run(this)` the guard clears `runtime`, the `Ctx` is leaked and the core is dropped on its thread. `settle` drops a `Ctx` only when no driver was kept and that worker did not panic. `limit` for a started thread takes the stack pointer inside `on_worker` less the requested size, which is below the real base by the frames above and inside the margin. I will read the two files again as committed (JT-3b) and `enter`'s new arms at JT-3c; this is the first of my two sampled reads before CP-0, and JT-8's is the second.

### 10.9 JT-2's four notes

1. *lir.md's promise narrowed to what is true now* (the VM checks both; native code refuses every entry with a parameter): right; a document states the present. JT-7 adds the native check for a program with `root` and restores the wording (already in JT-7's Work, 9.2). Between now and then an unverified rooted program with a zero-parameter entry would run natively without its start function: wrong, not unsound, behind `unsafe`. Accepted for that window.
2. *H-11 inexact for an `exit` in the start function.* Correct the sentence in 5.3 H-11: "On every path on which the start function returned the handle and the entry is not reached (a stop, a failure) the handle is abandoned with the heap, like every other word of a failed run; no end check runs on those paths. An `exit` inside the start function ends the run before a handle exists." That the VM's `finish` now also runs its registry checks at the end of the start function when the root failed is a fact of the VM's two-part entry, stated in vm.md by JT-2; no output moved. No further change.
3. *`LirFn::pinned()` does not list a rooted entry.* No change. Two independent guards hold the property: the parameter is a `Task`, a `lin` value, which borrow inference does not lend, and the verifier refuses a borrowed entry parameter. `pinned()` sees one function and cannot know which is the entry; teaching it would add a program-level input to a per-function rule for a case already closed.
4. *A fault while the start function's `Task` is current is named `root$main`.* Accepted as it is: that is the function the fault is in, no expectation prints it, and the VM gets no new test for it (K1). Natively no function is current during that wait, and JT-7's faults there are named by native.md's rule.

### 10.10 For the user

- **Asked:** the kind 2 change of 10.2 (`interrupted in <native code>` for a stop requested before the run starts; (a) accept and rename the test, recommended).
- **Told:**
  1. A worker whose runtime entry panicked now has its heap leaked instead of dropped at the end of the run; dropping would walk a heap that may be half-way through an operation. It only happens on a run that already ends in an internal error.
  2. The plan's Miri test for the pointer rule named a mutant that cannot fail; it is replaced by two that do, under both borrow models. The rule itself is unchanged.
  3. JT-3 is split as you approved (the swap, then the task and job items).
  4. A public wrapper kept only for tests (`enter`) is deleted; tests call the stub directly. No expected value changes.
  5. On Linux the first thread's stack is taken as at most 8 MiB below the run's start, even under a larger `ulimit -s`; this branch gets its test at the CLI unit.

## 11. JT-3b's second stop: the `Control` clause, `settle`'s success row, which stop names the fault (2026-12-02; JT-3b staged whole on 403a6d05)

The user's standing rule from now on (`JT-decisions.md`, 2026-12-02): after a thorough examination, an item I would put to the user is decided by my recommended option; I mark it **adopted per the user's standing rule**, and the coordinator records it and tells the user afterwards. Merges and pushes of `main`, force-pushes and anything outside the stage still go to the user.

Read: `jt/JT-3b-question-2.md`; the Fable advisor's `jt/JT-3b-advice-2.md` whole; finding 9 of `jt/JT-3b-review.md`; and myself: `eml_sched/src/sequence.rs` (`run`'s `# Safety`; the callback's sweep with its `SAFETY` comment; `Shell::finish`; `end_checks`), `eml_sched/src/run.rs` (`last_pass`, `counted_left`, `open_left`, `inbox_left`), `eml_sched/src/cells.rs` (`Registry::sweep_all` whole, `free_task`, the free function `sweep_all` with its `# Safety`), vm.md lines 348 to 360 (the VM's flush rule). No cargo run. The soundness items were examined by a Fable advisor first.

### 11.1 The `Control` clause of `sequence::run`: restated as a behavioural duty

**Ruling: the advisor's option (c).** The sentence "while this run is in flight no other run uses `start.config.control`" cannot be a safety clause. Every write a second run can make to a shared `Control` is also a safe public method of `Control`, callable by any thread that holds the `Arc`, with one run and no second machine; lir.md R-1 says engines must not rely on exclusive use. A clause that safe code can break with nothing `unsafe` protects nothing. A lock would not change that (the same writes stay reachable through the safe methods) and would turn R-1's listed case into an error.

**The condition the advisor left open, checked by me: `cells::sweep_all` after a run that a foreign END ended early.** The state: every loop left between items with no stop recorded; tasks may still be suspended; worker 0's ready queue may hold items.
- The sweep's preconditions are C1, C3 and C4 (its `# Safety`), and the `SAFETY` comment at its one call argues from: the calling worker's loop returned `Ok`, no stop is recorded, every other thread is joined, every driver was quiesced and none kept operations [V]. None of them is "the root finished". A foreign END changes none of them: a worker that reads END inside an item records a halt (a stop: no sweep); a worker between items leaves cleanly.
- Before the sweep, `end_checks` refuses a kept driver, a worker whose last pass met a notice that would run or (for workers other than 0) a non-empty ready queue, a non-empty open list, and a left inbox [V]. What can remain when it sweeps: suspended tasks, and worker 0's ready items.
- `Registry::sweep_all` is written for that: it frees operation records first, then every task, scope, channel, job and gate cell, and its own comment says runs end with sleeping tasks left [V]. It moves words into `Discards` and frees slots; the words are then dropped under their IDs on the calling worker's `Ctx`, which C1 covers. A task ID that is retired while objects of that ID remain gives a heap error (`TransferLeak`), which the callback records as a fault [V for the comment on `free_task`; I for `Discards::run`'s path, which I did not read]. So the worst a foreign END does at the sweep is an error or a leak that the checked mode reports. I found no path to undefined behaviour. Not read by me: `free_chan`, `free_job`, `Discards::run`.
- One more reader of the `Control` in `finish`: the end checks are skipped when the `Control` holds an exit code. That only makes the scheduler sweep less; the consequence on the engine's side is 11.2.

So the statement "no `unsafe` operation of the scheduler is guarded by a value read from the `Control`" holds as far as I and the advisor have read. To turn the remaining [I] into a test: **`eml_sched/tests` gains, before CP-0 passes (JT-3c if the `Script` helpers allow it, else a CP-0 fix), a `Script` test at two workers in which a test thread raises END through the `Control` at a `Policy::at` point while a task is suspended, and one in which it writes an exit code; each asserts the outcome (an error or a clean end, never a hang: the test raises END, it does not clear it) and runs in the Miri and TSan lines.** A foreign `clear_end` can make a run hang; that is R-1's "wrong behaviour" and gets no test.

**Texts.**

- `crates/eml_sched/src/sequence.rs`, `run`'s doc: the sentence leaves the `# Safety` list and becomes, outside it (`EN:`; the advisor's, accepted):

  > "While this run is in flight another run or another thread may use `start.config.control` (docs/spec/lir.md R-1). The stops, the exit code, END and NOTICE then go wrong: the run may end early, stop with the wrong error, or not end. This is a behavioural duty of the caller, not part of the safety contract: no `unsafe` operation of the scheduler is guarded by a value read from the `Control`."

  This is a doc-comment change in a frozen file. It removes an obligation from every caller, so no caller breaks; the freeze record's `# Safety` of `sequence::run` is amended by this ruling. K-3's expected diff of `crates/eml_sched/src` gains "`sequence.rs`: the doc comment of `run`, no code line", checked by JT-3b's reviewer. It lands in JT-3b's commit.
- runtime.md 「runの手順」 gains the same statement in one sentence, in JT-3b.
- `eml_nrt::run`'s `SAFETY` comment at the call and `run`'s doc (not its `# Safety`), `EN:` (the advisor's, accepted): "`config.control` may be used by another run or thread meanwhile (R-1): this run guards no `unsafe` operation by a value read from the `Control`, and `settle` decides whether a heap is read or dropped from `Retired.ran` and `driver_kept` only."
- direction.md: no DIR changes; the log records the amendment of the freeze.

### 11.2 `settle`'s success row: amended; must be fixed in this commit

The reviewer and the advisor are right, and the defect is in my table (A-4, H-6), not in the code that followed it. `Outcome` does not promise a recorded stop whenever a driver was kept: with an exit code in the `Control` (another thread's `exit(n)` is enough) `finish` skips the end checks, and `{ stop: None, exit: Some, driver_kept: true }` reaches `settle`, whose success row then reclaims, flushes and checks heaps that the `Workers` contract says must not be read. H-6's last row ("any `driver_kept`: as above, and every `Retired` leaked") prescribed exactly that read.

H-6's table, the first row replaced by two and the last row reworded (the advisor's, accepted):

| `Outcome.stop` | that worker's `Retired.error` | `Outcome.exit` | Result |
|---|---|---|---|
| `None`, no `driver_kept`, every `Retired.ran == Ok(())` | - | any | `Ok(Finished)`: `Ctx::reclaim` on every retired heap (the calling thread's last), `Engine::end` over every heap in one call, stats summed |
| `None`, otherwise | - | any | `Err(Internal("a run ended with no stop but not every worker ended cleanly"))`; no heap reclaimed, flushed or checked |
| any `driver_kept` | - | - | the row's result, taken without reading any heap, and every `Retired` leaked |

The other rows stand. The engine decides whether a heap is read or dropped from `Retired.ran` and `driver_kept` alone, never from `Outcome.stop` or `Outcome.exit` alone. The exit code is not kept in the new row (under `stop: None` it may be another run's). Tests: two stand-in cases on `settle` (`stop: None` with one `driver_kept`; `stop: None` with one `ran: Err(Halt::Panicked)`), each asserting the internal error, that nothing was flushed and that no `Foreign` destructor ran. native.md 「実行の始めと終わり」 carries the same rows.

### 11.3 Which stop names the fault: the place of a stop-bit stop is the lowest worker that stopped in code. **Adopted per the user's standing rule**

This rewords a sentence of my A-4 that the plan quotes ("the first recorded stop decides: an error another worker records later is not reported") and it decides what a user reads after Ctrl-C, so I treat it as an item for the user and decide it under the standing rule.

What I weighed:
- Under the sentence as written, the message of an interrupt, a terminate or a memory-limit stop depends on which thread recorded first: a worker at a safepoint (`interrupted in <function>`) or a loop that was idle (`interrupted in <native code>`). In the separate seat, the seat every `eml run` has, the main worker's loop is always idle, so it will usually win, and the user would usually lose the function name.
- The VM is deterministic here: stop-bit errors are quiet on workers 1..N-1 and worker 0 names the stop where it was [the advisor's V]. vm.md's readers and every restated `signal` test expect that name. Option (i) (document the dependence, accept two messages in tests) would be a sixth item of 「VMとの違い」 against S-4's five, would put a two-valued expectation into every signal test in the seat users get, and would make the output parity of interrupted programs a matter of chance.
- Option (ii) needs no new state: a stop bit is raised on every worker's word and stays up, both readers rank the stop bits above END, so a worker that was in code reads the same stop at its next safepoint and keeps its own error in its `Retired` whatever was recorded first [the advisor's V]. `settle` reads only `Retired.error`, no heap, so 11.2 is untouched.
- What stays dependent on timing is inherent: where worker 0 happened to be when the signal arrived, two different stop bits raised at once, and a worker that finished its item before its next safepoint (then no code was running there, and `<native code>` is true).
- The kind 2 change of 10.2 is consistent with it: a stop set before the run finds no worker in code, so `<native code>`.

**Ruling: (ii).** H-6's sentence becomes (the advisor's, accepted):

> "The first recorded stop decides which stop ends the run: an error another worker records later is not reported, and an error recorded earlier wins over a later `exit`. One exception names the place only: when that stop is a stop-bit stop (interrupted, terminated, the memory limit), the reported error is that of the lowest-numbered worker that halted in code on the same stop (the main worker last), and `<native code>` when none did."

The rule covers both shapes of the first record (`Cause::Fault(Stopped(s))`, and `Cause::Halt` whose worker's error is `Stopped(s)` or its `Extern` form), so that two workers in code do not race for the name. Rows 2 and 5 of the table gain "for a stop-bit stop, the place as the sentence says". native.md 「実行の始めと終わり」 has the sentence; item 4 of 「VMとの違い」 says `<native code>` names a stop-bit stop only when no worker was in code. Tests: a separate-seat run in which a stand-in spins on the safepoint until the bit, expecting exactly the function's name; a case on `settle` with `Cause::Fault(Stopped(Interrupted))` from the main worker and errors on workers 1 and 0, expecting worker 0's. direction.md's log notes that A-4's sentence is amended.

### 11.4 The Steward's other fixes: no objection, with one change

- Finding 3 (the seat chosen per run from the driver that run takes, and set on every run): yes. It is H-1's sentence read per run, and it is still one place.
- Finding 5 (the test sizes its thread as `stack.rs` does): yes.
- Nit 7: yes, both ends: `run`'s `# Safety` asks for one readable, initialised word at `argv`, `returned`'s `# Safety` states what its `decref` needs, and the two allocations in `jit.rs` are `.max(1)`.
- Nits 6, 8, 10, 11, 12: yes. Nit 10's scan (no `&` between `unsafe fn enter(` and `eml_enter(`) is a good mechanical hold of the point Miri cannot reach.
- **Nit 9 is not settled by a sentence in native.md: the run flushes.** The VM flushes on every end of a run, an error included, "so that output and error keep their order under `> out 2>&1`" [V: vm.md 348], and the native run before this unit flushed on every failure. A run stopped while its workers were between items would now lose buffered output; that is a behaviour the user sees and a difference from the VM that 「VMとの違い」 does not list (S-4). So: on every row but success, `settle` flushes each `Ctx` it is about to drop (not a panicked worker's, not any when a driver was kept), ignoring a flush error, since the run's own error stands; the success row flushes as it does. P-6's probe is unchanged (the panicked worker's `Ctx` is never flushed). A test on `settle`: a `Cause::Fault` row with buffered output on a worker that did not halt; the output is written before the error is returned. native.md's flush rule says "every worker's output is flushed at the end of a run, except a worker whose entry panicked and every worker when a driver kept operations".

### 11.5 The two earlier items, under the standing rule

- **10.2, the kind 2 change** (`interrupted in <native code>` for a stop requested before the run starts; the test renamed; a new test for an interrupt during the run): option (a). **Adopted per the user's standing rule.** Row 9c of 7.4.2 is applied with today's date; the new test of 10.2 expects the function's name, which 11.3 makes deterministic in either seat.
- **The shorter native gate** (9.5; approved by the user in advance): in force from the first gate after JT-3b's own, if JT-3b's report shows no gated row spreading more than 0.05 % over three passes with the worker and monitor threads in place. The gate is then one pass of B and one of HEAD; a row over +0.5 % is re-measured in three alternating pairs, and if its median stays over, over the 15 rounds of D-21 (f), failing if it stays over. JT-3b's own gate runs as D-21 (f) is written (it is the unit the gate was made for). **Adopted per the user's standing rule.** Texts: D-23 gains at the next edit of 00 "D-21 (f)'s procedure is shortened (user, 2026-12-02): one pass of B and one of HEAD; the three pairs and the 15 rounds only for a row over the bound"; 7.3.3's native gate row and `bench/native-gate.sh`'s default follow in JT-3c's commit (a change under `bench/` that touches no measured code; its doc sentence in benchmarks.md 「ネイティブの数値」 with it). If the spread condition fails, the gate stays as written and I am told.

### 11.6 After this ruling

One fix round, a fresh Fable review of the fixes (11.1 to 11.4 are all soundness-adjacent: the reviewer is Fable), the gates, the commit, the bench gate with the spread report, the push and CI. My second read of `exec.rs` and `run.rs` is on the commit.

### 11.7 For the user (all told; nothing is asked)

1. **Adopted per the standing rule:** after an interrupt, a terminate or the memory limit, the error names the function of the lowest-numbered worker that was running code, as the VM does, and `<native code>` only when no worker was in code. Without this the message would have depended on which thread noticed first.
2. **Adopted per the standing rule:** the one changed test message (`interrupted in <native code>` when the stop is requested before the run starts), with the test renamed and a new test for an interrupt during the run.
3. **Adopted per the standing rule:** the shorter native gate (one pass each side, the longer procedure only for a row over the bound), from the unit after JT-3b if its spread report allows.
4. A sentence of the scheduler's safety contract (no other run uses the same `Control`) was not enforceable and protected nothing; it is restated as a behavioural duty, in a frozen file, comment only, after I checked the one path the advisor had left open. Sharing a `Control` between runs can still make a run end early, report the wrong stop or hang, as lir.md already says.
5. My settle table (H-6) told the engine to read heaps in a case where a driver might still hold their memory; found by the Fable review before the commit and corrected.
6. A run that ends with an error flushes its output as the VM does; the staged code had lost that on one path.

## 12. JT-3b's native gate failed: what the constant is, and what is done about it (2026-12-03; 0ffd62cb local, not pushed)

Read: `jt/JT-3b-question-3.md`; the researcher's `jt/JT-3b-bench/diagnosis.md` whole; and myself: `crates/eml_rt/src/alloc.rs` `Pages::blocks_in` (its `requires` / `ensures`, the loop), `crates/eml_rt/src/heap/walk.rs` `finalize_all`, `crates/eml_rt/CLAUDE.md` (the crate's gate), the committed `crates/eml_nrt/src/run.rs` (`limit`, `on_worker`, `settle`'s flush lines), 00 D-21 (f) again. No cargo run.

### 12.1 How the result is to be read

The gate did its job. D-21 (f) measures the whole process on purpose, and it found two costs that no reviewer saw, neither of them in a per-operation path [the diagnosis: the allocation, release and reuse entries, the safepoint and the generated code have identical counts at B and HEAD].

**Is a per-run constant judged differently from a per-operation cost?** Not by the gate, and I do not change that. A constant is paid by every `eml run`; on programs as small as the bench rows it is exactly what the user's whole-process measure was chosen to see. What differs is the remedy. A per-operation regression is a defect of the lowering or the runtime path and is fixed there. A per-run constant has two parts that must be told apart before anything else is decided:
- what the run does that nothing needs: removed;
- what the design needs (here: the run sequence, a monitor thread, the main worker's `Ctx`): stated in absolute instructions, kept, and watched against the bound. Only if this second part alone crosses the bound does the question of an allowance arise, and that question is the user's gate (mine to recommend under the standing rule), never a reason to weaken the design or to move B.

Here the first part is about 129,000 of the 160,000 and all of the extra in the three allocation-heavy rows. So: **no allowance, no new B, no change to the gate. Both avoidable causes are removed and the gate is run again as D-21 (f) is written.**

The second part is about 30,000 to 40,000 instructions per run [the diagnosis: 22,000 the sequence's setup and teardown, 9,000 the second started thread, 9,000 two workers' state], about +0.15 % of `empty`, the smallest row. The bound on `empty` is about 120,000 instructions over B for the whole stage. Later units add to it by design (JT-18's large-stack calling thread is one more thread). So that it is seen before it trips: **each digest of a gated unit states the `empty` row's difference from B in instructions**, and a unit that would take it past 90,000 tells me before its gate is read.

### 12.2 The stack query: measured only when a worker runs code on the calling thread (option (a))

`stack::caller` runs once per run on the process's first thread, where glibc's `pthread_getattr_np` reads `/proc/self/maps`: about 129,000 instructions. In a separate run the value only places the main worker's limit, and the main worker runs code only for a pinned task. Every `eml run --native` is a separate run, and most programs have no pinned task. Computing it eagerly is work for nothing, with or without a gate.

I weighed the others:
- (b) keep and accept: the constant would then need an allowance for a value nothing reads. No.
- (c) another source for the bounds on the first thread: new per-OS `unsafe` reasoning to save a call that (a) removes entirely. No.
- That the cost will fall away by itself at JT-18 (on Linux and Windows the run then starts on a thread the `eml` binary makes, where the query costs about 1,000): true for the default build, not for a build with the native Qt backend, where the first thread keeps the run. (a) is right in both.

**Ruling.** `eml_nrt::run` measures the calling thread before `sequence::run` only in the merged seat, where worker 0 runs there and "too small" refuses the run, as now. In the separate seat nothing is measured at the start: the main worker's `Ctx` gets the limit under which no code runs (today's value for an unmeasurable thread), and the pair is measured on the main worker's own thread when it first opens an item, that is at its first pinned task (JT-15), where a too-small thread is SC-4's error, as H-1 already says. A program with pinned tasks pays the query once per run; a program without pays nothing.

Soundness: nothing changes. `caller` is a safe function measuring the thread it is called on; the main worker is the calling thread, so the later measurement is of the same stack. `top` is then a little lower than at the run's start, which moves the Linux first-thread clamp down by the same few frames; the margins cover it. No code runs on the main worker before its limit is set, because the placeholder limit sends every safepoint to the cold path.

Texts:
- 5.3 H-1, the third quoted rule, replaced: "In the merged seat the calling thread is worker 0: `eml_nrt::run` measures the calling thread's stack before it calls `sequence::run`, gives that worker its limit from the measured pair, and refuses a too-small thread. In the separate seat the calling thread is the main worker, which runs code only for a pinned task: its limit is the one under which no code runs until it opens its first item, where it measures its own thread once and takes its limit from that pair; a too-small thread is then SC-4's error at that pinned start. A run that starts no pinned task never measures."
- H-1's "Too small" bullet: unchanged in meaning; "the query" for the separate seat reads "at the main worker's first item".
- JT-3b: the separate seat passes no pair; `NativeWorkers::limit` for `Place::Main` is the placeholder. JT-4: `limits.rs` holds the main worker's pair as "not yet measured"; `WorkerCore::set_stack` is called for it when it is measured, so `Signs::stack` reads "not set" until then (A-1's form already has that). JT-15: the measurement at the main worker's first item, with `stack::a_small_calling_thread_refuses_a_pinned_start`. JT-18's clamp test is unchanged.
- native.md 「安全点」 and 「実行の始めと終わり」 say when the calling thread is measured. direction.md RA-17 is reworded.
- For `jit-repl` (a note, not this stage's work): a session runs merged on one thread for its whole life; it measures once per session, not per input.

### 12.3 The heap's drop: `eml_rt` reserves a page's block list once (option (d)), admitted as its own commit

What happens [the diagnosis, V by callgrind; the code read by me]: `Heap::drop` runs `finalize_all`, which asks `Pages::blocks_in` for one page's blocks at a time; `blocks_in` starts from `Vec::new()` and pushes each block, about ten growths per page. Before the swap each heap was dropped on its worker's thread; now `settle` drops every heap on the calling thread, as H-6 requires, and there each growth copies (about four times the instructions for the same number of calls; why the calling thread's allocator copies more is the researcher's inference and I do not need it). The VM has always paid this.

- (e) drop each `Ctx` on its own thread: no. The end checks read every heap after the join (DIR-11 R2), and H-6's order is a soundness rule, not a convenience.
- (f) accept, record, and give three rows an allowance: no. It is not a cost of the design; it is a list grown the slow way, in a place every run of either engine passes.
- (d): the block count of a page is known before the loop pushes (the limit less the first block, over the block size, which the loop already computes). Reserving it makes one allocation per page whatever allocator the thread has.

**Ruling: (d). A change to `eml_rt` is admitted in this stage for this one function**, which the plan's 9.6 makes my decision ("a need to change `eml_rt`"). Conditions:
1. Its own commit, `Reserve a page's block list before filling it`, placed **before** JT-3b in the branch (both are unpushed; JT-3b is re-applied on top), so that it is measured against its own parent and JT-3b passes its gate at its own commit. It is a fix the gate found: not a row of 7.1, not counted in the 26.
2. `blocks_in`'s `requires` and `ensures` do not change; `finalize_all` does not change. No new trust item: no `external_body`, `assume`, `admit` or `assume_specification`, and no row added to T0..T18. If Verus has no specification for the call that reserves, or the capacity's arithmetic needs an assumption, the unit stops and comes back to me (the fallback is then (f), decided under the standing rule).
3. `eml_rt`'s own gate in full (`crates/eml_rt/CLAUDE.md`): `cargo verus verify -p eml_rt` after `cargo clean -p eml_rt`, `verusfmt --check`, the full `cargo nextest run` (an `eml_rt` change), clippy, fmt, the Miri `trusted::` line in both models (the path is the `Drop` boundary), and `bench/rt-gate.sh 403a6d05` on a clean tree. I expect the gated rows of `rt.sh` to fall or stay; a row over the bound stops the unit.
4. Review: Fable (verified code of the runtime core). Implementer: Opus.
5. No expected value changes: `RunStats` counts heap objects, not Rust allocations. If one does, it is a stop.
6. K-standing checks: the stage's expected diff gains "`crates/eml_rt/src/alloc.rs`: `Pages::blocks_in`, one reservation"; benchmarks.md is not edited now (the tables are replaced at the Close; the VM's two tables keep JT-1b's values under N-7 and will then be a little high for allocation-heavy rows, which their commit line already explains).

Plan text: 7.3.3's `eml_rt` gate row: "once: `Reserve a page's block list before filling it`, before JT-3b [A, section 12]; otherwise never expected". 9.6's "a need to change `eml_rt`" stays an escalation for anything else.

### 12.4 JT-3b after this

- 0ffd62cb is amended (it is unpushed) with 12.2 and 12.5, re-applied on the `eml_rt` commit, reviewed by Fable on the difference, gated, and its native gate is run again **as D-21 (f) is written** against 3033068c. Expected: every row +30,000 to +40,000, the three allocation rows at or below B. If a row is still over, it comes back to me with the new diagnosis; nothing is allowed without that.
- The spread report stands (largest 0.0136 %, under 0.05 %): **the shorter gate is in force from JT-3c**, as adopted in 11.5.
- Then the push and CI. No unit starts on JT-3b before its gate has passed.

### 12.5 The two notes from JT-3b's last reviews

1. *The flush rule against the row "`None`, otherwise".* My 11.4 and 11.2 did disagree, and resolving toward "use no `Ctx`" was the safe reading. But the purpose of 11.4 was that a run's output is written at every end, as the VM does, and the committed code flushes only when a stop is recorded and no driver was kept [V: `let flush = stop.is_some() && !kept`]. When a driver was kept every `Ctx` is leaked, each holds the host, so the host is never dropped and its buffered output is never written: a run that ends with the driver error loses what the program printed. The Steward states that a flush goes to the run's one shared host and reads no heap. If that is so, the rule needs no `Ctx` at all: **`eml_nrt::run` flushes its host once at every end of a run, through the `HostRef` it owns, after `settle` has decided the result and whatever the row** (success, any stop, a kept driver, a panicked worker, "not every worker clean"); a flush error is the run's error only on the success row. No heap and no `Ctx` is read for it, so 11.2's rows stand with "no heap reclaimed or checked, no `Ctx` used". The two `settle` tests that expect no flush on the unclean rows expect one host flush; P-6's probe stays the `Foreign` destructor count. If `Ctx::flush` also holds output of its own that the host does not (I did not find its body), the Steward tells me before applying this, and the rule is then the host flush on every row plus each non-panicked, non-leaked `Ctx`'s own flush.
2. *The sentence on a panicked worker's output*, reworded to what the code does (its `Ctx` is never used; its buffered output is in the shared host and is written by the run's flush): right, and with (1) the sentence is simply "the run flushes its host at every end; a panicked worker's `Ctx` is never used". The three wording nits may ride in JT-3c.

### 12.6 For the user (all told; nothing is asked, nothing needed the standing rule)

1. The native bench gate failed at JT-3b and is **not** relaxed. It found two real costs outside any per-operation path: a stack query whose result nothing used (about 129,000 instructions on every run), and the runtime's end-of-run walk growing a list the slow way (about 1 to 1.5 million instructions on three allocation-heavy programs once heaps are dropped on the calling thread). Both are removed; the gate is run again unchanged.
2. The second fix is a small change inside the verified runtime core (`eml_rt`), which the plan did not expect to touch: admitted as its own commit under that crate's full gate (Verus, Miri, its bench gate), Fable-reviewed, with no new trusted assumption. It also makes the VM's end of run cheaper.
3. What the new run structure costs by design is about 30,000 to 40,000 instructions per run (a monitor thread, the main worker's state, the run sequence), about 0.15 % of the smallest bench program; it is under the bound and is now reported at every gated unit.
4. The shorter gate you approved is in force from JT-3c (the count repeats to 0.014 % with the threads in place).
5. A run now flushes its output at every kind of end, including the driver-error path, where the committed code would have lost it.

## 13. The `eml_rt` commit's own gate fails on one row: the bench measured a fold the shipped binary never had (2026-12-03; 20bef471 local)

Read: `jt/JT-3b-question-4.md`; the researcher's `jt/RT-reserve-bench/diagnosis.md` whole (reproduction, the per-function diffs, the symbol tables, the candidate table, the one-unit experiment, the probe); `crates/eml_rt/CLAUDE.md` again. No cargo run. Confirmed by the Steward since section 12: `Ctx::flush` holds no output of its own, so 12.5's flush rule applies as written.

### 13.1 What the row says

- The change is what 12.3 asked for: one `reserve` in `Pages::blocks_in`, `requires` / `ensures` unchanged, vstd's own specification, no proof line and no trust item, 1,276 verified before and after, Miri and the full run green, a clean Fable review. Its saving is there: `list`, `map`, `map-reuse` about -1.3 M each in `rt.sh`; on the VM `list.em` -1.05 M and `orders.em` -1.77 M.
- `concat-copy` rose by 18 instructions per iteration (and `show-string`, `show-string-dense` by the same 18 on a tenth of the iterations). `blocks_in` runs twice in that whole run. The 18 are on the path that frees a large object: `release_large` → `return_page`, which tests whether any page is pinned. In the three bench binaries at the parent that test did not exist: they never pin, the compiler proved the counter is never written, deleted the test and the pin table, and called `free` directly. At 20bef471 the units fall differently and the test is back. A probe that adds only `black_box(limit)` to `blocks_in` gives the same +18. With one code-generation unit both commits fold and the difference is 58 instructions in all [all the researcher's V].
- The shipped `eml` binary has the test, out of line, at both commits [V: `nm`, `objdump`]. So nothing a user runs got slower. The row moved because the bench binary at the parent was measuring code that `eml` never contains.

So the instrument was wrong at the parent, by a known mechanism that benchmarks.md already calls fragile in two other places, and any later edit near `alloc.rs` could flip it again in either direction.

### 13.2 Ruling: option (2). The bench keeps the pin path live, as its own commit before the reservation. **Adopted per the user's standing rule**

I treat this as an item for the user because it decides how `eml_rt`'s bench gate (a rule of `crates/eml_rt/CLAUDE.md`) is read for one commit, and decide it under the standing rule.

What I weighed:
- (1) pass 20bef471 by ruling and record the cause. It leaves the instrument wrong: every later change to `eml_rt` or to a module that shares its unit can lose or regain the fold, each time a failed or a falsely improved gate and a diagnosis like this one. A gate passed by exception is also the first step to a gate nobody trusts. No.
- (3) withdraw the reservation and allow three native rows about +1.3 % to +1.5 %: gives up a real saving on both engines and relaxes the user's native gate because a bench binary was mis-built. No.
- An inlining attribute on `return_page` to chase the fold: no, and not only because it is trust item T17. It would tune shipped code to a bench artefact.
- Building the benches with one code-generation unit: stable, but then the bench is not built as `eml` is.
- (2) make the bench contain what the shipped binary contains. It removes the cause, costs a few lines of bench code, and after it both gates are read as written with no exception.

**The commit** `Keep the pin path live in the runtime benches`, on 403a6d05, before the reservation:
1. Each of the three bench programs (`rt_bench`, `rt_extern_bench`, `nrt_bench`) pins and unpins one real large object through `eml_rt`'s public API before its measured case, in one small function with a comment that cites the finding below. It is a real call on a real object: no `black_box`, no dead branch. If the compiler still deletes the pin test (checked by `nm`: `return_page` and the pin counter must be present in all three binaries), the pin becomes a measured case selected by the program's argument instead, and the Steward tells me.
2. No file under `crates/eml_rt/src` changes. Verus, Miri and the test runs are not affected; the usual G still runs.
3. benchmarks.md 「所見」 gains one finding (title by the Steward, in the document's vocabulary) with what a finding must have: the claim (the runtime benches keep a page pinned once so that the path that frees a large object is the shipped one; without it the compiler deletes the pin test in a bench binary, and the row then moves by 18 instructions per large free with any change that re-splits the units); the numbers and their machine and commits (403a6d05 and 20bef471, `concat-copy` +18,000,123, the probe, the one-unit experiment); what cites it (the comment in the three programs). The `rt.sh` table is not replaced inside the stage; the finding says that its `concat-copy`, `show-string` and `show-string-dense` values predate this and by how much.
4. **How its own gate run is read.** This commit changes the instrument, so for the rows the instrument changes, the comparison with its parent is a description, not a verdict. `bench/rt-gate.sh 403a6d05` is run and its output kept. Acceptance: (i) the rows that free a large object per iteration rise by about 18 instructions per iteration (`concat-copy` about +18.0 M, `show-string` and `show-string-dense` about +1.8 M each); (ii) every other gated row is within the bound (+0.1 %), the one-off cost of the pin at start included; (iii) the symbols as in point 1. A gated row outside (i) that is over the bound stops the unit and comes to me. The script is not changed and `crates/eml_rt/CLAUDE.md` is not edited: the rule there is about a change to the runtime, and this is the one commit that changes what the gate measures.
5. Implementer Opus; review Opus, then the Steward (bench code and one finding; no `unsafe`, no runtime code). It is a fix a gate found: not a row of 7.1, not counted in the 26.

**Then** 20bef471 is re-applied on that commit, unchanged, and `bench/rt-gate.sh <that commit>` is run **as written**: every gated row within +0.1 %, with the saving on `list`, `map`, `map-reuse`. If a row is over, it comes back to me; I do not expect one, since with the pin test always present the fold can no longer differ between the two sides. Then JT-3b as section 12.4 says, and the native gate against 3033068c as D-21 (f) is written.

The native gate is not touched by any of this: it runs `eml`, which always had the test.

### 13.3 Two notes that are not this stage's work

- The shipped path pays for the pin test on every large-object free with an out-of-line call whose frame is large because the pin table's lookup is inlined into it. The researcher's form E3 (`park` kept out of line, plain Rust outside `verus!`, no trust item) made that path 7 instructions shorter per free in the bench. That is a possible small gain in `eml_rt`, measurable honestly once the bench keeps the path live. Not done here: a roadmap note at the Close, with the number.
- The diagnosis could not say why cachegrind counts 35 where callgrind counts 32 for the same function. The gate's tool is cachegrind on both sides, so the comparison holds; the difference between the tools is noted in the finding and not pursued.

### 13.4 For the user (told; one item adopted per the standing rule)

1. **Adopted per the standing rule:** the small fix in the verified runtime core failed its own bench gate on one row, and the cause is the bench, not the fix. The bench programs never pin a page, so the compiler had deleted a pin check from them that the real `eml` binary always executes; the row moved when that deletion stopped happening. The bench programs now pin one page so that they measure the code that ships; that commit is read as a change of the instrument for the three affected rows, and after it the runtime fix passes its gate as written. No gate, bound or rule is changed, and nothing a user runs got slower.
2. The savings of the runtime fix are confirmed: about 1.05 M instructions on `list` and 1.77 M on `orders` on the VM, and the same on native code once heaps are dropped on the calling thread.
3. The flush rule of section 12 stands as written (confirmed: a `Ctx` holds no output of its own).

## 14. A durable rule for reading a failed bench gate; the order of the two bench commits (2026-12-03)

Read: `jt/JT-3b-question-5.md`; `jt/RT-reserve-bench/pin-variants.md` (the method, the symbol tables, the 35-row table of six variants); sections 12 and 13 again against what happened. No cargo run. The coordinator's observation is right: JT-3b has stopped three times on the bench gates and each stop was a fresh ruling. This section replaces case-by-case rulings with one rule, corrects my order of section 13, and says what stays strict.

### 14.1 What the three stops were

| Stop | What moved | What it was |
|---|---|---|
| 12 | every native row +160 k; three rows +1 M more | **work**: a function called that was not called before (`stack::caller`); more bytes copied by `realloc` because the heaps moved to another thread. Real, avoidable, fixed |
| 13 | `concat-copy` +18 per large free | **displacement**: the same source, entered the same number of times, compiled differently (a fold lost when the units split otherwise). Reproduced by a change that does nothing; gone with one code-generation unit |
| now | with the pin first: `list` / `map` / `map-reuse` +6 M; `find-byte` +1 per iteration; `find-bytes-1mib-windows` +0.19 % | the first is **work caused by allocator luck** (the same number of `realloc` calls, 735 of them copying instead of 2) on a list that the reservation stops growing; the second is the bench program's own code compiled differently; the third is in libc's `memcmp`, cause not determined |

Two things follow. First, the gates must stay strict on work: the two findings of section 12 were worth the stop, and a rule that waved through "the difference is in libc" would have hidden one of them. Second, a count that repeats to a few thousandths of a percent also sees every re-split of the compiler's units and every change of alignment, and with a bound of +0.1 % or +0.5 % each of those is a hard failure. Before the port the old counter's noise covered them; the user's own D-21 (f) was decided after five such rows had been "accepted as noise". They will keep coming: JT-3c to JT-17 add code to `eml_nrt` and `eml_native` in every unit.

My section 13 made this worse: I put a commit that changes the instrument in front of the fix and wrote an acceptance for it that its side effects could not meet. With the rule below neither special reading is needed.

### 14.2 The rule: how a failed bench gate is read (G-R). **Adopted per the user's standing rule**

It refines "fails the gate if it stays over" of D-21 (f) and the reading of `eml_rt`'s bench gate, so it is an item for the user; I decide it under the standing rule after weighing it against keeping every gate literal (14.1) and against the alternatives in 14.5.

0. The scripts, the rows and the bounds do not change. A gate that passes has passed. The rule applies only to a row that is over the bound.
1. **Attribute.** For each such row: the per-function difference of instructions between the two sides (builds with line tables, clones of equal path length, as the researchers did), and, for every function that accounts for more than 1 % of the row's difference, how often its body is entered on each side (callgrind; a body inlined on one side is counted by its nearest caller that is a function on both sides). The files are kept under `.git/nc-keep/jt/` and summarised in the commit message.
2. **Classify each function's difference.** It is **displacement** only if all of these hold:
   - (a) no commit between the two sides changes its source, a caller of it on the measured path, or a type whose layout it reads;
   - (b) its body is entered the same number of times on both sides;
   - (c) if it is a libc routine that copies, compares or allocates, its callers also call it the same number of times (no more copying, comparing or allocating was asked for; a `realloc` that starts to copy shows as more calls of the copy routine and is therefore not displacement);
   - (d) one independent sign: the difference is reproduced by a change that does nothing, or it disappears when the build has one code-generation unit, or it lies wholly in libc or in the bench program's own code.
   Anything else is **work**. If more than 5 % of the row's difference is unattributed, or a criterion cannot be shown, it is work.
3. **Verdict.** The row is judged on its work: the measured difference less its displacement, against the bound.
4. **Who decides.** The Steward, on the evidence, without waiting for me. Each digest lists every displaced row with its amount, the functions, the sign under (d) and the evidence files; I read that list at the digest, and a classification I do not accept is reopened. Work over the bound is a stop for me, as before.
5. **Limits.** On the native gate (the shipped binary, compared with B over the whole stage) a row carries at most +1.0 % of displacement; every carried row is attributed again at each checkpoint and at the Close and leaves the list when its displacement is gone; a row over the cap comes to me. On `bench/rt-gate.sh` (compared with the parent) nothing is carried.
6. **Record.** The plan's appendix gains the list "displaced rows" (row, gate, amount, functions, commit, evidence). The Close's message gives the whole stage's measured table beside that list, so the user sees what the shipped binary does, displaced or not. A displacement whose mechanism is worth citing becomes a finding in benchmarks.md 「所見」.
7. **Exposure.** When the attribution shows work in libc that depends on the allocator's or the layout's luck (a list regrown push by push, a copy that `realloc` may or may not make), the remedy is to remove the exposure in our code, as the reservation does. It is not classified away.
8. **The scripts** gain an option that subtracts a named displacement per row and prints it (`--displaced 'row=instructions ...'`, in `rt-gate.sh` and `native-gate.sh`), so that the reading is a command and not arithmetic by hand. It lands with JT-3c's change of `native-gate.sh` (the shorter gate, 11.5); until then the Steward subtracts by hand and shows the numbers.

Texts: benchmarks.md 「命令の数の測り方」 gains a paragraph with points 1 to 7 in the document's words, in JT-3c's commit with the script option (both CLAUDE.md files already point to that section, so neither is edited); 7.3.3 gains "a row over the bound is read by G-R (the Architect's section 14)"; 00 D-23 gains at its next edit "a row over the bound of D-21 (f) or of `rt-gate.sh` is judged on the work attributed to it; displacement (the same source entered the same number of times, compiled or aligned differently) is recorded and capped at +1.0 % per row on the native gate (user's standing rule, 2026-12-03)".

### 14.3 The two bench commits: the reservation first, then the pin, each read by G-R

Section 13's order (the pin first) and its acceptance are withdrawn. The order is:

1. **`Reserve a page's block list before filling it`, 20bef471, as committed, on 403a6d05.** Its gate output exists. `concat-copy` (+18,000,123) is displacement by the evidence already in hand: the whole difference is in `return_page` and `release_large`, whose sources no commit changed (a); `release_large` is entered once per iteration on both sides, and `return_page` is its inlined body on one side (b); it is reproduced by a `black_box` that allocates nothing and disappears with one code-generation unit (d). `show-string` and `show-string-dense` are under the bound. The work of the commit is the saving on `list`, `map`, `map-reuse`. **The gate passes under G-R**; the Steward records the row. No further measurement is needed for it.
2. **`Keep the pin path live in the runtime benches`, on top of it, with the pin called after the measured case** (the researcher's variant D; this changes "before its measured case" of 13.2, because a call before the `match` changes the bench program's own loop by one instruction per iteration in `find-byte`). By the table (D against R) its gate will show: a one-off of about 6,000 on every row (the pin itself: work, far under the bound); `find-bytes-1mib-windows` +6.76 M (+0.19 %), over the bound. That row is displacement **if** callgrind shows `memcmp` entered the same number of times on both sides and its caller unchanged, which is one run on each side and not an hour of research: (a) holds (no source on that path changes), (d) holds (it lies wholly in libc). If the call counts differ it is work and comes to me. The symbols must be present in all three binaries, as now.
   - Why keep this commit at all, now that G-R would handle a fold flip: it is written, it makes the benches contain what `eml` contains, and it stops the same three rows from flipping at every later change near `alloc.rs`. Its finding in 「所見」 is as 13.2 point 3 says, plus the `memcmp` row and the two things that were not determined.
   - It is still not a row of 7.1.
3. **JT-3b**, amended as section 12 says, on top; its native gate against 3033068c as D-21 (f) is written, read by G-R if a row is over.

The `list` / `map` / `map-reuse` rise of the pin-first order never occurs in this order; it is recorded in the finding as an instance of point 7 (the list that the reservation stops growing).

### 14.4 What stays strict

- Work is judged against the same bounds as before, on both gates, and a row of work over the bound stops the unit for me. Sections 12's two findings are work under this rule: a function called that was not called, and more calls of the copy routine.
- No gate is passed without a per-function attribution in a file. "It is probably layout" is not a classification.
- Displacement on the shipped binary is capped, re-checked at every checkpoint and shown to the user at the Close beside the measured table.

### 14.5 What I considered instead

- *Every gate literal, each artefact a ruling* (as until now): a day per unit for effects no source change causes, and the pressure it creates is to perturb code until the compiler falls back the other way, which is the kind of change this project forbids.
- *Wider bounds*: hides work of the same size as the displacement. No.
- *Build the gate's binaries with one code-generation unit*, so that the split cannot differ between the two sides: it removed the fold in the diagnosis (+58 instructions in all), and it may be the better instrument: the gate would then compare what the source says, while benchmarks.md's tables keep measuring the build that ships. But it does not remove alignment or allocator effects, the build is slower by an amount nobody measured, and I will not change the instrument a second time on an untested expectation. **Asked of CP-0**: one measurement (an Opus researcher): both gates between 3033068c and JT-3b's tip with one unit against the default, the build times, and whether the differences then equal the work that G-R attributes. If they do, I propose gate builds with one unit and G-R remains for what is left.
- *Compare each unit with the previous unit instead of with B*: loses the stage's cumulative bound, which is the user's protection against creep.

### 14.6 For the user (told; one item adopted per the standing rule)

1. **Adopted per the standing rule: how a failed bench gate is read from now on.** A row over the bound is first attributed function by function. Instructions that come from the same code being entered the same number of times but compiled or aligned differently ("displacement") are recorded and not counted; everything else ("work") is judged against the unchanged bounds and still stops the unit. On the gate that measures the shipped `eml`, displacement is capped at +1.0 % per row, re-checked at every checkpoint, and the Close shows you the whole stage's measured numbers beside the list. The gate scripts, rows and bounds are unchanged. Reason: the new counter repeats so exactly that every re-split of the compiler's units trips a bound of a tenth of a percent, and three such stops had held one unit for a day; the two stops that found real costs would still have stopped under this rule.
2. The order of the two small bench-related commits is corrected (my earlier order made the first one show side effects the second removes): first the runtime fix, then the bench change that makes the bench programs contain the code that ships.
3. At CP-0 one measurement decides whether the gates should build with a single code-generation unit, which may remove most of these effects at the root.

## 15. The run's flush needs a door `eml_rt` does not have: a verified `HostRef::flush` (2026-12-03)

Read: `jt/JT-3b-question-6.md`; `crates/eml_rt/src/host.rs` (`HostRef`, its `Clone` and `Drop`, `HostRef::new`, the `Host` trait's `flush`, `StdHost::flush`); `crates/eml_native/src/jit.rs` (who holds the host: `NativeMachine` holds a `HostRef` and passes clones to `eml_nrt::run`). No cargo run.

State accepted: 20bef471 and 6b0540e6 pass `rt-gate.sh` under G-R with the evidence the rule asks for (the `memcmp` row: entered 104,856,100 times on both sides, caller unchanged, wholly in libc); JT-3b at 7020126b passes the native gate as D-21 (f) is written with no row over, `empty` +38,620 (+0.162 %), the three allocation rows below B. That is what section 12 predicted, and the constant is the design's part.

### 15.1 The native.md deviation: right

native.md says that only the merged seat measures and that the separate seat does not; it does not say "at the main worker's first item", because no code does that before JT-15. Documents state the present (DIR-13). My 12.2 sentence for the separate seat is written at JT-15 with the code.

### 15.2 The flush: option (a), as a verified method with no new trust item; (b) is the fallback, decided now

What the rule is for (12.5): a run's buffered output is written at every end, as the VM's is, including the rows on which every `Ctx` is leaked, where the host is otherwise never dropped and never flushed.

Weighed:
- **(d)** keep the committed behaviour: loses the program's output on the driver-error row. No.
- **(c)** hand `eml_nrt::run` the host itself: a second way to name the same host on the engine's public surface, for one call. No. (The caller that made the `Arc<dyn Host>` can always flush its own copy, and `eml` is saved today by the order of drops; but "the run flushes at its end" is the engine's promise on the VM, and a caller of `NativeMachine` should not have to know that it must do it itself.)
- **(b)** flush through one sound `Ctx`: no change to `eml_rt`, and sound (`Ctx::flush` is `host_flush(&self.host)`, proved to change nothing of the `Ctx`; a `&mut Ctx` covers the struct, not the pages a kept driver may still write). But it leaves the row on which every worker panicked without a flush, and it makes the kept-driver row call a method on a retired `Ctx`, which the `Workers` contract words as "not read". It is a workaround for a missing door.
- **(a)** give `HostRef` the door. The Steward expects it to be `external_body` with a new trust row. It need not be: `host_flush` is already the `external_body` function of trust item T11, with its specification, and `Ctx::flush` is ordinary verified code that calls it. `HostRef::flush(&self)` can be the same: a `pub fn` inside `verus!` whose body is the call of `host_flush(self)`. That adds no `external_body`, no trust row and no FFI boundary; it makes an existing verified call reachable without a `Ctx`. It is also what `jit-repl` will need when a session ends a failed run whose `Ctx` it must not touch.

**Ruling: (a) in that form, as its own commit before JT-3b; if it cannot be written in that form, (b), with no further ruling.**

The commit `Let a HostRef flush its host`, on 6b0540e6:
1. `HostRef::flush(&self) -> <the result type of `Ctx::flush`>`, verified code calling `host_flush(self)`, with the `ensures` that `Ctx::flush` has as far as it applies (nothing of a heap is named). `Ctx::flush` may call it instead of `host_flush` directly if that is not a larger diff; otherwise it is left alone.
2. No `external_body`, `assume`, `admit` or `assume_specification` is added and `src/trust.rs`'s list does not change. **If the method can only be written with one of them, the unit stops there, the commit is dropped, and JT-3b takes (b)**: one `Ctx::flush` on one `Ctx` that is not a panicked worker's, before anything is leaked or dropped, on every row; the row on which every worker panicked writes nothing; native.md says exactly that; and the door is a roadmap note for the unit that next opens `eml_rt`.
3. One Miri test in `src/heap/tests/trusted.rs` (it crosses the Host boundary): a `HostRef` flushes a host whose every `Ctx` has been forgotten.
4. `eml_rt`'s full gate (`crates/eml_rt/CLAUDE.md`): Verus after a clean, verusfmt, the full run, clippy, fmt, Miri `trusted::` in both models, `bench/rt-gate.sh 6b0540e6`, read by G-R if a row is over. The public surface test follows (`surface::`): a safe method that names no runtime memory.
5. Implementer Opus; review Fable (the runtime core's public surface). Not a row of 7.1, not counted in the 26. This is the second and last change to `eml_rt` I admit in this stage for JT-3b; 7.3.3's `eml_rt` row names both.

JT-3b then, with it: `eml_nrt::run` flushes once at every end through the `HostRef` it owns, as 12.5 says: on the success row where the code flushes now (its error is the run's error, as the VM's is), on every other row after the result is decided and with its error ignored; no `Ctx` is used for a flush on any row, and the per-`Ctx` flushes of the committed code go. The two `settle` tests on the unclean rows expect one host flush; a test on the kept-driver row and one on the all-panicked row (a merged worker whose entry panicked) expect the buffered output written. native.md's flush rule is one sentence: "the run flushes its host once at every end; a panicked worker's `Ctx` is never used". The three wording nits ride with it.

The native gate on the final tree: the full procedure has passed on 7020126b and the change adds one call per run, so **one pass of each side is enough** for the final tree (the shorter form, a unit early); a row over is read by G-R.

Then the Fable review of the whole difference, the full sanitizer and Miri lines, the push and CI.

### 15.3 For the user (told; nothing is asked, nothing needed the standing rule)

1. JT-3b's native bench gate now passes as written, with no row over and no rule applied: the run structure costs about 38,600 instructions per run (0.16 % of the smallest program), and the three allocation-heavy programs are now cheaper than before the stage.
2. One more small change in the verified runtime core is admitted, the last for this unit: a `HostRef` can flush its host. It is verified code over an existing trusted function, with no new trusted assumption; if it turns out to need one, it is dropped and the flush goes through a `Ctx` instead, with one stated gap (a run in which every worker's runtime entry panicked writes no buffered output).
3. With it, a native run writes its buffered output at every kind of end, as the VM does.

## 16. JT-3b as pushed: my read and the digest check (2026-12-03; d1e1da51 on 20bef471, 6b0540e6, 4b463c56)

Read: `git show d1e1da51:crates/eml_nrt/src/exec.rs` (everything outside its tests) and `run.rs` (`run`, `NativeWorkers`, `on_worker`, `Retired`, `settle`, `lowest`, `stop_bit`); architecture.md 「公開の面と`unsafe`」 (the classification rule); the digests from 20bef471 to d1e1da51. No cargo run. This is the first of my two sampled reads before CP-0 (the second is JT-8).

### 16.1 The read

**No memory-safety finding.** The code is what sections 10 to 15 ruled: `run` takes `&raw mut self` and does not name `self` until the guard has dropped; `Published::new` publishes from a raw place; `with` borrows two disjoint fields for the closure only; `enter` copies `Entrances` by a raw place, holds nothing across `eml_enter`, and re-derives each borrow afterwards; `on_worker` keeps the `Ctx` in `ManuallyDrop` from its creation; the separate seat measures nothing and gives the main worker the limit under which no code runs; `settle` takes the success row only when no driver was kept and every worker returned `Ok`, names a stop-bit stop by the lowest worker that halted in code, flushes the host once through the `HostRef` on every row, and drops a `Ctx` only when no driver was kept and that worker did not panic.

**One finding, a classification, to be fixed in JT-3c (no hold): four private functions of `exec.rs` are safe and must be `unsafe fn`.** `ctx_of`, `worker_of`, `fatal` and `stop` take the raw `*mut NativeExec` and, inside an `unsafe` block, project a field place from it (`&raw mut (*this).ctx`) or dereference it. That is sound only if `this` is the live pointer of the run, a fact only the caller knows. architecture.md's rule is explicit for this case: "a private function too is an `unsafe fn` when its `unsafe` operation relies on a fact only the caller checks". Even the two that "only make a place" rely on it: projecting a field from a pointer that is not inside a live object is undefined behaviour whether or not the place is read. All call sites today pass the right pointer, so nothing is wrong at run time; the defect is that the four signatures promise more than they can keep, and the next arm written in this file (JT-3c adds two) could call them from a context where the promise does not hold without writing `unsafe`.
- Fix: the four become `unsafe fn` with a `# Safety` line ("`this` is the pointer the run's callback received, as for `Exec::enter`, and no reference derived from it is live" for `fatal` and `stop`; "`this` points into a live `NativeExec`" for the two place functions), and their call sites say `unsafe` with the clause they rely on. No behaviour changes; the placement tests are unaffected.
- Four Fable passes did not report it. The reviewers' checklist for every unit that adds `unsafe` gains one line: "each function, private ones included, whose `unsafe` block relies on a parameter or on state the caller sets up is an `unsafe fn` (architecture.md 「公開の面と`unsafe`」)". I will look for the same shape in `par.rs` at JT-8.

Two smaller observations, no action: a halting item flushes through its `Ctx` and `settle` then flushes the host again (harmless, and the item's flush keeps the order of output and error when the halt is not the last thing the run does); a host whose `flush` panics unwinds out of `eml_nrt::run` with every `Ctx` still in `ManuallyDrop`, so they leak and nothing is dropped mid-unwind (sound, as the digest says).

### 16.2 The digest

- **The two G-R classifications: accepted.** `concat-copy` at 20bef471: the difference is in two functions no commit changed, entered the same number of times (one of them as an inlined body), reproduced by a change that does nothing and reduced to 58 instructions with one code-generation unit: all four criteria. `find-bytes-1mib-windows` at 6b0540e6: libc's `memcmp` entered 104,856,100 times on both sides, its caller unchanged, wholly in libc; the remaining 6,118 is the pin's own work, far under the bound. Both are recorded in the plan's 13.11 with their evidence. Nothing is carried (they are `rt-gate.sh` rows), and the native gate carries none.
- **The native gate:** no row over on the final tree, `empty` +37,859 (+0.158 %) against the 90,000 mark; the allocation rows below B. Accepted.
- **Rejected findings: none.** The carried wordings (N1 to N3, D1 to D5) and the assertion that a flush error wins over a leak report on the success row go into JT-3c, in the paragraphs and tests they belong to. Agreed.
- **Files outside 5.4's map:** all are ones a ruling admitted (the `sequence.rs` doc comment, the two `eml_rt` commits, the bench programs) or tests and CI lines. K1: `spawns.rs` only. Agreed.
- **JT-3c's load is too mixed.** Beside its own work (the `Entry` and `Job` arms, the three stubs as `Door`s, the RA-16 tests, the seed test, and now 16.1's fix) the digest gives it the gate scripts' short default and `--displaced`, the G-R paragraph of benchmarks.md and D-23's two sentences. Those are tooling and a document about the instrument; they do not belong in a Fable-reviewed diff of the engine's `enter`. **They go into a commit of their own**, `Read a failed bench gate by attribution` (the two scripts' option and default, benchmarks.md's paragraph), Opus with the Steward's review, not a row of 7.1, before or after JT-3c as is convenient; JT-3c's own gate needs neither (one pair of each side is an argument the scripts already take). D-23's sentences ride with whichever commit next edits 00.
- **The `Script` tests of a foreign END and exit code** stay "JT-3c if the helpers allow, else a CP-0 fix": if they would add a second subject to JT-3c's review, they are a CP-0 fix.
- **JT-2's and JT-3a's notes:** ruled in 10.9. JT-3a's note that vm.md's `Finished` pattern already lacked two fields before this stage: not this stage's to correct (DIR-13 as amended covers sentences a unit makes false), and vm.md goes at vm-retire.
- **Delegation:** as ruled. Opus implementers; Fable on every review of the unit and of `eml_rt`'s public surface; Opus then the Steward on bench code; Sonnet nowhere near a judgement. Three advisors were consulted before three rulings of mine, which is what CLAUDE.md asks for soundness questions.

### 16.3 For the user (told; nothing is asked)

1. JT-3b is pushed. My own read of its `unsafe` code found no memory-safety defect. It found one thing to correct in the next unit: four small private functions take a raw pointer and are written as safe functions although only their caller can know the pointer is valid; by the project's rule they must be `unsafe fn`. Nothing misbehaves today; the fix makes the next person who calls them state why it is allowed.
2. The Steward's two classifications under the new gate-reading rule are accepted; the native gate carries no displacement.

## 17. JT-3c's stop: one `argv` shared by every worker, and the contract of `run` (2026-12-03; staged on d1e1da51). The last ruling of this arrangement

Read: `jt/JT-3c-question.md`; the Fable advisor's `jt/JT-3c-advice.md` (sections 1 to 3 in full: the confirmation, the reachability, the comparison of fixes, the fatal path, the tests, the clauses K-1 to K-4 with their table, `ResumeIo`). No cargo run. A soundness matter: a Fable advisor first, then this ruling. Items I would have put to the user are decided under the standing rule, which ends with this section.

### 17.1 F-1: accepted, blocking. A task or job item is entered with words in `enter`'s own frame

The defect is real: one `Entrances`, so one `argv`, reaches every worker; root items on worker 0 and task or job items on any worker read and write the same words with no ordering. It is a data race on plain words, it can hand worker 0 another task's closure as the root's `Task`, and it breaks DIR-10. It is reachable by a caller who meets `run`'s `# Safety` as written (the staged two-worker test is one), so the public contract was insufficient; no compiled program reaches it at this commit.

**The fix is the advisor's (i):** `enter` has a local `[u64; ARGV_WORDS]`, takes its address once with `&raw mut` and never names it again; task and job items are called with it; `entrances.argv` is used by root items only, which run only on worker 0. I checked the reasoning I can check from here: the pointer is not derived from `this` and is no reference, so H-2's five points are untouched; `eml_enter` passes `argv` in a register and stores it nowhere, and the fatal path returns into `enter`, whose frame is never cut, so the words outlive every use; `enter` is not re-entered on a worker (a join runs in native frames or blocks, it does not call `enter`). Rejected with the advisor: the words as a field of `Worker` (an entry's `&mut Worker` would cover memory a stub reaches by raw pointer); one `argv` per worker from the factory (a third thing to own, for nothing). Root items keep the caller's `argv`: its length is the caller's and the caller reads results from it after the run.

Texts (the advisor's, accepted verbatim): the replacement sentences of `run`'s `# Safety` on `entrances.argv` (root items only, worker 0's thread only, at least one readable word; a task or job item's `argv` is the worker's own for that one call, and `start`, `resume`, `job` keep no pointer to it); `ARGV_WORDS` private to `exec.rs`; `Entrances`' doc; native.md 「`Image`」 and 「実行の始めと終わり」; plan 5.3 H-2 gains "`Entrances.argv` is the root items' only; a task or job item is entered with words in `enter`'s own frame."

Tests, all in this commit: `exec::tasks::two_workers_enter_task_items_at_once` (two barriers; each item reads its own closure and its own markers; the two addresses differ from each other and from the run's `argv`; it fails on the staged tree without a sanitizer); the root's word recorded by a `root_result` stand-in; the job item's `argv` asserted not to be the run's. **A seventh TSan step is admitted now**, in CI and testing.md: `-p eml_nrt --lib -- exec::tasks::` (with `--skip fatal::` only if the implementer shows it is needed, and says so). testing.md's sentence that only one worker runs code is rewritten.

Why no gate saw it, and the rule that follows: the tests that run two workers through `enter` are lib tests, and no Miri or TSan line ran them. The plan's own R-7 says each sanitizer line arrives in the unit that adds its tests; 7.3.3 had scheduled the native TSan line for JT-10. **From now on a unit that adds a test with more than one worker adds, in the same commit, the sanitizer line that runs that test**, and its report names the line. 7.3.3's TSan row is amended to say so.

### 17.2 F-2: the written contract. Accepted as the advisor wrote it

- `run`'s `# Safety` gains K-1 to K-4 (the thunks' use of `cells` and the core under SM-7 and C1 to C3; who takes the one reference in `argv[0]`; the end a task leaves, worded without the crate-private `Current`; the job's end with SM-5's `share` clause).
- The `SAFETY` comment at the call of `sequence::run` is replaced by the advisor's text (the four things the engine does through the `WorkerCore`; everything else is the caller's thunks' promise).
- The table "call in the new arms, discharged by" goes into the unit's report and the review; `returned`'s and `run_stands`' `# Safety` cite K-1 to K-4.
- One point is left to the unit that writes the rows (JT-7), in its Review line: whether a value a `finish_ok` row deposits must already be shared to the task's ID (the reviewer's stronger reading) is the depositing row's duty under JG-6 and is settled there, not in `enter`.

### 17.3 F-3: `ResumeIo`. Accepted: the truth stated now, the door decided at JT-7

`enter` stays as it is (it cannot tell the machine's stub from a stand-in, and the arm must be testable). The emitted `resume` stub is documented as the entrance of `Resume` items only (`image.rs`, `thunk.rs`, `jit.rs`, native.md); a stand-in test pins the `ResumeIo` arm's `argv` layout. JT-7, which first makes a `ResumeIo` item reachable, gains a Work and a Review line: how the continuation of a `ResumeIo` item receives the pair. My direction for that unit: **two doors, `resume` and `resume_io`, each with one contract**, the second calling the compiled `Std.Async.resume_io` as the VM does, so that no door serves an item kind it is wrong for; one stub that reads the kind is the alternative the unit may argue for. Until then `NativeMachine` discharges `run`'s contract for `ResumeIo` by unreachability, and `jit.rs` says that in so many words.

### 17.4 The smaller fixes and tests: accepted

`opened`'s `# Safety` (the provenance of the entry and the job, the `argv` clause); `enter` cites SM-5 and `sequence::run` for what it relies on; `Current` leaves `run`'s public contract; tests of `exit` inside a task item and inside a job item; the `ResumeIo` layout test. The implementer's note that no limit class is set for task and job items until JT-4 is right as stated (the state is the conservative one and no compiled code reaches such an item).

### 17.5 The kind 2 row: accepted. **Adopted per the user's standing rule**

`eml_native` `machine::symbols_cover_adapters_and_helpers` expects three more names (`eml$stub$job`, `eml$stub$resume`, `eml$stub$start`). `symbols()` exists to name every code address the machine defines; the machine defines the stubs at every load; leaving them out to keep the expectation would bend the design to a test. Plan 7.4.2 gains: "`machine::symbols_cover_adapters_and_helpers`: the helpers' list gains the three stubs (`eml$stub$job`, `eml$stub$resume`, `eml$stub$start`), JT-3c; the machine names every code address it defines."

### 17.6 After this

One Opus fix round, a fresh Fable review of the fixes, the gates with the new TSan step, the commit, the shorter native gate against 3033068c with `empty`'s difference reported (the stubs add code to every load; the mark is 90,000), the push and CI; then `Read a failed bench gate by attribution`. At that point the arrangement of Architect, Steward and Critic ends by the user's decision. What a successor needs from me is in `.git/nc-keep/jt/handoff-architect.md`.

### 17.7 For the user

1. A blocking soundness defect was found by the Fable review of JT-3c before the commit: all workers shared one argument buffer, a data race once task items run on more than one worker. Fixed by giving each task or job item its own words in the entering function's frame; a two-worker test and a new ThreadSanitizer step now cover it. No shipped behaviour was affected (no compiled program can reach a task item yet).
2. The contract of the engine's `run` now states what a caller's entry code must uphold for tasks and jobs.
3. **Adopted per the standing rule:** one test's expected list gains the three new stub names.
4. A rule added from this: a unit that adds a multi-worker test adds the sanitizer line that runs it in the same commit.

## 18. JT-3c's native gate fails on work: no stub is emitted before a row needs its door (2026-12-03; a8ec6254 local). The last ruling

Read: `jt/JT-3c-question-2.md`; `jt/JT-3c-advice-2.md` section 1 (G-1: what the engine writes, what the emitted stubs pass, the Reprs, the VM's path); amendment S-43; `std/Async.em` 49-64, 101-108, 355-356 (`start_task`, `resume_task`, `resume_io`, `start`). No cargo run. Items I would have put to the user are decided under the standing rule, which ends after this section.

### 18.1 The gate: option A. **Adopted per the user's standing rule**

The reading is right: `empty` +642,849, every row +500,000 to +641,000, all of it Cranelift compiling three functions on every load. That is work under G-R (new bodies entered), far past the mark, and by 12.1's own test it is the part that nothing needs: no compiled program can make a task or job item at this commit.

- **C** (accept about 600,000 per run until JT-7) would carry known work through four units' gates and hide anything smaller. No.
- **B** (emit only where reachable) is A with more code today, and keeps stubs that are wrong (18.2).
- **A**: the machine emits no stub. `Entrances.start`, `.resume`, `.job` are `Option<Door>`; `NativeMachine` passes `None`; `enter` answers an internal error for an item whose door is absent. `eml_nrt` keeps what JT-3c is for: the `Entry` and `Job` arms, the item's own `argv`, K-1 to K-4, the stand-in tests, the two-worker test, the TSan step. Removed: `Stub` and `define_stub`, the stub part of `jit.rs`, `clif::the_task_and_job_stubs`.

**`Option<Door>` is not an interim shape, and S-33's objection does not apply to it.** In JT-3a an optional field would have existed only until the stubs came. Here "absent" is a state the finished design has for good: a door enters compiled code that exists only in a program that loads `Std.Async` (or uses `par` / `compute`), exactly as `root_result` is already `Option<Door>` for a program whose `main` has no `Async`. A program without tasks has no task door and pays nothing for one. The engine's check ("an item whose door is absent is an internal error") is the same kind as the arity check of a rooted program.

Texts:
- 5.3 H-2, the `Entrances` bullet: "`Entrances { main, argv, result_rc, root_result: Option<Door>, start: Option<Door>, resume: Option<Door>, job: Option<Door> }`. A door is present only when the program holds the code it enters; `enter` refuses an item whose door is absent with an internal error. The code generator emits no stub of its own: each door is a thunk over a compiled function, supplied by the unit that first makes its item reachable (JT-7: the task doors; JT-8: the job door). `Entrances.argv` is the root items' only; a task or job item is entered with words in `enter`'s own frame."
- JT-3c's unit text: "the three stubs emitted by the code generator" leaves; "`Entrances`' three task and job doors as `Option<Door>`, absent from the machine" enters. S-33's "plain `Door`" is superseded by this ruling.
- **7.4.2 row 9d is withdrawn** (and with it my adoption in 17.5): `machine::symbols_cover_adapters_and_helpers` keeps its expectation, since no stub is defined.
- native.md 「`Image`」: the doors and when they are present; no sentence about emitted stubs.
- One Opus fix round, a Fable pass on the difference, the gates, the shorter native gate again: I expect `empty` back at JT-3b's value (about +38,000). Then the push and CI, then `Read a failed bench gate by attribution`.

### 18.2 G-1 and S-43: the stub shape of H-2 was wrong, and the doors are the standard library's own entries

Confirmed from the advisor's evidence and from std [V: `std/Async.em`]: `Std.Async` already has the three functions "the runtime calls by name", kept monomorphic so that their names fix their ABI: `start_task f` (installs the `Async` handler and runs `f ()`), `resume_task k w = k w`, `resume_io k w op = k (w, op)`. The VM enters tasks through them. The stubs H-2 described applied the closure or the continuation directly: a started closure would run under no `Async` handler, and a continuation would receive the raw `Wake` tag where it expects a boxed value (`Woke` would be read through address 0, `Cancelled` as `Woke`). So H-2's stub shape was a correct entrance of no compiled task item. The error was in the design the plan carried (and I approved); it was caught by the second Fable review before anything could reach it, and under A the wrong stubs never land.

**S-43: accepted in content.** It was applied on the advisor's text without my review, on the belief that the arrangement had ended; it had not, but the text is right. With A its sentence "the emitted `start` and `resume` stubs are a correct entrance of no compiled task item" becomes "no stub is emitted"; its JT-7 Work and Review lines and its JT-8 Review clause stand, sharpened as follows.

**Direction for JT-7 (replaces 17.3's "two doors" sentence with the full statement):**
- The task doors are thunks over the compiled functions `Std.Async.start_task` (door `start`: `argv[0]` the closure the start row passed), `Std.Async.resume_task` (door `resume`: `argv[0]` the continuation, `argv[1]` the wake) and `Std.Async.resume_io` (a third door `resume_io`: `argv[0]`, `argv[1]`, `argv[2]` the operation number). `enter` routes `Resume` to `resume` and `ResumeIo` to `resume_io`; no door serves an item kind it is wrong for.
- Each word of `argv` reaches compiled code in the Repr of the parameter that receives it: the thunk is made for the function's signature, so the raw `Wake` tag meets an `enum` parameter and the raw operation number an `int` parameter, as on the VM. Nothing in `eml_nrt` boxes them.
- The three functions are in a program exactly when it loads `Std.Async`; the `Image` names their code only then, and the doors are `None` otherwise.
- Tests the unit must have beside S-43's compiled cancelled-resume test: a compiled task whose first operation is an `Async` operation (it fails without the handler); a compiled `ResumeIo` whose continuation reads the operation number.
- Cost to watch: a thunk is a function Cranelift compiles (about 200,000 instructions each on this instrument). Three per load of a program with tasks is what the design needs and is stated in the unit's record; the unit should make one thunk per signature per machine, not per item kind, and may consider whether these three fixed signatures need generated thunks at all. `empty` loads no `Std.Async` and must not move.

**Direction for JT-8:** the job door is decided there with the same test: what compiled code a job's closure is entered through, with the argument and result in the Reprs that code expects (S-43's Review clause). If that is an application of a closure to `()`, the unit says which compiled function performs it; it does not bring back a hand-emitted stub without showing its Reprs against a compiled job.

### 18.3 For the user

1. **Adopted per the standing rule:** the native bench gate failed at JT-3c on real work (about 600,000 instructions per run: three small helper functions compiled at every program load that no program can use yet). They are not emitted; the engine's side of the unit stays. The test-list change of 17.5 is withdrawn with them.
2. Those helpers would also have been wrong: the approved design had them call a task's code directly, bypassing the standard library's entry functions that install the task's effect handler and box the wake-up value. The second Fable review caught it before any program could reach them. The unit that first runs a compiled task (JT-7) enters tasks through the standard library's own entry functions, as the VM does, with tests for exactly the two failures.
