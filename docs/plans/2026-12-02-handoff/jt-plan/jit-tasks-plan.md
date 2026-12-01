# Stage jit-tasks: native code runs every program, fast and checked, at N workers

- Created: 2026-11-17 (design-level plan); refreshed into this executable plan 2026-12-01 after the re-examination (`.git/nc-keep/jt-plan/JT-reexam.md`, revision 2), the Architect's rulings (`JT-architect.md`), the Critic's round (`JT-critic.md`) and the user's decisions (`JT-decisions.md`).
- Base: the tip of main after the docs-trim merge (`docs/trim`); `Start jit-tasks` waits for that merge, and JT-1 records the hash as `<base>`. Line numbers are hints read at 07743df6; code is addressed by item names, docs by section names.
- Status: executable plan, revision 2. Approving it is the agreement for section 5.2 (the changes to 01 and 00, recorded as 00 §D D-23 by JT-1), for the test changes of 7.4, for the user decisions of section 11 and for the list "Decisions the user approves with the plan" in section 11.
- Design documents: `docs/plans/2026-11-17-runtime/00-decisions.md` (00, wins), `01-design.md` (01) §11 as changed by 5.2, `02-ledger.md`. docs/spec/runtime.md is the scheduler's specification and wins over 01 wherever both speak. This file stands alone where it differs from 01.
- Roles: the Architect owns direction (DIR-n, RA-n of `.git/nc-keep/direction.md`, carried here as JG-n); the Steward owns this plan and its execution; the Critic is a fresh adversarial examiner. The execution orchestrator follows section 9.
- Language: this plan is English. `docs/`, code comments and CLAUDE.md prose are Japanese, drafted in English and translated with PLaMo (`form: plain`, identifiers and section names in `glossary`, earlier parts as `history`), reviewed, with no space between Japanese and Latin characters or inline code. Text marked `EN:` is such a draft. A unit's report states the PLaMo calls it made.
- Tags: [V] read in the tree at 07743df6, [C] the Critic's check, [A] the Architect's ruling, [I] inferred, **[JT-1]** a fact JT-1 must confirm before the unit that uses it (collected in 10.1).
- Units are JT-1 to JT-22. They replace the design-level plan's JT-1 to JT-16; the old numbers appear only in 5.2 and section 12.

## Revision 2

Inputs: `jt-plan/JT-plan-critic.md` (B-1, B-2, S-1 to S-13, N-1 to N-8) and the Architect's rulings "Before Start" at the end of `jt-plan/JT-architect.md`. Revision 1 is kept as `jt-plan/jit-tasks-plan.r1.md`.

| Finding | Verdict | Where |
|---|---|---|
| B-1 `Finished` is in `eml_sched/src/config.rs` | accepted | section 2, 5.4, K-3, JT-3a, JT-4's wording |
| B-2 the root split was not designed | accepted; the Architect's design verbatim | 5.3 H-11, Y-15, JT-2 (Fable), 7.4.6, section 11 item 1 |
| S-1 the fallback could not run | accepted, in the Architect's form | 9.3 |
| S-2 three criteria could not pass | accepted | S-1's grep and `differs` 0; S-6 is the ASan lines (no new placement test); S-15 cites the K1 table 7.4.6 |
| S-3 test changes misclassified | accepted | 7.4.2 rows 9 and 9b; 7.4.1 and 7.4.5 (`unsupported_reads_lowering`); K2's stop rule in 7.4.4 and 9.6; `the_stack_limit_is_set_once` is the one test of that fact |
| S-4 tests before their mechanism | accepted | the pinned-start test at JT-15; the RA-16 tests at JT-3 only; `with_driver` tested at JT-3; the stubs arrive at JT-3 |
| S-5 the sized threads | accepted | 5.3 H-1, JT-3a, JT-15, Y-17 |
| S-6 Miri lines as integration tests | accepted | `--lib`; 5.5; nothing `pub` for a test |
| S-7 Q-2's open decisions | accepted, as the Architect ruled | 5.3 H-1 (a) to (c), JT-18, section 11 item 3 |
| S-8 A-3 is dischargeable | accepted; the stop condition is withdrawn | 5.3 H-3, P-8, JT-8, JT-14 |
| S-9 the stress run after CP-B | accepted | the stress test and its CI line are JT-17's; `src/` fixes in JT-18 to JT-21 get Fable |
| S-10 `fatal::` at N workers | accepted | section 6; 5.3 H-5's ASan test |
| S-11 the plan cited the file it replaces | accepted | H-10 cites 00 §D D-15; JT-15's and JT-20's content inlined |
| S-12 JT-3 had no split rule | accepted, modified: a default split into JT-3a / JT-3b inside the one unit, with the implementer allowed to keep one commit if the split costs more. Reason for not making it a 23rd unit: the user fixed 22 units (Q-1), and 9.7's limit counts commits | 7.1, JT-3 |
| S-13 items answerable before Start | accepted | 10.1 "Settled before Start" |
| N-1 to N-8 | accepted | JT-1's Completion; `IoDriver`'s re-export (5.5); native.md 「エントリ」 and 「止める手順」 (section 8, JT-8, JT-16, JT-17); gui marks at JT-15; the "101 rows -> unit" table (JT-1 (i)); Y-16 maps D-21's old numbers; SM-5 and the guard's one write (H-2); E0004 before the library opens (7.4.2 row 9) |

Rejected: nothing.

## 1. Goal and success criteria

