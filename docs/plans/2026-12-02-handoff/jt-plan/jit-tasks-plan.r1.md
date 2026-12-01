# Stage jit-tasks: native code runs every program, fast and checked, at N workers

- Created: 2026-11-17 (design-level plan); refreshed into this executable plan 2026-12-01 after the re-examination (`.git/nc-keep/jt-plan/JT-reexam.md`, revision 2), the Architect's rulings (`JT-architect.md`), the Critic's round (`JT-critic.md`) and the user's decisions (`JT-decisions.md`).
- Base: main @ b93a0080 (the merge of `sched-core`), or the tip of main after the docs-trim merge if that lands first; JT-1 records the hash as `<base>`. Line numbers are hints read at 07743df6; code is addressed by item names, docs by section names.
- Status: executable plan. Approving it is the agreement for section 5.2 (the changes to 01, recorded as 00 §D D-23 by JT-1), for the test changes of 7.4 and for the user decisions of section 11.
- Design documents: `docs/plans/2026-11-17-runtime/00-decisions.md` (00, wins), `01-design.md` (01) §11 as changed by 5.2, `02-ledger.md`. docs/spec/runtime.md is the scheduler's specification and wins over 01 wherever both speak. This file stands alone where it differs from 01.
- Roles: the Architect owns direction (DIR-n, RA-n of `.git/nc-keep/direction.md`, carried here as JG-n); the Steward owns this plan and its execution; the Critic is a fresh adversarial examiner. The execution orchestrator follows section 9.
- Language: this plan is English. `docs/`, code comments and CLAUDE.md prose are Japanese, drafted in English and translated with PLaMo (`form: plain`, identifiers and section names in `glossary`, earlier parts as `history`), reviewed, with no space between Japanese and Latin characters or inline code. Text marked `EN:` is such a draft. A unit's report states the PLaMo calls it made.
- Tags: [V] read in the tree at 07743df6, [C] the Critic's check, [A] the Architect's ruling, [I] inferred, **[JT-1]** a fact JT-1 must confirm before the unit that uses it (collected in 10.1).
- Units are JT-1 to JT-22. They replace the design-level plan's JT-1 to JT-16; the old numbers appear only in 5.2 and section 12.

## 1. Goal and success criteria

