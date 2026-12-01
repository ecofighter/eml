# jit-tasks: re-examination against the tree at 07743df6 (`Close sched-core`), revision 2

2026-12-01, the Steward-to-be. Read only; no cargo process was run. Tags: [V] read in the tree or a kept file today (file:line), [I] inferred, [C] the Critic's check that I did not repeat. "plan" is `docs/plans/2026-11-17-jit-tasks.md`; "01" is `docs/plans/2026-11-17-runtime/01-design.md`; paths without a prefix are under `crates/`.

## Revision

Inputs: `jt-plan/JT-critic.md` (B-1, B-2, S-1 to S-11, N-1 to N-7) and `jt-plan/JT-architect.md` (A-1 to A-6, the order change, then B-1, B-2, S-8, S-11 after the Critic).

| Finding | Verdict | What changed here |
|---|---|---|
| B-1 injected driver needs the merged seat | accepted (the Architect's replaced A-5) | H-1: separate, except a run with an injected driver, which is one worker in the merged seat on the helper's sized thread; `Start.driver` is this stage's; 13 `with_driver` sites listed by U-1 (5.4) |
| B-2 shape (V) invalidates `ctx.runtime` | accepted; my H-2 recommendation was wrong | H-2 rewritten as the pointer rule (five points), a placement test and a Miri test with its mutant, all in U-3; D-17 and S-1 corrected |
| S-1 calling-thread stack needed at the swap | accepted | the calling-thread query moves into U-3; `eml_nrt/tests/run.rs`'s 14 tests stay merged on a sized thread (kind 3, listed) |
| S-2 H-5 misdescribed the lend | accepted | H-5 rewritten from vm.md 「`blocking` の呼び出し」 [V: `docs/spec/vm.md:1109-1114`] |
| S-3 the seed budget has almost no native effect | accepted, modified in one point | H-9 says so; no new counter: budget yields are read from `RunStats.parks` (seeded minus `Sequential`). Reason against a counter in `eml_nrt`: `Counts.reorders` is frozen as one sum [V: `sc/cp-b.md` Freeze], and a yield is `yield_now`, a park the existing field already counts [V: `config.rs:37`; I: `yield_now` is `park_time 0`, U-1 confirms] |
| S-4 no mechanism for forced interleavings | accepted | T-2 names the mechanism per test |
| S-5 5.4 undercounts `Machine` | accepted | 5.4 carries the classification rule and the `Machine` line counts; the three counts per file are U-1's |
| S-6 kind-1 tests missing | accepted | section 5 adds `cli.rs:1925`, `cli.rs:1989`, the per-form snapshot of `api.rs:1363`, the harness and `bench/native.sh` |
| S-7 U-7 not commit-sized; R-2's premise unchecked | accepted | U-7 split in three (mechanism, remaining rows, restatements); U-1 produces the file-to-row-group matrix and fixes the slice order from it |
| S-8 U-6, U-8, U-10 need Fable | accepted (the Architect too) | the review column |
| S-9 G0 does not establish G-18; Windows seen four times | accepted, modified | G0 runs the reverse-dependency closure of the crates touched, not always the full run (the closure of `eml_nrt` is `eml_native`, `eml_cli`, `eml_test_support`; of `eml_sched` it is nearly everything, so that unit runs the full suite); a push and one CI run after every Fable-marked unit |
| S-10 the N-worker stop path has no tool | accepted | a TSan probe of one `fatal::` test in U-3; S-8 names the gap |
| S-11 Q-2 lacks option (d) and the depth limit | accepted | Q-2 |
| N-1 to N-7 | accepted | A-3's stop condition verbatim in the `par` unit; stress counts scoped; K1-a named for `eml_vm/src/lib.rs:683`; Q-1 and Q-3 corrected; the too-small-stack test sizes its own thread; dev-dependency edges listed for U-1; the DIR-14 ledger row |
| Architect: `par` directly after the first `Async` slice | accepted | `par` is U-8, after the mechanism unit U-7; no dependency prevents it (it needs job items and the stubs only) |
| Architect A-1, A-2, A-4, A-6, R-1 to R-9 | taken as ruled | sections 2, 4, 6 |

Rejected: nothing. Two modifications are stated above (S-3's counter, S-9's "full run per unit").

Unit count: 22 (was 19). Checkpoints: CP-0 after U-8, CP-A after U-15, CP-B after U-17, Close.

Verdict: the plan's goal and decisions stand and `eml_sched`'s frozen API is enough (plus A-1's two additive items). The executable plan is written from sections 1 to 6 below; three questions are the user's (section 7).

## 1. Drift

| # | Premise | Tree | Consequence |
|---|---|---|---|
| D-1 | 01 §11.2, §2.2: `drive::<NativeExec<M>>(this, Until::..)`, `enter(this, call, argv) -> Result<(), Fatal>`; plan §3 line 36: "`drive(Until::Root)` runs until the root scope has closed" | `Exec::enter(this, item: Item) -> Result<(), Halt>` [V: `eml_sched/src/exec.rs:93-112`]; `drive` is `pub(crate)`, no `Until` [V: `drive.rs:116`]; the root is `Step::Root(Main)` / `Root(Result)` [V: `drive.rs:177-192`] | plan §3 reworded: worker 0's loop runs `Item::Root(Main)`, reads `WorkerCore::root()` once, and runs `Item::Root(Result)` after the verdict reads the scope closed |
| D-2 | 01 §11.1: `Worker<M>`, `core: WorkerCore<NativePolicy>`, `children: Vec<Child>`; 01 §11.2: job open and close by the engine | No `NativePolicy` (`InOrder`, `Seeded`, `Standard`) [V: `sc/cp-b.md`]. The loop opens and closes every item [V: `drive.rs:311-378, 389-427, 432-461`]. RA-16: no join stack | no `children`, no `Child`; a job item's engine work is the limit class, `argv`, the stub, `set_end`; `Worker` is not generic [V: `eml_nrt/src/worker.rs:15`] |
| D-3 | 01 §11.3: `TaskCx<'a, E: Exec>`; `on_own`, `run_ready`, `Pending::run`, `end_run()` | private to `eml_sched::sequence`. `exit` from an item that is not `main`: `cells::end_with_exit` then `Err(Halt::Stopped)`; settles as `Stopped { Cause::Halt }` with `exit: Some(n)` [V: `cells.rs:5995`, `eml_sched/tests/end.rs:330-332`] | the settle table of H-6 (A-4) |
| D-4 | 01 §11.4 signatures; packed `(id, serial)` | `take_own -> Result<Option<Job>, RunFault>`, `wait_join(core, serial)`, `join(ctx, right: Word, id)` [V: `fork.rs:22, 48, 71, 90`] | as plan JT-8 |
| D-5 | 01 §11.5: `limits::set` called by `drive`; the safepoint collects | the caller is `NativeExec::enter`; `WorkerCore::collect` is `pub(crate)` [V: `core.rs:567`]; today's safepoint lowers NOTICE of worker 0 [V: `eml_nrt/src/services.rs:34`, `run.rs:31-33`] | A-2 (ruled): lower NOTICE of `core.index()`, collect nothing |
| D-6 | 01 §11.5: a new `defers` argument | the service already takes `ep_helper`, the lowering passes it [V: `services.rs:25`, `eml_native/src/lower/safepoint.rs:31-34`] | the existing argument gets its meaning; the `n < m` arm passes 1 |
| D-7 | 01 §11.6 run steps in `eml_nrt` | all in `sequence::run` [V: `sequence.rs:29-41, 175-270`]; the GUI `Park` reaches a run only through `RunConfig.main_park`, set for the VM only today [V: `eml_cli/src/main.rs:146-149`] | plan text only |
| D-8 | plan says nothing of the seat | `RunConfig.seat` defaults to `Merged` [V: `config.rs:162-167, 219`]; `Workers::stack` answers only for started threads [V: `sequence.rs:199-206`]; an injected driver is refused unless N = 1 and merged [V: `sequence.rs:194-197`] | H-1 (B-1) |
| D-9 | plan JT-3: `Slot.stack` declared here | `Signs` frozen with `current`, `phase` [V: `sc/cp-b.md`, `run.rs:912`] | A-1 (ruled): `WorkerCore::set_stack`, `Signs::stack`, added at U-4 |
| D-10 | plan JT-6: a spending row "yields when it answers true" | a row cannot yield; std yields only in `check_cancelled`, which no std function calls [V: `std/Async.em:138-141`, grep]; runtime.md leaves the choice to the engine [V: `docs/spec/runtime.md:187`] | H-9 |
| D-11 | plan §6: "`masked` hook tests" | none exist [V, C]; `masked` has one user, `eml_cli/src/lib.rs:345` | `spawns.rs`'s row `("eml_cli/src/lib.rs", "Masked::new", 1)` changes instead [V: `eml_vm/tests/spawns.rs:19`] |
| D-12 | counts `(45, 187, 1, 101)`, `SHARED` 230, line 620 | `(45, 189, 1, 101)`, 234 entries [V: `eml_native/tests/rows.rs:64, 68`]; `SHARED.len() == 232` [V: `eml_rows/src/rows.rs:847`]; atomic rows at 625-628 | new counts `(45, 189, 1, 3, 98)`; entries 335 at the end [I] |
| D-13 | `ui.rs:574, 624` | `eml_cli/tests/ui.rs:580, 630, 1893`; `eml_vm/src/lib.rs:683` (K1-a), `eml_nrt/src/run.rs:239`, `eml_sched/src/config.rs:124` [V] | kind 3; the VM literal is named with its K1 clause (N-3) |
| D-14 | 01 §11.10 line counts | 301 tests in the 13 files, 21 in `eml_rows/tests/gui.rs` [V] | 5.4 |
| D-15 | crate change is two edges | `stack.rs` needs `libc` (unix) and `windows-sys` (windows), both in the workspace [V: `nix/crate-graph.sh:39`]; the restatements need dev-dependencies of `eml_native` on `eml_io` (the test driver) and on `eml_rows` with `gui` [I, N-6] | U-1 lists every new edge and dev-edge with its `nix/crate-graph.sh` row |
| D-16 | lir.md gets D-ET-2 and R-5 | R-12 describes `Options.masked`; R-5 says "the head of a new run"; R-3 names the two driver entries [V: `docs/spec/lir.md`] | R-12 rewritten at the swap; R-5: `call` is `Item::Root(Main)`; R-3 gains the native `with_driver` |
| D-17 | plan JT-2: Miri with a `Script` that calls the shipped entries | a `Script` owns its own core and `Ctx`; a failing `shim` ends in naked asm | Miri runs the row bodies from a `Script`, and, on a real `NativeExec`, `with` and the entries that do not fail (B-2) |
| D-18 | `compile_native` "loses the call" | it then equals `compile` [V: `eml_cli/src/lib.rs:265-290`] | deleted (R-8) |
| D-19 | native.md 「断る形」: no held argument, no eml closure called from Rust | both false once task rows are lowered [V: `docs/spec/native.md:419-435`] | the mechanism unit states how a held argument is passed [I: the row's parameter Repr]; U-1 confirms |
| D-20 | `eml_nrt::image::Start` | clashes with `eml_sched::sequence::Start` | renamed `Program`, the item table of H-2 |

Confirmed, not drift: the six `Finished` literals; no `TypeRow.address` yet; `Counter::word` is the slot's address [V: `counters.rs:27-35`]; `bench/pfib.em` exists, `bench/atomic.em` does not; `own_driver` is `unsafe fn` [V: `core.rs:134`]; `pool::submit`'s pin clause [V: `pool.rs:32-42`]; the 7 `native: skip` files all name the depth limit [C].

## 2. Hard problems

### H-1 Stacks, the seat and the calling thread (B-1, S-1)

- Seat (the Architect's replaced A-5): a native run is `Seat::Separate`, except a run with an injected driver, which is one worker in `Seat::Merged`. The seat is chosen in one place on the engine's side (`NativeMachine`: separate, unless the caller came through the native `with_driver`, an `unsafe fn` under lir.md R-3). `eml_nrt::run` honours `config.seat` and has no branch on why. A session (`Workers::session`, `Scripts::lending`, a caller's `Ctx`) stays `jit-repl`'s.
- The calling thread's stack is needed from the swap on: it is the main worker's (separate) or worker 0's (merged). `eml_nrt::run` queries it once, before `sequence::run`, and stores `Option<(base, top)>` in the factory; `on_worker` of the calling thread's place takes its limit from the pair. The query (`stack.rs`: `libc`, `windows-sys`) is U-3's; U-4 keeps the limit classes, `Signs::stack` and the safepoint.
- A started thread uses `top = SP`, `base = top - Options.stack` as today [V: `eml_nrt/src/run.rs:109-114`].
- Calling thread too small (at most 4 MiB below `top`, or a failed query): separate seat: the first pinned start is SC-4's error and the run otherwise proceeds; merged seat: worker 0 would run `main` there, so the run is refused before `sequence::run` with the same error text [I: U-1 confirms the wording with the plan's SC-4].
- Tests: `execute_native` runs on a 16 MiB scoped thread (the helper's, outside `eml_nrt`); injected-driver tests run merged on that thread; `eml_nrt/tests/run.rs`'s 14 tests call with the default (merged) configuration [V: `grep`, C: lines 62, 104] and stay merged on a thread the test sizes; the test of "too small" sizes its own thread (N-5).
- Depth: a pinned task has a few MiB on every OS where a worker has `Options.stack` (1 GiB). A program that recurses deeply under `Async.start_on_main` and passes on the VM can fail natively; the helper's 16 MiB hides it in tests. native.md 「VMとの違い」 item 1 says so; U-1 lists the UI files that run pinned tasks. Q-2.
- N workers reserve N x 1 GiB of address space; a thread that cannot start ends the run before any item (X-18).

### H-2 `NativeExec`: the pointer rule (B-2)

My first recommendation ("`Worker` boxed, `ctx.runtime` set once, `with` as two reborrows through the owner") is not built: a `&mut` made through the owner after the raw pointer was published invalidates `ctx.runtime` under Stacked Borrows, and the next entry's `worker::of` [V: `eml_nrt/src/worker.rs:161-166`] uses a dead pointer. The rule, as the Architect states it, for U-3:

1. Every access to the `Worker`, its core and the `Ctx`, by `Exec::with`, by `Exec::enter` and by every entry, goes through a pointer derived from the one `*mut NativeExec` the `run` callback received. `ctx.runtime` is set from a pointer derived from that pointer (`addr_of_mut!`), once, before the first item, and cleared by a guard when `run` returns.
2. While `ctx.runtime` is set no reference to the owner exists: no `Box` deref, no `&mut NativeExec`, no `&mut` of the struct that contains the `Worker`. A boxed `Worker` is turned into a raw pointer (`Box::into_raw`) before the pointer is published and rebuilt only after it is cleared.
3. `with` makes its two `&mut` (core, `Ctx`) from field places of the raw pointer; they end when the closure returns. `enter` holds no reference across `eml_enter`.
4. The `Worker` does not contain the `Ctx` and the `Ctx` does not contain the `Worker`.
5. Placement test in `eml_nrt`: in the file that implements `Exec`, `&mut *this` and `&*this` do not occur; `eml_enter` has one caller; `set_runtime` has one setter site and one clearing site.

Test (U-3, a Miri line of `eml_nrt`, both borrow models): on a real `NativeExec`: `with`; an entry that succeeds (`plain`, and a `shim` whose body returns `Ok`) called directly with the `Ctx` pointer; `with` again; a second entry. The mutant "`with` reborrows through the owner" must fail under Miri; the unit report shows it.

The rest of H-2 stands:
- The policy type is fixed: `WorkerCore<Standard>`; `TaskCx<'a, M>`.
- `Program` (D-20) names `main` (thunk, code, `result_rc`), `root_result`, and three stubs the code generator emits once per machine: `start` (`argv[0]` closure, applied to `()`), `resume` (`argv[0]` continuation, `argv[1]` wake, `argv[2]` op), `job` (`argv[0]` closure, result left in `argv[0]`). `Job.site` is not read natively. This is plan JT-5's `Image.tasks`.
- The engine's duties at a task item (RA-16) and the two mutation tests as plan JT-6.

### H-3 `par` natively (A-3)

- The sequence of 01 §11.4 with a frame record `{ id: u32, serial: u64, parent: u32, evv: Word, class }` in a stack slot, passed by pointer to `eml_nrt_fork(ctx, g, record)`, `eml_nrt_left(ctx, record)`, `eml_nrt_join(ctx, l, r, tag, record)`.
- Order (ruled): `eml_nrt_fork` saves the parent's `evv` into the record with `switch_task((), parent)`, then calls `fork`. native.md 「`par`」: the `evv` is saved in the frame record before the fork and put back after the join; the record owns that reference; on the fatal path the record is cut with its frame and the reference is not released.
- The swap does not discharge `fork`'s clause "`g` reaches no object that `Ctx::heap_mut`'s `# Safety` keeps from `share`": that is a fact about what a `par` child's closure can reach. Stop condition of the `par` unit, verbatim from the Architect: (1) the unit cites the rule the VM's `par` rests on for this fact, by section; (2) if no document states it, the unit stops and the question goes back to the Architect with the VM's fork path, as a soundness question about `par` on both engines.
- Nothing but a value or the fatal path leaves the sequence (children total, class `Stops`, `exit` and every wait need `IO` or `Async`). A cut frame's listed job is dropped with the `Run`; an item that returns with an unjoined fork is the loop's fault [V: `drive.rs:341-348`].
- `shared_objects` and `reuses` are schedule-dependent at more than one worker; at one worker nothing is taken [I].
- CLIF pin (G-13): three entry calls, two `eml$apply$1` calls, one compare, no unwind point, no cleanup block.

### H-4 Task rows over `cells`

- 101 rows [V: `eml_rows/src/rows.rs`, the task group]: `Async` 38, `Chan` 6, `Atomic` 4, `Net` 19, `Stream` 15, `Exec` 11, `Tls` 3, `Gui` 5.
- The checklist of every row unit: C1 to C4; `here()` and `own_driver()` only to `cells` functions; no core method that takes the registry while the row holds it; `own_driver` and `pool::submit` only inside an item; `spend()` before the driver borrow; `reclaim_if_due` before `Registry::start` and every publish and `share`; a signal park calls `Registry::watch` in the registering section.
- One table macro (R-9, with the Architect's conditions): it emits each entry and its descriptor row as `entries!` does; nothing on the run path dispatches over the table; no `#[used]`; `Checked` named only in `mode.rs`; the "spends" mark is on the row. Files by group from the start: `rows/task/{async_, chan, stream, exec, net, tls, gui, atomic}.rs`.
- `Aside` at the shim as 01 §11.3; a `shim` body runs inside the macro's closure, so every guard is dropped before `eml_fatal` [V: `docs/spec/native.md:29-33`].
- A task's end: `finish_*` rows deposit the outcome in `Current`; `enter` calls `cells::finish` after the stub returns (the VM's `deposit` rule [V: `eml_vm/src/vm.rs:3534-3545`]).
- No native row calls a `cells` function that waits by token (`Runnable::Token` at `schedule` is an internal error [V: `core.rs:292-301`]); a placement test.
- Which rows a program reaches is not known per UI file: U-1's matrix (S-7) decides the slice order.

### H-5 Blocking C (S-2; rewritten from vm.md 「`blocking` の呼び出し」 [V: `docs/spec/vm.md:1080, 1109-1114`])

- What is lent and what is copied: an object argument is lent with a `PagePin` only when it lies in a large-object page; C reads and writes it in place on the pool thread, a large `MutUnboxedArray` included, and the take does nothing for it. Any other object is copied: the job owns the copy, and the copy of a small `MutUnboxedArray` is written back on the owner's worker at the take, whatever the wake.
- The two rules that make "only that C call reads or writes the lent range" true (T16), which the native rows keep and U-16's review checks: (1) every object argument is held by the waiting task's continuation from the submit until the take returns; (2) a task cancelled after the submit resumes only after the job has ended; only the take releases the continuation.
- Pins: taken on the submitting worker before `pool::submit`; dropped by the job after C returns and before the answer is built. A job writes through a pin only an object that no root and no other task reaches, and that has no scanned field (both, joined with "and": `sc/cp-b-architect.md`, `sc/sc17-architect.md`).
- Every pool job goes through `pool::submit`; the cancelled case drops the value on the worker (`Answer::Cancelled`) [V: `pool.rs:81-111`].
- Tests: the abandoned call under ASan ("still reads its lent argument after every heap of the run is dropped"), and in checked mode the bytes read through the pin are compared after the object is freed and after the heap is dropped, because ASan does not see an overwrite of mapped memory [C: `sc/cp-b-architect.md:113`].
- Carried for the Windows review: IOCP paths that insert slots outside `submit`'s head.

### H-6 The fatal path, panics and `exit`

- `eml_fatal` cuts to the item's own `eml_enter`; below it everything is a value. With one `eml_enter` per item nothing crosses toolkit frames (G-15, G-16).
- `Halt::Stopped` keeps today's flush; after `Halt::Panicked` the factory neither flushes nor reads the `Ctx`.
- The settle table (A-4, ruled; native.md 「実行の始めと終わり」, U-3). The first recorded stop decides.

| `Outcome.stop` | that worker's `Retired.error` | `Outcome.exit` | Result |
|---|---|---|---|
| `None` | - | any | `Ok(Finished)`; take in remote frees (calling thread's heap last), end checks over every heap in one call, stats summed |
| `Stopped { Cause::Halt }` | `Some(e)` | any | `Err(e)`; no check |
| `Stopped { Cause::Halt }` | `None` | `Some(n)` | `Ok(Finished { exit: Some(n) })`; no end check, nothing swept |
| `Stopped { Cause::Halt }` | `None` | `None` | `Err(Internal("a worker halted without an error"))` |
| `Stopped { Cause::Fault(f) }` | - | any | `Err(f)` named `<native code>` |
| any `driver_kept` | - | - | as above, every `Retired` leaked |

- At N workers a stop ends every running worker through `eml_fatal`. ASan skips `fatal::`, Miri cannot run the stub, and TSan's tolerance of the cut is unknown (S-10): U-3 probes one `fatal::` test under TSan and writes the result into testing.md; if it passes, the table's rows are tested with stand-in thunks under TSan; if not, testing.md names the stop path as covered by plain runs only.

### H-7 The main worker's `Park`

`sequence::run` makes the `Park` from `config.main_park` [V: `sequence.rs:208-215`]. The engine's parts: `GateHost`'s implementer over `&mut WorkerCore<Standard>` (`own_driver` is `unsafe { core.own_driver() }.map(drop)`: the borrow is dropped at once) [V: `eml_rows/src/gui.rs:20-29`]; the CLI passes `gui_park` for both engines; the main worker's stack (H-1); `next_owner(true)`. The `Gui` rows call `open_gate` / `release_gate` with no registry guard held.

### H-8 Limits at the safepoint (A-2)

- `limits::set` is the one writer of `stack_limit`; `enter` sets the class (`Root`, `Job`: `Stops`; `Entry`: `Task`). The hot path is unchanged and pinned.
- The safepoint lowers NOTICE of `core.index()` and collects nothing. runtime.md 「workerのループ」 gets the Architect's paragraph in U-3; native.md says the same at the safepoint. U-1 states whether vm.md gives the VM a collect inside a running task; if so, 「VMとの違い」 names it and any UI file that depends on it is a kind 2 item for the user.
- `Hit::Raise`: park `Fault::Raised { IO_RESOURCE_LIMIT }` only when `ev_find(io_effect)` finds a handler, else the fatal `DepthLimit`. Its tests need a `Task` item: stand-in in U-4, compiled in U-7.

### H-9 The operation budget and `Seeded` (S-3)

- Spending rows call `spend()` and drop the answer. `AsyncSpendBudget` answers "the cell's budget ran out, or `core.spend()`".
- What this gives, stated in the plan: `spend_budget` has one user, `check_cancelled`, and no std function calls it [V]. Native seed coverage is therefore the ready-queue order (`pick`) plus the checkpoints a program writes itself. About 90 rows call `spend()` for the count only.
- Documents that change: stdlib.md 「操作の予算」 (under a seed a checkpoint also yields when the policy's budget ran out; runtime.md:191 keeps the two budgets separate elsewhere); native.md 「VMとの違い」 item 2 (the VM's `Seeded` preempts inside an entry; native code does not).
- The Close metric: `reorders > 0` per file can hold with no yield. The Close message reports, per seed, the files with `reorders > 0` and the files whose `RunStats.parks` exceeds the `Sequential` run's (budget yields). No counter is added (Revision).

### H-10 `Std.Atomic`

As plan §4 D-15, as one early unit (U-6, Fable: fast code uses a word as an address; safety rests on the verifier rule and `TypeRow.address`). `prim yield_to` occurs in 9 test files [V]; U-1 lists which pin a message and whether today's passes emit LIR the new window rule rejects [C: not checked by anyone yet].

### H-11 The root split (D-10 (b))

Its own unit (U-2): translate, `Program.root`, text, verifier, the VM's call (K1-b). VM-testable; the only unit that touches `eml_vm` for an IR change.

### Architect items: all ruled

A-1 accepted (additive, U-4; the "not set" form freezes at CP-0); A-2 accepted; A-3 accepted with the stop condition; A-4 accepted; A-5 replaced (H-1); A-6: U-1 writes the table "frozen item -> consumer (unit) -> test"; `Start.driver` is this stage's; an item with no production caller at `Close jit-repl` is deleted there.

## 3. Health concerns

### Soundness

- S-1 The borrow pattern of `with` / entry / `with` is under Miri (H-2); only the stub itself is outside every tool. Fable reviews U-3.
- S-2 `Ctx::set_runtime` is safe, so "`ctx.runtime` is this run's `Worker`" is each entry's promise; one setter site and one clearing site (placement).
- S-3 Nothing fallible in `on_worker` outside `run`: the stack query, the constants region and the `Worker`'s lookup tables (sorted per worker today [V: `worker.rs:55-81`]) are built before `sequence::run` and shared.
- S-4 Constants and data slots are written once before `sequence::run`; the start barrier orders them before any code.
- S-5 `Engine::end` takes every retired heap in one call (`owners().check` over all); the one-heap form [V: `mode.rs:48`] goes.
- S-6 `Retired` and the factory are `pub(crate)`; `eml_nrt::run::run` stays the one `pub unsafe fn`; the native `with_driver` is `pub unsafe fn` with `# Safety` (R-3).
- S-7 Each unit that adds entries states the rows of lir.md 「エンジンの約束」 it relies on; the docs unit only audits.
- S-8 TSan and ASan instrument the runtime's Rust, not generated code: they do not check isolation across workers (the checked-mode audits and the N = 8 stress run do), and the N-worker stop path may be outside both (H-6). testing.md says both.
- S-9 Every test whose run ends through an entry's error lives under `fatal::` (G-18).

### Maintainability

- M-1 The restated tests exist twice until VR-2 (about 11,000 lines): a DIR-14 duplicate; U-1 names its ledger row with VR-2 as the deletion date. One helper module in `eml_native/tests/common` carries the VM tests' helper names over `execute_native`.
- M-2 Row files by group from the start (H-4).
- M-3 One predicate, `rows::lowering(row).is_some()`, read by `unsupported` from U-6 on.

### Test health

- T-1 A lost wake shows as a hang: latches opened on every exit path; a hang-only mutant is recorded as such.
- T-2 Forced interleavings, per test (S-4). No test policy in `eml_nrt`. "`par` taken" and "`par::a_join_wait_with_a_compute_and_a_task`": stand-in thunks in `eml_nrt/tests` whose left child waits on a latch the right child opens, so a take is certain (the prototype's "par taken on worker 1"). "Stop during the wait": the test thread spins on `Signs::phase == Join` (DIR-8's allowance), then stops the run. `workers::`: stand-in items with latches. Compiled-program tests assert schedule-free facts only (outputs, error classes).
- T-3 Refused in review: asserting which worker ran a job; `claims > 0` on a compiled program; real-clock timers near the scheduling noise; a default worker count.
- T-4 The 1 s rule: restated files are measured at `-j 1` in their unit; a test over 1 s is split.
- T-5 Miri: two new lines of `eml_nrt` (the pointer-rule test in U-3, the row scripts from U-7), each with a budget set at its first run and split before 100 s.
- T-6 The stress run (N = 8, checked, `par/`, census) is an `#[ignore]` test on a listed line (N-5 (a)).
- T-7 Stress before commit (N-2): the new stand-in multi-threaded tests of `eml_nrt` 2,000 times; compiled multi-worker restatements 100 times each wave, as one queued process.

## 4. Simplifications (all accepted by the Architect)

| # | Plan | Proposal |
|---|---|---|
| R-1 | `NativeExec` beside the old `run.rs` for three units | the swap first: one unit replaces `eml_nrt::run`'s body. Conditions: `bench/native.sh` and the `nrt_bench` rows before and after; the native gate; a Fable review |
| R-2 | all rows, then all lowering, 183 files at once | vertical slices; each names the files it expects to turn on (the count snapshot shows only the first rejecting form [C]) |
| R-3 | `Worker<M>`, `children`, `TaskCx<E>` | `Worker`, no child stack, `TaskCx<'a, M>` |
| R-4 | "workers 1..N-1" as code | a test wave; a needed change in `eml_sched` is an escalation |
| R-5, R-6 | D-15 and the root split inside larger units | their own early units |
| R-7 | sanitizer lines at the end | each line in the unit that adds its tests |
| R-8 | `compile_native` kept | deleted |
| R-9 | an entry per row by hand | one table macro |

## 5. Test changes by kind

Unit numbers are section 6's. U-1 turns "listed by U-1" into names; it greps `E0004`, `unsupported`, `compile_native` over `crates/*/tests`, `bench/` and `docs/`.

### Kind 1

| File | Tests | Unit |
|---|---|---|
| `eml_native/tests/unsupported.rs` | `async_row_is_rejected`, `every_row_with_a_held_argument_is_rejected`, `the_first_function_and_row_are_reported` | U-7 |
| | `par_is_rejected` | U-8 |
| | `blocking_c_is_rejected`, `forms_are_sorted_and_distinct` | U-16 |
| `eml_cli/tests/cli.rs` | `native_rejects_with_e0004_and_exit_1` (1925), `load_only_with_native_still_rejects_with_e0004` (1989): both run `PAR` [C] | U-8: re-pointed to a form still refused (blocking C), then deleted at U-16; U-1 decides which |
| | `native_refuses_workers_other_than_one_and_gui` (about 2044) | U-18 |
| `eml_cli/tests/api.rs` | `compile_native_reports_each_rejected_form_once` (1363), `compile_native_keeps_an_accepted_program` (1399) | U-16 (deleted with `compile_native`) |
| `eml_nrt/tests/run.rs` | `the_worker_stack_is_reserved` (421), `the_stack_limit_is_three_mebibytes_above_the_base` (208): restated on the factory or deleted, by name | U-3 |
| VM tests not restated | by file and construct (5.4) | none now; VR-2 |

### Kind 2

| What | Where | Unit |
|---|---|---|
| Core IR / LIR texts of `Async` mains | `eml_core_ir/tests`, `eml_lir/tests/text.rs`, `lowering::every_program_lowers_to_the_same_text` (listed by U-1) | U-2 |
| `spawns.rs` site list | `eml_vm/tests/spawns.rs:19` (K1-a) | U-3 |
| run-end errors of `eml_nrt` | `eml_nrt/tests/run.rs` (585 and neighbours) | U-3 |
| `trust::` and `entries::` lists of `eml_nrt` | unit tests | each unit adding a file or entry |
| `eml_sched/tests/placement.rs` rules reading `eml_nrt`; `the_hooks_decide_nothing` gains `stack` | | U-3, U-4, U-7 |
| CLIF pins: safepoint, the `n < m` arm | `eml_native/tests/clif.rs` | U-5 |
| the verifier's four window messages | the files of H-10 | U-6 |
| `rows::the_rows_are_partitioned` counts and task clause | `eml_native/tests/rows.rs:26-69` | U-6, each row unit |
| `compile_native_reports_each_rejected_form_once`'s snapshot (one line per form [C: its program unread]) | `eml_cli/tests/api.rs:1363` | U-7, U-8 |
| native UI count snapshots, in steps; final form without `rejected` / `unlowered` | the two `.snap` files | U-6 to U-16 |
| the harness: `for_each_native_file`, `NativeTally` stop reading `unsupported` | `eml_cli/tests/ui.rs:846-890` | U-16 |
| `bench/native.sh`'s `rejected` handling | `bench/` | U-16 |
| `RunStats` parity: `shared_objects`, `reuses` schedule-dependent for native `par` at N > 1 | harness, testing.md | U-8, U-19 |
| harness outputs of the native worker and seed runs | `eml_cli/tests/ui.rs` | U-19 |
| `surface.rs` `SAFE` entries | | U-3 and each unit |
| `bench/atomic.em` pin (K1-e) | `eml_vm/tests/bench.rs` | U-20 |
| plan §1's `async/counter.repl` natively: it is `jit-repl`'s; the completion condition is corrected | plan | U-1 |

### Kind 3

- `Finished` literals: `eml_cli/tests/ui.rs:580, 630, 1893` (U-3).
- `eml_nrt/tests/run.rs`: the 12 remaining tests run on a sized thread; configuration and expectations unchanged (U-3).
- `unsupported.rs`'s two surviving tests move to `rows.rs` (U-16).
- Each restated test with the VR-2 deletion of its original is one kind-3 move.

### 5.4 The VM tests restated natively (K2)

Classification rule for U-1, by construct: a `Machine::new(..)` that loads and runs one program is restated on `NativeMachine`; appending, session roots and recovery are `jit-repl`'s; `with_driver` is restated at one worker in the merged seat through the native `with_driver` (13 sites [C]: `api.rs` 449, 552; `ffi.rs` 528; `io.rs` 384, 436, 610, 660, 1001, 1065, 1071, 1794; `signal.rs` 310; `seat.rs` 68); `placed` / `placed_jobs` read `claims` and what the job did, or are not restated; `preemptions`, `Seeded` preemption and `Seat` internals are not restated. U-1's table carries three counts per file: restated, later stage, not restated.

| VM file | Tests | `Machine` lines | Unit |
|---|---|---|---|
| `run.rs` | 20 | 0 | U-3 (sync), U-10 |
| `api.rs` | 33 | 11 | U-3, U-10, U-17 |
| `tasks.rs` | 29 | 0 | U-10 |
| `roots.rs` | 8 | 4 | U-10 |
| `par.rs` | 19 | 0 | U-8 (one worker), U-17 |
| `chan.rs` | 17 | 0 | U-11 |
| `io.rs` | 41 | 14 | U-12, U-13 (the `HoldingDriver` tests, merged), U-17 |
| `signal.rs` | 11 | 4 | U-13, U-17 |
| `pinned.rs` | 34 | 5 | U-15 |
| `seat.rs` | 9 | 20 | U-15 (few expected) |
| `eml_rows/tests/gui.rs` | 21 | - | U-15 |
| `ffi.rs`, `ffi_abandon.rs` | 34, 12 | 8, 9 | U-16; whether the abandoned-call test has a restatable original is U-1's (if not, it is a new test) |
| `workers.rs` | 34 | 14 | U-17 |

### New tests

As the plan names them, plus: the pointer-rule Miri test and its placement test; the settle table's `Cause::Halt` rows; the end check over N heaps reports a leak in a peer's heap; the TSan probe; the checked-mode byte compare through a pin; the stand-in "taken" tests of T-2; the too-small calling thread in both seats.

## 6. Execution flow

### Units

| Unit | Content | Gate beyond G0 | Review |
|---|---|---|---|
| U-1 `Start jit-tasks` | executable plan; per-test classification (5.4); the matrix "rejected UI file -> row groups" from the compiled programs (183 files) and the slice order it fixes; the A-6 table; the DIR-14 ledger row; edges and dev-edges; pins that hold today; baseline | - | Steward |
| U-2 root split | D-10 (b), K1-b | `eml_core_ir`, `eml_lir`, `eml_vm`, UI | Opus; Steward |
| U-3 the swap | `eml_nrt::run` over `sequence::run`; `NativeExec` under the pointer rule; factory, `Retired`, settle table, end checks over N heaps; the seat choice and the native `with_driver`; the calling-thread stack query; NOTICE of `core.index()` with runtime.md's paragraph; `Finished`'s three fields (K1-a for the VM literal); `masked` and every spawn deleted; H-1's frame-chain test; stand-in tests; the Miri line; the TSan `fatal::` probe | Miri both models; ASan; cross clippy (the query is per OS); `bench/native.sh` and `nrt_bench` before and after; native gate | Fable |
| U-4 limits | `limits.rs`, classes, `Signs::stack` (A-1), the safepoint over `eml_steps::limit::hit`, `landed`, `failed` | full suite (`eml_sched` changes); ASan | Fable |
| U-5 limit lowering | `ACTION_RAISE`, the `n < m` arm, `ACTION_UNWIND` deleted | CLIF pins; native gate | Opus; Steward |
| U-6 `Std.Atomic` | D-15 whole; `unsupported` reads `lowering` | verifier tests; pins | Fable |
| U-7 task mechanism | the table macro; start, finish, park, ready, take; the three stubs; `Item::Root(Result)`; held arguments; stand-in tests; the row-script Miri line; the first UI files | Miri; ASan | Fable |
| U-8 `par` | the three shims, the frame record, lowering, `Done::Join`; A-3's stop condition; restated `par` (one worker); stand-in "taken" and "stop during the wait" | CLIF pin (G-13); ASan; TSan on the stand-ins | Fable |
| CP-0 | root, entry, job, fork and join all consumed | full G; Critic (the unsafe core); Architect (A-6 table, freeze of A-1's form) | |
| U-9 remaining `Async` rows | scopes, cancel, shield, budget, time, root rows | Miri; ASan | Fable |
| U-10 `Async` restatements | `tasks`, `roots`, `run`, `api` (one worker); first TSan / ASan native task lines in CI | `-j 1` timing | Opus; Steward |
| U-11 `Chan` | 6 rows, `ParkSend` / `ParkRecv`; restated `chan` | Miri; TSan | Fable |
| U-12 I/O a | `Stream`, `Exec`, `ParkIo`, `ParkIoUntil`, `OpReady`; restated `io` (part) | Windows cross clippy; ASan | Fable |
| U-13 I/O b | `Net`, `Tls`, `ParkSignal`; harness clock and signal marks; the injected-driver restatements | as U-12 | Fable |
| U-14 `compute` | `ForkJob`, `TakeJob`, `DropJob`, `Done::Cell`; `par::a_join_wait_with_a_compute_and_a_task` | Miri; TSan | Fable |
| U-15 main worker | pinned starts, `GateHost`, the `Gui` rows; restated `pinned`, `seat`, `gui` | feature-off runs; ASan | Fable |
| CP-A | every task row and `par` at one worker | full G; Critic (rows against `cells`) | Architect |
| U-16 blocking C | `rows/blocking.rs`, `c.rs`, `DATUM_C`, edge to `eml_cabi`; `Unsupported`, `compile_native` deleted; harness and `bench/native.sh`; restated `ffi`, `ffi_abandon` | ASan; the checked byte compare | Fable |
| U-17 N workers | helpers and harness pass worker counts; the multi-worker restatements; `workers::` | TSan; stress locally | Fable |
| CP-B | every program at N workers | full G; Critic (concurrency, the end of a run) | Architect |
| U-18 CLI | usage errors lifted; `gui_park` for both engines; Q-2's outcome | `cli::` | Opus; Steward |
| U-19 harness | native `par/`, `async/` at 2 and 8; `async/` seeds; parity; `ui::limit_depth_native`; the stress test and its CI line | `-j 1` timing | Opus; Steward |
| U-20 bench and CI | the JT-14 rows, `bench/atomic.em`, the `bench/net` reading | actionlint; native gate | Steward |
| U-21 docs | docs/future pruned; the promise audit; CLAUDE.md | `citations::`, `surface::` | Opus; Steward |
| U-22 Close | Fable whole-branch review; `Close jit-tasks` | full G; CI | Critic, Architect, Steward |

If U-1's matrix shows that the entry wrapper or a std wrapper reaches a later group's row, the Steward reorders U-9 to U-15 from the matrix; `par` stays at U-8.

### Gates

- G0, every unit: build; `cargo nextest run` of the crates touched and every crate that depends on them (the reverse-dependency closure; a change in `eml_sched`, `eml_rt`, `eml_extern` or `eml_lir` is the full run); clippy with `-D warnings`, the feature-combo lines for the crates touched; `cargo fmt`; `nix/crate-graph.sh --check` when an edge, feature or re-export moved; K1's diff check; the unit's greps from plan §1.
- A push and one CI run after every Fable-marked unit (Windows and both Linux targets run there).
- The mutation list per unit; hang-only kills marked.
- Native gate (00 D-21 (f)) for a change of native code or a run path of `eml_nrt` / `eml_rt`; `crates/eml_rt/CLAUDE.md`'s gate for `eml_rt`.
- Checkpoints: full `cargo nextest run --no-fail-fast`; every Miri, TSan, ASan line; both Verus crates after `cargo clean -p`; the ledger pass; CI. CP-0's report lists every place the implementers wanted something `eml_sched` does not give.

### Roles

- Architect (Fable): direction checks at CP-0, CP-A, CP-B, Close; A-3's stop condition if it fires; any frozen item.
- Steward (Fable): the plan, rulings on reviews, amendments.
- Critic (Fable, fresh): the four checkpoints.
- Implementers and routine reviews: Opus. A Fable-marked unit (U-3, U-4, U-6, U-7, U-8, U-9, U-11 to U-17) is not committed on another review alone.

### Cadence and lessons

One cargo, Miri, sanitizer or Verus process at a time; no docs edit during a full run; `git diff --no-ext-diff`; `command ls`; `.em` probes under `timeout` and a memory cap; macOS TSan with `--test-threads=1`; T-7's stress counts; the full local run (about 23 minutes [V: `sc/cp-b.md`]) at checkpoints, before each push and where G0 asks; Fable consults batched; the Close re-measures `bench/rt.sh` and 「ネイティブの数値」 only.

## 7. Questions for the user

| # | Question | Options | Views |
|---|---|---|---|
| Q-1 | The stage is 22 units (the plan allowed 16; its risk row asks before splitting) | (a) one stage, checkpoints CP-0, CP-A, CP-B; (b) split at CP-A: `jit-tasks` = U-1 to U-15 (every task row and `par` at one worker; blocking C still refused, N workers untested natively), a second stage = U-16 to U-22 | Mine: (a). The Architect: (a). (b)'s first half is green but meets no completion condition of plan §1 and costs a second Start and Close |
| Q-2 | Pinned tasks and `Std.Gui` run on the process's first thread, on its stack. On Windows that is 1 MiB by default [I: confirmed in U-3], so every pinned task ends with `the calling thread's stack is too small for main-thread tasks`. On every OS a pinned task has a few MiB where a worker has 1 GiB: a program that recurses deeply under `Async.start_on_main` and passes on the VM can fail natively | (a) link `eml` with a larger first-thread stack on Windows and macOS, document `ulimit -s` on Linux; (b) Windows only; (c) no change, document; (d) `eml run` starts one large-stack thread to be the calling thread where the toolkit does not need the process's first thread (Windows, Linux with Qt), no link flag, no `ulimit` note; macOS still needs the first thread, so it keeps 8 MiB or takes (a)'s link flag | Mine: (d), plus the macOS link flag of (a): one mechanism on two systems, and macOS cannot be helped otherwise. The Architect: no objection to (d) (the thread is the artifact's; `eml_nrt` still starts none). The Critic raised (d) |
| Q-3 | When the Fable limit is reached mid-stage | (a) Opus continues the units not marked Fable and all gate runs; Fable-marked units wait; (b) everything waits; (c) Opus also reviews Fable-marked units, Fable re-reviews later | Mine: (a). (c) contradicts CLAUDE.md's rule that a soundness matter is not settled on an implementer's or a reviewer's judgment alone, and 13 of 22 units are Fable-marked, so it would need the user to lift that rule; not recommended |

Told, not asked: two items are added to a frozen type (A-1); inside one native entry nothing is collected (A-2); the merged seat exists natively for injected-driver runs only (B-1).

## Additional checks

- [V] today, second pass: `std/Async.em:138-141` (`check_cancelled` has no std caller); `eml_cli/tests/cli.rs:1925, 1989`; `docs/spec/vm.md:1080, 1109-1114`; `RunConfig::default()` in `eml_nrt/tests/run.rs`; `RunStats.parks` at `config.rs:37`. No cargo process run.
- Not checked: that `yield_now` is counted in `parks` (H-9's metric); whether `Session::compile` returns `Trusted`; the per-test split of 5.4; the UI-file-to-row-group matrix; the Windows first-thread default; TSan and `eml_fatal`; whether the new verifier rule rejects LIR today's passes emit; the VM's fork path and what a `par` child's closure can capture (A-3); `nix/crate-graph.sh`'s dev-edge rows.