- Goal: native code runs the task layer on `eml_sched`'s scheduler: task rows, `par` and `compute`, blocking C, limits at the safepoint, the main worker and its `Park`, workers 1..N-1, signals and the fatal path. Every program is accepted natively, fast and checked, at any worker count; native seed runs cover `async/`. The VM changes only under K1.
- Success criteria (commands from the repository root):
  - S-1: no form is refused: `grep -rn 'struct Unsupported\|eml_native::unsupported\|eml_native::Form\|compile_native' crates bench --include='*.rs' --include='*.sh'` prints nothing and `crates/eml_native/src/unsupported.rs` does not exist; the two native UI count snapshots have no `rejected` and no `unlowered` line; `bench/native.sh` has numbers for every row, no `rejected`, and `differs` 0.
  - S-2 (G-10): `grep -rn 'strand\|Stacks\|CreateFiber\|thread_local!' crates/eml_nrt/src crates/eml_native/src` prints nothing; `placement::eml_enter_has_one_caller` passes; `Exec::enter` has one caller (`eml_sched`'s `placement::enter_has_one_caller`).
  - S-3 (G-13): the CLIF pin `par::the_sequence_has_no_unwind_point` passes.
  - S-4 (G-14 as restated by Y-14): docs/spec/native.md 「VMとの違い」 has exactly five items (01's two, today's items 3 and 4, and the collect inside a task); every `-- native: skip` mark names item 1; outputs are compared on every file but the `-- workers: skip` ones.
  - S-5 (G-15..G-17, DIR-4): `grep -rn 'thread::Builder\|thread::scope\|thread::spawn\|clear_end' crates/eml_nrt/src` prints nothing; `placement::the_stack_limit_is_set_once` (the existing test, its expected file now `limits.rs`) passes; the safepoint's hot path pin is unchanged.
  - S-6 (G-18): every commit passes `cargo nextest run`; the ASan lines of 7.3.3 pass with `--skip fatal::` (no placement test exists for this [C] and none is added: a test outside `fatal::` that reaches `eml_fatal` fails the ASan line, which is the check; section 6 states the placement rule).
  - S-7 (G-19): `grep -rn 'rows::call\|#\[used\]' crates/eml_nrt/src` prints nothing.
  - S-8 (G-7): `ui::run_native_checked` and `ui::run_fail_native_checked` pass with every compared `RunStats` field at one worker; the native worker and seed runs of JT-19 pass on the schedule-free fields.
  - S-9 (01 §11.8): `placement::heap_stores_have_three_sites`, the dominance pins in both lowerings, and the stress test `stress::par_at_eight_workers_checked` on its listed CI line pass.
  - S-10 (G-22): `hooks::the_frame_chain_reaches_eml_enter` and `hooks::the_stack_bounds_are_read_from_another_thread` pass.
  - S-11: `Finished` has `claims`, `join_waits`, `reorders`, filled from `Outcome.counts`.
  - S-12 (G-24): `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'` passes at every commit.
  - S-13 (D-15): the three atomic CLIF pins pass; `grep -rn 'atomic_rmw\|atomic_load\|atomic_store' crates/eml_native/src` hits only `lower/rows.rs`; `tests/ui/run/std/std_atomic.em` and `tests/ui/run/async/counter.em` pass natively, fast and checked. (The transcript `async/counter.repl` natively is `jit-repl`'s: 5.2 Y-12.)
  - S-14 (B-2): `placement::the_exec_file_takes_no_reference_to_the_owner` passes; the Miri line `exec::` of `eml_nrt` passes in both borrow models.
  - S-15 (K1, DIR-2): `git --no-pager diff --no-ext-diff --stat <base> -- crates/eml_vm` lists only the files of the K1 table (7.4.6).
  - S-16 (DIR-9, A-6): the table of 5.6 has no empty cell.
  - S-17: `eml run --native --workers 4`, `--gui stub`, `EML_WORKERS=4`, `EML_GUI=stub`, `--debug-heap`, `--stats` work (`cli::` tests of JT-18).
  - S-18: the Miri, TSan and ASan lines of 7.3.3 pass locally and in CI; CI `success` on every job for the Close commit.
  - S-19: a Fable whole-branch review before the Close; its findings closed or recorded as roadmap items.

## 2. Scope

- In: `eml_nrt` (`NativeExec`, the factory, `Worker` with the core, `limits.rs`, `stack.rs`, `rows/task/`, `rows/blocking.rs`, the settle rule, the end checks over N heaps); `eml_native` (the three item stubs, lowering of limits, task rows, `par`, blocking C, `Std.Atomic`; `Unsupported` deleted; the native `with_driver`); `eml_sched` (`config.rs`: `Finished`'s three fields, JT-3; two additive items on frozen types, A-1, JT-4); `eml_extern` (`TypeRow.address`); `eml_lir` (`Program.root`, the window rule); `eml_core_ir` (the root split); `eml_cli` (the usage errors lifted, `gui_park` for both engines, the calling thread of Q-2, `compile_native` deleted); `eml_vm` under K1-a, K1-b, K1-e only; the restated tests; docs; CI lines; bench rows.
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
| JG-1 | The VM is frozen: `crates/eml_vm` changes only as the K1 table (7.4.6) lists; vm.md is not edited | DIR-2, DIR-13 | S-15 at every unit |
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
| JG-12 | One predicate decides what native code accepts: `rows::lowering(row).is_some()` | M-3 | `placement::unsupported_reads_lowering`, added at JT-6 and deleted with `Unsupported` at JT-16 (7.4.5) |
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
| Y-13 | `Session::compile_native` is deleted, not kept without its check (`Session::compile` already returns `Compiled<eml_lir::Trusted>` [C: `eml_cli/src/lib.rs:217`]) |
| Y-14 | 00 §B A-47 / G-14: 「VMとの違い」 has five items, not four: the fifth is "the VM collects at a safepoint inside a running task; native code does not" [A] |
| Y-15 | 00 §D D-10 (b), restated [A, verbatim]: "`jit-tasks` splits the wrapper at the wait into a start function the engine calls first (`root$main () = root_start (bottom main)`, named by a new `Program.root`, returning the root's `Task`) and the entry, which takes that `Task` (`entry$main t = <after> (root_result t)`); the engine keeps the handle between the two calls; natively the loop runs between them, and the VM follows by calling the start function at the head of its run and passing its result to the entry. The rows keep their signatures." |
| Y-16 | 00 §D D-21's old unit numbers: K1-b "at JT-5" is JT-2; K1-e "JT-14's pin" is JT-20; the GUI restatement "at JT-6" is JT-15; the TSan line "at JT-14" is JT-10 |
| Y-17 | 01 §11.1's "`execute_native` runs on a 16 MiB scoped thread": kept, and extended to the UI harness and the restated `pinned` / `gui` files (H-1) |

### 5.3 Hard problems: decision, mechanism, test

#### H-1 Stacks, the seat and the calling thread

- Decision [A, replaced A-5, verbatim rules]:
  - "`WorkerCore<Standard>` is the engine's only core type; no policy type in `eml_nrt`, none for tests."
  - "A native run of this stage is `Seat::Separate`, except a run with an injected driver, which is one worker in the merged seat. The seat is chosen in one place on the engine's side of `eml_nrt::run` (separate, unless the caller came through the native `with_driver`, which is an `unsafe fn` under lir.md R-3). `eml_nrt::run` honours `config.seat` and has no branch on why."
  - "In the merged seat the calling thread is worker 0. `eml_nrt::run` measures the calling thread's stack before it calls `sequence::run` and gives that worker its limit from the measured pair; the same measurement serves the main worker in the separate seat."
  - "What stays `jit-repl`'s: a session (`Workers::session`, `Scripts::lending`, a caller's `Ctx`)."
- Mechanism: `eml_nrt/src/stack.rs` `caller() -> Option<(usize /* base */, usize /* top */)>`: `top = arch::stack_pointer()`; base by `pthread_getattr_np` (Linux; `base = max(queried, top - 8 MiB)` on the process's first thread, where the reported size is the rlimit), `pthread_get_stackaddr_np` / `pthread_get_stacksize_np` (macOS), `GetCurrentThreadStackLimits` (Windows). Dependencies: `libc` (cfg unix), `windows-sys` (cfg windows). The factory holds the pair. A started thread: `top = SP` in `on_worker`, `base = top - Options.stack`. Margins: started threads `hard = base + 1 MiB`, the calling thread `hard = base + 2 MiB`; `real = hard + 2 MiB` (01 §11.1).
- Too small (at most 4 MiB between `base` and `top`, or a failed query): separate seat: the main worker's first pinned start ends the run with `the calling thread's stack is too small for main-thread tasks` (SC-4), and a run without pinned tasks is unaffected; merged seat: `eml_nrt::run` returns that error before `sequence::run` **[JT-1: the merged wording; default the same text]**.
- Q-2 (user: (d) plus the macOS link flag), under the Architect's constraints [A]:
  - (a) Native only. The VM's `eml run` stays on the process's first thread, so vm.md stays true (K1, DIR-13). The branch is in `eml_cli`, on the engine, and goes with the VM at VR-3.
  - (b) "The run moves to a started thread only when no native GUI backend will run on it, or when the toolkit documents that it may: never on macOS; on Linux not with the native Qt backend (the first thread keeps the run, with its smaller stack, and the docs say so); on Windows with the native backend only after the manual check of testing.md 「GUIの手での確認」 at the CLI unit, and a failure there stops for the user. With the stub backend or no GUI the started thread is used on Linux and Windows."
  - Predicate for (b): the first thread keeps the run when the binary is built with `gui-native` and the chosen backend (`--gui`, else `EML_GUI`, else `native`) is `native`, and always on macOS; otherwise (a build without `gui-native`, or `--gui stub`) Linux and Windows use the started thread. On Windows with `gui-native` and `native`, the started thread is used once the manual check has passed.
  - (c) The first thread, which then only joins, blocks SIGINT and SIGTERM for the join; the started thread is masked as the VM's run thread is; `spawns.rs` gains both sites (K1-a).
  - The started thread has `Options.stack`. macOS links `eml` with `-stack_size` **[JT-1: the value, default 64 MiB; where the flag is set, default `crates/eml_cli/build.rs`; that `pthread_get_stacksize_np` reports it on the first thread]**. The thread is the artifact's; `eml_nrt` starts none.
- Sized threads in tests (01 §11.1, [A] B-1): `eml_test_support::execute_native` runs every native test run on a 16 MiB scoped thread from JT-3 (so a merged injected-driver run has room for worker 0, and a separate run's main worker has room for pinned tasks); `eml_nrt/tests` size their own threads; the UI harness's native runs and the restated `pinned` / `gui` files go through the same helper (checked at JT-15). architecture.md 「CLI と lib API」 states the caller's stack requirement of the native `execute_on` (JT-3).
- Tests: JT-3: `stack::the_caller_pair_brackets_the_stack_pointer`; `stack::a_small_calling_thread_refuses_a_merged_run` (sizes its own thread); `run::a_merged_run_takes_its_limit_from_the_calling_thread`; `run::an_injected_driver_runs_one_merged_worker` and `run::an_injected_driver_at_two_workers_is_refused` (stand-in, through `NativeMachine::with_driver`). JT-4: `hooks::the_stack_bounds_are_read_from_another_thread`. JT-15: `stack::a_small_calling_thread_refuses_a_pinned_start` (sizes its own thread; a pinned start exists natively only then).

#### H-2 `NativeExec` and the pointer rule [A, B-2, verbatim]

1. "Every access to the `Worker`, its core and the `Ctx`, by `Exec::with`, by `Exec::enter` and by every entry, goes through a pointer derived from the one `*mut NativeExec` the `run` callback received. `ctx.runtime` is set from a pointer derived from that same pointer (`addr_of_mut!`), once, before the first item, and cleared by a guard when `run` returns."
2. "While `ctx.runtime` is set, no reference to the owner exists: no `Box` deref, no `&mut NativeExec`, no `&mut` to the struct that contains the `Worker`. If the `Worker` is boxed, the box is turned into a raw pointer (`Box::into_raw`) before the pointer is published and rebuilt only after it is cleared."
3. "`with` makes its two `&mut` (the core, the `Ctx`) from field places of the raw pointer and they end when the closure returns. `enter` holds no reference at all across `eml_enter`."
4. "The `Worker` does not contain the `Ctx`, and the `Ctx` does not contain the `Worker`: the entry's `&mut Worker` (from `ctx.runtime`) and its `&mut Ctx` never overlap."
5. "Placement test in `eml_nrt`: in the file that implements `Exec` for `NativeExec`, `&mut *this` and `&*this` do not occur, `eml_enter` has one caller, and `set_runtime` has one setter site and one clearing site."

- Shape: `NativeExec<M> { ctx: ManuallyDrop<Ctx<M>>, worker: Worker, program: *const Program }`; `Worker { core: WorkerCore<Standard>, cur: Current, limits: Limits, exit, panic, error, counts, tables: *const Tables }`. `Current` is the cold state of the running item (its cell, its kind, the deposited outcome).
- `Program` (today's `image::Start`, renamed): `main` (thunk, code, `result_rc`), `root_result: Option<..>`, and three stubs the code generator emits once per machine: `start` (`argv[0]` closure, applied to `()`), `resume` (`argv[0]` continuation, `argv[1]` wake, `argv[2]` op), `job` (`argv[0]` closure; result in `argv[0]`). `Job.site` is not read. The fields and the three stubs arrive at JT-3: the code generator emits them once per machine from then on, and the stand-in tests of `eml_nrt` supply Rust thunks; compiled code first reaches them at JT-7 (start, resume) and JT-8 (job).
- `enter` by item: `Root(Main)`: class `Stops`, call `main`, then the `exit` abort or the result's release as today's `finish`'s first half; with `Program.root` set, `main` is the start function and its result, the root's `Task`, is kept in the `Worker` (H-11). `Root(Result)`: call the entry with that handle. `Entry`: `Start`: `Registry::started(cell)`, `transfer_back(closure, spawner)` under the task's ID; resume: `Registry::resumed(cell, wake, io)` and deliver its returned wake; class `Task`; after the stub returns, `cells::finish` with `Current`'s outcome and `schedule` what it wakes. `Job`: class `Stops`, call `job`, `set_end`. A fatal: `Halt::Panicked` for `FATAL_PANICKED` (nothing read from the `Ctx`), else the error into `Worker.error` and `Halt::Stopped`.
- SM-5: `with` stays callable after an unwind out of `with` or `enter` and after `Halt::Panicked`; it keeps no state. After `Halt::Panicked` the `Ctx` is not read; the guard's clearing of `ctx.runtime` is the one write allowed on it.
- Tests (all JT-3): Miri (both models) `exec::with_then_an_entry_then_with` on a real `NativeExec` (a `plain` entry and a `shim` whose body returns `Ok`, called with the `Ctx` pointer; then `with`; then a second entry); the mutant "`with` reborrows through the owner" fails under Miri and the unit report shows it [A]. `placement::the_exec_file_takes_no_reference_to_the_owner`, `placement::eml_enter_has_one_caller`, `placement::set_runtime_has_one_setter_and_one_clearing_site`. The RA-16 mutation tests, stand-in, at JT-3 where `enter` implements the duties: `tasks::a_started_closure_is_not_left_shared`, `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled`. `exec::` tests are unit tests in `eml_nrt/src` (`--lib`); nothing becomes `pub` for a test.

#### H-3 `par`

- Sequence (01 §11.4 with the record): `eml_nrt_fork(ctx, g, record)`; `l = eml$apply$1(ctx, f, Unit)`; `g2 = eml_nrt_left(ctx, record)`; `r = if g2 is a box { eml$apply$1(ctx, g2, Unit) } else { Unit }`; `pair = eml_nrt_join(ctx, l, r, tag, record)`. The record `{ id: u32, serial: u64, parent: u32, evv: Word, class }` is a stack slot of the frame. The three are `shim` entries of class `Task`.
- `eml_nrt_fork`: `switch_task((), parent)` saving the `evv` into the record, then `fork::fork`, then class `Stops`. `eml_nrt_left`: assert no yield; `take_own(serial)`: `Some(job)`: switch to `id`, return `job.g.into_word()`; `None`: return `Unit`. `eml_nrt_join`: assert no yield; if taken, `wait_join(serial)` (a stop is the fatal `Stopped`); restore the parent's ID, `evv` and class; `fork::join(ctx, r, id)`; build the pair.
- native.md 「`par`」 [A, verbatim]: "the `evv` is saved in the frame record before the fork and put back after the join; the record owns that reference; on the fatal path the record is cut with its frame and the reference is not released."
- The clause "`g` reaches no object that `Ctx::heap_mut`'s `# Safety` keeps from `share`" is discharged [A, on the Critic's citation]: docs/spec/object-model.md 「evidence の3つの物体」 (and 「基本操作の契約」): a value (a closure, data, a root) reaches only retired evidence, a verifier rule, so the `share` a fork calls on a value reaches no object whose precondition asks for a positive rc. It holds for three words, each a value: `g` of `fork` (JT-8), `g` of `fork_cell` (JT-14), and the end a `Done::Join` job item leaves with `set_end` (SM-5). The `SAFETY` comments of the three call sites cite that section. The earlier stop condition of the `par` unit is withdrawn.
- native.md 「`par`」 also gets [A]: "the frame record is one of the places a running `evv` is reached from, as the VM's join node is."
- Tests: CLIF pin `par::the_sequence_has_no_unwind_point`; stand-in tests in `eml_nrt/tests/par.rs` (7.5 T-2): `par::a_child_run_in_place`, `par::a_taken_child` (the left child waits on a latch the right child opens), `par::fatal::a_stop_during_the_wait` (the test thread spins on `Signs::phase == Join`), `par::the_record_restores_the_parent`, `par::fatal::a_failing_taken_child_ends_the_run`; restated `par` tests at one worker.

#### H-4 Task rows

- One table macro `task_rows!` in `eml_nrt/src/rows/task/mod.rs`: per row `[spends] fn Variant(cx, args..) -> ret { body }`. It emits the body `fn(&mut TaskCx<M>, ..) -> Result<ret, Aside>`, the `shim` entry `eml_x_<Variant>` with its descriptor row as `entries!` does, and the row's mark. Conditions [A]: "nothing on the run path dispatches over the table; no `#[used]`; `Checked` is named only in `mode.rs`; the 'spends' mark is on the row, so fast and checked code spend at the same rows."
- `TaskCx<'a, M> { core: &'a mut WorkerCore<Standard>, ctx: &'a mut Ctx<M>, cur: &'a mut Current, site: u64 }`; `Aside { Fault(RunFault), Raise(cells::Raise) }`. At the shim: `Ok(v)` returns; `Fault(RunFault::Extern(f))` on a row that faults sets the fault and returns a placeholder; `Raise(Io)` sets `Fault::Raised`; `Raise(Panic(m))` parks the panic; any other fault is recorded and is the fatal path.
- Files: `rows/task/{mod, async_, chan, stream, exec, net, tls, gui, atomic}.rs`.
- The `finish_*` rows deposit in `Current`; `enter` calls `cells::finish`. No row calls a `cells` function that waits by token (`placement::no_row_waits_by_token`).
- Held arguments are passed with the row's parameter Repr, as any `obj` **[JT-1]**.
- Tests: `rows::the_rows_are_partitioned` (task clause: every task row has an entry); `rows::the_spending_marks_are_runtime_mds_list`; `tasks::` and `tasks::fatal::` stand-in tests per group; Miri row scripts (`Scripts<M, Standard>` in `#[cfg(test)] mod scripts` of each `rows/task/` file, run with `--lib`; `eml_sched` is an ordinary dependency, so no export and no dev-dependency is needed) per group; `tasks::the_watched_word_has_the_kind_after_a_signal_park`.

#### H-5 Blocking C (from docs/spec/vm.md 「`blocking` の呼び出し」)

- An object argument is lent with a `PagePin` only when it lies in a large-object page; C reads and writes it in place on the pool thread, a large `MutUnboxedArray` included, and the take does nothing for it. Any other object is copied; the job owns the copy; the copy of a small `MutUnboxedArray` is written back on the owner's worker at the take, whatever the wake.
- T16's two rules, kept by the native rows: every object argument is held by the waiting task's continuation from the submit until the take returns; a task cancelled after the submit resumes only after the job has ended, and only the take releases the continuation.
- Pins are taken on the submitting worker before `pool::submit` and dropped by the job after C returns and before the answer is built. A job writes through a pin only an object that no root and no other task reaches and that has no scanned field [A: CP-B, SC-17].
- `Image.c: Slice<CRow>`, `CRow { function, call: CCall, dtor }`, datum kind `DATUM_C`; entries `eml_x_c_submit(ctx, cfn, argv) -> int`, `eml_x_c_take(ctx, cfn, token, wake, argv, out) -> unit`; bodies in `rows/blocking.rs`; the wait between them is the `AsyncParkIo` row; edge `eml_nrt -> eml_cabi`.
- Tests: restated `ffi`, `ffi_abandon`; `ffi_abandon::a_call_the_run_abandoned_still_reads_its_lent_argument` under ASan, a one-worker test whose abandoning `exit` is an abort that reaches no `eml_fatal` (JT-16 confirms that path before relying on it; if it reaches `eml_fatal`, the test abandons by returning from `main`); in checked mode `ffi_abandon::the_pinned_bytes_are_unchanged_after_the_free_and_after_the_heap_is_dropped`.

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
- Tests: `placement::the_stack_limit_is_set_once` (existing; kind 2: its file); stand-in `limits::a_task_over_real_raises`, `limits::fatal::a_job_over_real_stops`; CLIF pins; `apply::the_fewer_arm_never_raises`, `limits::a_raise_at_a_clause_entry_nests` (compiled, JT-7).

#### H-9 The operation budget

- Every spending row calls `WorkerCore::spend()` once, before it borrows the driver, and drops the answer. `AsyncSpendBudget` answers "the cell's budget ran out, or `core.spend()`".
- Stated limits: `spend_budget` has one user, `check_cancelled`, and no std function calls it [V: `std/Async.em:138-141`]; native seed coverage is the ready-queue order plus the checkpoints a program writes. stdlib.md 「操作の予算」 and native.md 「VMとの違い」 item 2 say so.
- The Close message reports, per seed, the `run/async/` files with `reorders > 0` and those whose `RunStats.parks` exceeds the `Sequential` run's **[JT-1: that `yield_now` is counted in `parks`; if not, the second number is dropped and the message says why]**. No counter is added.

#### H-10 `Std.Atomic` (00 §D D-15)

As 00 §D D-15 (its text is the specification; `git show b93a0080:docs/plans/2026-11-17-jit-tasks.md` §4 "D-15" has the same in four bullets): `TypeRow.address`, `Extern::reads_address()`, the four entries (in `rows/task/atomic.rs`), `ATOMIC` and `Lowering::Atomic` in `lower/rows.rs`, the window rule in `eml_lir` with ", or a row that reads an address" in the four messages. **[JT-1: that today's passes emit no LIR the new window rule rejects; if they do, JT-6 stops and the Architect rules (9.6); no pass is changed to fit.]**

#### H-11 The root split (00 §D D-10 (b) as restated, Y-15) [A, the design verbatim]

- "`root$main : Unit -> <IO> Task a`, `root$main () = root_start (bottom main)`. It is the function `Program.root` names. It returns the root's `Task` handle."
- "`entry$main : Task a -> <IO, Panic> a`, `entry$main t = <after> (root_result t)`. The entry has one parameter when `Program.root` is set, none otherwise."
- "The rows `root_start` and `root_result` keep their signatures. `eml_extern`'s table, `std/Async.em`'s externs, the held-argument list of stdlib.md 「extern の境界」 and its count, and core-ir.md's row table do not change."
- "`Std.Async.root` stays as it is, `root f = root_result (root_start (bottom f))`, and `entry$input$N` keeps calling it until the REPL's entries are split."
- "The engine calls the start function, owns its result (one reference to the handle, a `Lin` value produced once and consumed once), runs until the root scope has closed, and calls the entry with the handle. ... On every path that does not reach the entry (a stop, an `exit`, a failure) it is abandoned with the heap, like every other word of a failed run; no end check runs on those paths."
- "Natively: worker 0's `Worker` holds the word between `Item::Root(Main)` and `Item::Root(Result)`, under worker 0's home ID; it never crosses a thread (DIR-10). The native `root_result` finds the scope closed, takes the result and does not wait; a root that is not closed there is an internal error."
- "The VM (K1-b, and nothing wider): its run entry calls the start function and passes the result to the entry; `root_result` waits by token as today. Both VM arms are unchanged."
- "LIR: `Program.root` in the text form; a verifier rule: when `root` is set it names a function of no parameter whose result is one `obj`, and the entry has exactly one `obj` parameter; when it is not set the entry has none."
- "If JT-1 finds that the VM cannot pass the start function's result to the entry without changing more than its run entry, the question returns to me before JT-2."
- Docs made false and rewritten at JT-2 [C, A]: core-ir.md (the translate rule of the entry wrapper and its sentences near lines 327, 337, 436); lir.md (`Program`'s text form, the verifier rule); stdlib.md 「`Std.Async`」 ("the entry function passes `main` or the input function to `root`; only the entry function calls `root`" becomes: `main`'s wrapper is the start function and the entry; `root` is called only by the entry of a REPL input). vm.md is not edited (its line 343 stays true [C]).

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
| `eml_sched/src/config.rs` | JT-3 | `Finished` gains `claims`, `join_waits`, `reorders` (and `Finished::not_run`); `config` is not frozen |
| `eml_sched/src/{core, run}.rs` | JT-4 | A-1's two items only |
| `eml_extern/src/lib.rs`, `eml_lir/src/{verify, check}.rs` | JT-6 | D-15 |
| `eml_core_ir`, `eml_lir` (text, verifier), `eml_vm` (K1-b) | JT-2 | the root split |
| `eml_cli/src/{main, lib}.rs`, `build.rs` | JT-3, JT-16, JT-18 | `masked_run` deleted; `compile_native` deleted; the usage errors; the calling thread |

A file entering or leaving this map is an escalation (9.6), except a split of a `rows/task/` file.

### 5.5 The public surface and its classes

- `eml_nrt::run::run` stays the one `pub unsafe fn` of the run; `NativeWorkers`, `NativeExec`, `Retired`, `TaskCx`, `Aside`, `Current` are `pub(crate)`. Nothing becomes `pub` for a test: `exec::` and the row scripts are unit tests in `src/` (`--lib`), and the stand-in tests in `eml_nrt/tests` use only `run::run`, `Image` / `Program` and the exported entries.
- `NativeMachine::with_driver` is `pub unsafe fn` with `# Safety` (lir.md R-3). It names `IoDriver`: `eml_native` names `eml_rt` only in `mem.rs` (`only_mem_names_eml_rt`), so `eml_nrt` re-exports `IoDriver` as a type of its public signature and the `nix/crate-graph.sh` table follows **[JT-1: or `mem.rs` re-exports it; the smaller diff wins]**.
- `WorkerCore::set_stack`, `Signs::stack`: safe; "they store and read two integers; no `unsafe` operation in or under `eml_sched` relies on them" [A-1]. The "not set" form (an `Option`, or `current`'s form) is the Steward's choice in JT-4 and freezes at CP-0.
- `Options` loses `masked`. `eml_nrt` re-exports `Seat` only if `eml_native` must name it (a type of its public signature; the `nix/crate-graph.sh` table follows) [A].

### 5.6 Frozen item of `eml_sched` -> consumer (unit) -> test (S-16)

JT-1 writes the full table from `sc/cp-a.md` and `sc/cp-b.md`. Rules [A-6, verbatim]: "An item whose consumer is this stage has a production caller in `eml_nrt` by `Close jit-tasks`. `Scripts::lending`, `Workers::session` and the merged seat are `jit-repl`'s [the merged seat itself is this stage's for injected-driver runs, B-1]. `Start.driver` is this stage's (the restated tests on an injected driver at one worker pass it through the native helper). An item with no production caller at `Close jit-repl` is deleted at that Close." Known rows:

| Item | Unit | Test |
|---|---|---|
| `sequence::run`, `Start`, `Outcome`, `Retiree`, `Counts`, `Workers`, `Exec`, `Env`, `Halt`, `Place`, `Item`, `Stopped`, `Cause` | JT-3 | `run::`, `end::` |
| `Start.driver` | JT-3 | `run::an_injected_driver_runs_one_merged_worker`; the restatements at JT-13 |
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
- Restated tests keep the VM test's name, under the module path 7.4 gives; any test whose run ends early (an error, a stop, an interrupt or an `exit`) at more than one worker, or through an entry's error at one worker, is under `fatal::` from its first commit (at N workers a stop cuts every running worker through `eml_fatal`).
- Every multi-worker test sets `Limits.workers` explicitly.
- Stop every Bash call moved to the background before finishing a unit. Ad-hoc `.em` runs under `timeout` and a memory cap, one at a time.
- A soundness question goes to a Fable advisor before the fix is settled (CLAUDE.md); 9.6 says who.

## 7. Implementation tasks

### 7.1 Task table

| ID | Commit title | Implementer | Review before the commit |
|---|---|---|---|
| JT-1 | `Start jit-tasks` | Opus | Steward |
| JT-2 | `Split the root entry at its wait` | Opus | **Fable** |
| JT-3a | `Prepare the native run for the scheduler` | Opus | Opus, then Steward |
| JT-3b | `Run native code on the scheduler's run sequence` | Opus | **Fable** |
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

The Fable-marked units are the 13 of the re-examination (JT-3b, JT-4, JT-6, JT-7, JT-8, JT-9, JT-11 to JT-17) and JT-2 [A]: 14. JT-3 is two commits by default (JT-3a mechanical, JT-3b the swap); they count as one of the 22 units and as two of 9.7's 25 commits. "A unit marked Fable is not committed on another review alone." [A]

### 7.2 Units

Every unit ends with: G; the standing checks; `git --no-pager diff --no-ext-diff --name-only HEAD~1 HEAD` listing only files the unit names; the unit's test names present in `cargo nextest list`. Listed names are the required minimum. "Left" = left to the implementer. Each row unit's Tests include "the UI files JT-1's matrix assigns to it turn on" and the count snapshots' new numbers, which the unit's commit message states.

#### JT-1: `Start jit-tasks`

- Work:
  1. `git switch -c plan/jit-tasks` at `<base>`; `mkdir -p .git/nc-keep/jt`.
  2. Replace `docs/plans/2026-11-17-jit-tasks.md` with this plan. Append D-23 to 00 §D: one sentence per row of 5.2, the user's decisions of section 11, and the Architect's rulings by reference to this plan's 5.3.
  3. Deliverables, each a table in `.git/nc-keep/jt/` and, where marked, in this plan by amendment. (h) and (i) are read-only and come before JT-2 starts:
     - (h) For JT-2 [A]: the `eml_vm/src` files of the K1-b change by name (into 7.4.6); the kind-2 list of 7.4.2 row 1; confirmation that the VM passes the start function's result to the entry by changing its run entry only (else back to the Architect).
     - (i) The table "each of the 101 task rows -> unit" (`AsyncParkDrain`, `AsyncClaimScope`, `AsyncCancelMembers` included), and any `cli::`, UI or restated `signal` / `io` test whose expected value differs natively because native code does not collect inside a task: such a test is listed VM-only with that reason [A].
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
- Completion: `git diff --name-status HEAD~1 HEAD`: `M` this plan, `M` `00-decisions.md`, `M` `02-ledger.md`, `M` the three plans of section 12, the two test files of item 4, and `docs/future/roadmap.md` only if item 6 changed it; `citations::` passes.

#### JT-2: `Split the root entry at its wait`

- Work: 5.3 H-11 as written: translate emits `root$main` (returns the `Task`) and `entry$main t` for an entry whose row has `Async`; `Program.root` in Core IR and LIR with text form and the verifier rule; the VM's run entry calls the start function and passes its result to the entry (K1-b: the files JT-1 (h) names, nothing wider). No row, no `std/` file and no `eml_extern` table changes. `entry$input$N` is untouched.
- Tests: `translate::an_async_main_is_split_at_its_wait`; `text::a_root_round_trips` (Core IR and LIR); `verify::a_root_takes_no_parameter_and_returns_one_obj`, `verify::an_entry_with_a_root_takes_one_obj`, `verify::an_entry_without_a_root_takes_none`; kind 2: 7.4.2 row 1. The extern-table, std-signature and held-argument tests do not change (a change there is a finding).
- Docs: core-ir.md, lir.md, stdlib.md 「`Std.Async`」 as H-11 lists; vm.md not edited.
- Gates: the full `cargo nextest run` (`eml_core_ir`, `eml_lir`).
- Review: Fable [A: "it fixes who owns a `Lin` word between two engine calls on both engines"]. Completion: every VM suite and UI test passes with outputs unchanged.

#### JT-3: `Run native code on the scheduler's run sequence` (two commits by default)

- JT-3a `Prepare the native run for the scheduler` (mechanical, green on the old run path; Opus, then Steward): `Finished.{claims, join_waits, reorders}` in `eml_sched/src/config.rs` with the six literals (`eml_vm/src/lib.rs` under K1-a; the VM reports zeros; vm.md's list of `Finished`'s fields is not edited [A]: runtime.md and native.md describe the three); `image::Start` renamed `Program` with the stub fields; `stack.rs` with `stack::the_caller_pair_brackets_the_stack_pointer`; `eml_test_support::execute_native` on a 16 MiB scoped thread. Gate: the full `cargo nextest run`; cross clippy on the three targets. If the implementer finds the split costs more than it saves, JT-3 is one commit, reviewed by Fable as one diff whatever its size.
- JT-3b, Work: 5.3 H-1 (the query, the seat), H-2 (whole), H-6 (whole); `Worker` holds the core; `Ctx::for_worker`; the constants region and data slots built once before `sequence::run` and attached by every factory; `Engine::end(ctxs, census)`; `policy(place)` = `Standard::of(sched, k)` with N for `Place::Main`; `stack(place)` = `Options.stack`; `Finished`'s three fields filled from `Outcome.counts`; `Options.masked`, `masked_run`, the thread spawn, the gate channel and `WORKER` deleted; the safepoint's `take_notice(core.index())`; `NativeMachine::with_driver` with its seat choice; the three stubs emitted by the code generator. Item kinds `Entry` and `Job` are implemented and tested with Rust stand-ins (the prototype's eight tests are the starting point).
- Tests: 5.3's JT-3 tests for H-1, H-2 (the RA-16 mutation tests among them), H-6; `hooks::the_frame_chain_reaches_eml_enter`; `run::a_seed_reaches_the_policy`; the TSan probe; `eml_nrt/tests/run.rs`: the 14 tests run merged on a sized thread; the two stack tests as 7.4.1.
- Docs: native.md 「実行の始めと終わり」 (the run, the seat, the settle table, the flush rule, `Finished`'s three fields), 「`eml_enter`」 (the pointer rule), 「安全点」 (NOTICE), 「VMとの違い」 (the new item: the VM collects at a safepoint inside a running task and native code does not; its three consequences as section 11 lists them); architecture.md 「CLI と lib API」 (the caller's stack); runtime.md 「workerのループ」 (A-2's paragraph); lir.md R-3, R-5, R-12; testing.md (the Miri line, the probe's result); architecture.md 「`eml_nrt`の内部」; CLAUDE.md's `eml_nrt` row and Miri command list.
- Gates beyond G: the full `cargo nextest run`; Miri `exec::` both models; ASan `eml_nrt`, `eml_native`; cross clippy on all three targets; `bench/native.sh` and `nrt_bench` before and after, in the commit message [A]; the native gate.
- Review: Fable (H-2's rule point by point; S-2 to S-6 of 7.5; `stack.rs` of JT-3a, per-OS `unsafe` FFI whose first consumer is this commit). Completion: S-5, S-11, S-14 hold; every existing native test passes unchanged except 7.4's list.

#### JT-4: `Give the safepoint its limit classes`

- Work: 5.3 H-8 without the lowering; `limits.rs`; `WorkerCore::set_stack`, `Signs::stack` (the only change to a frozen type of `eml_sched` in the stage); each worker writes its bounds; edge `eml_nrt -> eml_steps`; `eml_nrt_landed` / `eml_nrt_failed` set the class.
- Tests: `limits::` (5.3 H-8, stand-in); `hooks::the_stack_bounds_are_read_from_another_thread`; `eml_sched`'s `placement::the_hooks_decide_nothing` gains `stack`.
- Docs: native.md 「安全点」「タスクの上限」; runtime.md 「フック」 (the stack bounds); `nix/crate-graph.sh`.
- Gates: the full `cargo nextest run` (an `eml_sched` change); ASan; the native gate.
- Review: Fable. Completion: S-10's second test; `placement::the_stack_limit_is_set_once` passes with `limits.rs` as its file.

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

- Work: `task_rows!`; the rows of start, finish, park, ready, take and the root (`AsyncStartRaw`, `AsyncStartInRaw`, `AsyncRootStart`, `AsyncRootResult`, `AsyncPark`, `AsyncReady`, `AsyncFinishOk`, `AsyncFinishIo`, `AsyncFinishPanic`, `AsyncTaskCell`, `AsyncTakeResult`, `AsyncDetach`; the exact set is JT-1's matrix's "smallest set that turns a UI file on"); compiled code reaches the `start` and `resume` stubs; `Item::Root(Result)` natively (the entry called with the kept handle; the native `root_result` does not wait); lowering of task rows (`lower/tasks.rs`: a called row with its Repr; held arguments); `root_start` calls `set_root`; `start` asks `next_owner(false)`.
- Tests: `tasks::` stand-ins for each row; `limits::a_raise_at_a_clause_entry_nests`; the first Miri row-script line; `unsupported.rs`'s three tests deleted (7.4.1); the UI files of the matrix.
- Docs: native.md 「タスク」 (born), 「断る形」 (the two false sentences go), 「`Image`」 (`Program`'s stubs); runtime.md 「操作の予算」 only if a mark's list changes.
- Gates: Miri both models; ASan.
- Review: Fable (7.5's row checklist; `enter`'s duties).

#### JT-8: `Run par natively`

- Work: 5.3 H-3 whole; `lower/par.rs`; `Done::Join` items end with `set_end`; the `par` form leaves `unsupported`.
- `SAFETY` at the `fork` call and at the job item's `set_end` cites object-model.md 「evidence の3つの物体」 (5.3 H-3).
- Tests: 5.3 H-3's; `unsupported::par_is_rejected` deleted; `cli.rs`'s two E0004 tests and `api.rs`'s `compile_native_reports_each_rejected_form_once` re-pointed to a blocking C program (7.4.2 row 9); restated `par` (one worker).
- Docs: native.md 「`par`」 (born, with the Architect's two sentences), 「エントリ」「記述子の表」 (the three `par` entries); testing.md (`shared_objects`, `reuses` schedule-dependent natively at N > 1).
- Gates: the CLIF pin; ASan; TSan on the stand-ins.
- Review: Fable.

#### CP-0 (after JT-8)

Full G of 9.2; the Critic on JT-2 to JT-8 (the unsafe core: the root handle, the pointer rule, `enter`'s duties, the settle table, the `par` record); the Architect's direction check, the 5.6 table, the freeze of A-1's form. The implementers' reports list every place they wanted something `eml_sched` does not give; this is the last cheap point for such an escalation.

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
- Review: Fable (`fork_cell`'s `g` and its `SAFETY` citation, 5.3 H-3; `transfer_back` / `retire_worker` under the task's ID).

#### JT-15: `Run pinned tasks and the GUI natively`

- Work: `AsyncStartMainRaw`, `AsyncStartOffMainRaw`, `next_owner(true)`; `gate.rs`; the 5 `Gui` rows; SC-4's error at the first pinned start on a small calling thread; the harness honours the gui marks natively; every native UI run and the restated `pinned` / `gui` files reach the run through the 16 MiB helper (H-1).
- Tests: `stack::a_small_calling_thread_refuses_a_pinned_start`; restated `pinned`, `seat` (what the classification keeps), `gui` (from `eml_rows/tests/gui.rs`); the `gui_off` run; ASan.
- Docs: native.md 「メインのworker」 (born), 「VMとの違い」 item 1 (a pinned task's depth); stdlib.md 「`Std.Par`」 (the largest range a pinned task can pass, from JT-20's bytes per spine level; "inside a task, `par` keeps the task's worker until the join; use `compute` to keep serving") and 「`compute`」 (a pinned caller's job is never run by the separate main worker, with its price).
- Review: Fable.

#### CP-A (after JT-15)

Every task row and `par` run natively at one worker; `rows::the_rows_are_partitioned` has its final counts. Full G; the Critic (the rows against C1 to C4 and JG-6, JG-7); the Architect. The Steward re-reads JT-16 to JT-22 against what was built (9.4).

#### JT-16: `Run blocking C calls natively`

- Work: 5.3 H-5 whole; `Unsupported`, `Form`, `unsupported` deleted; `Session::compile_native` deleted and its callers use `compile`; the UI harness (`for_each_native_file`, `NativeTally`) and `bench/native.sh` stop reading `unsupported`; the 7 `native: skip` marks re-read (each names item 1 or is removed).
- Tests: H-5's; restated `ffi`, `ffi_abandon`; 7.4.1's deletions, `placement::unsupported_reads_lowering` among them; the two count snapshots in their final form.
- Docs: native.md 「Cの関数の呼び出し」, 「エントリ」 (`eml_x_c_submit` / `eml_x_c_take`), 「断る形」 deleted; architecture.md (the edge `eml_nrt -> eml_cabi`); CLAUDE.md (the `eml_native` row, the Commands sentence on E0004, the Testing bullet on the native UI tests).
- Gates: ASan with the abandoned-call test; the checked byte compare.
- Review: Fable (T16's two rules; the pin conditions; the Windows item carried from SC-17).

#### JT-17: `Test native code at N workers`

- Work: the native helpers and the UI harness pass worker counts; no production code is expected. "If the wave needs a change in `eml_sched`, that is an escalation, not a fix in the unit." [A]
- Tests: the multi-worker restatements (`workers`, and those of `api`, `tasks`, `chan`, `par`, `ffi`, `io`, `signal`, `pinned` the classification marks N > 1); `workers::`, `workers::fatal::` stand-ins; assertions on schedule-free facts only for compiled programs (7.5 T-3).
- Also here (moved from JT-19 so CP-B's full G has it): the stress test `stress::par_at_eight_workers_checked` (`#[ignore]`) with its CI line and its entry in testing.md 「CI」; the harness's first native runs of `par/` at 2 and 8 workers, checked, with census, as the stress test's body.
- Docs: native.md 「止める手順」 (born: how a stop ends N native workers); testing.md 「CI」.
- Gates: TSan in full on the native task tests; T-7's stress counts; the stress line.
- Review: Fable.

#### CP-B (after JT-17)

Full G; the Critic, adversarial on concurrency and the end of a run at N workers; the Architect.

#### JT-18: `Accept workers and the GUI with --native`

- Work: `workers_for` and `gui_for` lose their native arms; `gui_park` for both engines; Q-2 as 5.3 H-1 (a) to (c): native only; the started thread only where (b) allows; the first thread blocks SIGINT and SIGTERM for the join and the started thread is masked; `spawns.rs` gains both sites (K1-a); macOS links with `-stack_size`; the manual check of testing.md 「GUIの手での確認」 on Windows with the native backend, a failure stopping for the user.
- Tests: `cli::native_runs_at_four_workers`, `cli::native_takes_eml_workers`, `cli::native_opens_the_stub_gui`, `cli::native_takes_eml_gui`, `cli::native_prints_stats`; `native_refuses_workers_other_than_one_and_gui` deleted; `cli::native_runs_a_deep_pinned_task` (a pinned task recursing past 8 MiB passes under `eml run --native --gui stub`, so it takes the started thread in any build; not run on macOS, where the first thread keeps the run) **[JT-1: whether such a UI file exists]**.
- Docs: native.md 「VMとの違い」 item 2; CLAUDE.md's Commands; README if it states the usage errors.
- Review: Opus, Steward. A change to `eml_nrt` or `eml_native` `src/` made in JT-18 to JT-21 to fix a failure gets a Fable review.

#### JT-19: `Run the UI tests natively at N workers and under seeds`

- Work: the harness runs `par/` and `async/` natively at 2 and 8 workers, `async/` under both seeds, checked and fast, with census; parity on the schedule-free fields; `ui::limit_depth_native` (the `-- max-depth:` files natively on an 8 MiB stack, compared with the VM's fast run). (The stress test is JT-17's.)
- Tests: the new directory tests (1 s per file, 5 s in all; split into their own directory tests if the budget needs it); `ui::a_seed_reorders_two_ready_tasks`.
- Docs: testing.md 「ネイティブで流す」「seed で流す」「CI」.
- Review: Opus, Steward.

#### JT-20: `Measure native tasks`

- Work, the bench rows over `bench/pfib.em` (it takes the cutoff as a second argument; `pfib 2 20` stays its pinned default):
  - native `pfib 30`, cutoff 2, N = 1: the lock share of a fork (over 15 % keeps the CAS claim's roadmap condition met), and the share of std `par`'s two `try_panic` and two `Result` boxes (an input of `par-direct`, 00 §D D-12);
  - `pfib` at N = 1, 2, 4, 8;
  - native `pfib 30`, cutoff 20: speed-up T(N = 1) / T(N = 4), median of 5 runs each, with the fork share at N = 1 beside it (help-on-join's condition is read on this row);
  - bytes per spine level (stdlib.md states the largest range a pinned task can pass). A result below 2^32 elements makes the three-level split of D-SP-2 a roadmap item; no code is written for it here.
  - `bench/atomic.em` (a tail loop of `Atomic.add` on one `Counter`, sized as the other `bench/` programs) with its pin in `crates/eml_vm/tests/bench.rs` (K1-e) and its rows.
  - One `bench/net` reading with the driver's every-build check of a pending key, compared with the last reading before it. The rows are read knowing that every collect of a worker takes the registry lock two or three times (the fix, if the native gate shows it, is a cached deadline once `cells.rs` is open again, `vm-retire`).
- Roadmap handling: the `jit-tasks` item is deleted at the Close; the `rt-concurrent-proofs` condition is re-read; for the CAS claim and help-on-join, a condition found met schedules no stage: the item gets the number and its 見直す条件 becomes "Decided by the design of `par-direct` (「段の列」)"; a condition not met stays; the numbers are cited in benchmarks.md either way.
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
- K-3: `git --no-pager diff --no-ext-diff --stat <base> -- crates/eml_sched/src` lists nothing before JT-3, `config.rs` from JT-3, and `config.rs`, `core.rs`, `run.rs` from JT-4.
- K-4: on the staged diff, no added Japanese line has a space between Japanese and Latin text or inline code (`.git/nc-keep/sc/ja-space.sh`).
- K-5: the mutation list: the implementer's report names the mutants tried per new rule and the test that kills each; a hang-only kill is marked.

#### 7.3.3 Sanitizer, Miri and other lines

| Line | Added | Command (local; both Miri settings) |
|---|---|---|
| Miri, `eml_nrt` `exec::` | JT-3 | `cargo miri test -p eml_nrt --lib -- exec::` (joins today's `--lib` line) |
| Miri, `eml_nrt` row scripts | JT-7, widened by each row unit | `... -p eml_nrt --lib -- scripts::`; 120 s `user` per setting, split before 100 s |
| ASan, native task tests | JT-10 | CLAUDE.md's ASan command, `-p eml_native -- --skip fatal::` (existing) and `-p eml_nrt -- --skip fatal::` |
| TSan, native task tests | JT-10 (JT-8 by hand on the stand-ins) | CLAUDE.md's TSan command with `-p eml_nrt --test integration` and the `eml_native` task modules **[JT-1: the module filter, after JT-3's probe]** |
| stress | JT-17 | `cargo nextest run -p eml_cli --release --run-ignored only -E 'test(stress::par_at_eight_workers_checked)'` **[JT-1: the crate that holds it]** |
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
| `eml_cli/tests/api.rs` | `compile_native_reports_each_rejected_form_once` (its program is `par` only [C]; re-pointed at JT-8, 7.4.2 row 9), `compile_native_keeps_an_accepted_program` | JT-16 | `compile_native` deleted |
| `eml_nrt/tests/run.rs` | `the_worker_stack_is_reserved`: kept, on worker 0 of a separate run **[JT-1]**; `the_stack_limit_is_three_mebibytes_above_the_base`: kept for a started worker, and a second test states the calling thread's margins | JT-3 | the run's shape |
| `eml_native/tests/placement.rs` | `unsupported_reads_lowering` (added at JT-6) | JT-16 | `Unsupported` deleted |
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
| 9 | the programs and messages of `compile_native_reports_each_rejected_form_once`, `native_rejects_with_e0004_and_exit_1`, `load_only_with_native_still_rejects_with_e0004`: `par` becomes a blocking C call with its `link` item **[JT-1: that E0004 comes before the library is opened, with `--load-only` too]** | `eml_cli/tests/{api, cli}.rs` | JT-8 |
| 9b | `placement::the_stack_limit_is_set_once`: the file that holds the one `set_stack_limit(` call (`run.rs`, then `limits.rs`); no second test for the fact | `eml_native/tests/placement.rs` | JT-3, JT-4 |
| 10 | the two native UI count snapshots, in steps | `eml_cli/tests/snapshots/` | JT-6 to JT-16 |
| 11 | the UI harness and `bench/native.sh` | `eml_cli/tests/ui.rs`, `bench/` | JT-16 |
| 12 | `RunStats` parity: `shared_objects`, `reuses` schedule-dependent for native `par` at N > 1 | harness | JT-8, JT-19 |
| 13 | harness outputs of the native worker and seed runs | `eml_cli/tests/ui.rs` | JT-19 |
| 14 | `surface.rs` `SAFE` entries | | JT-3 and each unit |
| 15 | `bench/atomic.em` pin (K1-e) | `eml_vm/tests/bench.rs` | JT-20 |
| 16 | none expected: a test whose expected value differs natively because native code does not collect inside a task is not restated with another value; it is listed VM-only with that reason (JT-1 (i)) [A] | | |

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

K2's stop rule (00 §D D-21 (b)): a restated test that needs another expected value natively stops the unit; the two copies never carry different values. The test is then VM-only with its reason, by a plan amendment.

#### 7.4.5 New tests, real time, `#[ignore]`

- New: the names in 5.3 and 7.2.
- Real-time tests: only restatements of VM tests that are real-time in the original, listed by JT-1; none new.
- `#[ignore]`: `stress::par_at_eight_workers_checked` (JT-17; listed in testing.md 「CI」, N-5 (a)).
- A test this stage adds and deletes: `placement::unsupported_reads_lowering` (JT-6 to JT-16).
- A test this stage adds may change its expected value later only where a later unit's Work lands the mechanism the value pins; the commit message lists it.

#### 7.4.6 The K1 table (S-15; JT-1 completes the rows marked)

| File under `crates/eml_vm` | Clause | Unit |
|---|---|---|
| the run-entry file(s) of the root split **[JT-1 (h): names]** | K1-b | JT-2 |
| tests whose dumps print the entry of an `Async` main **[JT-1 (f): names]** | K1-a (expected value) | JT-2 |
| `src/lib.rs` (the `Finished` literal: three zero fields) | K1-a | JT-3 |
| `tests/spawns.rs` (the site list) | K1-a (expected value) | JT-3, JT-18 |
| tests that pin one of the verifier's four window messages (`tests/structs.rs`, `tests/miri/blocking.lir` if they do) **[JT-1 (f)]** | K1-a (expected value) | JT-6 |
| `tests/bench.rs` (`bench/atomic.em`'s pin) | K1-e | JT-20 |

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
| P-8 | a published value reaches no evidence that needs a positive rc: `g` of `fork`, `g` of `fork_cell`, the end of a `Done::Join` item | object-model.md 「evidence の3つの物体」 (the verifier's rule), cited in the three `SAFETY` comments; Fable at JT-8 and JT-14 |
| P-13 | the root's `Task` between the two root items | H-11: one reference, held by worker 0's `Worker`, never crossing a thread; Fable at JT-2 and JT-3 |
| P-9 | the lend of blocking C | T16's two rules; ASan; the checked byte compare |
| P-10 | fast code and an address word | the verifier rule; `TypeRow.address`; Fable at JT-6 |
| P-11 | isolation across workers | checked-mode audits; the stress test. TSan and ASan do not see generated code (testing.md says so) |
| P-12 | the N-worker stop path through `eml_fatal` | plain runs; TSan only if JT-3's probe passes |

Test health rules: T-1 every wait on another thread is on a latch opened on every exit path. T-2 forced interleavings use stand-in thunks with latches, or the `Signs::phase == Join` spin; no test policy. T-3 refused in review: asserting which worker ran a job; `claims > 0` on a compiled program; a default worker count; a real-clock timer near scheduling noise. T-4 a test over 1 s at `-j 1` is split. T-7 stress before commit: new stand-in multi-threaded tests 2,000 times; compiled multi-worker restatements 100 times per wave, queued as one process.

## 8. Docs: file by file

| File | Sections | Units |
|---|---|---|
| docs/spec/native.md | 「エントリ」 with 「記述子の表」 (the table `task_rows!` adds, the three `par` entries, `eml_x_c_submit` / `take`), 「止める手順」 (new, JT-17), 「実行の始めと終わり」「`eml_enter`」「安全点」「タスクの上限」「`Image`」「タスク」(new)「`par`」(new)「メインのworker」(new)「Cの関数の呼び出し」「行の下ろし方」「関数の値」「VMとの違い」(five items)「断る形」(deleted) | JT-3 to JT-18 as 7.2 |
| docs/spec/runtime.md | 「workerのループ」(A-2), 「フック」(the stack bounds), 「`Std.Atomic`の数の表」, 「操作の予算」 | JT-3, JT-4, JT-6, JT-9 |
| docs/spec/lir.md | the `root` text form and rule; 「実行の前提」; 「エンジンの約束」 R-3, R-5, R-12 and the audit; 「yieldの確認までの間」 | JT-2, JT-3, JT-6, JT-21 |
| docs/spec/core-ir.md | 「変換の規則」 (the entry wrapper) | JT-2 |
| docs/spec/stdlib.md | 「`Std.Async`」 (the entry wrapper), 「`Std.Atomic`」, 「操作の予算」, 「`Std.Par`」, 「`compute`」 | JT-2, JT-6, JT-9, JT-15 |
| docs/implementation/testing.md | the Miri lines, the probe, the restated files, 「ネイティブで流す」「seed で流す」「CI」, the sanitizer reach | JT-3, JT-8, JT-10, JT-19 |
| docs/implementation/architecture.md | 「`eml_nrt`の内部」, 「CLI と lib API」 (the caller's stack for the native `execute_on`), the edges | JT-3, JT-4, JT-16 |
| docs/implementation/benchmarks.md | 「ネイティブの数値」 | JT-20, JT-22 |
| docs/implementation/status.md, docs/future/{native, multicore, roadmap}.md | | JT-6, JT-20, JT-21, JT-22 |
| CLAUDE.md, `nix/crate-graph.sh`, `.github/workflows/ci.yml` | pointers, tables, lines | the unit that changes the fact |

vm.md is untouched (DIR-13, K1): not for the root split, not for `Finished`'s three fields, not for Q-2 (native only) [A]. `Start jit-tasks` waits for the docs-trim merge, which edits testing.md, architecture.md, roadmap.md and CLAUDE.md.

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

- Fresh Fable on the staged diff: the 14 Fable-marked units of 7.1.
- Opus on the staged diff, then the Steward: JT-3a, JT-5, JT-10, JT-18, JT-19, JT-21. The Steward alone: JT-1, JT-20.
- The Critic: CP-0, CP-A, CP-B, JT-22 (whole branch).
- The Architect: CP-0, CP-A, CP-B, JT-22; 9.6.
- Fable limit (user, Q-3 (a), with the Architect's detail; the Steward, the Critic and the Architect are all Fable):
  - (i) "A unit whose review column has no Fable mark may be committed on its Opus review with the Steward's ruling owed. It is committed locally and not pushed; the owed ruling is a listed item; at most two units are outstanding that way; the Steward's findings land as follow-up commits. A unit marked Fable does not start." The list is `.git/nc-keep/jt/owed.md`.
  - (ii) "Only the next unit in order runs. No unit runs ahead of an unfinished one, and no partial unit is left in the tree."
  - (iii) "No checkpoint (CP-0, CP-A, CP-B, Close) passes while a ruling is owed or while its Critic or Architect is out, and no unit after a checkpoint starts before it has passed."
  - Gate runs continue. Opus never reviews in place of Fable (CLAUDE.md's soundness rule). In practice the fallback covers JT-3a, JT-5, JT-10 and JT-18 to JT-21, each only when it is the next unit.

### 9.4 Mid-stage re-examination

At CP-0 the Steward re-reads JT-9 to JT-15 against JT-1's matrix and what JT-3 to JT-8 built; at CP-A, JT-16 to JT-22. An amendment that changes a decision of section 5 goes to the Architect, and to the user if it changes 7.4 or section 11.

### 9.5 Artefacts

Briefs, reviews, checkpoint records, gate outputs, JT-1's tables: `.git/nc-keep/jt/`. Planning records stay in `.git/nc-keep/jt-plan/`. The orchestrator runs `git stash list` and `git status` before starting the next agent and never starts two agents that build. One cargo, Miri, sanitizer or Verus process on the machine at a time; no `docs/` edit while a full run is going (tests read `docs/`). `git diff --no-ext-diff` always; `command ls`.

### 9.6 Escalate to the Architect (stop the unit; write the question to `.git/nc-keep/jt/`)

A JG-n or S-n cannot be met as written; a frozen item of `eml_sched` changes or a third item is wanted beside A-1's two; `cells.rs`, `park.rs` or a kernel of `eml_steps` needs a change; a restated test needs another expected value natively (K2's stop rule); the VM cannot pass the start function's result to the entry by changing its run entry only; the new window rule rejects LIR today's passes emit; the pointer rule cannot be kept or its Miri test cannot be written; a new trust row, crate edge beyond 7.2's, feature, `unsafe impl` or `surface.rs` `Reason`; a file enters or leaves 5.4; `eml_vm` needs a change no K1 clause covers, or vm.md must change; a need to change `eml_rt`; a ledger row would become "dropped"; the multi-worker wave needs a scheduler change; the settle table gains a row.

### 9.7 Stop for the user

A push to `main` and the merge; a kind 1 or kind 2 test change outside 7.4; a major soundness problem (a Fable advisor first); a disagreement between the Architect and the Steward; more than 25 unit commits (7.1's rows; fix and checkpoint follow-ups do not count); fewer than half of the `run/async/` files with `reorders > 0` at the Close; the manual GUI check on Windows with the native backend fails on the started thread (H-1 (b)).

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

### 10.1 Open items

Settled before Start (read-only; were items of revision 1):
- The root split's shape and the docs it makes false: 5.3 H-11 [A]; vm.md stays.
- The VM collects at a safepoint inside a running task (vm.md 「タスクとスケジュール」) and native code does not: a fifth item of 「VMとの違い」, written at JT-3, approved by the user with the plan (section 11) [A].
- Q-2's mechanism: native only; GUI threading defaults; signal masks (5.3 H-1) [A].
- Nothing becomes `pub` for a test; the Miri lines are `--lib` (5.5).
- No placement test for `fatal::` exists and none is added (S-6).
- `Session::compile` returns `Compiled<eml_lir::Trusted>` [C]; Y-13 stands.
- Start waits for the docs-trim merge.
- vm.md is not edited for `Finished`'s three fields [A].
- A-3's stop condition is discharged by object-model.md 「evidence の3つの物体」 [A].

What JT-1 must still confirm (each needs a build, or changes nothing outside this plan):
1. The per-test classification of 7.4.4, the final native file names, and the "101 rows -> unit" table.
2. The UI-file-to-row-group matrix; the row set of JT-7; the order of JT-9 to JT-15.
3. Whether `yield_now` is counted in `RunStats.parks` (H-9's second number; default: drop the number and say why).
4. The `eml_vm/src` files of the K1-b change, and that the VM's run entry alone changes (else the Architect).
5. Whether today's passes emit LIR the new window rule rejects (default: JT-6 stops for the Architect); the tests that pin a window message.
6. How a held argument's Repr reaches an entry (default: as any `obj`; a difference is written into JT-7's Work by amendment).
7. The macOS `-stack_size` value and where the flag is set; that the query reports it; the Windows first-thread default (for the docs only, since the started thread is used there).
8. The merged-seat wording for a too-small calling thread (default: SC-4's text).
9. The TSan module filter after JT-3's probe; the crate that holds the stress test (default `eml_cli`).
10. The fate of `the_worker_stack_is_reserved` (default: kept on worker 0 of a separate run); the VM's `Finished.stats` for `exit` under a task against the settle table's row 3, with the UI files that pin it.
11. `eml_native`'s dev-edges and their `nix/crate-graph.sh` rows; whether `eml_nrt` or `mem.rs` re-exports `IoDriver`.
12. The UI files that run pinned tasks and whether one recurses deeply; whether any test pins the VM's collect inside a task (JT-1 (i)).
13. That E0004 comes before a `link`ed library is opened, with `--load-only` too (7.4.2 row 9).

## 11. User decisions

Decided 2026-12-01:
- Q-1 (a): one stage of 22 units; checkpoints CP-0 after JT-8, CP-A after JT-15, CP-B after JT-17, then the Close.
- Q-2 (d): `eml run` starts one large-stack thread as the calling thread where the toolkit does not need the process's first thread, plus the macOS link flag (`-stack_size`) for the first thread there.
- Q-3 (a): when the Fable limit is reached mid-stage, Opus continues the units not marked Fable and all gate runs; Fable-marked units and Fable reviews wait.
- Standing: N-5 (a) (CI runs an `#[ignore]` test only on a line listed in testing.md); K1, K2; no push to `main` without asking.

### Decisions the user approves with the plan

1. **00 §D D-10 (b), restated (Y-15).** The root split keeps the `Task` handle as a value: `root$main ()` returns it, `entry$main t` takes it, the engine holds it between the two calls, and the rows `root_start` / `root_result` keep their signatures. Alternative not taken: `root_result ()` without the handle, which changes two row signatures, `std`, the held-argument list and two VM arms.
2. **Native code does not collect inside a running task; the VM does (Y-14, a fifth item of 「VMとの違い」).** Visible consequences [A]: (i) a worker inside one item takes no forwarded operation, completion or relayed signal until the item ends; with another worker asleep that worker collects; with one worker, or every worker inside an item, they wait; (ii) Ctrl-C with a signal waiter during one long computation at one worker: on the VM the first signal reaches its waiter at a safepoint; natively it waits, and a second signal of the same kind ends the process at once (buffered output is lost, as stdlib.md already says of that exit); (iii) I/O latency: a task whose stream is hosted by a worker inside a long item waits for that item. Alternative not taken: a collect at the native safepoint, which is a second place where the loop's steps run (DIR-4) and needs `collect` given to the engine.
3. **Q-2's refinements [A].** The large-stack thread is native only (the VM's `eml run` stays on the first thread). It is not used on macOS, not on Linux with the native Qt backend (the first thread keeps the run with its smaller stack; the docs say so), and on Windows with the native backend only after a manual GUI check, whose failure stops for the user. A pinned task's depth is a few MiB wherever the first thread keeps the run.
4. **Q-3's refinements [A].** While Fable is out: a non-Fable unit may be committed locally on its Opus review with the Steward's ruling owed, at most two outstanding, not pushed; only the next unit in order runs; no checkpoint passes while a ruling is owed or Fable is out.
5. **The test changes of 7.4**, kinds 1 and 2, and the K1 table 7.4.6 (the only VM files the stage touches).
6. **JT-2 is Fable-reviewed** (14 Fable-marked units) and **JT-3 is two commits by default**; the stage stays 22 units, and the user stop is at more than 25 unit commits.
7. **The seed budget natively (H-9):** native seed runs cover the ready-queue order and the checkpoints a program writes itself; the VM's preemption inside an entry has no native counterpart.

## 12. Changes to other plans (committed by JT-1)

| File | Change |
|---|---|
| `2026-11-17-jit-repl.md` | "`jit-tasks`:" received item: the merged seat exists natively for injected-driver runs; `eml_nrt::run` honours `config.seat`; the session opens it with `Workers::session`. Add: the transcript `async/counter.repl` natively is this stage's (Y-12). Add: `Scripts::lending`, `Workers::session` with no production caller at `Close jit-repl` are deleted there [A-6] |
| `2026-11-17-vm-retire.md` | VR-2's file list follows 7.4.4's native names; the helper module `vm_names.rs` is renamed or folded at VR-2 |
| `2026-11-22-native-prof.md` | `Signs::stack` exists from JT-4 with its "not set" form; the sampler is its first production reader |
| `2026-11-17-sched-proofs.md` | none |
| 00 §D | D-23 (JT-1) |
| direction.md | already carries DIR-9's exception, RA-16's rule, RA-17 [A]; the Architect's file, not edited by a unit |