- Goal: native code runs the task layer on `eml_sched`'s scheduler: task rows, `par` and `compute`, blocking C, limits at the safepoint, the main worker and its `Park`, workers 1..N-1, signals and the fatal path. Every program is accepted natively, fast and checked, at any worker count; native seed runs cover `async/`. The VM changes only under K1.
- Success criteria (commands from the repository root):
  - S-1: no form is refused: `grep -rn 'Unsupported\|fn unsupported\|compile_native' crates --include='*.rs'` prints nothing outside `crates/eml_clink`, `crates/eml_types` and `crates/eml_rt` (their unrelated `unsupported` helpers); the two native UI count snapshots have no `rejected` and no `unlowered` line; `bench/native.sh` prints no `rejected`.
  - S-2 (G-10): `grep -rn 'strand\|Stacks\|CreateFiber\|thread_local!' crates/eml_nrt/src crates/eml_native/src` prints nothing; `placement::eml_enter_has_one_caller` passes; `Exec::enter` has one caller (`eml_sched`'s `placement::enter_has_one_caller`).
  - S-3 (G-13): the CLIF pin `par::the_sequence_has_no_unwind_point` passes.
  - S-4 (G-14): docs/spec/native.md 「VMとの違い」 has exactly four items; every `-- native: skip` mark names item 1; outputs are compared on every file but the `-- workers: skip` ones.
  - S-5 (G-15..G-17, DIR-4): `grep -rn 'thread::Builder\|thread::scope\|thread::spawn\|clear_end' crates/eml_nrt/src` prints nothing; `limits::the_stack_limit_has_one_writer` passes; the safepoint's hot path pin is unchanged.
  - S-6 (G-18): every commit passes `cargo nextest run`; `placement::a_test_that_reaches_eml_fatal_is_in_a_fatal_module` passes **[JT-1: whether this placement test exists today or is the ASan line's skip alone]**.
  - S-7 (G-19): `grep -rn 'rows::call\|#\[used\]' crates/eml_nrt/src` prints nothing.
  - S-8 (G-7): `ui::run_native_checked` and `ui::run_fail_native_checked` pass with every compared `RunStats` field at one worker; the native worker and seed runs of JT-19 pass on the schedule-free fields.
  - S-9 (01 §11.8): `placement::heap_stores_have_three_sites`, the dominance pins in both lowerings, and the stress test `stress::par_at_eight_workers_checked` on its listed CI line pass.
  - S-10 (G-22): `hooks::the_frame_chain_reaches_eml_enter` and `hooks::the_stack_bounds_are_read_from_another_thread` pass.
  - S-11: `Finished` has `claims`, `join_waits`, `reorders`, filled from `Outcome.counts`.
  - S-12 (G-24): `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'` passes at every commit.
  - S-13 (D-15): the three atomic CLIF pins pass; `grep -rn 'atomic_rmw\|atomic_load\|atomic_store' crates/eml_native/src` hits only `lower/rows.rs`; `tests/ui/run/std/std_atomic.em` and `tests/ui/run/async/counter.em` pass natively, fast and checked. (The transcript `async/counter.repl` natively is `jit-repl`'s: 5.2 Y-12.)
  - S-14 (B-2): `placement::the_exec_file_takes_no_reference_to_the_owner` passes; the Miri line `exec::` of `eml_nrt` passes in both borrow models.
  - S-15 (K1, DIR-2): `git --no-pager diff --no-ext-diff --stat <base> -- crates/eml_vm` lists only the files 7.4 names with their K1 clause.
  - S-16 (DIR-9, A-6): the table of 5.6 has no empty cell.
  - S-17: `eml run --native --workers 4`, `--gui stub`, `EML_WORKERS=4`, `EML_GUI=stub`, `--debug-heap`, `--stats` work (`cli::` tests of JT-18).
  - S-18: the Miri, TSan and ASan lines of 7.3.3 pass locally and in CI; CI `success` on every job for the Close commit.
  - S-19: a Fable whole-branch review before the Close; its findings closed or recorded as roadmap items.

## 2. Scope

- In: `eml_nrt` (`NativeExec`, the factory, `Worker` with the core, `limits.rs`, `stack.rs`, `rows/task/`, `rows/blocking.rs`, the settle rule, the end checks over N heaps); `eml_native` (the three item stubs, lowering of limits, task rows, `par`, blocking C, `Std.Atomic`; `Unsupported` deleted; the native `with_driver`); `eml_sched` (two additive items, A-1); `eml_extern` (`TypeRow.address`); `eml_lir` (`Program.root`, the window rule); `eml_core_ir` (the root split); `eml_cli` (the usage errors lifted, `gui_park` for both engines, the calling thread of Q-2, `compile_native` deleted); `eml_vm` under K1-a, K1-b, K1-e only; the restated tests; docs; CI lines; bench rows.
- Out: the native REPL, a session's `Ctx`, `Workers::session`, `Scripts::lending`, recovery (`jit-repl`); deleting the VM and the parity harness (`vm-retire`); the CAS claim and help-on-join (roadmap items read at JT-20); any change to `cells.rs`, `park.rs`, the kernels of `eml_steps`, or a frozen item of `eml_sched` other than A-1's two additions.

## 3. Background (code at the base)

- `eml_sched` is complete and frozen: `sequence::run` over `Workers` / `Exec`, `Item`, `Halt`, `Outcome`, `Retiree`, `Counts`, `WorkerCore`'s methods, `fork` / `fork_cell` / `take_own` / `wait_join` / `join`, `pool::{submit, take}`, `Policy` with `Standard`, `Signs`, `counters`, `eml_steps::limit::hit` [V: `.git/nc-keep/sc/cp-a.md`, `cp-b.md` "Freeze"]. `own_driver` and `here` are `unsafe fn`.
- `eml_nrt::run::run` today spawns one 1 GiB thread, makes one `Ctx::new`, enters once, and settles alone [V: `eml_nrt/src/run.rs:54-135`]; the safepoint reads worker 0's word [V: `services.rs:34`]; `Options.masked` has one user [V: `eml_cli/src/lib.rs:345`].
- `eml_native::unsupported` refuses `Call::Par`, every `is_async` row and `CSubmit` / `CTake` [V: `eml_native/src/unsupported.rs`]; 183 UI files are refused (148 + 35) [V: the two `.snap` files].
- The task name group has 101 rows: `Async` 38, `Chan` 6, `Atomic` 4, `Net` 19, `Stream` 15, `Exec` 11, `Tls` 3, `Gui` 5 [V: `eml_rows/src/rows.rs`]. Counts today: `(inline, called, par, task)` = `(45, 189, 1, 101)`, 234 `eml_x_` entries, `SHARED.len() == 232` [V].
- The consumer prototype of sched-core's CP-A built `NativeExec`, the factory, `settle`, three `par` shims and one task row with no forced change to `eml_sched` [V: `.git/nc-keep/sc/proto/`].
- VM tests to restate: 301 in 13 files, 21 in `eml_rows/tests/gui.rs` [V].

## 4. Prerequisites

- `Close sched-core` merged (done, b93a0080). The runtime appendix `docs/plans/2026-11-17-runtime/` is present.
- direction.md carries DIR-9's exception (the stack hook), RA-16's pointer rule and RA-17 (the seat; no collect inside an item) [A].
- Tools: the devShell; `.#miri`; `.#cross`.

## 5. Decisions

### 5.1 Long-term guidelines (conformance criteria)

| JG | Rule | From | Check |
|---|---|---|---|
| JG-1 | The VM is frozen: `crates/eml_vm` changes only under a K1 clause a unit names | DIR-2 | S-15 at every unit |
| JG-2 | One loop, one run sequence: `eml_nrt` has no loop, starts no thread, has no `clear_end`; nothing is collected inside an item | DIR-4, RA-17 | S-5 |
| JG-3 | No asm other than the entry stubs, no stack switch, no thread-local in `eml_nrt` / `eml_native` | G-10 | S-2 |
| JG-4 | The engine, not the loop, opens a task item; the native frames are the join stack; `eml_nrt` keeps no child stack | RA-16 | review of JT-3, JT-8 |
| JG-5 | The pointer rule of 5.3 H-2 | RA-16 (B-2) | S-14 |
| JG-6 | A word crosses threads only as `Marked`; every run-time `share`, `Registry::start` and publish of `eml_nrt` follows `reclaim_if_due` on the same `Ctx` | DIR-10 | `eml_sched`'s `placement::` rules that read `eml_nrt` |
| JG-7 | `here()` and `own_driver()` go only to `cells` functions; a row that holds the registry calls no core method that takes it; `own_driver` and `pool::submit` only inside an item | SM-7, CP-B | review checklist of every row unit (7.5) |
| JG-8 | Every entry that can run arbitrary Rust is a `shim`; no row names `eml_fatal`; a test that reaches `eml_fatal` is under `fatal::` | native.md 「包みの本体」, G-18 | S-6 |
| JG-9 | Nothing on `eml_nrt`'s run path reads a descriptor table or dispatches over `Extern`; no `#[used]`; `Checked` is named only in `mode.rs` | G-19 | S-7; the `fast_only` example |
| JG-10 | No test-only back door: no test policy in `eml_nrt`, no `cfg(test)` item other than `mod tests`, no duration decides an outcome | DIR-7, DIR-8, the user's rule | review; `grep -rn 'thread::sleep' crates/eml_nrt/tests crates/eml_native/tests` lists only tests named in 7.4 as real-time |
| JG-11 | No code without a near consumer: a frozen item of `eml_sched` whose consumer is this stage has a production caller in `eml_nrt` at Close | DIR-9, A-6 | S-16 |
| JG-12 | One predicate decides what native code accepts: `rows::lowering(row).is_some()` | M-3 | `placement::unsupported_reads_lowering` until `Unsupported` is deleted |
| JG-13 | Docs state what is true now; a rule is written in the unit that implements it; docs and code name no stage | DIR-13 | `citations::`; the grep of JT-21 |
| JG-14 | A duplicate has a deletion date: the restated tests are one ledger row with VR-2 | DIR-14 | the ledger |

### 5.2 Changes to 01 and to the design-level plan (JT-1 records them as 00 §D D-23)

| # | Restated |
|---|---|
| Y-1 | 01 §11.1: `Worker` is not generic and has no `children`; there is no `Child` and no `NativePolicy`; the engine's core type is `WorkerCore<Standard>`; `TaskCx<'a, M>` |
| Y-2 | 01 §11.1: a native run is `Seat::Separate`, except a run with an injected driver, which is one worker in `Seat::Merged`; `eml_nrt::run` honours `config.seat`; the calling thread's stack is queried by `eml_nrt::run` before `sequence::run` (5.3 H-1) |
| Y-3 | 01 §11.2: the loop opens and closes every item; a job item's engine work is the limit class, `argv`, the stub and `set_end`; `NativeExec` obeys the pointer rule (5.3 H-2) |
| Y-4 | 01 §11.3: `on_own`, `run_ready`, `Pending::run`, `end_run` are `eml_sched`'s; the engine's end of a run is the settle table (5.3 H-6) |
| Y-5 | 01 §11.4: the fork record is in the native frame; `eml_nrt_fork` saves the `evv` into it before `fork` (5.3 H-3) |
| Y-6 | 01 §11.5: `limits::set`'s caller at an item's open is `NativeExec::enter`; the safepoint lowers NOTICE of its worker and collects nothing; the third argument of `eml_nrt_safepoint` is today's `ep_helper` |
| Y-7 | 01 §11.6: H-5's text replaces "the out-arguments are written on the worker"; `Options.masked` is deleted at the swap |
| Y-8 | 01 §11.9, §11.10 and the design-level plan's units: replaced by 7.1 and 7.4 |
| Y-9 | 01 §15.2 H-3: `WorkerCore::set_stack` and `Signs::stack` are added to the frozen types at JT-4 [A-1] |
| Y-10 | The design-level plan's "a spending row yields when `spend` answers true": 5.3 H-9 |
| Y-11 | The design-level plan's "`masked` hook tests", the counts `(45, 187, 1, 101)`, "`SHARED` keeps 230 rows", `ui.rs:574, 624`: void or corrected (7.4) |
| Y-12 | The design-level plan's completion condition "the transcript `async/counter.repl` passes natively": it is `jit-repl`'s |
| Y-13 | `Session::compile_native` is deleted, not kept without its check |

### 5.3 Hard problems: decision, mechanism, test

#### H-1 Stacks, the seat and the calling thread

- Decision [A, replaced A-5, verbatim rules]:
  - "`WorkerCore<Standard>` is the engine's only core type; no policy type in `eml_nrt`, none for tests."
  - "A native run of this stage is `Seat::Separate`, except a run with an injected driver, which is one worker in the merged seat. The seat is chosen in one place on the engine's side of `eml_nrt::run` (separate, unless the caller came through the native `with_driver`, which is an `unsafe fn` under lir.md R-3). `eml_nrt::run` honours `config.seat` and has no branch on why."
  - "In the merged seat the calling thread is worker 0. `eml_nrt::run` measures the calling thread's stack before it calls `sequence::run` and gives that worker its limit from the measured pair; the same measurement serves the main worker in the separate seat."
  - "What stays `jit-repl`'s: a session (`Workers::session`, `Scripts::lending`, a caller's `Ctx`)."
- Mechanism: `eml_nrt/src/stack.rs` `caller() -> Option<(usize /* base */, usize /* top */)>`: `top = arch::stack_pointer()`; base by `pthread_getattr_np` (Linux; `base = max(queried, top - 8 MiB)` on the process's first thread, where the reported size is the rlimit), `pthread_get_stackaddr_np` / `pthread_get_stacksize_np` (macOS), `GetCurrentThreadStackLimits` (Windows). Dependencies: `libc` (cfg unix), `windows-sys` (cfg windows). The factory holds the pair. A started thread: `top = SP` in `on_worker`, `base = top - Options.stack`. Margins: started threads `hard = base + 1 MiB`, the calling thread `hard = base + 2 MiB`; `real = hard + 2 MiB` (01 §11.1).
- Too small (at most 4 MiB between `base` and `top`, or a failed query): separate seat: the main worker's first pinned start ends the run with `the calling thread's stack is too small for main-thread tasks` (SC-4), and a run without pinned tasks is unaffected; merged seat: `eml_nrt::run` returns that error before `sequence::run` **[JT-1: the merged wording; default the same text]**.
- Q-2 (user: (d) plus the macOS link flag): `eml run` (JT-18) runs the whole run from one thread it starts with `Options.stack` on Windows and Linux; on macOS the first thread stays the calling thread (AppKit) and `eml` is linked with `-stack_size` **[JT-1: the value; default 64 MiB, and whether the flag goes in `crates/eml_cli/build.rs` or `nix/`]**. The thread is the artifact's; `eml_nrt` starts none.
- Tests: `stack::the_caller_pair_brackets_the_stack_pointer`; `stack::a_small_calling_thread_refuses_a_pinned_start` (separate) and `stack::a_small_calling_thread_refuses_a_merged_run` (each sizes its own thread, N-5); `run::a_merged_run_takes_its_limit_from_the_calling_thread`; `hooks::the_stack_bounds_are_read_from_another_thread` (JT-4).

#### H-2 `NativeExec` and the pointer rule [A, B-2, verbatim]

1. "Every access to the `Worker`, its core and the `Ctx`, by `Exec::with`, by `Exec::enter` and by every entry, goes through a pointer derived from the one `*mut NativeExec` the `run` callback received. `ctx.runtime` is set from a pointer derived from that same pointer (`addr_of_mut!`), once, before the first item, and cleared by a guard when `run` returns."
2. "While `ctx.runtime` is set, no reference to the owner exists: no `Box` deref, no `&mut NativeExec`, no `&mut` to the struct that contains the `Worker`. If the `Worker` is boxed, the box is turned into a raw pointer (`Box::into_raw`) before the pointer is published and rebuilt only after it is cleared."
3. "`with` makes its two `&mut` (the core, the `Ctx`) from field places of the raw pointer and they end when the closure returns. `enter` holds no reference at all across `eml_enter`."
4. "The `Worker` does not contain the `Ctx`, and the `Ctx` does not contain the `Worker`: the entry's `&mut Worker` (from `ctx.runtime`) and its `&mut Ctx` never overlap."
5. "Placement test in `eml_nrt`: in the file that implements `Exec` for `NativeExec`, `&mut *this` and `&*this` do not occur, `eml_enter` has one caller, and `set_runtime` has one setter site and one clearing site."

- Shape: `NativeExec<M> { ctx: ManuallyDrop<Ctx<M>>, worker: Worker, program: *const Program }`; `Worker { core: WorkerCore<Standard>, cur: Current, limits: Limits, exit, panic, error, counts, tables: *const Tables }`. `Current` is the cold state of the running item (its cell, its kind, the deposited outcome).
- `Program` (today's `image::Start`, renamed): `main` (thunk, code, `result_rc`), `root_result: Option<..>`, and three stubs the code generator emits once per machine: `start` (`argv[0]` closure, applied to `()`), `resume` (`argv[0]` continuation, `argv[1]` wake, `argv[2]` op), `job` (`argv[0]` closure; result in `argv[0]`). `Job.site` is not read.
- `enter` by item: `Root(Main)`: class `Stops`, call `main`, then the `exit` abort or the result's release as today's `finish`'s first half; with `Program.root` set, `main` is the start function (H-11). `Root(Result)`: call `root_result`. `Entry`: `Start`: `Registry::started(cell)`, `transfer_back(closure, spawner)` under the task's ID; resume: `Registry::resumed(cell, wake, io)` and deliver its returned wake; class `Task`; after the stub returns, `cells::finish` with `Current`'s outcome and `schedule` what it wakes. `Job`: class `Stops`, call `job`, `set_end`. A fatal: `Halt::Panicked` for `FATAL_PANICKED` (nothing read from the `Ctx`), else the error into `Worker.error` and `Halt::Stopped`.
- Tests: Miri (both models) `exec::with_then_an_entry_then_with` on a real `NativeExec` (a `plain` entry and a `shim` whose body returns `Ok`, called with the `Ctx` pointer; then `with`; then a second entry); the mutant "`with` reborrows through the owner" fails under Miri and the unit report shows it [A]. `placement::the_exec_file_takes_no_reference_to_the_owner`, `placement::eml_enter_has_one_caller`, `placement::set_runtime_has_one_setter_and_one_clearing_site`. The RA-16 mutation tests: `tasks::a_started_closure_is_not_left_shared`, `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled`.

#### H-3 `par`

- Sequence (01 §11.4 with the record): `eml_nrt_fork(ctx, g, record)`; `l = eml$apply$1(ctx, f, Unit)`; `g2 = eml_nrt_left(ctx, record)`; `r = if g2 is a box { eml$apply$1(ctx, g2, Unit) } else { Unit }`; `pair = eml_nrt_join(ctx, l, r, tag, record)`. The record `{ id: u32, serial: u64, parent: u32, evv: Word, class }` is a stack slot of the frame. The three are `shim` entries of class `Task`.
- `eml_nrt_fork`: `switch_task((), parent)` saving the `evv` into the record, then `fork::fork`, then class `Stops`. `eml_nrt_left`: assert no yield; `take_own(serial)`: `Some(job)`: switch to `id`, return `job.g.into_word()`; `None`: return `Unit`. `eml_nrt_join`: assert no yield; if taken, `wait_join(serial)` (a stop is the fatal `Stopped`); restore the parent's ID, `evv` and class; `fork::join(ctx, r, id)`; build the pair.
- native.md 「`par`」 [A, verbatim]: "the `evv` is saved in the frame record before the fork and put back after the join; the record owns that reference; on the fatal path the record is cut with its frame and the reference is not released."
- Stop condition of JT-8 [A, verbatim]: "1. It cites the rule the VM's `par` rests on for this fact (the LIR is the same for both engines, so the ground is the same), by section. 2. If no document states it, the unit stops and the question comes back to me with the VM's fork path; it is then a soundness question about `par` on both engines, not a native one." The fact is `fork`'s clause "`g` reaches no object that `Ctx::heap_mut`'s `# Safety` keeps from `share`".
- Tests: CLIF pin `par::the_sequence_has_no_unwind_point`; stand-in tests in `eml_nrt/tests/par.rs` (7.5 T-2): `par::a_child_run_in_place`, `par::a_taken_child` (the left child waits on a latch the right child opens), `par::fatal::a_stop_during_the_wait` (the test thread spins on `Signs::phase == Join`), `par::the_record_restores_the_parent`, `par::fatal::a_failing_taken_child_ends_the_run`; restated `par` tests at one worker.

#### H-4 Task rows

- One table macro `task_rows!` in `eml_nrt/src/rows/task/mod.rs`: per row `[spends] fn Variant(cx, args..) -> ret { body }`. It emits the body `fn(&mut TaskCx<M>, ..) -> Result<ret, Aside>`, the `shim` entry `eml_x_<Variant>` with its descriptor row as `entries!` does, and the row's mark. Conditions [A]: "nothing on the run path dispatches over the table; no `#[used]`; `Checked` is named only in `mode.rs`; the 'spends' mark is on the row, so fast and checked code spend at the same rows."
- `TaskCx<'a, M> { core: &'a mut WorkerCore<Standard>, ctx: &'a mut Ctx<M>, cur: &'a mut Current, site: u64 }`; `Aside { Fault(RunFault), Raise(cells::Raise) }`. At the shim: `Ok(v)` returns; `Fault(RunFault::Extern(f))` on a row that faults sets the fault and returns a placeholder; `Raise(Io)` sets `Fault::Raised`; `Raise(Panic(m))` parks the panic; any other fault is recorded and is the fatal path.
- Files: `rows/task/{mod, async_, chan, stream, exec, net, tls, gui, atomic}.rs`.
- The `finish_*` rows deposit in `Current`; `enter` calls `cells::finish`. No row calls a `cells` function that waits by token (`placement::no_row_waits_by_token`).
- Held arguments are passed with the row's parameter Repr, as any `obj` **[JT-1]**.
- Tests: `rows::the_rows_are_partitioned` (task clause: every task row has an entry); `rows::the_spending_marks_are_runtime_mds_list`; `tasks::` and `tasks::fatal::` stand-in tests per group; Miri row scripts (`Scripts<M, Standard>` in `eml_nrt/tests/scripts.rs`) per group; `tasks::the_watched_word_has_the_kind_after_a_signal_park`.

#### H-5 Blocking C (from docs/spec/vm.md 「`blocking` の呼び出し」)

- An object argument is lent with a `PagePin` only when it lies in a large-object page; C reads and writes it in place on the pool thread, a large `MutUnboxedArray` included, and the take does nothing for it. Any other object is copied; the job owns the copy; the copy of a small `MutUnboxedArray` is written back on the owner's worker at the take, whatever the wake.
- T16's two rules, kept by the native rows: every object argument is held by the waiting task's continuation from the submit until the take returns; a task cancelled after the submit resumes only after the job has ended, and only the take releases the continuation.
- Pins are taken on the submitting worker before `pool::submit` and dropped by the job after C returns and before the answer is built. A job writes through a pin only an object that no root and no other task reaches and that has no scanned field [A: CP-B, SC-17].
- `Image.c: Slice<CRow>`, `CRow { function, call: CCall, dtor }`, datum kind `DATUM_C`; entries `eml_x_c_submit(ctx, cfn, argv) -> int`, `eml_x_c_take(ctx, cfn, token, wake, argv, out) -> unit`; bodies in `rows/blocking.rs`; the wait between them is the `AsyncParkIo` row; edge `eml_nrt -> eml_cabi`.
- Tests: restated `ffi`, `ffi_abandon`; `ffi_abandon::a_call_the_run_abandoned_still_reads_its_lent_argument` under ASan; in checked mode `ffi_abandon::the_pinned_bytes_are_unchanged_after_the_free_and_after_the_heap_is_dropped`.

#### H-6 The end of a run: the settle table [A-4]

| `Outcome.stop` | that worker's `Retired.error` | `Outcome.exit` | Result |
|---|---|---|---|
| `None` | - | any | `Ok(Finished)`: `Ctx::reclaim` on every retired heap (the calling thread's last), `Engine::end` over every heap in one call, stats summed |
| `Stopped { Cause::Halt }` | `Some(e)` | any | `Err(e)`; no check |
| `Stopped { Cause::Halt }` | `None` | `Some(n)` | `Ok(Finished { exit: Some(n) })`; no end check, nothing swept |
| `Stopped { Cause::Halt }` | `None` | `None` | `Err(Internal("a worker halted without an error"))` |
| `Stopped { Cause::Fault(f) }` | - | any | `Err(f)` named `<native code>` |
| any `driver_kept` | - | - | as above, and every `Retired` leaked |

- "The first recorded stop decides: an error another worker records later is not reported, and an error recorded earlier wins over a later `exit`." [A]
- `Retired { place index, ran: Result<(), Halt>, error, ctx, stats }`, `pub(crate)`. After `Halt::Panicked`: the `Ctx` is detached and wrapped, never flushed, read, checked or recovered; dropped only after every thread joined. After `Halt::Stopped`: the worker flushes its output.
- `on_worker` does nothing fallible outside `run` (the query, the constants region, the lookup tables are built before `sequence::run`).
- Tests (stand-in thunks): `end::` one per table row; `end::a_leak_in_a_peers_heap_is_reported`; `end::fatal::an_entry_panic_reads_nothing`.
- The TSan probe (S-10 of the Critic): JT-3 runs one `fatal::` test under TSan and writes the result into testing.md; the table's rows then run under TSan, or testing.md names the N-worker stop path as covered by plain runs only.

#### H-7 The main worker

`GateHost`'s implementer is a type of `eml_nrt` over `&mut WorkerCore<Standard>` (`own_driver`: `unsafe { core.own_driver() }.map(drop)`, the borrow dropped at once); pinned starts ask `next_owner(true)`; the `Gui` rows call `open_gate` / `release_gate` with no registry guard held; the CLI passes `gui_park` for both engines.

#### H-8 Limits at the safepoint

- `eml_nrt/src/limits.rs`: `set(worker, ctx, class)` is the one writer of `stack_limit` (`Stops`, `Task`: `real`; `Aborting`: `hard`). Callers: `NativeExec::enter`, the three `par` entries, `eml_nrt_safepoint`, `eml_nrt_failed`, `eml_nrt_landed`.
- `eml_nrt_safepoint(ctx, function, ep_helper)`: (1) `poll(0)`: a stop other than NOTICE is the fatal `Stopped`; NOTICE: `take_notice(core.index())` and poll again; (2) `SP >= stack_limit`: continue; (3) `eml_steps::limit::hit(Probe { class, yielding, site, beyond_grace: SP < hard, over_real: SP < real })`: `Stop`: fatal `DepthLimit`; `Stay`: continue; `Raise`: `set(Aborting)`, and with a handler found by `ev_find(io_effect)` park `Fault::Raised { IO_RESOURCE_LIMIT }` and return `ACTION_RAISE`, else `set(Task)` and the fatal `DepthLimit`.
- runtime.md 「workerのループ」 [A-2, verbatim, `EN:`]: "An item may lower its worker's `NOTICE` at a safepoint, and it collects nothing. The loop does not need the bit after an item: a notice is in the inbox before its bit is raised, and a worker that has run an item looks at the mail. Inside one item no completion is collected, no operation another worker forwarded to this worker is submitted, and no relayed signal is delivered by this worker; they wait for the worker's next `Inbox`. A long item therefore delays the I/O its worker hosts."
- Lowering: `ACTION_RAISE` calls `eml$raise(ctx, me, ENTRY_SITE, PURITY_EFFECTFUL)` then the function's `leave`; `ACTION_UNWIND` deleted; the `n < m` arm passes `ep_helper = 1` and has no cleanup path.
- Tests: `limits::the_stack_limit_has_one_writer`; stand-in `limits::a_task_over_real_raises`, `limits::fatal::a_job_over_real_stops`; CLIF pins; `apply::the_fewer_arm_never_raises`, `limits::a_raise_at_a_clause_entry_nests` (compiled, JT-7).

#### H-9 The operation budget

- Every spending row calls `WorkerCore::spend()` once, before it borrows the driver, and drops the answer. `AsyncSpendBudget` answers "the cell's budget ran out, or `core.spend()`".
- Stated limits: `spend_budget` has one user, `check_cancelled`, and no std function calls it [V: `std/Async.em:138-141`]; native seed coverage is the ready-queue order plus the checkpoints a program writes. stdlib.md 「操作の予算」 and native.md 「VMとの違い」 item 2 say so.
- The Close message reports, per seed, the `run/async/` files with `reorders > 0` and those whose `RunStats.parks` exceeds the `Sequential` run's **[JT-1: that `yield_now` is counted in `parks`; if not, the second number is dropped and the message says why]**. No counter is added.

#### H-10 `Std.Atomic` (00 §D D-15)

As the design-level plan's §4 D-15: `TypeRow.address`, `Extern::reads_address()`, the four entries (in `rows/task/atomic.rs`), `ATOMIC` and `Lowering::Atomic` in `lower/rows.rs`, the window rule in `eml_lir` with ", or a row that reads an address" in the four messages. **[JT-1: that today's passes emit no LIR the new window rule rejects.]**

#### H-11 The root split (00 §D D-10 (b))

`Program.root` names `root$main () = root_start (bottom main)`; `entry$main () = <after> (root_result ())`; Core IR and LIR text forms and a verifier rule; the VM compiles a call of the start function at the head of the entry (K1-b). Natively `Item::Root(Main)` is the start function and `Item::Root(Result)` is the entry.

### 5.4 The file map

| File | Unit | Content |
|---|---|---|
| `eml_nrt/src/exec.rs` (new) | JT-3 | `NativeExec`, `impl Exec`, the one caller of `eml_enter` |
| `eml_nrt/src/run.rs` | JT-3 | `run` over `sequence::run`, `NativeWorkers`, `Retired`, `settle` |
| `eml_nrt/src/stack.rs` (new) | JT-3 | the calling thread's bounds |
| `eml_nrt/src/limits.rs` (new) | JT-4 | the limit classes, the one writer |
| `eml_nrt/src/worker.rs`, `mode.rs`, `image.rs`, `services.rs` | JT-3, JT-4 | the core in `Worker`; `Engine::end` over heaps; `Program`; the safepoint |
| `eml_nrt/src/rows/task/*.rs` (new) | JT-6, JT-7, JT-9, JT-11 to JT-15 | task rows by group |
| `eml_nrt/src/par.rs` (new) | JT-8 | the three `par` entries |
| `eml_nrt/src/rows/blocking.rs` (new), `c.rs` | JT-16 | blocking C |
| `eml_nrt/src/gate.rs` (new) | JT-15 | `GateHost`'s implementer |
| `eml_native/src/lower/{safepoint, apply, rows, par (new), c, tasks (new)}.rs`, `jit.rs`, `thunk.rs` | JT-5 to JT-16 | lowering, stubs, `with_driver` |
| `eml_native/src/unsupported.rs` | deleted JT-16 | |
| `eml_sched/src/{core, run}.rs` | JT-4 | A-1's two items only |
| `eml_extern/src/lib.rs`, `eml_lir/src/{verify, check}.rs` | JT-6 | D-15 |
| `eml_core_ir`, `eml_lir` (text, verifier), `eml_vm` (K1-b) | JT-2 | the root split |
| `eml_cli/src/{main, lib}.rs`, `build.rs` | JT-3, JT-16, JT-18 | `masked_run` deleted; `compile_native` deleted; the usage errors; the calling thread |

A file entering or leaving this map is an escalation (9.6), except a split of a `rows/task/` file.

### 5.5 The public surface and its classes

- `eml_nrt::run::run` stays the one `pub unsafe fn` of the run; `NativeWorkers`, `NativeExec`, `Retired`, `TaskCx`, `Aside`, `Current` are `pub(crate)` (or `#[doc(hidden)] pub` only where `eml_nrt/tests` needs them; each then has a `surface.rs` entry with a reason) **[JT-1: which items the stand-in tests name]**.
- `NativeMachine::with_driver` is `pub unsafe fn` with `# Safety` (lir.md R-3).
- `WorkerCore::set_stack`, `Signs::stack`: safe; "they store and read two integers; no `unsafe` operation in or under `eml_sched` relies on them" [A-1]. The "not set" form (an `Option`, or `current`'s form) is the Steward's choice in JT-4 and freezes at CP-0.
- `Options` loses `masked`. `eml_nrt` re-exports `Seat` only if `eml_native` must name it (a type of its public signature; the `nix/crate-graph.sh` table follows) [A].

### 5.6 Frozen item of `eml_sched` -> consumer (unit) -> test (S-16)

JT-1 writes the full table from `sc/cp-a.md` and `sc/cp-b.md`. Rules [A-6, verbatim]: "An item whose consumer is this stage has a production caller in `eml_nrt` by `Close jit-tasks`. `Scripts::lending`, `Workers::session` and the merged seat are `jit-repl`'s [the merged seat itself is this stage's for injected-driver runs, B-1]. `Start.driver` is this stage's (the restated tests on an injected driver at one worker pass it through the native helper). An item with no production caller at `Close jit-repl` is deleted at that Close." Known rows:

| Item | Unit | Test |
|---|---|---|
| `sequence::run`, `Start`, `Outcome`, `Retiree`, `Counts`, `Workers`, `Exec`, `Env`, `Halt`, `Place`, `Item`, `Stopped`, `Cause` | JT-3 | `run::`, `end::` |
| `Start.driver` | JT-3 (API), JT-13 (tests) | the injected-driver restatements |
| `WorkerCore::{schedule, set_root, set_end, next_owner, here, shared, index, control}` | JT-3, JT-7 | `tasks::` |
| `fork`, `take_own`, `wait_join`, `join` | JT-8 | `par::` |
| `fork_cell` | JT-14 | `tasks::compute_` |
| `own_driver`, `now_floor`, `now_ceil`, `host`, `spend` | JT-9, JT-12 | `tasks::`, `io::` |
| `open_gate`, `release_gate`, `swap_holds`, `holds`, `wake` | JT-15 | `gui::` |
| `pool::{submit, take, Answer}` | JT-16 | `ffi::` |
| `Standard::of` | JT-3 | `run::a_seed_reaches_the_policy` |
| `counters::{new, find, Counter}` | JT-6 | `tasks::a_counter_word_outside_the_table_is_an_internal_error` |
| `eml_steps::limit::{hit, Probe, Limit, Site, Hit}` | JT-4 | `limits::` |
| `Signs::{current, phase}`, `NO_CELL`, `JOB_TAG` | tests only here (JT-8's spin); production reader `native-prof` (the hook exception) | |

### 5.7 Short-term decisions

- The VM-only fields of `Finished` (`preemptions`, `placed`, `placed_jobs`) stay 0 natively until `vm-retire`.
- `Options.stack` stays 1 GiB for every started worker.
- `GateHost` stays a trait until `vm-retire`.
- The restated tests live in `crates/eml_native/tests` beside the VM's originals until VR-2 (K2).

## 6. Constraints and conventions

- One unit = one commit on the branch `plan/jit-tasks`; each passes G (7.3.1) and the standing checks. A pushed commit is never amended; a review fix after a push is a follow-up commit `Fix <what> (JT-n review)`.
- Test-first: a unit's tests are written first and fail before the code; the implementer's report shows the red step.
- Code comments are Japanese, say why, cite `docs/` sections, name no stage and no `docs/plans/` path. Every `unsafe` block has a `// SAFETY:` comment naming a contract clause (C1..C4, the `# Safety` of its caller) or a trust row.
- A spec section is written in the unit that implements the rule.
- A changed snapshot or `.snap.new` outside 7.4's list is a finding.
- Restated tests keep the VM test's name, under the module path 7.4 gives; a test whose run ends through an entry's error is under `fatal::` from its first commit.
- Every multi-worker test sets `Limits.workers` explicitly.
- Stop every Bash call moved to the background before finishing a unit. Ad-hoc `.em` runs under `timeout` and a memory cap, one at a time.
- A soundness question goes to a Fable advisor before the fix is settled (CLAUDE.md); 9.6 says who.

## 7. Implementation tasks

### 7.1 Task table

| ID | Commit title | Implementer | Review before the commit |
|---|---|---|---|
| JT-1 | `Start jit-tasks` | Opus | Steward |
| JT-2 | `Split the root entry at its wait` | Opus | Opus, then Steward |
| JT-3 | `Run native code on the scheduler's run sequence` | Opus | **Fable** |
| JT-4 | `Give the safepoint its limit classes` | Opus | **Fable** |
| JT-5 | `Lower the raise at a safepoint` | Opus | Opus, then Steward |
| JT-6 | `Run Std.Atomic natively` | Opus | **Fable** |
| JT-7 | `Run a task natively` | Opus | **Fable** |
| JT-8 | `Run par natively` | Opus | **Fable** |
| CP-0 | | | Critic; Architect |
| JT-9 | `Add the remaining Async rows` | Opus | **Fable** |
| JT-10 | `Restate the task tests on native code` | Opus | Opus, then Steward |
| JT-11 | `Run channels natively` | Opus | **Fable** |
| JT-12 | `Run streams and child processes natively` | Opus | **Fable** |
| JT-13 | `Run sockets, TLS and signals natively` | Opus | **Fable** |
| JT-14 | `Run compute jobs natively` | Opus | **Fable** |
| JT-15 | `Run pinned tasks and the GUI natively` | Opus | **Fable** |
| CP-A | | | Critic; Architect |
| JT-16 | `Run blocking C calls natively` | Opus | **Fable** |
| JT-17 | `Test native code at N workers` | Opus | **Fable** |
| CP-B | | | Critic; Architect |
| JT-18 | `Accept workers and the GUI with --native` | Opus | Opus, then Steward |
| JT-19 | `Run the UI tests natively at N workers and under seeds` | Opus | Opus, then Steward |
| JT-20 | `Measure native tasks` | Opus | Steward |
| JT-21 | `Describe native tasks in the docs` | Opus | Opus, then Steward |
| JT-22 | `Close jit-tasks` | Opus | Critic; Architect; Steward |

The 13 Fable-marked units are JT-3, JT-4, JT-6, JT-7, JT-8, JT-9, JT-11 to JT-17. "A unit marked Fable is not committed on another review alone." [A]

### 7.2 Units

Every unit ends with: G; the standing checks; `git --no-pager diff --no-ext-diff --name-only HEAD~1 HEAD` listing only files the unit names; the unit's test names present in `cargo nextest list`. Listed names are the required minimum. "Left" = left to the implementer. Each row unit's Tests include "the UI files JT-1's matrix assigns to it turn on" and the count snapshots' new numbers, which the unit's commit message states.

#### JT-1: `Start jit-tasks`

- Work:
  1. `git switch -c plan/jit-tasks` at `<base>`; `mkdir -p .git/nc-keep/jt`.
  2. Replace `docs/plans/2026-11-17-jit-tasks.md` with this plan. Append D-23 to 00 §D: one sentence per row of 5.2, the user's decisions of section 11, and the Architect's rulings by reference to this plan's 5.3.
  3. Deliverables, each a table in `.git/nc-keep/jt/` and, where marked, in this plan by amendment:
     - (a) **The classification** of the 322 VM tests (5.4 of the re-examination; into 7.4.4): per test: restated (unit, native module path, `fatal::` or not), later stage (`jit-repl`), not restated (reason). Rule by construct: a `Machine::new(..)` that loads and runs one program: restated on `NativeMachine`; appending, session roots, recovery: `jit-repl`; `with_driver` (13 sites [C]): restated at one worker, merged, through `NativeMachine::with_driver`; `placed` / `placed_jobs`: read `claims` and what the job did, or not restated; `preemptions`, `Seeded` preemption, `Seat` internals: not restated.
     - (b) **The matrix** "refused UI file -> task-row groups it reaches" for the 183 files, from the compiled programs (a throwaway test or script under `.git/nc-keep/jt/`, not committed). From it: the UI files each of JT-6 to JT-16 turns on, and a confirmation or reordering of JT-9 to JT-15 (`par` stays JT-8).
     - (c) The 5.6 table in full.
     - (d) The DIR-14 ledger row for the restated tests (deletion at VR-2), and every 02-ledger row whose test is "at jit-tasks" with its unit.
     - (e) Edges and dev-edges: `eml_nrt -> eml_steps`, `eml_nrt -> eml_cabi`, `libc`, `windows-sys`; `eml_native`'s dev-dependencies for the restatements (`eml_io`'s test driver, `eml_rows` with `gui`), with their `nix/crate-graph.sh` rows.
     - (f) The lists 7.4 leaves to it: tests pinning one of the verifier's four window messages; Core IR / LIR texts of `Async` mains; `grep -rn 'E0004\|unsupported\|compile_native'` over `crates/*/tests`, `bench/`, `docs/`; the UI files that run pinned tasks; the 7 `native: skip` files re-read.
     - (g) Every **[JT-1]** item of 10.1 answered.
  4. The pins that hold today, added as tests: `placement::heap_stores_have_three_sites`; the dominance pins `rc::the_inline_store_is_dominated_by_the_local_range_compare` in fast and checked lowering.
  5. Baseline into `.git/nc-keep/jt/log.md`: `cargo nextest run` totals; the two native count snapshots; `bench/native.sh`; the `nrt_bench` rows; `user` time of the existing `eml_nrt` Miri line.
  6. The roadmap's `jit-tasks` item is edited only if a sentence is now false.
- Docs: none.
- Review: Steward. The amended plan (3 (a), (b), (f) change 7.4) is shown to the user only if a kind 1 or kind 2 item appears that 7.4 does not already cover by scope.
- Completion: `git diff --name-status HEAD~1 HEAD`: `M` this plan, `M` `00-decisions.md`, `M` `02-ledger.md`, the two test files of item 4; `citations::` passes.

#### JT-2: `Split the root entry at its wait`

- Work: translate emits `root$main` and `entry$main` for an entry whose row has `Async`; `Program.root` in Core IR and LIR with text form and verifier rule (the root function has arity 0 and is called by no function); the VM compiles a call of the start function at the head of the entry (K1-b: `crates/eml_vm/src` files named in the unit's report).
- Tests: `translate::an_async_main_is_split_at_its_wait`, `text::a_root_round_trips` (Core IR and LIR), `verify::a_called_root_is_refused`; kind 2: 7.4.2 row 1.
- Docs: core-ir.md 「変換の規則」 (the entry wrapper), lir.md (the `root` line of the text form, the verifier's list), vm.md is not touched **[JT-1: whether vm.md's text on the entry wrapper becomes false; if so K1 and DIR-13 conflict and the Architect rules]**.
- Review: Opus, Steward. Completion: every VM suite and UI test passes with outputs unchanged.

#### JT-3: `Run native code on the scheduler's run sequence`

- Work: 5.3 H-1 (the query, the seat), H-2 (whole), H-6 (whole); `Worker` holds the core; `Ctx::for_worker`; the constants region and data slots built once before `sequence::run` and attached by every factory; `Engine::end(ctxs, census)`; `policy(place)` = `Standard::of(sched, k)` with N for `Place::Main`; `stack(place)` = `Options.stack`; `Finished.{claims, join_waits, reorders}` and the six literals (`eml_vm/src/lib.rs` under K1-a); `Options.masked`, `masked_run`, the thread spawn, the gate channel and `WORKER` deleted; the safepoint's `take_notice(core.index())`; `NativeMachine::with_driver`; `image::Start` renamed `Program`. Item kinds `Entry` and `Job` are implemented and tested with Rust stand-ins (the prototype's eight tests are the starting point).
- Tests: 5.3's tests for H-1, H-2, H-6; `hooks::the_frame_chain_reaches_eml_enter`; `run::a_seed_reaches_the_policy`; the TSan probe; `eml_nrt/tests/run.rs`: the 14 tests run merged on a sized thread; the two stack tests as 7.4.1.
- Docs: native.md 「実行の始めと終わり」 (the run, the seat, the settle table, the flush rule), 「`eml_enter`」 (the pointer rule), 「安全点」 (NOTICE); runtime.md 「workerのループ」 (A-2's paragraph); lir.md R-3, R-5, R-12; testing.md (the Miri line, the probe's result); architecture.md 「`eml_nrt`の内部」; CLAUDE.md's `eml_nrt` row and Miri command list.
- Gates beyond G: Miri `exec::` both models; ASan `eml_nrt`, `eml_native`; cross clippy on all three targets; `bench/native.sh` and `nrt_bench` before and after, in the commit message [A]; the native gate.
- Review: Fable (H-2's rule point by point; S-2 to S-6 of 7.5). Completion: S-5, S-11, S-14 hold; every existing native test passes unchanged except 7.4's list.

#### JT-4: `Give the safepoint its limit classes`

- Work: 5.3 H-8 without the lowering; `limits.rs`; `WorkerCore::set_stack`, `Signs::stack` (the only `eml_sched` change of the stage); each worker writes its bounds; edge `eml_nrt -> eml_steps`; `eml_nrt_landed` / `eml_nrt_failed` set the class.
- Tests: `limits::` (5.3 H-8, stand-in); `hooks::the_stack_bounds_are_read_from_another_thread`; `eml_sched`'s `placement::the_hooks_decide_nothing` gains `stack`.
- Docs: native.md 「安全点」「タスクの上限」; runtime.md 「フック」 (the stack bounds); `nix/crate-graph.sh`.
- Gates: the full `cargo nextest run` (an `eml_sched` change); ASan; the native gate.
- Review: Fable. Completion: S-10's second test; `the_stack_limit_has_one_writer`.

#### JT-5: `Lower the raise at a safepoint`

- Work: `ACTION_RAISE` in `lower/safepoint.rs`; the `n < m` arm passes 1; `ACTION_UNWIND` deleted.
- Tests: CLIF pins (kind 2); `apply::the_fewer_arm_never_raises` (CLIF).
- Docs: native.md 「安全点」, 「関数の値」 (the `n < m` arm).
- Review: Opus, Steward. Gates: the native gate.

#### JT-6: `Run Std.Atomic natively`

- Work: 5.3 H-10 whole; `unsupported`'s row arm becomes `rows::lowering(row).is_none()` (JG-12); `task_rows!` is born here with the four atomic rows if JT-1's matrix keeps this order, else the four entries are written with `entries!` and move into the macro at JT-7 (Left).
- Tests: C-AT-10 (`externs::only_counter_has_an_address`, `externs::the_address_rows_are_the_atomic_rows`), C-AT-11 (`verify::a_row_that_reads_an_address_is_refused_in_the_window`, three positions); `atomic::add_is_one_instruction`, `atomic::load_and_store_are_one_instruction`, `atomic::checked_calls_the_entry`; `tasks::a_counter_word_outside_the_table_is_an_internal_error`; `rows::the_rows_are_partitioned` to `(45, 189, 1, 3, 98)`; `std_atomic.em` natively.
- Docs: native.md 「行の下ろし方」; lir.md 「実行の前提」, 「エンジンの約束」 R-5, 「yieldの確認までの間」, the message list; stdlib.md 「`Std.Atomic`」; runtime.md 「`Std.Atomic`の数の表」; docs/future/native.md loses the D-15 bullet.
- Review: Fable (a word used as an address: what the verifier rule and `TypeRow.address` guarantee, and what a word outside the table does in fast code).

#### JT-7: `Run a task natively`

- Work: `task_rows!`; the rows of start, finish, park, ready, take and the root (`AsyncStartRaw`, `AsyncStartInRaw`, `AsyncRootStart`, `AsyncRootResult`, `AsyncPark`, `AsyncReady`, `AsyncFinishOk`, `AsyncFinishIo`, `AsyncFinishPanic`, `AsyncTaskCell`, `AsyncTakeResult`, `AsyncDetach`; the exact set is JT-1's matrix's "smallest set that turns a UI file on"); the three stubs in `eml_native`; `Item::Root(Result)` natively; lowering of task rows (`lower/tasks.rs`: a called row with its Repr; held arguments); `root_start` calls `set_root`; `start` asks `next_owner(false)`.
- Tests: `tasks::` stand-ins for each row; the two RA-16 mutation tests; `limits::a_raise_at_a_clause_entry_nests`; the first Miri row-script line; `unsupported.rs`'s three tests deleted (7.4.1); the UI files of the matrix.
- Docs: native.md 「タスク」 (born), 「断る形」 (the two false sentences go), 「`Image`」 (`Program`'s stubs); runtime.md 「操作の予算」 only if a mark's list changes.
- Gates: Miri both models; ASan.
- Review: Fable (7.5's row checklist; `enter`'s duties).

#### JT-8: `Run par natively`

- Work: 5.3 H-3 whole; `lower/par.rs`; `Done::Join` items end with `set_end`; the `par` form leaves `unsupported`.
- Stop condition: 5.3 H-3's, verbatim; the unit's brief quotes it and the report answers point 1 before any review.
- Tests: 5.3 H-3's; `unsupported::par_is_rejected` deleted; `cli.rs`'s two E0004 tests re-pointed (7.4.1); restated `par` (one worker).
- Docs: native.md 「`par`」 (born, with the Architect's sentence); testing.md (`shared_objects`, `reuses` schedule-dependent natively at N > 1).
- Gates: the CLIF pin; ASan; TSan on the stand-ins.
- Review: Fable.

#### CP-0 (after JT-8)

Full G of 9.2; the Critic on JT-3 to JT-8 (the unsafe core: the pointer rule, `enter`'s duties, the settle table, the `par` record); the Architect's direction check, the 5.6 table, the freeze of A-1's form. The implementers' reports list every place they wanted something `eml_sched` does not give; this is the last cheap point for such an escalation.

#### JT-9: `Add the remaining Async rows`

- Work: scopes, cancel, shield, budget, time and the rest of the 38 (`AsyncOpenScope` .. `AsyncCancelMembers`, `AsyncParkTime`, `AsyncCancelPoint`, `AsyncSpendBudget`, `AsyncShieldEnter` / `Leave`, `AsyncStartMainRaw` / `OffMainRaw` wait for JT-15, `AsyncParkSend` / `Recv` for JT-11, `AsyncParkIo` / `IoUntil` / `OpReady` for JT-12, `AsyncParkSignal` for JT-13, the job rows for JT-14); H-9's budget rule and the spending marks.
- Tests: `tasks::` per row; `rows::the_spending_marks_are_runtime_mds_list`; Miri scripts; the matrix's UI files.
- Docs: stdlib.md 「操作の予算」; native.md 「タスク」, 「VMとの違い」 item 2.
- Review: Fable.

#### JT-10: `Restate the task tests on native code`

- Work: the helper module `eml_native/tests/common/vm_names.rs` (the VM tests' helper names over `execute_native`); restated `tasks`, `roots`, `run`, `api` (one worker), as 7.4.4; the first native task lines of TSan and ASan in `ci.yml`.
- Tests: the restated names; `-j 1` timing of each new file.
- Docs: testing.md (the restated files; the sanitizer lines).
- Review: Opus (each restated test against its original), Steward.

#### JT-11: `Run channels natively`

- Work: the 6 `Chan` rows, `AsyncParkSend`, `AsyncParkRecv`. Tests: `chan::` stand-ins and Miri scripts (a value crossing two workers' heaps); restated `chan`. Docs: native.md 「タスク」. Gates: Miri; TSan. Review: Fable (`share`, `reclaim_if_due`, the receiver's `transfer_back`).

#### JT-12: `Run streams and child processes natively`

- Work: `Stream` 15, `Exec` 11, `AsyncParkIo`, `AsyncParkIoUntil`, `AsyncOpReady`. Tests: `io::` stand-ins on the test driver; restated `io` (its `Stream` / `Exec` part, one worker). Docs: native.md 「タスク」. Gates: Windows cross clippy; ASan. Review: Fable (lent memory, `RawBuf`, `own_driver`).

#### JT-13: `Run sockets, TLS and signals natively`

- Work: `Net` 19, `Tls` 3, `AsyncParkSignal` with `Registry::watch` in the registering section; the harness honours the clock and signal marks natively.
- Tests: restated `io` (the rest), `signal` (one worker); the injected-driver restatements, merged, the `HoldingDriver` tests among them [A]; `tasks::the_watched_word_has_the_kind_after_a_signal_park`; the `tls_off` run.
- Docs: native.md 「タスク」; testing.md (the marks natively).
- Review: Fable.

#### JT-14: `Run compute jobs natively`

- Work: `AsyncForkJob` (`fork_cell`), `AsyncTakeJob` (`transfer_back(end, id)`, `retire_worker(id)` under the task's ID), `AsyncDropJob`; `Done::Cell` items.
- Tests: `tasks::compute_` stand-ins; `par::a_join_wait_with_a_compute_and_a_task` [A: here, the later of the `par` unit and this one]; Miri; TSan.
- Review: Fable.

#### JT-15: `Run pinned tasks and the GUI natively`

- Work: `AsyncStartMainRaw`, `AsyncStartOffMainRaw`, `next_owner(true)`; `gate.rs`; the 5 `Gui` rows; SC-4's error at the first pinned start on a small calling thread.
- Tests: restated `pinned`, `seat` (what the classification keeps), `gui` (from `eml_rows/tests/gui.rs`); the `gui_off` run; ASan.
- Docs: native.md 「メインのworker」 (born), 「VMとの違い」 item 1 (a pinned task's depth); stdlib.md 「`Std.Par`」 and 「`compute`」 sentences of the design-level plan's §7.
- Review: Fable.

#### CP-A (after JT-15)

Every task row and `par` run natively at one worker; `rows::the_rows_are_partitioned` has its final counts. Full G; the Critic (the rows against C1 to C4 and JG-6, JG-7); the Architect. The Steward re-reads JT-16 to JT-22 against what was built (9.4).

#### JT-16: `Run blocking C calls natively`

- Work: 5.3 H-5 whole; `Unsupported`, `Form`, `unsupported` deleted; `Session::compile_native` deleted and its callers use `compile`; the UI harness (`for_each_native_file`, `NativeTally`) and `bench/native.sh` stop reading `unsupported`; the 7 `native: skip` marks re-read (each names item 1 or is removed).
- Tests: H-5's; restated `ffi`, `ffi_abandon`; 7.4.1's deletions; the two count snapshots in their final form.
- Docs: native.md 「Cの関数の呼び出し」, 「断る形」 deleted; architecture.md (the edge `eml_nrt -> eml_cabi`); CLAUDE.md (the `eml_native` row, the Commands sentence on E0004, the Testing bullet on the native UI tests).
- Gates: ASan with the abandoned-call test; the checked byte compare.
- Review: Fable (T16's two rules; the pin conditions; the Windows item carried from SC-17).

#### JT-17: `Test native code at N workers`

- Work: the native helpers and the UI harness pass worker counts; no production code is expected. "If the wave needs a change in `eml_sched`, that is an escalation, not a fix in the unit." [A]
- Tests: the multi-worker restatements (`workers`, and those of `api`, `tasks`, `chan`, `par`, `ffi`, `io`, `signal`, `pinned` the classification marks N > 1); `workers::`, `workers::fatal::` stand-ins; assertions on schedule-free facts only for compiled programs (7.5 T-3).
- Gates: TSan in full on the native task tests; T-7's stress counts; the stress test of JT-19 run by hand if it exists by then.
- Review: Fable.

#### CP-B (after JT-17)

Full G; the Critic, adversarial on concurrency and the end of a run at N workers; the Architect.

#### JT-18: `Accept workers and the GUI with --native`

- Work: `workers_for` and `gui_for` lose their native arms; `gui_park` for both engines; Q-2: `eml run` starts the calling thread with `Options.stack` on Windows and Linux (`spawn_masked` or its equal, so `spawns.rs`'s list gains the site: K1-a) and macOS links with `-stack_size`.
- Tests: `cli::native_runs_at_four_workers`, `cli::native_takes_eml_workers`, `cli::native_opens_the_stub_gui`, `cli::native_takes_eml_gui`, `cli::native_prints_stats`; `native_refuses_workers_other_than_one_and_gui` deleted; a test that a pinned task recursing past 8 MiB passes under `eml run --native` **[JT-1: whether such a UI file exists]**.
- Docs: native.md 「VMとの違い」 item 2; CLAUDE.md's Commands; README if it states the usage errors.
- Review: Opus, Steward.

#### JT-19: `Run the UI tests natively at N workers and under seeds`

- Work: the harness runs `par/` and `async/` natively at 2 and 8 workers, `async/` under both seeds, checked and fast, with census; parity on the schedule-free fields; `ui::limit_depth_native` (the `-- max-depth:` files natively on an 8 MiB stack, compared with the VM's fast run); the stress test `stress::par_at_eight_workers_checked` (`#[ignore]`, one CI line, listed in testing.md).
- Tests: the new directory tests (1 s per file, 5 s in all; split into their own directory tests if the budget needs it); `ui::a_seed_reorders_two_ready_tasks`.
- Docs: testing.md 「ネイティブで流す」「seed で流す」「CI」.
- Review: Opus, Steward.

#### JT-20: `Measure native tasks`

- Work: the design-level plan's JT-14 rows (`pfib 30` cutoff 2 at N = 1 with the lock share; `pfib` at N = 1, 2, 4, 8; cutoff 20 at N = 4 with the fork share; the `try_panic` / `Result` share; bytes per spine level); `bench/atomic.em` with its pin (K1-e) and rows; one `bench/net` reading against the last one; the roadmap conditions read as the design-level plan's §8 says.
- Docs: benchmarks.md 「ネイティブの数値」; roadmap.md (the CAS claim, help-on-join, `par-direct` items).
- Review: Steward.

#### JT-21: `Describe native tasks in the docs`

- Work: docs/future/native.md and multicore.md reduced to what stays future; status.md; the promise audit (D-ET-2) of lir.md 「エンジンの約束」 against the new entries and `surface.rs`'s `SAFE`; CLAUDE.md rows (`eml_nrt`, `eml_sched`, the multi-worker invariant); the stage's name in no document outside `docs/plans` and `docs/reports`.
- Review: Opus, Steward.

#### JT-22: `Close jit-tasks`

- Work: the Fable whole-branch review and its fixes (follow-up commits before the Close); `bench/rt.sh` and 「ネイティブの数値」 re-measured on a clean tree; the Close message with H-9's per-seed counts (fewer than half of the `run/async/` files with `reorders > 0` is reported to the user before the Close); the roadmap's `jit-tasks` item deleted; this plan deleted (the shared appendix stays).
- Completion: S-1 to S-19.

### 7.3 Gates and standing checks

#### 7.3.1 G (every unit, after `git add -A`)

1. `cargo build` -> exit 0.
2. `cargo nextest run` of the crates the unit touches and every crate that depends on them; a change in `eml_sched`, `eml_rt`, `eml_extern`, `eml_lir` or `eml_core_ir` is the full `cargo nextest run`. No test this stage adds is re-run to pass.
3. `cargo clippy --all-targets -- -D warnings`; CLAUDE.md's feature-combo clippy lines for the crates touched; `cargo fmt --check`.
4. `bash nix/crate-graph.sh --check`.
5. `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`.
6. `git status --porcelain | grep '\.snap'` lists only snapshots 7.4 names for the unit.
7. `cargo nextest run --profile timing -j 1` on the test binaries the unit adds tests to.
8. From JT-3 on: the three cross-target clippy lines of CLAUDE.md when a file with per-OS code changed.
9. A push and one CI run after every Fable-marked unit; a red job is fixed by a follow-up commit, never by a retry.

#### 7.3.2 Standing checks

- K-1: S-15's diff lists only K1 files of units done.
- K-2: S-2's and S-5's greps (from JT-3), S-7's grep.
- K-3: `git --no-pager diff --no-ext-diff --stat <base> -- crates/eml_sched/src` lists only `core.rs` and `run.rs` (from JT-4; nothing before).
- K-4: on the staged diff, no added Japanese line has a space between Japanese and Latin text or inline code (`.git/nc-keep/sc/ja-space.sh`).
- K-5: the mutation list: the implementer's report names the mutants tried per new rule and the test that kills each; a hang-only kill is marked.

#### 7.3.3 Sanitizer, Miri and other lines

| Line | Added | Command (local; both Miri settings) |
|---|---|---|
| Miri, `eml_nrt` `exec::` | JT-3 | `cargo miri test -p eml_nrt --test integration -- exec::` |
| Miri, `eml_nrt` row scripts | JT-7, widened by each row unit | `... -p eml_nrt --test integration -- scripts::`; 120 s `user` per setting, split before 100 s |
| ASan, native task tests | JT-10 | CLAUDE.md's ASan command, `-p eml_native -- --skip fatal::` (existing) and `-p eml_nrt -- --skip fatal::` |
| TSan, native task tests | JT-10 (JT-8 by hand on the stand-ins) | CLAUDE.md's TSan command with `-p eml_nrt --test integration` and the `eml_native` task modules **[JT-1: the module filter, after JT-3's probe]** |
| stress | JT-19 | `cargo nextest run -p eml_cli --release --run-ignored only -E 'test(stress::par_at_eight_workers_checked)'` **[JT-1: the crate that holds it]** |
| native gate | JT-3 on, units that change native code or a run path | 00 §D D-21 (f) |
| `eml_rt` gate | never expected; a need is an escalation | `bench/rt-gate.sh` |

### 7.4 Test changes by kind

A kind 1 or kind 2 change found during execution that this section does not cover stops the unit for a plan amendment the user approves.

#### 7.4.1 Kind 1

| File | Tests | Unit | Reason |
|---|---|---|---|
| `eml_native/tests/unsupported.rs` | `async_row_is_rejected`, `every_row_with_a_held_argument_is_rejected`, `the_first_function_and_row_are_reported` | JT-7 | task rows are accepted |
| | `par_is_rejected` | JT-8 | |
| | `blocking_c_is_rejected`, `forms_are_sorted_and_distinct` | JT-16 | `Unsupported` deleted |
| `eml_cli/tests/cli.rs` | `native_rejects_with_e0004_and_exit_1`, `load_only_with_native_still_rejects_with_e0004` | JT-8: their program changes to a blocking C call (kind 2 there); deleted at JT-16 | no form is refused |
| | `native_refuses_workers_other_than_one_and_gui` | JT-18 | the usage errors are lifted |
| `eml_cli/tests/api.rs` | `compile_native_reports_each_rejected_form_once`, `compile_native_keeps_an_accepted_program` | JT-16 | `compile_native` deleted |
| `eml_nrt/tests/run.rs` | `the_worker_stack_is_reserved`: kept, on worker 0 of a separate run **[JT-1]**; `the_stack_limit_is_three_mebibytes_above_the_base`: kept for a started worker, and a second test states the calling thread's margins | JT-3 | the run's shape |
| VM tests not restated | 7.4.4's third column | none now | deleted with their files at VR-2 |

#### 7.4.2 Kind 2 (scopes)

| # | What | Where | Unit |
|---|---|---|---|
| 1 | Core IR and LIR texts of programs whose `main` has `Async` | `eml_core_ir/tests`, `eml_lir/tests/text.rs`, `lowering::every_program_lowers_to_the_same_text`, any VM dump that prints the entry (JT-1 (f)) | JT-2 |
| 2 | `spawns.rs` site list (K1-a) | `eml_vm/tests/spawns.rs` | JT-3 (`Masked::new` in `eml_cli/src/lib.rs` goes), JT-18 (the calling thread's spawn) |
| 3 | run-end errors of `eml_nrt` | `eml_nrt/tests/run.rs` | JT-3 |
| 4 | `trust::`, `entries::` lists of `eml_nrt`; `eml_native/tests/placement.rs` lists | | every unit adding a file or an entry |
| 5 | `eml_sched/tests/placement.rs` rules that read `eml_nrt`; `the_hooks_decide_nothing` | | JT-3, JT-4, JT-7 |
| 6 | CLIF pins of the safepoint and the `n < m` arm | `eml_native/tests/clif.rs` | JT-5 |
| 7 | the verifier's four window messages | JT-1 (f)'s list | JT-6 |
| 8 | `rows::the_rows_are_partitioned` counts and task clause; the entry count | `eml_native/tests/rows.rs` | JT-6, each row unit |
| 9 | `compile_native_reports_each_rejected_form_once`'s snapshot | `eml_cli/tests/api.rs` | JT-7, JT-8 |
| 10 | the two native UI count snapshots, in steps | `eml_cli/tests/snapshots/` | JT-6 to JT-16 |
| 11 | the UI harness and `bench/native.sh` | `eml_cli/tests/ui.rs`, `bench/` | JT-16 |
| 12 | `RunStats` parity: `shared_objects`, `reuses` schedule-dependent for native `par` at N > 1 | harness | JT-8, JT-19 |
| 13 | harness outputs of the native worker and seed runs | `eml_cli/tests/ui.rs` | JT-19 |
| 14 | `surface.rs` `SAFE` entries | | JT-3 and each unit |
| 15 | `bench/atomic.em` pin (K1-e) | `eml_vm/tests/bench.rs` | JT-20 |
| 16 | a UI file whose output depends on a collect inside a running task, if any **[JT-1]** | `tests/ui` | JT-9; listed for the user |

#### 7.4.3 Kind 3

- `Finished` literals: `eml_cli/tests/ui.rs` (three) (JT-3).
- `eml_nrt/tests/run.rs`: the other 12 tests run on a sized thread (JT-3).
- `unsupported.rs`'s `inline_and_called_rows_are_supported` and `the_inline_table_is_the_vm_arithmetic_list_without_float_mod` move to `rows.rs` (JT-16).
- Each restated test with the VR-2 deletion of its original is one kind-3 move (00 UJ-19 (5)).

#### 7.4.4 The VM tests restated natively (K2)

JT-1 replaces the "split" column by three counts and the per-test list.

| VM file | Tests | Native file | Unit | Split |
|---|---|---|---|---|
| `run.rs` | 20 | `vm_run.rs` | JT-3 (sync), JT-10 | [JT-1] |
| `api.rs` | 33 | `vm_api.rs` | JT-10, JT-13 (2 `with_driver`), JT-17 | [JT-1] |
| `tasks.rs` | 29 | `tasks.rs` | JT-10 | [JT-1] |
| `roots.rs` | 8 | `roots.rs` | JT-10 | [JT-1] |
| `par.rs` | 19 | `par.rs` | JT-8, JT-17 | [JT-1] |
| `chan.rs` | 17 | `chan.rs` | JT-11 | [JT-1] |
| `io.rs` | 41 | `io.rs` | JT-12, JT-13 (8 `with_driver`), JT-17 | [JT-1] |
| `signal.rs` | 11 | `signal.rs` | JT-13 (1 `with_driver`), JT-17 | [JT-1] |
| `pinned.rs` | 34 | `pinned.rs` | JT-15 | [JT-1] |
| `seat.rs` | 9 | `seat.rs` | JT-15 (1 `with_driver`) | [JT-1] |
| `eml_rows/tests/gui.rs` | 21 | `gui.rs` | JT-15 | [JT-1] |
| `ffi.rs` | 34 | `ffi.rs` | JT-16 (1 `with_driver`) | [JT-1] |
| `ffi_abandon.rs` | 12 | `ffi_abandon.rs` | JT-16 | [JT-1] |
| `workers.rs` | 34 | `workers.rs` | JT-17 | [JT-1] |

File names avoid the existing `eml_native/tests/{machine, apply, calls, data, rows, c}.rs` **[JT-1: final names]**.

#### 7.4.5 New tests, real time, `#[ignore]`

- New: the names in 5.3 and 7.2.
- Real-time tests: only restatements of VM tests that are real-time in the original, listed by JT-1; none new.
- `#[ignore]`: `stress::par_at_eight_workers_checked` (listed in testing.md 「CI」, N-5 (a)).
- A test this stage adds may change its expected value later only where a later unit's Work lands the mechanism the value pins; the commit message lists it.

### 7.5 Soundness points and what holds each

| # | Point | Held by |
|---|---|---|
| P-1 | the borrow pattern of `with` / entry / `with` | H-2's rule; Miri `exec::`; the placement tests; Fable at JT-3 |
| P-2 | `ctx.runtime` is this run's `Worker` | one setter and one clearing site |
| P-3 | nothing fallible in `on_worker` outside `run` | review at JT-3; `end::` |
| P-4 | constants and slots before any code | the start barrier; review |
| P-5 | the end checks see every heap | `end::a_leak_in_a_peers_heap_is_reported` |
| P-6 | a panicked worker's heap is never read | `end::fatal::an_entry_panic_reads_nothing` |
| P-7 | the `cells` contract per row (C1 to C4, JG-6, JG-7) | the row checklist in every row unit's review; Miri scripts; `eml_sched`'s placement rules over `eml_nrt` |
| P-8 | `fork`'s clause on `g` | JT-8's stop condition |
| P-9 | the lend of blocking C | T16's two rules; ASan; the checked byte compare |
| P-10 | fast code and an address word | the verifier rule; `TypeRow.address`; Fable at JT-6 |
| P-11 | isolation across workers | checked-mode audits; the stress test. TSan and ASan do not see generated code (testing.md says so) |
| P-12 | the N-worker stop path through `eml_fatal` | plain runs; TSan only if JT-3's probe passes |

Test health rules: T-1 every wait on another thread is on a latch opened on every exit path. T-2 forced interleavings use stand-in thunks with latches, or the `Signs::phase == Join` spin; no test policy. T-3 refused in review: asserting which worker ran a job; `claims > 0` on a compiled program; a default worker count; a real-clock timer near scheduling noise. T-4 a test over 1 s at `-j 1` is split. T-7 stress before commit: new stand-in multi-threaded tests 2,000 times; compiled multi-worker restatements 100 times per wave, queued as one process.

## 8. Docs: file by file

| File | Sections | Units |
|---|---|---|
| docs/spec/native.md | 「実行の始めと終わり」「`eml_enter`」「安全点」「タスクの上限」「`Image`」「タスク」(new)「`par`」(new)「メインのworker」(new)「Cの関数の呼び出し」「行の下ろし方」「関数の値」「VMとの違い」(four items)「断る形」(deleted) | JT-3 to JT-18 as 7.2 |
| docs/spec/runtime.md | 「workerのループ」(A-2), 「フック」(the stack bounds), 「`Std.Atomic`の数の表」, 「操作の予算」 | JT-3, JT-4, JT-6, JT-9 |
| docs/spec/lir.md | the `root` text form and rule; 「実行の前提」; 「エンジンの約束」 R-3, R-5, R-12 and the audit; 「yieldの確認までの間」 | JT-2, JT-3, JT-6, JT-21 |
| docs/spec/core-ir.md | 「変換の規則」 (the entry wrapper) | JT-2 |
| docs/spec/stdlib.md | 「`Std.Atomic`」, 「操作の予算」, 「`Std.Par`」, 「`compute`」 | JT-6, JT-9, JT-15 |
| docs/implementation/testing.md | the Miri lines, the probe, the restated files, 「ネイティブで流す」「seed で流す」「CI」, the sanitizer reach | JT-3, JT-8, JT-10, JT-19 |
| docs/implementation/architecture.md | 「`eml_nrt`の内部」, the edges | JT-3, JT-4, JT-16 |
| docs/implementation/benchmarks.md | 「ネイティブの数値」 | JT-20, JT-22 |
| docs/implementation/status.md, docs/future/{native, multicore, roadmap}.md | | JT-6, JT-20, JT-21, JT-22 |
| CLAUDE.md, `nix/crate-graph.sh`, `.github/workflows/ci.yml` | pointers, tables, lines | the unit that changes the fact |

vm.md is untouched (DIR-13) unless 10.1's item on JT-2 fires. The docs-trim branch edits testing.md, architecture.md, roadmap.md and CLAUDE.md: JT-1 starts after that merge or rebases onto it before JT-3 **[JT-1]**.

## 9. Execution flow (for the execution orchestrator)

### 9.1 Per unit

1. Write `.git/nc-keep/jt/JT-<n>-brief.md` from 7.2 (work, tests, docs, completion, the JG-n in force, section 6, the unit's soundness points of 7.5). Check `ps` for cargo; start one implementer in the main working tree.
2. The implementer works test-first, runs G items 1 to 3 and the unit's own lines, stages, and reports: the red step, commands with results, the mutation list, the PLaMo calls, every place it wanted something `eml_sched` does not give, open questions. It does not commit.
3. The orchestrator re-runs G in full and the standing checks.
4. Review on the staged diff (7.1's reviewer, a fresh agent). Findings go to `.git/nc-keep/jt/JT-<n>-review.md`; the Steward judges each; accepted ones are fixed and the review is repeated on the fix only. A soundness finding the Steward rejects stays in the file marked `rejected`, and the Critic reads every such entry at the next checkpoint.
5. Commit; one line in `log.md`. After a Fable-marked unit: push and dispatch CI (`gh workflow run CI --ref plan/jit-tasks`).

### 9.2 Checkpoints

CP-0 after JT-8, CP-A after JT-15, CP-B after JT-17, the Close at JT-22. Order: fixes, the Critic, fixes, the full G and CI, then the Architect on that tip. The full G of a checkpoint: `cargo nextest run --no-fail-fast` (about 24 minutes, alone on the machine); every Miri line in both settings; every TSan and ASan line; `cargo verus verify` of `eml_rt` and `eml_steps` after `cargo clean -p` (a cached run prints only "Finished"); the stress line once it exists; the ledger pass. Each writes `.git/nc-keep/jt/cp-<x>.md`.

### 9.3 Review cadence

- Fresh Fable on the staged diff: the 13 units of 7.1.
- Opus on the staged diff, then the Steward: JT-2, JT-5, JT-10, JT-18, JT-19, JT-21. The Steward alone: JT-1, JT-20.
- The Critic: CP-0, CP-A, CP-B, JT-22 (whole branch).
- The Architect: CP-0, CP-A, CP-B, JT-22; JT-8's stop condition if it fires; 9.6.
- Fable limit (user, Q-3 (a)): when the Fable limit is reached, Opus continues the units not marked Fable and all gate runs; Fable-marked units and Fable reviews wait. An Opus unit that depends on an uncommitted Fable-marked unit waits too; the units that can run ahead are JT-10 (after JT-9 is committed), JT-18, JT-20's bench scaffolding, JT-21's pruning of docs/future. Opus never reviews in place of Fable (CLAUDE.md's soundness rule).

### 9.4 Mid-stage re-examination

At CP-0 the Steward re-reads JT-9 to JT-15 against JT-1's matrix and what JT-3 to JT-8 built; at CP-A, JT-16 to JT-22. An amendment that changes a decision of section 5 goes to the Architect, and to the user if it changes 7.4 or section 11.

### 9.5 Artefacts

Briefs, reviews, checkpoint records, gate outputs, JT-1's tables: `.git/nc-keep/jt/`. Planning records stay in `.git/nc-keep/jt-plan/`. The orchestrator runs `git stash list` and `git status` before starting the next agent and never starts two agents that build. One cargo, Miri, sanitizer or Verus process on the machine at a time; no `docs/` edit while a full run is going (tests read `docs/`). `git diff --no-ext-diff` always; `command ls`.

### 9.6 Escalate to the Architect (stop the unit; write the question to `.git/nc-keep/jt/`)

A JG-n or S-n cannot be met as written; a frozen item of `eml_sched` changes or a third item is wanted beside A-1's two; `cells.rs`, `park.rs` or a kernel of `eml_steps` needs a change; JT-8's stop condition fires; the pointer rule cannot be kept or its Miri test cannot be written; a new trust row, crate edge beyond 7.2's, feature, `unsafe impl` or `surface.rs` `Reason`; a file enters or leaves 5.4; `eml_vm` needs a change no K1 clause covers, or vm.md must change; a need to change `eml_rt`; a ledger row would become "dropped"; the multi-worker wave needs a scheduler change; the settle table gains a row.

### 9.7 Stop for the user

A push to `main` and the merge; a kind 1 or kind 2 test change outside 7.4; a major soundness problem (a Fable advisor first); a disagreement between the Architect and the Steward; more than 25 unit commits (7.1's rows; fix and checkpoint follow-ups do not count); fewer than half of the `run/async/` files with `reorders > 0` at the Close; a UI file whose output depends on a collect inside a running task (7.4.2 row 16).

## 10. Risks and open items

| Item | Default |
|---|---|
| JT-1's matrix shows the entry wrapper or a std wrapper reaches a later group's row | the Steward reorders JT-9 to JT-15; `par` stays JT-8; no user stop |
| JT-7 or JT-13 exceeds a reviewable diff (about 1,500 lines without tests) | split at a row-group boundary into `JT-na` / `JT-nb`, both Fable; counts against 9.7's 25 |
| A thread of the default worker count cannot reserve 1 GiB | the run ends before any item (X-18); the message names the count; no code change |
| TSan cannot run the `fatal::` tests | P-12's wording in testing.md; no workaround |
| A restated file breaks the 1 s rule | split tests; never `#[ignore]` |
| The native worker and seed directory tests break the 5 s budget | their own directory tests with the same budgets |
| `pthread_getattr_np` on the first thread is slow or wrong under a changed rlimit | queried once per run; `base = max(queried, top - 8 MiB)` |
| The Windows IOCP item of SC-17 | read in JT-16's review; a defect is fixed in `eml_io` with its own test |
| The docs-trim branch conflicts with a unit's docs | rebase the docs hunk; the rule text of this plan wins |

### 10.1 What JT-1 must still confirm (none could be settled read-only)

1. The per-test classification of 7.4.4 and the final native file names.
2. The UI-file-to-row-group matrix; the row set of JT-7; the order of JT-9 to JT-15.
3. Whether `yield_now` is counted in `RunStats.parks` (H-9's second number).
4. Whether vm.md gives the VM a collect inside a running task (A-2's duty; 7.4.2 row 16).
5. Whether vm.md or core-ir.md text on the entry wrapper becomes false at JT-2.
6. Whether today's passes emit LIR the new window rule rejects (H-10); the tests that pin a window message.
7. How a held argument's Repr reaches an entry (H-4).
8. Whether `Session::compile` already returns `Trusted` (Y-13's shape).
9. The Windows first-thread default; the macOS `-stack_size` value and where the flag is set; whether Qt on Linux accepts a non-first GUI thread in the tests' backend (Q-2).
10. The merged-seat wording for a too-small calling thread.
11. Which `eml_nrt` items the stand-in tests name (5.5) and their `surface.rs` reasons.
12. Whether a placement test for `fatal::` exists (S-6); the TSan module filter; the crate of the stress test.
13. The fate of `the_worker_stack_is_reserved`; the VM's `Finished.stats` for `exit` under a task against the settle table's row 3; the UI files that pin it.
14. The dev-edges of `eml_native` and their `nix/crate-graph.sh` rows.
15. The UI files that run pinned tasks and whether one recurses deeply.
16. The base hash after the docs-trim merge.

## 11. User decisions (2026-12-01)

- Q-1 (a): one stage of 22 units; checkpoints CP-0 after JT-8, CP-A after JT-15, CP-B after JT-17, then the Close.
- Q-2 (d): `eml run` starts one large-stack thread as the calling thread where the toolkit does not need the process's first thread (Windows, Linux with Qt), plus the macOS link flag (`-stack_size`) for the first thread there.
- Q-3 (a): when the Fable limit is reached mid-stage, Opus continues the units not marked Fable and all gate runs; Fable-marked units and Fable reviews wait.
- Standing: N-5 (a) (CI runs an `#[ignore]` test only on a line listed in testing.md); K1, K2; no push to `main` without asking.

## 12. Changes to other plans (committed by JT-1)

| File | Change |
|---|---|
| `2026-11-17-jit-repl.md` | "`jit-tasks`:" received item: the merged seat exists natively for injected-driver runs; `eml_nrt::run` honours `config.seat`; the session opens it with `Workers::session`. Add: the transcript `async/counter.repl` natively is this stage's (Y-12). Add: `Scripts::lending`, `Workers::session` with no production caller at `Close jit-repl` are deleted there [A-6] |
| `2026-11-17-vm-retire.md` | VR-2's file list follows 7.4.4's native names; the helper module `vm_names.rs` is renamed or folded at VR-2 |
| `2026-11-22-native-prof.md` | `Signs::stack` exists from JT-4 with its "not set" form; the sampler is its first production reader |
| `2026-11-17-sched-proofs.md` | none |
| 00 §D | D-23 (JT-1) |
| direction.md | already carries DIR-9's exception, RA-16's rule, RA-17 [A]; the Architect's file, not edited by a unit |
