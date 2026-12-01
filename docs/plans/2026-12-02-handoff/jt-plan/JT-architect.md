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
