# Stage jit-tasks: native code runs every program, fast and checked, at N workers

- Created: 2026-11-17 (design-level plan); refreshed into this executable plan 2026-12-01 after the re-examination (`.git/nc-keep/jt-plan/JT-reexam.md`, revision 2), the Architect's rulings (`JT-architect.md`), the Critic's round (`JT-critic.md`) and the user's decisions (`JT-decisions.md`).
- Base: the tip of main after the docs-trim merge (`docs/trim`); `Start jit-tasks` waits for that merge, and JT-1 records the hash as `<base>`. Line numbers are hints read at 07743df6; code is addressed by item names, docs by section names. `<base>` = f1f843d2. For bench comparisons B is JT-1b's commit (section 11, Benchmarks).
- Status: executable plan, revision 2. Approving it is the agreement for section 5.2 (the changes to 01 and 00, recorded as 00 §D D-23 by JT-1), for the test changes of 7.4, for the user decisions of section 11 and for the list "Decisions the user approves with the plan" in section 11.
- Design documents: `docs/plans/2026-11-17-runtime/00-decisions.md` (00, wins), `01-design.md` (01) §11 as changed by 5.2, `02-ledger.md`. docs/spec/runtime.md is the scheduler's specification and wins over 01 wherever both speak. This file stands alone where it differs from 01.
- Roles (the user, 2026-12-01): the Architect keeps the long-term direction consistent (DIR-n, RA-n of `.git/nc-keep/direction.md`, carried here as JG-n) and supervises the Steward; the Steward owns this plan and drives its execution through Opus and Sonnet agents, which it supervises; the Critic is a fresh adversarial examiner; the orchestrator relays between the Steward, the Architect, the Critic and the user, launches the Architect and the Critic, and keeps the program log. Only the user decides a change to a user decision, a merge and a push to `main`.
- Language: this plan is English. `docs/`, code comments and CLAUDE.md prose are Japanese. On the second machine PLaMo is not available and the user decided (2026-12-01) that Japanese is written with the `natural-japanese:natural-japanese` skill and without PLaMo (CLAUDE.md's fallback): the skill is invoked before writing and its rules are applied to every Japanese sentence; an agent without the `Skill` tool reads the skill's `SKILL.md` and runs its `scripts/lint.py` (through `.git/nc-keep/jt/ja-lint.sh`; an aid, never a gate) on what it wrote; a unit that is mostly Japanese prose (JT-1b, JT-21) also gets a pass by an agent that has the `Skill` tool before its review. CLAUDE.md's other rules hold and win over the skill's examples: the plain style, the documents' vocabulary, no space between Japanese and Latin characters or inline code. Text marked `EN:` is the source of the Japanese paragraph, which says what the draft says and no more. A unit's report states that it used the skill, with the lint's result, in place of the PLaMo calls.
- Tags: [V] read in the tree at 07743df6, [C] the Critic's check, [A] the Architect's ruling, [I] inferred, **[JT-1]** a fact JT-1 must confirm before the unit that uses it (collected in 10.1).
- Units are JT-1 to JT-22, and JT-1b (the bench port, added at Start on the second machine). They replace the design-level plan's JT-1 to JT-16; the old numbers appear only in 5.2 and section 12.

## Revision 2

Inputs: `jt-plan/JT-plan-critic.md` (B-1, B-2, S-1 to S-13, N-1 to N-8) and the Architect's rulings "Before Start" at the end of `jt-plan/JT-architect.md`. Revision 1 is kept as `jt-plan/jit-tasks-plan.r1.md`.

| Finding | Verdict | Where |
|---|---|---|
| B-1 `Finished` is in `eml_sched/src/config.rs` | accepted | section 2, 5.4, K-3, JT-3a, JT-4's wording |
| B-2 the root split was not designed | accepted; the Architect's design verbatim | 5.3 H-11, Y-15, JT-2 (Fable), 7.4.6, section 11 item 1 |
| S-1 the fallback could not run | accepted, in the Architect's form | 9.3 |
| S-2 three criteria could not pass | accepted | S-1's grep and `differs` 0; S-6 is the ASan lines (no new placement test); S-15 cites the K1 table 7.4.6 |
| S-3 test changes misclassified | accepted | 7.4.2 rows 9 and 9b; 7.4.1 and 7.4.5 (`unsupported_reads_lowering`); K2's stop rule in 7.4.4 and 9.6; `the_stack_limit_is_set_once` is the one test of that fact |
| S-4 tests before their mechanism | accepted | the pinned-start test at JT-15; the RA-16 tests at JT-3 only; `with_driver` tested at JT-3; the doors' fields arrive at JT-3 |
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

## This machine

The stage runs on a second machine (Linux, WSL2, x86_64, 24 cores) from JT-1 on. Where this section and a later one differ, this one wins.

- Commands. There is no direnv: every cargo command runs as `bash .git/nc-keep/jt/dev.sh <command>` (the default devShell), `bash .git/nc-keep/jt/dev-miri.sh <command>` (`.#miri`: Miri and the sanitizers) or `bash .git/nc-keep/jt/dev-cross.sh <command>` (`.#cross`). `awk` and valgrind exist only inside the shells. `.git/nc-keep/jt/gates.md` holds every gate line as the exact string that runs here.
- The commands this plan calls "CLAUDE.md's" (the ASan and TSan commands, the feature-combination clippy lines, the cross-target clippy lines) are in docs/implementation/testing.md 「よく使うコマンド」 and 「feature の組み合わせの確認」.
- No gate is waived because this machine cannot run it [A]. macOS code is built and run only by CI here, and Windows code is run only by CI: the gate record of a unit names which party (this machine, or which CI job) ran which line. The first machine's rule "the `eml_sched` TSan step runs with `--test-threads=1`" does not apply.
- A test that exists at `<base>` and exceeds the 1 s rule here is recorded with its time and goes to the Steward and the user; it is not re-run to pass, and `#[ignore]` on it is a kind 1 change. A test this stage adds meets the rule here and in CI [A].
- Records. `.git/nc-keep/` is unversioned. `sc/` holds only `cp-a.md`, `cp-b.md` and `ja-space.sh` (a heuristic: a hit on a Japanese line is fixed; a hit judged false is dismissed in the gate record by file and line, and the script is not weakened [A]). The other records of sched-core stayed on the first machine; a question that would need one is a new question to the Architect, ruled from the tree, and nobody cites a missing ruling from memory [A]. The branch `handoff/jit-tasks` is the copy of `.git/nc-keep/` outside this machine: it is never merged, kept until the Close, and refreshed at JT-1 and at each checkpoint.

## 1. Goal and success criteria

- Goal: native code runs the task layer on `eml_sched`'s scheduler: task rows, `par` and `compute`, blocking C, limits at the safepoint, the main worker and its `Park`, workers 1..N-1, signals and the fatal path. Every program is accepted natively, fast and checked, at any worker count; native seed runs cover `async/`. The VM changes only under K1.
- Success criteria (commands from the repository root):
  - S-1: no form is refused: `grep -rn 'struct Unsupported\|eml_native::unsupported\|eml_native::Form\|compile_native' crates bench --include='*.rs' --include='*.sh'` prints nothing and `crates/eml_native/src/unsupported.rs` does not exist; the two native UI count snapshots have no `rejected` and no `unlowered` line; `bench/native.sh` has numbers for every row, no `rejected`, and `differs` 0.
  - S-2 (G-10): `grep -rn 'strand\|Stacks\|CreateFiber\|thread_local!' crates/eml_nrt/src crates/eml_native/src` prints nothing; `placement::eml_enter_has_one_caller` passes; `Exec::enter` has one caller (`eml_sched`'s `placement::enter_has_one_caller`).
  - S-3 (G-13): the CLIF pin `par::the_sequence_has_no_unwind_point` passes.
  - S-4 (G-14 as restated by Y-14): docs/spec/native.md 「VMとの違い」 has exactly five items (01's two, today's items 3 and 4, and the collect inside a task); every `-- native: skip` mark names item 1; outputs are compared on every file but the `-- workers: skip` ones.
  - S-5 (G-15..G-17, DIR-4): `placement::the_run_path_starts_no_thread` of `eml_nrt` passes (it scans `crates/eml_nrt/src` as `trust.rs` does, skips `#[cfg(test)]` modules, and finds no `thread::Builder`, `thread::scope`, `thread::spawn` or `clear_end`; added at JT-3b) [A 10.5]; `placement::the_stack_limit_is_set_once` (the existing test, its expected file now `limits.rs`) passes; the safepoint's hot path pin is unchanged.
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

- In: `eml_nrt` (`NativeExec`, the factory, `Worker` with the core, `limits.rs`, `stack.rs`, `rows/task/`, `rows/blocking.rs`, the settle rule, the end checks over N heaps); `eml_native` (the task and job doors, lowering of limits, task rows, `par`, blocking C, `Std.Atomic`; `Unsupported` deleted; the native `with_driver`); `eml_sched` (`config.rs`: `Finished`'s three fields, JT-3; two additive items on frozen types, A-1, JT-4); `eml_extern` (`TypeRow.address`); `eml_lir` (`Program.root`, the window rule); `eml_core_ir` (the root split); `eml_cli` (the usage errors lifted, `gui_park` for both engines, the calling thread of Q-2, `compile_native` deleted); `eml_vm` under K1-a, K1-b, K1-e only; the restated tests; docs; CI lines; bench rows.
- Out: the native REPL, a session's `Ctx`, `Workers::session`, `Scripts::lending`, recovery (`jit-repl`); deleting the VM and the parity harness (`vm-retire`); the CAS claim and help-on-join (roadmap items read at JT-20); any change to `cells.rs`, `park.rs`, the kernels of `eml_steps`, or a frozen item of `eml_sched` other than A-1's two additions.

## 3. Background (code at the base)

- `eml_sched` is complete and frozen: `sequence::run` over `Workers` / `Exec`, `Item`, `Halt`, `Outcome`, `Retiree`, `Counts`, `WorkerCore`'s methods, `fork` / `fork_cell` / `take_own` / `wait_join` / `join`, `pool::{submit, take}`, `Policy` with `Standard`, `Signs`, `counters`, `eml_steps::limit::hit` [V: `.git/nc-keep/sc/cp-a.md`, `cp-b.md` "Freeze"]. `own_driver` and `here` are `unsafe fn`.
- `eml_nrt::run::run` today spawns one 1 GiB thread, makes one `Ctx::new`, enters once, and settles alone [V: `eml_nrt/src/run.rs:54-135`]; the safepoint reads worker 0's word [V: `services.rs:34`]; `Options.masked` has one user [V: `eml_cli/src/lib.rs:345`].
- `eml_native::unsupported` refuses `Call::Par`, every `is_async` row and `CSubmit` / `CTake` [V: `eml_native/src/unsupported.rs`]; 183 UI files are refused (148 + 35) [V: the two `.snap` files].
- The task name group has 101 rows: `Async` 38, `Chan` 6, `Atomic` 4, `Net` 19, `Stream` 15, `Exec` 11, `Tls` 3, `Gui` 5 [V: `eml_rows/src/rows.rs`]. Counts today: `(inline, called, par, task)` = `(45, 189, 1, 101)`, 234 `eml_x_` entries, `SHARED.len() == 232` [V].
- The consumer prototype of sched-core's CP-A built `NativeExec`, the factory, `settle`, three `par` shims and one task row with no forced change to `eml_sched` [the record: `.git/nc-keep/execution-log.md`, CP-A step 1; the prototype itself stayed on the first machine and is not used: its `Worker` shape is the one H-2 forbids].
- VM tests to restate: 301 in 13 files, 21 in `eml_rows/tests/gui.rs` [V].

## 4. Prerequisites

- `Close sched-core` merged (done, b93a0080). The runtime appendix `docs/plans/2026-11-17-runtime/` is present.
- direction.md carries DIR-9's exception (the stack hook), RA-16's pointer rule and RA-17 (the seat; no collect inside an item) [A].
- Tools: the devShell (with valgrind from JT-1b), `.#miri`, `.#cross`, each through its wrapper ("This machine").

## 5. Decisions

### 5.1 Long-term guidelines (conformance criteria)

| JG | Rule | From | Check |
|---|---|---|---|
| JG-1 | The VM is frozen: `crates/eml_vm` changes only as the K1 table (7.4.6) lists; vm.md is edited only to correct a sentence that a unit's change makes false, in that unit's commit and by the smallest edit [A 8.1] | DIR-2, DIR-13 | S-15 at every unit |
| JG-2 | One loop, one run sequence: `eml_nrt` has no loop, starts no thread (outside its `#[cfg(test)]` modules), has no `clear_end`; nothing is collected inside an item | DIR-4, RA-17 | S-5 |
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
| Y-3 | 01 §11.2: the loop opens and closes every item; a job item's engine work is the limit class, `argv`, the door and `set_end`; `NativeExec` obeys the pointer rule (5.3 H-2) |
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
  - "In the merged seat the calling thread is worker 0: `eml_nrt::run` measures the calling thread's stack before it calls `sequence::run`, gives that worker its limit from the measured pair, and refuses a too-small thread. In the separate seat the calling thread is the main worker, which runs code only for a pinned task: its limit is the one under which no code runs until it opens its first item, where it measures its own thread once and takes its limit from that pair; a too-small thread is then SC-4's error at that pinned start. A run that starts no pinned task never measures." [A 12.2, replacing the eager query: on the process's first thread glibc's `pthread_getattr_np` reads `/proc/self/maps`, about 129,000 instructions a run, for a value nothing used. JT-3b: the separate seat passes no pair and `NativeWorkers::limit` for `Place::Main` is the placeholder. JT-4: `limits.rs` holds the main worker's pair as not yet measured and `WorkerCore::set_stack` is called for it when it is measured, so `Signs::stack` reads "not set" until then. JT-15: the measurement at the main worker's first item.]
  - "What stays `jit-repl`'s: a session (`Workers::session`, `Scripts::lending`, a caller's `Ctx`)."
- Mechanism: `eml_nrt/src/stack.rs` `caller() -> Option<(usize /* base */, usize /* top */)>`: `top = arch::stack_pointer()`; base by `pthread_getattr_np` (Linux; `base = max(queried, top - 8 MiB)` on the process's first thread, where the reported size is the rlimit), `pthread_get_stackaddr_np` / `pthread_get_stacksize_np` (macOS), `GetCurrentThreadStackLimits` (Windows). Dependencies: `libc` (cfg unix), `windows-sys` (cfg windows). The factory holds the pair. A started thread: `top = SP` in `on_worker`, `base = top - Options.stack`. Margins: started threads `hard = base + 1 MiB`, the calling thread `hard = base + 2 MiB`; `real = hard + 2 MiB` (01 §11.1).
- Too small (at most 4 MiB between `base` and `top`, or a failed query): separate seat: the main worker's first pinned start ends the run with `the calling thread's stack is too small for main-thread tasks` (SC-4), and a run without pinned tasks is unaffected; merged seat: `eml_nrt::run` returns that error before `sequence::run` **[JT-1: the merged wording; default the same text]**.
- Q-2 (user: (d) plus the macOS link flag), under the Architect's constraints [A]:
  - (a) Native only. The VM's `eml run` stays on the process's first thread, so vm.md stays true (K1, DIR-13). The branch is in `eml_cli`, on the engine, and goes with the VM at VR-3.
  - (b) "The run moves to a started thread only when no native GUI backend will run on it, or when the toolkit documents that it may: never on macOS; on Linux not with the native Qt backend (the first thread keeps the run, with its smaller stack, and the docs say so); on Windows with the native backend only after the manual check of testing.md 「GUIの手での確認」 at the CLI unit, and a failure there stops for the user. With the stub backend or no GUI the started thread is used on Linux and Windows."
  - Predicate for (b): the first thread keeps the run when the binary is built with `gui-native` and the chosen backend (`--gui`, else `EML_GUI`, else `native`) is `native`, and always on macOS; otherwise (a build without `gui-native`, or `--gui stub`) Linux and Windows use the started thread. On Windows with `gui-native` and `native`, the started thread is used once the manual check has passed.
  - (c) The first thread, which then only joins, blocks SIGINT and SIGTERM for the join; the started thread is masked as the VM's run thread is; `spawns.rs` gains both sites (K1-a).
  - The started thread has `Options.stack`. macOS links `eml` with `-stack_size` **[JT-1: the value, default 64 MiB; where the flag is set, default `crates/eml_cli/build.rs`. That `pthread_get_stacksize_np` reports it on the first thread is held by `cli::native_runs_a_deep_pinned_task` on macOS in CI, at the CLI unit]**. The thread is the artifact's; `eml_nrt` starts none.
- Sized threads in tests (01 §11.1, [A] B-1): `eml_test_support::execute_native` runs every native test run on a 16 MiB scoped thread from JT-3 (so a merged injected-driver run has room for worker 0, and a separate run's main worker has room for pinned tasks); `eml_nrt/tests` size their own threads; the UI harness's native runs and the restated `pinned` / `gui` files go through the same helper (checked at JT-15). architecture.md 「CLI と lib API」 states the caller's stack requirement of the native `execute_on` (JT-3).
- Tests: JT-3: `stack::the_caller_pair_brackets_the_stack_pointer`; `stack::a_small_calling_thread_refuses_a_merged_run` (sizes its own thread); `run::a_merged_run_takes_its_limit_from_the_calling_thread`; `run::an_injected_driver_runs_one_merged_worker` and `run::an_injected_driver_at_two_workers_is_refused` (stand-in, through `NativeMachine::with_driver`). JT-4: `hooks::the_stack_bounds_are_read_from_another_thread`. JT-15: `stack::a_small_calling_thread_refuses_a_pinned_start` (sizes its own thread; a pinned start exists natively only then).

#### H-2 `NativeExec` and the pointer rule [A, B-2, verbatim]

1. "Every access to the `Worker`, its core and the `Ctx`, by `Exec::with`, by `Exec::enter` and by every entry, goes through a pointer derived from the one `*mut NativeExec` the `run` callback received. `ctx.runtime` is set from a pointer derived from that same pointer (`addr_of_mut!`), once, before the first item, and cleared by a guard when `run` returns."
2. "While `ctx.runtime` is set, no reference to the owner exists: no `Box` deref, no `&mut NativeExec`, no `&mut` to the struct that contains the `Worker`. If the `Worker` is boxed, the box is turned into a raw pointer (`Box::into_raw`) before the pointer is published and rebuilt only after it is cleared."
3. "`with` makes its two `&mut` (the core, the `Ctx`) from field places of the raw pointer and they end when the closure returns. `enter` holds no reference at all across `eml_enter`."
4. "The `Worker` does not contain the `Ctx`, and the `Ctx` does not contain the `Worker`: the entry's `&mut Worker` (from `ctx.runtime`) and its `&mut Ctx` never overlap."
5. "Placement test in `eml_nrt`: in the file that implements `Exec` for `NativeExec`, `&mut *this` and `&*this` do not occur, `eml_enter` has one caller, and `set_runtime` has one setter site and one clearing site."

- Shape: `NativeExec<M> { ctx: ManuallyDrop<Ctx<M>>, worker: Worker, entrances: Entrances }`; `Worker { core: WorkerCore<Standard>, cur: Current, limits: Limits, exit, panic, error, counts, tables: &Tables }`. `Current` is the cold state of the running item (its cell, its kind, the deposited outcome).
- `Entrances` (each entrance a `Door { thunk, code }`, the pair `eml_enter` calls; today's `image::Start`, renamed; `Start` is `eml_sched`'s, `Program` is `eml_core_ir`'s and `eml_lir`'s, `Launch` is `eml_rt`'s): `Entrances { main, argv, result_rc, root_result: Option<Door>, start: Option<Door>, resume: Option<Door>, job: Option<Door> }`. A door is present only when the program holds the code it enters; `enter` refuses an item whose door is absent with an internal error. The code generator emits no stub of its own: each door is a thunk over a compiled function, supplied by the unit that first makes its item reachable (JT-7: the task doors; JT-8: the job door) [A 18.1; supersedes S-33's plain `Door`]. `Job.site` is not read. The fields arrive at JT-3 with `enter`'s arms, and the stand-in tests of `eml_nrt` supply Rust thunks. `Entrances.argv` is the root items' only; a task or job item is entered with words in `enter`'s own frame (a local `[u64; ARGV_WORDS]` whose address is taken once with `&raw mut`; one `argv` shared by every worker was a data race found by JT-3c's Fable review) [A 17.1]. The stub shape this bullet first described (a stub applying `argv[0]` with `eml$apply$1`) was a correct entrance of no compiled task item: a started closure would run under no `Async` handler, and a continuation would receive the raw `Wake` tag where it takes a boxed word. The task doors are thunks over `Std.Async.start_task`, `resume_task` and `resume_io` (JT-7) [A 18.2; JT-3c review 2, G-1].
- `enter` by item: `Root(Main)`: class `Stops`, call `main`, then the `exit` abort or the result's release as today's `finish`'s first half; with `Program.root` set, `main` is the start function and its result, the root's `Task`, is kept in the `Worker` (H-11). `Root(Result)`: call the entry with that handle. `Entry`: `Start`: `Registry::started(cell)`, `transfer_back(closure, spawner)` under the task's ID; resume: `Registry::resumed(cell, wake, io)` and deliver its returned wake; class `Task`; after the door returns, `cells::finish` with `Current`'s outcome and `schedule` what it wakes. `Job`: class `Stops`, call `job`, `set_end`. A fatal: `Halt::Panicked` for `FATAL_PANICKED` (nothing read from the `Ctx`), else the error into `Worker.error` and `Halt::Stopped`.
- SM-5: `with` stays callable after an unwind out of `with` or `enter` and after `Halt::Panicked`; it keeps no state. After `Halt::Panicked` the `Ctx` is not read; the guard's clearing of `ctx.runtime` is the one write allowed on it.
- Tests (all JT-3): Miri (both models) `exec::with_then_an_entry_then_with` on a real `NativeExec`: `with` (the closure writes the core), a `plain` entry and a `shim` (both write the `Worker` through `ctx.runtime`), `with` again (writes the core), a second entry. Two mutants fail under both models and the unit report shows them: `Published::new` publishes a pointer made through a reference; `run` takes `this` from `&mut self` and writes the owner by name while published. A reborrow of `this` that ends inside `with` is not undefined behaviour in either model; it is forbidden by the placement test so that 'no reference across an entry' can be checked by grep. `enter`'s side of point 3 is held by the placement test and review; Miri does not run `eml_enter`. [A 10.1, replacing the earlier mutant; what the five points protect: one raw pointer with `ctx.runtime` set from a raw place of it; nothing derived from it used across an entry and the owner not named while published; `Worker` and `Ctx` not containing each other.] In `on_worker` the `Ctx` is wrapped in `ManuallyDrop` at creation (an unwind before `NativeExec::new` must not drop a heap while other workers run, SM-9); `worker::of`'s `# Safety` says the caller does not replace `tables` (`Worker.tables` is a `&Tables`). `placement::the_exec_file_takes_no_reference_to_the_owner`, `placement::eml_enter_has_one_caller` (one call site in `crates/eml_nrt/src` outside test modules, in `exec.rs`: the public `enter` wrapper is deleted and its callers, tests and `nrt_bench`, call `eml_enter`; the packed word is decoded by one safe function the run path uses too) [A 10.4], `placement::set_runtime_has_one_setter_and_one_clearing_site`. The RA-16 mutation tests, stand-in, at JT-3 where `enter` implements the duties: `tasks::a_started_closure_is_not_left_shared`, `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled`. `exec::` tests are unit tests in `eml_nrt/src` (`--lib`); nothing becomes `pub` for a test.

#### H-3 `par`

- Sequence (01 §11.4 with the record): `eml_nrt_fork(ctx, g, record)`; `l = eml$apply$1(ctx, f, Unit)`; `g2 = eml_nrt_left(ctx, record)`; `r = if g2 is a box { eml$apply$1(ctx, g2, Unit) } else { Unit }`; `pair = eml_nrt_join(ctx, l, r, tag, record)`. The record `{ id: u32, serial: u64, parent: u32, evv: Word, class }` is a stack slot of the frame. The three are `shim` entries of class `Task`.
- `eml_nrt_fork`: `switch_task((), parent)` saving the `evv` into the record, then `fork::fork`, then class `Stops`. `eml_nrt_left`: assert no yield; `take_own(serial)`: `Some(job)`: switch to `id`, return `job.g.into_word()`; `None`: return `Unit`. `eml_nrt_join`: assert no yield; if taken, `wait_join(serial)` (a stop is the fatal `Stopped`); restore the parent's ID, `evv` and class; `fork::join(ctx, r, id)`; build the pair.
- native.md 「`par`」 [A, verbatim]: "the `evv` is saved in the frame record before the fork and put back after the join; the record owns that reference; on the fatal path the record is cut with its frame and the reference is not released."
- The clause "`g` reaches no object that `Ctx::heap_mut`'s `# Safety` keeps from `share`" is discharged [A, on the Critic's citation]: docs/spec/object-model.md 「evidence の3つの物体」 (and 「基本操作の契約」): a value (a closure, data, a root) reaches only retired evidence, a verifier rule, so the `share` a fork calls on a value reaches no object whose precondition asks for a positive rc. It holds for three words, each a value: `g` of `fork` (JT-8), `g` of `fork_cell` (JT-14), and the end a `Done::Join` job item leaves with `set_end` (SM-5). The `SAFETY` comments of the three call sites cite that section. The earlier stop condition of the `par` unit is withdrawn.
- native.md 「`par`」 also gets [A]: "the frame record is one of the places a running `evv` is reached from, as the VM's join node is."
- Tests: CLIF pin `par::the_sequence_has_no_unwind_point`; stand-in tests in `eml_nrt/tests/par.rs` (7.5 T-2): `par::a_child_run_in_place`, `par::a_taken_child` (the left child waits on a latch the right child opens), `par::fatal::a_stop_during_the_wait` (the test thread spins on `Signs::phase == Join`), `par::the_record_restores_the_parent`, `par::fatal::a_failing_taken_child_ends_the_run`; restated `par` tests at one worker.

#### H-4 Task rows

- One table macro `task_rows!` in `eml_nrt/src/rows/task/mod.rs`: per row `[spends] fn Variant(cx, args..) -> ret { body }`. It emits the body `fn(&mut TaskCx<M>, ..) -> Result<ret, Aside>`, the `shim` entry `eml_x_<Variant>` with its descriptor row as `entries!` does, and the row's mark. A row of `task_rows!` is written as a row of `extern_rows!` is (`fn Variant(cx, a: kind, ..) -> kind { body }`, the same kind tokens, the entry made by the same helper macros of `rows.rs` and `entries.rs`); the `spends` mark is the only addition, so that at `vm-retire`, when `eml_rows` merges into `eml_nrt`, the task rows move into the shared list's `task` group as text [A]. Conditions [A]: "nothing on the run path dispatches over the table; no `#[used]`; `Checked` is named only in `mode.rs`; the 'spends' mark is on the row, so fast and checked code spend at the same rows."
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
| `None`, no `driver_kept`, every `Retired.ran == Ok(())` | - | any | `Ok(Finished)`: `Ctx::reclaim` on every retired heap (the calling thread's last), `Engine::end` over every heap in one call, stats summed |
| `None`, otherwise | - | any | `Err(Internal("a run ended with no stop but not every worker ended cleanly"))`; no heap reclaimed, flushed or checked [A 11.2] |
| `Stopped { Cause::Halt }` | `Some(e)` | any | `Err(e)`; no check |
| `Stopped { Cause::Halt }` | `None` | `Some(n)` | `Ok(Finished { exit: Some(n) })`; no end check, nothing swept |
| `Stopped { Cause::Halt }` | `None` | `None` | `Err(Internal("a worker halted without an error"))` |
| `Stopped { Cause::Fault(f) }` | - | any | `Err(f)` named `<native code>` |
| any `driver_kept` | - | - | the row's result, taken without reading any heap, and every `Retired` leaked [A 11.2] |

- "The first recorded stop decides which stop ends the run: an error another worker records later is not reported, and an error recorded earlier wins over a later `exit`. One exception names the place only: when that stop is a stop-bit stop (interrupted, terminated, the memory limit), the reported error is that of the lowest-numbered worker that halted in code on the same stop (the main worker last), and `<native code>` when none did." [A 11.3, adopted per the user's standing rule; it covers both shapes of the first record, `Cause::Fault(Stopped(s))` and `Cause::Halt` whose worker's error is `Stopped(s)` or its `Extern` form; rows 2 and 5 of the table: for a stop-bit stop, the place as this sentence says.]
- The engine decides whether a heap is read or dropped from `Retired.ran` and `driver_kept` alone, never from `Outcome.stop` or `Outcome.exit` alone [A 11.2]. `eml_nrt::run` flushes its host once at every end of a run, through the `HostRef` it owns (`HostRef::flush`, verified code in `eml_rt` over the existing `host_flush` of trust item T11, added by its own commit `Let a HostRef flush its host` before JT-3b: no `external_body`, no trust row; a Miri test in `trusted.rs`; `eml_rt`'s full gate; Fable review) [A 15.2], after `settle` has decided the result and whatever the row (success, any stop, a kept driver, a panicked worker, "not every worker clean"); a flush error is the run's error only on the success row. No heap and no `Ctx` is read for it (`Ctx::flush` is only the host's flush and holds no output of its own [V]), so 11.2's rows stand as "no heap reclaimed or checked, no `Ctx` used", and a panicked worker's `Ctx` is never used. The two `settle` tests of the unclean rows expect one host flush; P-6's probe is the `Foreign` destructor count; a test on the kept-driver row and one on the all-panicked row (a merged worker whose entry panicked) expect the buffered output written; native.md's flush rule is one sentence: the run flushes its host once at every end, and a panicked worker's `Ctx` is never used [A 12.5, replacing the per-`Ctx` flush of 11.4] [A 11.4: the VM flushes on every end of a run, so that output and error keep their order].
- `sequence::run`'s sentence "no other run uses `start.config.control`" is not a safety clause: it leaves the `# Safety` list of `crates/eml_sched/src/sequence.rs` and becomes a behavioural duty in the doc comment (no code line), in JT-3b's commit; runtime.md 「runの手順」 and `eml_nrt::run`'s doc and `SAFETY` comment say the same; the freeze record's `# Safety` of `sequence::run` is amended by that ruling [A 11.1]. Owed before CP-0 passes (JT-3c if the `Script` helpers allow it, else a CP-0 fix): in `eml_sched/tests`, a `Script` test at two workers in which a test thread raises END through the `Control` at a `Policy::at` point while a task is suspended, and one in which it writes an exit code; each asserts the outcome (an error or a clean end, never a hang) and runs in the Miri and TSan lines.
- `Retired { place index, ran: Result<(), Halt>, error, ctx, stats }`, `pub(crate)`. After `Halt::Panicked`: the `Ctx` is detached and wrapped and then leaked by `settle`: never flushed, read, checked, recovered or dropped (docs/spec/runtime.md 「panic」: a shim catches a panic wherever the entry body raised it, so the heap may be mid-operation, and dropping a heap walks it). Every other worker's `Ctx` is dropped by `settle` after `sequence::run` returned, that is after every thread joined [A 10.3]. After `Halt::Stopped`: the worker flushes its output (and `settle` flushes as the rule above says).
- `on_worker` does nothing fallible outside `run` (the query, the constants region, the lookup tables are built before `sequence::run`).
- Tests (stand-in thunks): `end::` one per table row; `end::a_leak_in_a_peers_heap_is_reported`; `end::fatal::an_entry_panic_reads_nothing`. Also [A 11.2 to 11.4]: two cases on `settle` for the row "`None`, otherwise" (`stop: None` with one `driver_kept`; `stop: None` with one `ran: Err(Halt::Panicked)`), each asserting the internal error, that nothing was flushed and that no `Foreign` destructor ran; a separate-seat run in which a stand-in spins on the safepoint until the stop bit, expecting exactly the function's name; a case on `settle` with `Cause::Fault(Stopped(Interrupted))` recorded by the main worker and errors on workers 1 and 0, expecting worker 0's; a `Cause::Fault` row with buffered output on a worker that did not halt: the output is written before the error is returned.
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

- Every spending row calls `WorkerCore::spend()` once, before it borrows the driver. A row whose answer std already turns into a yield gives that answer also when `spend()` answered true: `AsyncSpendBudget` answers "the cell's budget ran out, or `core.spend()`"; `ChanReserveSend` and `ChanReserveRecv` (the rows behind `reserve_send` and `reserve_recv`), when `core.spend()` answered true and the row's `yields` argument is true, answer 3 without calling `cells` (no reservation is held: `cells` itself decides 3 before it reserves); `AsyncOpReady` answers 2 in place of 0 under the same condition only if JT-12 shows that this changes nothing `cells` counts for the wait, and is otherwise left as it is, with the reason in native.md. Every other spending row drops the answer. After answer 3 std yields and retries with `yields = true` in a new item, whose budget is drawn anew; the row can answer 3 again only if that item's budget is spent at its first `spend()`. The retry after a wake passes `yields = false` [std/Chan.em `send_loop`, `recv_loop`] and is never answered 3 for the item budget. Under `InOrder` the item budget never runs out, so a run without a seed is unchanged. JT-11 and JT-12 read the VM's arms around answers 3 and 2 before they write the rows; a surprise there goes to the Architect (9.6) [A, deep-dive A-1 as corrected; the user: yes].
- Stated limits: `spend_budget` has one user, `check_cancelled`, and no std function calls it [V: `std/Async.em:138-141`]; native seed coverage is the ready-queue order, the channel fast paths, the `Std.Net` waits if JT-12 keeps them, and the checkpoints a program writes; under a seed the task budget of stdlib.md 「操作の予算」 is refilled at the extra yields, so its positions differ from the unseeded run, which stdlib.md says in one sentence (JT-11). stdlib.md 「操作の予算」 and native.md 「VMとの違い」 item 2 say so.
- The Close message reports, per seed, the `run/async/` files with `reorders > 0` and those whose `RunStats.parks` exceeds the `Sequential` run's **[JT-1: that `yield_now` is counted in `parks`; if not, the second number is dropped and the message says why]**. No counter is added.

#### H-10 `Std.Atomic` (00 §D D-15)

As 00 §D D-15 (its text is the specification; `git show b93a0080:docs/plans/2026-11-17-jit-tasks.md` §4 "D-15" has the same in four bullets): `TypeRow.address`, `Extern::reads_address()`, the four entries (in `rows/task/atomic.rs`), `ATOMIC` and `Lowering::Atomic` in `lower/rows.rs`, the window rule in `eml_lir` with ", or a row that reads an address" in the four messages. **[JT-1: that today's passes emit no LIR the new window rule rejects; if they do, JT-6 stops and the Architect rules (9.6); no pass is changed to fit.]**

#### H-11 The root split (00 §D D-10 (b) as restated, Y-15) [A, the design verbatim]

- "`root$main : Unit -> <IO> Task a`, `root$main () = root_start (bottom main)`. It is the function `Program.root` names. It returns the root's `Task` handle."
- "`entry$main : Task a -> <IO, Panic> a`, `entry$main t = <after> (root_result t)`. The entry has one parameter when `Program.root` is set, none otherwise."
- "The rows `root_start` and `root_result` keep their signatures. `eml_extern`'s table, `std/Async.em`'s externs, the held-argument list of stdlib.md 「extern の境界」 and its count, and core-ir.md's row table do not change."
- "`Std.Async.root` stays as it is, `root f = root_result (root_start (bottom f))`, and `entry$input$N` keeps calling it until the REPL's entries are split."
- "The engine calls the start function, owns its result (one reference to the handle, a `Lin` value produced once and consumed once), runs until the root scope has closed, and calls the entry with the handle. ... On every path on which the start function returned the handle and the entry is not reached (a stop, a failure) the handle is abandoned with the heap, like every other word of a failed run; no end check runs on those paths. An `exit` inside the start function ends the run before a handle exists [A 10.9, corrected]."
- "Natively: worker 0's `Worker` holds the word between `Item::Root(Main)` and `Item::Root(Result)`, under worker 0's home ID; it never crosses a thread (DIR-10). The native `root_result` finds the scope closed, takes the result and does not wait; a root that is not closed there is an internal error."
- The VM (K1-b, and nothing wider) [A 8.1, restated on JT-1 (h)]: its run entry (`crates/eml_vm/src/lib.rs`: `Loaded`, `load` / `extend`, `run_recovering` / `run_entry`, `entry_body`) calls the start function, whose `root_start` arm waits for the root scope by token as today, and passes its result to the entry; `root_result` takes without waiting, as today and as natively. Both VM arms are unchanged.
- LIR [A 9.2, replacing the earlier rule]: `Program.root` in the text form (the text form names the root and not the entry: the entry is `entry$main`, else the first function). Verifier rule: when `root` is set it names a function of no parameter whose result is one `obj`, and the entry has exactly one `obj` parameter, which is not borrowed. The verifier has no rule on the parameters of an entry when `root` is not set. Engines: each refuses, in every build and before any code of the program runs, a program whose entry or start function does not take what the engine passes: without `root` the entry takes no parameter; with `root` the start function takes none and the entry takes one. The VM gains that refusal in `run_recovering`, with native code's words (`the entry function takes parameters`): it closes an old soundness gap behind `Trusted::new` (the VM ran such an entry with `()` in its parameter slots), under K1-d.
- "If JT-1 finds that the VM cannot pass the start function's result to the entry without changing more than its run entry, the question returns to me before JT-2."
- Docs made false and rewritten at JT-2 [C, A]: core-ir.md (the translate rule of the entry wrapper and its sentences near lines 327, 337, 436); lir.md (`Program`'s text form, the verifier rule); stdlib.md 「`Std.Async`」 ("the entry function passes `main` or the input function to `root`; only the entry function calls `root`" becomes: `main`'s wrapper is the start function and the entry; `root` is called only by the entry of a REPL input). vm.md: JT-2 corrects the sentences the split makes false (lines 68, 716, 800, 870, 871 at the base; 817 if it reads false), each by the smallest edit [A 8.1]; line 343 stays true [C]. JT-16 corrects line 1135's E0004 sentence the same way; JT-3a adds `Finished`'s three fields to vm.md's list only if that list reads as complete (then with "the VM reports 0").

### 5.4 The file map

| File | Unit | Content |
|---|---|---|
| `eml_nrt/src/exec.rs` (new) | JT-3 | `NativeExec`, `impl Exec`, the one caller of `eml_enter` |
| `eml_nrt/src/run.rs` | JT-3 | `run` over `sequence::run`, `NativeWorkers`, `Retired`, `settle` |
| `eml_nrt/src/stack.rs` (new) | JT-3 | the calling thread's bounds |
| `eml_nrt/src/limits.rs` (new) | JT-4 | the limit classes, the one writer |
| `eml_nrt/src/worker.rs`, `mode.rs`, `image.rs`, `services.rs` | JT-3, JT-4 | the core in `Worker`; `Engine::end` over heaps; `Entrances`; the safepoint |
| `eml_nrt/src/rows/task/*.rs` (new) | JT-6, JT-7, JT-9, JT-11 to JT-15 | task rows by group |
| `eml_nrt/src/par.rs` (new) | JT-8 | the three `par` entries |
| `eml_nrt/src/rows/blocking.rs` (new), `c.rs` | JT-16 | blocking C |
| `eml_nrt/src/gate.rs` (new) | JT-15 | `GateHost`'s implementer |
| `eml_native/src/lower/{safepoint, apply, rows, par (new), c, tasks (new)}.rs`, `jit.rs`, `thunk.rs` | JT-5 to JT-16 | lowering, the doors' thunks, `with_driver` |
| `eml_native/src/unsupported.rs` | deleted JT-16 | |
| `eml_sched/src/config.rs` | JT-3 | `Finished` gains `claims`, `join_waits`, `reorders` (and `Finished::not_run`); `config` is not frozen |
| `eml_sched/src/{core, run}.rs` | JT-4 | A-1's two items only |
| `eml_extern/src/lib.rs`, `eml_lir/src/{verify, check}.rs` | JT-6 | D-15 |
| `eml_core_ir`, `eml_lir` (text, verifier), `eml_vm` (K1-b) | JT-2 | the root split |
| `eml_cli/src/{main, lib}.rs`, `build.rs` | JT-3, JT-16, JT-18 | `masked_run` deleted; `compile_native` deleted; the usage errors; the calling thread |

A file entering or leaving this map is an escalation (9.6), except a split of a `rows/task/` file.

### 5.5 The public surface and its classes

- `eml_nrt::run::run` stays the one `pub unsafe fn` of the run; `NativeWorkers`, `NativeExec`, `Retired`, `TaskCx`, `Aside`, `Current` are `pub(crate)`. Nothing becomes `pub` for a test: `exec::` and the row scripts are unit tests in `src/` (`--lib`), and the stand-in tests in `eml_nrt/tests` use only `run::run`, `Image` / `Entrances` and the exported entries.
- `NativeMachine::with_driver` is `pub unsafe fn` with `# Safety` (lir.md R-3). It names `IoDriver`: `eml_native` names `eml_rt` only in `mem.rs` (`only_mem_names_eml_rt`), so `eml_nrt` re-exports `IoDriver` as a type of its public signature and the `nix/crate-graph.sh` table follows **[JT-1: or `mem.rs` re-exports it; the smaller diff wins]**.
- `WorkerCore::set_stack`, `Signs::stack`: safe; "they store and read two integers; no `unsafe` operation in or under `eml_sched` relies on them" [A-1]. The "not set" form (an `Option`, or `current`'s form) is the Steward's choice in JT-4 and freezes at CP-0.
- `Options` loses `masked`. `eml_nrt` re-exports `Seat` only if `eml_native` must name it (a type of its public signature; the `nix/crate-graph.sh` table follows) [A].

### 5.6 Frozen item of `eml_sched` -> consumer (unit) -> test (S-16)

The full table, written by JT-1 (c) from `sc/cp-a.md` and `sc/cp-b.md`. Rules [A-6, verbatim]: "An item whose consumer is this stage has a production caller in `eml_nrt` by `Close jit-tasks`. `Scripts::lending`, `Workers::session` and the merged seat are `jit-repl`'s [the merged seat itself is this stage's for injected-driver runs, B-1]. `Start.driver` is this stage's (the restated tests on an injected driver at one worker pass it through the native helper). An item with no production caller at `Close jit-repl` is deleted at that Close." Tags: [V] the consumer is named by this plan's text; [I] inferred from a unit's Work line. "Stage" is the stage that has an item this stage does not consume: `jit-repl`, `native-prof`, or `eml_sched` itself (called by the loop). No cell is empty (S-16).

| # | Frozen item (file) | Frozen at | Consumer unit (production caller in `eml_nrt`) | Test |
|---|---|---|---|---|
| 1 | `Halt { Stopped, Panicked }` (`exec.rs`) | CP-A | JT-3 (`NativeExec::enter`'s result; H-2, H-6) [V] | `end::` one per settle row; `end::fatal::an_entry_panic_reads_nothing` |
| 2 | `Place { Worker(u32), Main }` (`exec.rs`) | CP-A | JT-3 (`NativeWorkers::policy(place)`, `stack(place)`, `Retired`'s place) [V] | `run::a_seed_reaches_the_policy` |
| 3 | `Env::place` (`exec.rs`) | CP-A | JT-3 (`on_worker`) [I] | `run::` (the 14 tests of `eml_nrt/tests/run.rs` on the new run) [I] |
| 4 | `Env::control` (`exec.rs`) | CP-A | JT-3 (`on_worker`: the `Ctx` and the safepoint's word) [I] | `run::`; `limits::` (JT-4) [I] |
| 5 | `Env::owners` (`exec.rs`) | CP-A | JT-3 (`Ctx::for_worker` on the run's `Owners`) [I] | `end::a_leak_in_a_peers_heap_is_reported` |
| 6 | `Env::host` (`exec.rs`) | CP-A | JT-3 (`on_worker`: the worker's `Ctx` host) [I] | `run::` [I] |
| 7 | `Env::take_core` (`exec.rs`) | CP-A | JT-3 (`Worker { core: WorkerCore<Standard>, .. }`, H-2) [V] | `exec::with_then_an_entry_then_with` (Miri, both models) |
| 8 | `Exec` trait: `M`, `P`, `with`, `enter` (`exec.rs`) | CP-A | JT-3 (`impl Exec for NativeExec`) [V] | `exec::with_then_an_entry_then_with`; `placement::the_exec_file_takes_no_reference_to_the_owner`; `placement::eml_enter_has_one_caller`; `placement::set_runtime_has_one_setter_and_one_clearing_site` |
| 9 | `Workers` trait: `Exec`, `Retired`, `on_worker` (`exec.rs`) | CP-A | JT-3 (`NativeWorkers`) [V] | `run::`, `end::` |
| 10 | `Workers::policy` | CP-A | JT-3 (`Standard::of(sched, k)`) [V] | `run::a_seed_reaches_the_policy` |
| 11 | `Workers::stack` | CP-A | JT-3 (`stack(place) = Options.stack`) [V] | `run::the_worker_stack_is_reserved` (kept, worker 0 of a separate run, 7.4.1) |
| 12 | `Workers::session` (default `false`) | CP-A | none here: `eml_nrt` keeps the default; stage `jit-repl` (A-6; deleted at `Close jit-repl` if it has no production caller there) [V] | `jit-repl`'s (none here) |
| 13 | `Root { Main, Result }` (`job.rs`) | CP-A | `Main`: JT-3; `Result`: JT-3 with stand-ins, compiled at JT-7 (H-11, JT-7 Work) [V] | `run::`; `run/async/main_is_the_root.em` natively (13.2, under P1 JT-7) [I] |
| 14 | `EntryKind { Start, Resume, ResumeIo }` (`job.rs`) | CP-A | `Start`, `Resume`: JT-3 (stand-ins), compiled JT-7; `ResumeIo`: JT-12 [V for JT-3, I for JT-12] | `tasks::a_started_closure_is_not_left_shared`, `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled`; `io::` stand-ins (JT-12) |
| 15 | `Entry { cell, worker, kind, word }` (`job.rs`) | CP-A | JT-3 (`enter`'s `Entry` arm) [V] | as row 14 |
| 16 | `Done { Join, Cell }` (`job.rs`) | CP-A | `Join`: JT-8; `Cell`: JT-14 [V] | `par::a_taken_child`; `tasks::compute_` stand-ins |
| 17 | `Job { g, id, site, done }` (`job.rs`) | CP-A | JT-3 (`enter`'s `Job` arm, stand-in), compiled JT-8 [V] | `par::a_taken_child`, `par::fatal::a_failing_taken_child_ends_the_run` |
| 18 | `Item { Root, Entry, Job }` (`job.rs`) | CP-A | JT-3 [V] | `run::`, `tasks::`, `par::` |
| 19 | `Marked::into_word` (`job.rs`) | CP-A | JT-8 (`eml_nrt_left` returns `job.g.into_word()`, H-3) [V] | `par::a_taken_child` |
| 20 | `Stopped { worker, cause }` (`run.rs`) | CP-A | JT-3 (`settle`) [V] | `end::` one per settle row |
| 21 | `Cause { Halt, Fault }` (`run.rs`) | CP-A | JT-3 (`settle`, matched exhaustively) [V] | `end::` (rows 2 to 5 of the settle table) |
| 22 | `Start { owners, host, config }` (`sequence.rs`) | CP-A | JT-3 (built once in `eml_nrt::run`) [V] | `run::` |
| 23 | `Start.driver` (`sequence.rs`, landed SC-11) | CP-B | JT-3 (the native `with_driver`) [V] | `run::an_injected_driver_runs_one_merged_worker`, `run::an_injected_driver_at_two_workers_is_refused`; the injected-driver restatements at JT-13 |
| 24 | `Retiree { place, retired, driver_kept }` (`sequence.rs`) | CP-A | JT-3 (`settle`) [V] | `end::` (the `driver_kept` row) |
| 25 | `Counts.workers` | CP-A | JT-3 (`Finished.workers`) [I] | `run::` [I]; the UI harness's `Finished` compare (JT-19 at N > 1) |
| 26 | `Counts.claims`, `Counts.join_waits` | CP-A | JT-3 (`Finished.claims`, `join_waits`, S-11) [V] | S-11's `Finished` fields; JT-17's `workers::` assertions on schedule-free facts [I] |
| 27 | `Counts.reorders` (landed SC-15) | CP-B | JT-3 (`Finished.reorders`, S-11) [V] | `ui::a_seed_reorders_two_ready_tasks` (JT-19); the Close message's per-seed counts (H-9) |
| 28 | `Counts.placed_tasks`, `Counts.pinned_tasks` (SC-15) | CP-B | JT-3 (into `Finished`, as the VM reports them) [I]; `pinned_tasks` first non-zero at JT-15 | restated `pinned::` (JT-15) [I] |
| 29 | `Counts.holds_raised`, `Counts.holds_lowered` (SC-15) | CP-B | JT-3 (into `Finished`) [I]; first non-zero at JT-15 (`gate.rs`) | restated `gui::` (JT-15) [I] |
| 30 | `Outcome { stop, exit, counts, retired }` (`sequence.rs`) | CP-A | JT-3 (`settle`) [V] | `end::` |
| 31 | `sequence::run` (`sequence.rs`) | CP-A | JT-3 (`eml_nrt::run`, S-5) [V] | `run::`; `placement::enter_has_one_caller` (`eml_sched`) |
| 32 | `WorkerCore::index` (`core.rs`) | CP-A | JT-3 (`take_notice(core.index())` at the safepoint; `Retired`'s index) [V] | `run::`; `limits::` (JT-4) |
| 33 | `WorkerCore::control` | CP-A | JT-3 (the safepoint's `poll`) [V] | `limits::a_task_over_real_raises` (JT-4) [I] |
| 34 | `WorkerCore::shared` | CP-A | JT-7 (the task rows reach the registry through it) [I] | `tasks::` stand-ins (JT-7) |
| 35 | `WorkerCore::here` (`unsafe fn`) | CP-A | JT-7 (task rows pass it to `cells` only, JG-7) [V] | `tasks::` stand-ins; Miri `scripts::` (JT-7) |
| 36 | `WorkerCore::schedule` | CP-A | JT-3 (`enter` schedules what `cells::finish` wakes), JT-7 (rows) [V] | `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled`; `tasks::` |
| 37 | `WorkerCore::set_root` | CP-A | JT-7 (`root_start` calls it) [V] | `tasks::` (the `AsyncRootStart` stand-in); `run/async/main_is_the_root.em` natively [I] |
| 38 | `WorkerCore::set_end` | CP-A | JT-3 (`Job` arm stand-in), JT-8 (`Done::Join`), JT-14 (`Done::Cell`) [V] | `par::a_taken_child`; `tasks::compute_` |
| 39 | `WorkerCore::next_owner` | CP-A | JT-7 (`start` asks `next_owner(false)`), JT-15 (`next_owner(true)`) [V] | `tasks::` (JT-7); restated `pinned::` (JT-15) |
| 40 | `WorkerCore::signs` | CP-B | JT-4 (the worker writes its bounds, `set_stack`; `Signs` read by the hook test) [I]; production reader `native-prof` | `hooks::the_stack_bounds_are_read_from_another_thread` |
| 41 | `WorkerCore::host` | CP-B | JT-12 (I/O rows choose the hosting worker) [I: no unit's Work in 7.2 names it; read from the rows that host I/O] | `io::` stand-ins (JT-12) |
| 42 | `WorkerCore::own_driver` (`unsafe fn`, SC-17) | CP-B | JT-12 (I/O rows, `cells` functions only, JG-7); JT-15 (`GateHost`'s implementer, H-7) [V] | `io::` stand-ins; restated `io::` (JT-13); `gui::` (JT-15) |
| 43 | `WorkerCore::now_floor`, `now_ceil` | CP-B | JT-9 (`AsyncParkTime`, `AsyncCancelPoint`'s deadline reads) [I: no unit's Work in 7.2 names it; read from the rows that read a deadline] | `tasks::` (JT-9) |
| 44 | `WorkerCore::open_gate`, `release_gate`, `swap_holds`, `holds`, `wake` | CP-B | JT-15 (`gate.rs`, H-7) [V] | restated `gui::` (JT-15) |
| 45 | `WorkerCore::spend` | CP-B | JT-9 (`AsyncSpendBudget`; every spending row from JT-9 on, H-9), JT-11 (answer 3) [V] | `rows::the_spending_marks_are_runtime_mds_list`; `chan::a_spent_budget_answers_three_before_it_reserves` (JT-11) |
| 46 | `WorkerCore::set_stack` (added at JT-4, A-1, Y-9) | JT-4 (freezes at CP-0) | JT-4 (each worker writes its bounds) [V] | `hooks::the_stack_bounds_are_read_from_another_thread`; `placement::the_hooks_decide_nothing` (`eml_sched`) gains `stack` |
| 47 | `fork::fork` (`unsafe fn`) | CP-A | JT-8 (`eml_nrt_fork`) [V] | `par::a_child_run_in_place`, `par::a_taken_child`; CLIF `par::the_sequence_has_no_unwind_point` |
| 48 | `fork::fork_cell` (`unsafe fn`) | CP-A | JT-14 (`AsyncForkJob`) [V] | `tasks::compute_` stand-ins; `par::a_join_wait_with_a_compute_and_a_task` |
| 49 | `fork::take_own` | CP-A | JT-8 (`eml_nrt_left`) [V] | `par::a_child_run_in_place` |
| 50 | `fork::wait_join` | CP-A | JT-8 (`eml_nrt_join`) [V] | `par::a_taken_child`, `par::fatal::a_stop_during_the_wait` |
| 51 | `fork::join` (`unsafe fn`) | CP-A | JT-8 (`eml_nrt_join`) [V] | `par::the_record_restores_the_parent` |
| 52 | `Policy::pick`, `Policy::budget` (SC-15) | CP-B | no `eml_nrt` caller by design: the loop calls them on `Standard` (H-1: no policy type in `eml_nrt`); this stage's consumer is JT-3's `policy(place)` returning `Standard` [V] | `run::a_seed_reaches_the_policy`; `ui::a_seed_reorders_two_ready_tasks` (JT-19) |
| 53 | `Policy::at`, `Point`, `ShellPoint` | CP-A / CP-B | no `eml_nrt` caller: the loop and the shells call `at` (eml_sched itself); `Standard`'s `at` does nothing; stage `native-prof` reads `Point` (H-6's argument) [I] | `eml_sched`'s own tests (`policy::`, `explore::`); none here |
| 54 | `InOrder`, `Seeded::new` | CP-B | JT-3 (through `Standard::of`) [V] | `run::a_seed_reaches_the_policy` |
| 55 | `Standard`, `Standard::of` | CP-B | JT-3 (`policy(place) = Standard::of(sched, k)`, N for `Place::Main`) [V] | `run::a_seed_reaches_the_policy` |
| 56 | `pool::Answer`, `pool::submit` (`unsafe fn`), `pool::take` (`unsafe fn`) | CP-B (SC-16's `# Safety`) | JT-16 (`rows/blocking.rs`) [V] | restated `ffi::`, `ffi_abandon::`; `ffi_abandon::a_call_the_run_abandoned_still_reads_its_lent_argument` (ASan) |
| 57 | `script::Enter`, `Script::new`, `Scripts::new` | CP-B | JT-7 (`#[cfg(test)] mod scripts` of each `rows/task/` file, H-4), widened by each row unit; no production caller by design (a test harness of `eml_sched`) [V] | Miri `scripts::` (JT-7 on, both models) |
| 58 | `Scripts::lending` (`unsafe fn`) | CP-B | none here; stage `jit-repl` (A-6; deleted at `Close jit-repl` without a production caller) [V] | `jit-repl`'s (none here) |
| 59 | `Signs::current`, `Signs::phase`, `Phase`, `NO_CELL`, `JOB_TAG` (`run.rs`) | CP-B | tests only here (JT-8's spin on `Signs::phase == Join`); production reader stage `native-prof` (the hook exception, DIR-9) [V] | `par::a_taken_child`, `par::fatal::a_stop_during_the_wait` (the spin) |
| 60 | `Signs::stack` (added at JT-4, A-1, Y-9) | JT-4 (freezes at CP-0) | written by JT-4 (`set_stack`); production reader stage `native-prof` (DIR-9's exception) [V] | `hooks::the_stack_bounds_are_read_from_another_thread` |
| 61 | `counters::new`, `counters::find`, `Counter::{word, add_and_load, load, store}` (`counters.rs`) | CP-B | JT-6 (`rows/task/atomic.rs`, D-15) [V] | `tasks::a_counter_word_outside_the_table_is_an_internal_error`; `atomic::checked_calls_the_entry`; `run/std/std_atomic.em` natively (JT-13 in the plan's order, where it holds `AsyncParkSignal` (13.2); JT-7 under P1; 13.10 item 3) |
| 62 | `eml_steps::limit::{Limit, Site, Probe, Hit, hit}` | CP-B | JT-4 (`eml_nrt_safepoint`, edge `eml_nrt -> eml_steps`) [V] | `limits::a_task_over_real_raises`, `limits::fatal::a_job_over_real_stops` |
| 63 | `eml_steps` kernels `open`, `sleepers`, `plan`, `idle`, `verdict`, `Label` | CP-B | no `eml_nrt` caller by design: the loop (eml_sched itself) [V: cp-b "frozen since SC-3 / SC-6b"] | `eml_steps`' Verus proofs and `explore::`; none here |

Not frozen (cp-b): `park.rs`, `cells`, `config`, `error`, `doorbell`, `driver`. `config.rs`'s `Finished` gains `claims`, `join_waits`, `reorders` at JT-3 (5.4); that is not a frozen item.

Check against A-6 [V]: every item whose consumer is this stage has a production caller in `eml_nrt` by the Close (rows 1 to 11, 13 to 39, 41 to 51, 54 to 56, 61, 62; rows 13, 14, 16, 28, 29 by the units named). The items without one are stated: `Workers::session`, `Scripts::lending` (`jit-repl`); `WorkerCore::signs`, `Signs::{current, phase, stack}`, `Phase`, `NO_CELL`, `JOB_TAG` (`native-prof`); `Policy::{pick, budget, at}`, `Point`, `ShellPoint`, the kernels (called by `eml_sched`'s own loop, which every native run executes); `script::{Enter, Script, Scripts::new}` (a test harness, used by the row scripts).

### 5.7 Short-term decisions

- The VM-only fields of `Finished` (`preemptions`, `placed`, `placed_jobs`) stay 0 natively until `vm-retire`.
- `Options.stack` stays 1 GiB for every started worker.
- `GateHost` stays a trait until `vm-retire`.
- The restated tests live in `crates/eml_native/tests` beside the VM's originals until VR-2 (K2).

## 6. Constraints and conventions

- One unit = one commit on the branch `plan/jit-tasks`; each passes G (7.3.1) and the standing checks. A pushed commit is never amended; a review fix after a push is a follow-up commit `Fix <what> (JT-n review)`. Commits outside 7.1's rows are of four kinds only: such review fixes, checkpoint follow-ups, a tooling commit the Architect ruled (one: `Check macOS code from Linux`, 7.2), and a fix the bench gate found that the Architect admitted (four: `Reserve a page's block list before filling it` and `Let a HostRef flush its host`, in `eml_rt`; `Keep the pin path live in the runtime benches`, in the bench programs; `Read a failed bench gate by attribution`, in the gate scripts and benchmarks.md; 7.3.2, 7.3.3).
- Test-first: a unit's tests are written first and fail before the code; the implementer's report shows the red step.
- Code comments are Japanese, say why, cite `docs/` sections, name no stage and no `docs/plans/` path. Every `unsafe` block has a `// SAFETY:` comment naming a contract clause (C1..C4, the `# Safety` of its caller) or a trust row.
- A spec section is written in the unit that implements the rule.
- A changed snapshot or `.snap.new` outside 7.4's list is a finding.
- Restated tests keep the VM test's name, under the module path 7.4 gives; any test whose run ends early (an error, a stop, an interrupt or an `exit`) at more than one worker, or through an entry's error at one worker, is under `fatal::` from its first commit (at N workers a stop cuts every running worker through `eml_fatal`).
- Every multi-worker test sets `Limits.workers` explicitly.
- Stop every Bash call moved to the background before finishing a unit. Ad-hoc `.em` runs under `timeout` and a memory cap, one at a time.
- A soundness question goes to the Architect at once and to a Fable advisor before the fix is settled (CLAUDE.md); 9.1 step 4 and 9.6 say how.

## 7. Implementation tasks

### 7.1 Task table

| ID | Commit title | Implementer | Review before the commit |
|---|---|---|---|
| JT-1 | `Start jit-tasks` | Opus | Opus, then Steward |
| JT-1b | `Measure instructions with valgrind on Linux` | Opus | Opus, then Steward |
| JT-2 | `Split the root entry at its wait` | Opus | **Fable** |
| JT-3a | `Prepare the native run for the scheduler` | Opus | Opus, then Steward |
| JT-3b | `Run native code on the scheduler's run sequence` | Opus | **Fable** |
| JT-3c | `Enter task and job items` | Opus | **Fable** |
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
| JT-20 | `Measure native tasks` | Opus | Opus, then Steward |
| JT-21 | `Describe native tasks in the docs` | Opus | Opus, then Steward |
| JT-22 | `Close jit-tasks` | Opus | Critic; Architect; Steward |

The Fable-marked units are the 13 of the re-examination (JT-3b, JT-4, JT-6, JT-7, JT-8, JT-9, JT-11 to JT-17) and JT-2 [A]: 14. JT-3 is two commits by default (JT-3a mechanical, JT-3b the swap); they count as one of the 22 units and as two of 9.7's 25 commits; with JT-1b the stage has 24 unit commits, 25 if JT-3b is split by 7.2's rule. "A unit marked Fable is not committed on another review alone." [A]

### 7.2 Units

Every unit ends with: G; the standing checks; `git --no-pager diff --no-ext-diff --name-only HEAD~1 HEAD` listing only files the unit names; the unit's test names present in `cargo nextest list`. Listed names are the required minimum. "Left" = left to the implementer. Each row unit's Tests include "the UI files JT-1's matrix (section 13.2) assigns to it turn on" and the count snapshots' new numbers, which the unit's commit message states.

#### JT-1: `Start jit-tasks`

- Work:
  1. `git switch -c plan/jit-tasks` at `<base>`; `mkdir -p .git/nc-keep/jt`.
  2. Replace `docs/plans/2026-11-17-jit-tasks.md` with this plan. Append D-23 to 00 §D: one sentence per row of 5.2, the user's decisions of section 11, the restatement of D-21 (f) verbatim (section 11, Benchmarks), and the Architect's rulings by reference to this plan's 5.3.
  3. Deliverables. Every table a later unit's Work, Tests or Completion line reads is committed in this plan, in a last section "13. Appendices (JT-1's tables)" with one subsection per deliverable (and 7.4.4, 7.4.6, 5.6 and 10.1 amended in place); `.git/nc-keep/jt/` keeps only working files (briefs, reviews, gate outputs, the throwaway harness). JT-1 is one unit and one commit, implemented by three implementers in sequence on the one staged tree: (h), (i) and the pins; (a) and (b); (c) to (g), the appendices, D-23, section 12's edits and the baseline. (h) and (i) are read-only and come before JT-2 starts:
     - (h) For JT-2 [A]: the `eml_vm/src` files of the K1-b change by name (into 7.4.6); the kind-2 list of 7.4.2 row 1; confirmation that the VM passes the start function's result to the entry by changing its run entry only (else back to the Architect).
     - (i) The table "each of the 101 task rows -> unit" (`AsyncParkDrain`, `AsyncClaimScope`, `AsyncCancelMembers` included), and any `cli::`, UI or restated `signal` / `io` test whose expected value differs natively because native code does not collect inside a task: such a test is listed VM-only with that reason [A].
     - (a) **The classification** of the 322 VM tests (5.4 of the re-examination; into 7.4.4): per test: restated (unit, native module path, `fatal::` or not), later stage (`jit-repl`), not restated (reason). Rule by construct: a `Machine::new(..)` that loads and runs one program: restated on `NativeMachine`; appending, session roots, recovery: `jit-repl`; `with_driver` (13 sites [C]): restated at one worker, merged, through `NativeMachine::with_driver`; `placed` / `placed_jobs`: read `claims` and what the job did, or not restated; `preemptions`, `Seeded` preemption, `Seat` internals: not restated.
     - (b) **The matrix** "refused UI file -> task-row groups it reaches" for the 183 files, from the compiled programs (a throwaway test or script under `.git/nc-keep/jt/`, not committed). From it: the UI files each of JT-6 to JT-16 turns on, and a confirmation or reordering of JT-9 to JT-15 (`par` stays JT-8).
     - (c) The 5.6 table in full.
     - (d) The DIR-14 ledger row for the restated tests (deletion at VR-2), and every 02-ledger row whose test is "at jit-tasks" with its unit.
     - (e) Edges and dev-edges: `eml_nrt -> eml_steps`, `eml_nrt -> eml_cabi`, `libc`, `windows-sys`; `eml_native`'s dev-dependencies for the restatements (`eml_io`'s test driver, `eml_rows` with `gui`; admitted beside them [A 8.3]: `eml_sched` from JT-10, `eml_gui` at JT-15, `libc` on unix at JT-13 / JT-15), with their `nix/crate-graph.sh` rows.
     - (f) The lists 7.4 leaves to it: tests pinning one of the verifier's four window messages; Core IR / LIR texts of `Async` mains; `grep -rn 'E0004\|unsupported\|compile_native'` over `crates/*/tests`, `bench/`, `docs/`; the UI files that run pinned tasks; the 7 `native: skip` files re-read.
     - (g) Every **[JT-1]** item of 10.1 answered.
  4. The pins that hold today, added as tests: `placement::heap_stores_have_three_sites`; the dominance pins `rc::the_inline_store_is_dominated_by_the_local_range_compare` in fast and checked lowering.
  5. Baseline into `.git/nc-keep/jt/log.md`: `cargo nextest run` totals and wall time; one whole-workspace `cargo nextest run --profile timing -j 1 --no-fail-fast`, every failure recorded with its time and taken to the user before JT-2; the two native count snapshots; (the bench tables are JT-1b's); `user` time of the existing `eml_nrt` Miri line.
  6. The roadmap's `jit-tasks` item is edited only if a sentence is now false.
- Docs: none.
- Review: Opus (a fresh reviewer that samples the tables against the tree: counts per file against `cargo nextest list`, ten rows of each table re-derived), then the Steward. The amended plan (3 (a), (b), (f) change 7.4) is shown to the user only if a kind 1 or kind 2 item appears that 7.4 does not already cover by scope.
- Completion: `git diff --name-status HEAD~1 HEAD`: `M` this plan, `M` `00-decisions.md`, `M` `02-ledger.md`, `M` the three plans of section 12, the two test files of item 4, and `docs/future/roadmap.md` only if item 6 changed it; `citations::` passes.

#### JT-1b: `Measure instructions with valgrind on Linux`

- Work: valgrind and GNU `time` in the default devShell and `.#base`, under the flake's Linux guard only (the macOS devShell must still evaluate); one sourced file under `bench/` holds the count (`valgrind --tool=cachegrind --cache-sim=no`, the `I refs` line), the real time and the peak resident size of a run without valgrind, and the environment lines (machine and CPU, kernel and distribution, `rustc -V`, `valgrind --version`, the commit with its dirty mark); `run.sh`, `rt.sh`, `native.sh`, `scripts.sh` use it and lose their macOS leg; they exit with a message unless the OS is Linux and valgrind is found. Under valgrind a pass takes one count per row [A, 7.3]; the real-time column stays the median of three runs without valgrind; a row a gate reads whose spread (three counts, measured once in this unit) passes 0.05 % keeps three counts, and the Architect is told. A per-run time limit that a run under valgrind would hit is scaled for those runs. `rt-gate.sh` unchanged but for what follows from that. New: `bench/native-gate.sh`, D-21 (f)'s procedure in `rt-gate.sh`'s shape (the checkouts, the trap that restores the branch, the medians over 3 alternating pairs of `native.sh`'s native whole-process column, the +0.5 % bound, the 15-round re-measure of a row that is over) [A, 7.4]. No file under `crates/` or `std/` changes. Every table of benchmarks.md 「今の数値」 and 「ネイティブの数値」 is measured on this unit's tree and replaced; the tables name JT-1's commit, whose `crates/*/src` and `std/` are what was measured, and the commit message says that this commit's scripts measured its parent's code.
- Tests: none added (the scripts are not under test today). The report gives, per row of `native.sh` and `rt.sh`, three counts on one tree and their spread, names every row over 0.05 %, and gives the wall time of one pass of each script and the total the stage's gates will cost (7.3.3's lines over JT-3a to JT-22 and four checkpoints). A pass of `native.sh` or `run.sh` over 45 minutes, a row a gate reads over 0.1 %, or a leg that cannot run here stops the unit for the Architect; a stage total over a day goes to the Architect before JT-3b; no row or column is dropped to pass. The rows no gate reads (`empty`, `println-*`, `read-*`, `stdout-*`, the native rows of `rt.sh`) are reported, not judged.
- Docs: benchmarks.md: the head (the count and the machine), 「測り方」, 「命令の数の測り方」 (valgrind, why not `perf`: no counter under WSL2; one count per row with the measured spread; the per-real-time caution; the unread rows with their measured spread), 「スクリプトの計測」 where it names `time -l`, the four tables with their environment lines, 「ネイティブの数値」 where it states the gate (`bench/native-gate.sh`), the sentence at the head of 「所見」 (a finding states its machine and its measure; an `instructions retired` value of the arm64 Mac is not compared with an `Ir` value of the tables); roadmap.md where it names `instructions retired` or `time -l` (the resident size's source among them); architecture.md 「リポジトリ」 (the devShell's contents); testing.md 「よく使うコマンド」 where a bench line says macOS, and the new script's line; and any sentence elsewhere in `docs/` or a CLAUDE.md that cites one of the tables for a number or says the scripts need macOS (docs/spec/native.md: the `eml_enter` figure; `crates/eml_rt/CLAUDE.md`: the gate's platform note).
- Gates: G items 1 and 3 to 6; `git --no-pager diff --no-ext-diff --stat <base> HEAD -- 'crates/*/src' std` empty; both devShells build and have valgrind.
- After the commit and before the push (the two procedures need a clean committed tree, and each runs the script of the commit it checks out, so no commit before this one can be a side): `bench/rt-gate.sh <this commit> 1` and one pair of `bench/native-gate.sh` with this commit on both sides; every row's difference must lie within the report's spread. A fault found there is fixed by amending the unpushed commit. Then the commit is pushed and CI dispatched (the flake changed): B must be immutable before a gate reads it.
- Review: a pass over the Japanese by an agent with the `Skill` tool; Opus; then the Steward: that one tree measured twice agrees within the report's spread; that no number of the first machine is left in a table; that the findings are untouched but for the named machine and measure. Completion: B for the stage's bench gates is this commit, pushed, written into `.git/nc-keep/jt/log.md`. Under 9.3's fallback JT-1b may be committed with the Steward's ruling owed, but no unit that reads the gate (JT-3a on) starts before that ruling.

Tooling commit, not a unit [A, 7.5]: `Check macOS code from Linux` (`aarch64-apple-darwin` `rust-std` in `.#cross`, its clippy line with the Windows line's flags, the target lists of testing.md and architecture.md 「リポジトリ」), a commit of its own before JT-3a, reviewed by the Steward, tried once and dropped if it does not check from Linux.

#### JT-2: `Split the root entry at its wait`

- Work: 5.3 H-11 as written: translate emits `root$main` (returns the `Task`) and `entry$main t` for an entry whose row has `Async`; `Program.root` in Core IR and LIR with text form and the verifier rule; the VM's run entry calls the start function and passes its result to the entry (K1-b: the files JT-1 (h) names, nothing wider). No row, no `std/` file and no `eml_extern` table changes. `entry$input$N` is untouched.
- Tests: `translate::an_async_main_is_split_at_its_wait`; `text::a_root_round_trips` (Core IR and LIR); `verify::a_root_takes_no_parameter_and_returns_one_obj`, `verify::an_entry_with_a_root_takes_one_obj`, `verify::an_entry_with_a_root_is_not_borrowed`; in `crates/eml_vm/tests/machine.rs` (K1-d): `machine::an_entry_with_parameters_is_refused_without_a_root` (fast and checked: refused with native code's message, nothing ran, the machine usable afterwards; the program's entry takes an `obj` parameter and its body does not read it as an object, so the mutant "the refusal removed" runs a harmless body and fails the assertion; no mutant may execute the undefined behaviour the test guards against) and `machine::a_root_with_other_arities_is_refused` (a program built with `Trusted::unverified`: a start function with a parameter; an entry with two) if the VM's test helpers can build one, else the digest says why not [A 9.2]; kind 2: 7.4.2 row 1. The extern-table, std-signature and held-argument tests do not change (a change there is a finding).
- Docs: core-ir.md (also: `entry$main` has one parameter exactly when `main`'s row has `Async`, which depends on `main`'s type only), lir.md (the one-sided verifier rule, the sentence on the text form, and a new promise in 「エンジンの約束」, `EN:` "An engine passes the entry no argument when the program has no `root`, and the result of the start function when it has one. Each engine checks this before it runs any code of the program, in every build: without `root`, an entry that takes a parameter is refused with the internal error `the entry function takes parameters`; with `root`, a start function that takes a parameter or an entry that does not take exactly one is refused. This is the engine's check and not a premise of `Trusted::new`."; 「実行の前提」 is not changed), stdlib.md 「`Std.Async`」 as H-11 lists; vm.md: the sentences H-11 names, and at 「追記」 what `Machine::run` refuses. Also the sentences the split makes false in docs/implementation/architecture.md and docs/future/async.md, and the `root` line in testing.md 「LIR のテキストの形」.
- Gates: the full `cargo nextest run` (`eml_core_ir`, `eml_lir`).
- Review: Fable [A: "it fixes who owns a `Lin` word between two engine calls on both engines"]; also [A 8.1]: the first `Finish`: `finish`'s end checks answer at the end of the start function as they do today at the end of the entry, and why; both `vm::run` calls are one run (one registry, the same workers, one `Finished`); `RunStats` unchanged, `peak_stack` included; an error or `exit` in the first part never reaches the entry; `Task.entry` is the entry in the second part (vm.md 343); `vm.rs`'s diff is one comment. Completion: every VM suite and UI test passes with outputs unchanged. Stops for the Architect [A 9.4], each with its measured scope and never compensated for in code: any UI output, transcript or test value in which a fault's function name changes (no device may print another name than the function the fault is in); any `RunStats` counter of any UI file or test that changes, `peak_stack` included (no call or frame is kept only so that a counter stays); a need to change anything in `vm.rs` other than the one comment, or anything after `sched.run.record`; a native test or UI count whose error changes to `the entry function takes parameters` (the order of the two checks in `eml_native`'s `prepare` is not swapped). Required of the second `vm::run`: directly after the first, inside the same `catch_unwind` closure and before `sched.run.record`; no instruction and no safepoint between the two; the order: read the handle from slot 0, `note_depth`, `Task::new` on the entry, copy `worker`, set `keep_result` to what the caller asked, write the handle into the entry's slot 0, replace the task; skipped when the first returned an error or `task.exit` is set. The reviewer also checks: every pass that special-cases `program.entry` carries and renumbers `root`, and none removes or rewrites `root$main`.

#### JT-3: `Run native code on the scheduler's run sequence` (two commits by default)

- JT-3a `Prepare the native run for the scheduler` (mechanical, green on the old run path; Opus, then Steward): `Finished.{claims, join_waits, reorders}` in `eml_sched/src/config.rs` with the six literals (`eml_vm/src/lib.rs` under K1-a; the VM reports zeros; vm.md's list of `Finished`'s fields is not edited [A]: runtime.md and native.md describe the three); `image::Start` renamed `Entrances` (each entrance a `Door`) with `root_result: Option<Door>`; the three fields `start`, `resume`, `job` arrive in JT-3c as `Option<Door>`, absent from the machine [A 18.1]; `stack.rs` with `stack::the_caller_pair_brackets_the_stack_pointer`; `eml_test_support::execute_native` on a 16 MiB scoped thread. Gate: the full `cargo nextest run`; cross clippy on the three targets. If the implementer finds the split costs more than it saves, JT-3 is one commit, reviewed by Fable as one diff whatever its size. JT-3b is split only if its staged diff exceeds about 1,500 changed lines outside tests or its Fable reviewer cannot check H-2 point by point in one pass: JT-3b `Run native code on the scheduler's run sequence` (root items only; every existing test green; the gates) and JT-3c `Enter task and job items` (the `Entry` and `Job` arms, `Entrances`' three task and job doors as `Option<Door>`, absent from the machine, the RA-16 mutation tests), both Fable. That is one more unit commit (approved by the user, 2026-12-02); beyond it and JT-7's split a further split of any unit stops for the user (9.7). The split is taken [A 10.6]: JT-3b is the swap with root items only (H-1, H-2 for the root items, H-6, the deletions, `with_driver`, the placement tests, `end::`, `hooks::the_frame_chain_reaches_eml_enter`, the TSan probe, the bench gate with the spread of three passes per row, the docs of what is true at its commit: native code runs root items on the scheduler and refuses task and job items when compiling, as before); JT-3c is the `Entry` and `Job` arms, `Entrances`' three task and job doors as `Option<Door>`, absent from the machine (the code generator emits no stub), the RA-16 mutation tests and `run::a_seed_reaches_the_policy`. JT-3b's Fable reviewer also confirms the conditions of the test helper `worker::tests::with_core` (the test body runs inside `on_worker` and the core is dropped there; `#[cfg(test)]` only, nothing `pub`, no `unsafe impl`; its Miri time measured) and states what bounds a native frame and a runtime entry's frame against the guard page [A 10.7, 10.8]. native.md 「安全点」 says that on Linux the first thread's range is at most 8 MiB below the stack pointer at the run's start, whatever the limit.
- JT-3b, Work: 5.3 H-1 (the query, the seat), H-2 (whole), H-6 (whole); `Worker` holds the core; `Ctx::for_worker`; the constants region and data slots built once before `sequence::run` and attached by every factory; `Engine::end(ctxs, census)`; `policy(place)` = `Standard::of(sched, k)` with N for `Place::Main`; `stack(place)` = `Options.stack`; `Finished`'s three fields filled from `Outcome.counts`; `Options.masked`, `masked_run`, the thread spawn, the gate channel and `WORKER` deleted; the safepoint's `take_notice(core.index())`; `NativeMachine::with_driver` with its seat choice. Item kinds `Entry` and `Job` are implemented and tested with Rust stand-ins.
- Tests: 5.3's JT-3 tests for H-1, H-2 (the RA-16 mutation tests among them), H-6; `hooks::the_frame_chain_reaches_eml_enter`; `run::a_seed_reaches_the_policy`; the TSan probe; `eml_nrt/tests/run.rs`: the 14 tests run merged on a sized thread; the two stack tests as 7.4.1.
- Docs: native.md 「実行の始めと終わり」 (the run, the seat, the settle table, the flush rule, `Finished`'s three fields), 「`eml_enter`」 (the pointer rule), 「安全点」 (NOTICE), 「VMとの違い」 (the new item: the VM collects at a safepoint inside a running task and native code does not; its three consequences as section 11 lists them); architecture.md 「CLI と lib API」 (the caller's stack); runtime.md 「workerのループ」 (A-2's paragraph); lir.md R-3, R-5, R-12; testing.md (the Miri line, the probe's result); architecture.md 「`eml_nrt`の内部」; CLAUDE.md's `eml_nrt` row and Miri command list.
- Gates beyond G: the full `cargo nextest run`; Miri `exec::` both models; ASan `eml_nrt`, `eml_native`; cross clippy on all three targets; `bench/native.sh` and `nrt_bench` before and after, in the commit message [A]; the spread of three counts per row, a gated row over 0.1 % going to the Architect before the gate is read; the native gate.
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

- Work: 5.3 H-10 whole; `unsupported`'s row arm becomes `rows::lowering(row).is_none()` (JG-12); `task_rows!` is born here with the four atomic rows, else the four entries are written with `entries!` and move into the macro at JT-7 (Left). JT-6 and JT-7 are not swapped [A 8.2].
- Tests: C-AT-10 (`externs::only_counter_has_an_address`, `externs::the_address_rows_are_the_atomic_rows`), C-AT-11 (`verify::a_row_that_reads_an_address_is_refused_in_the_window`, three positions); `atomic::add_is_one_instruction`, `atomic::load_and_store_are_one_instruction`, `atomic::checked_calls_the_entry`; `tasks::a_counter_word_outside_the_table_is_an_internal_error`; `rows::the_rows_are_partitioned` to `(45, 189, 1, 3, 98)`; the four rows run in compiled fast and checked code in a program that loads no `Std.Async`, if `Std.Atomic` can be used without it (a test in `eml_native/tests`); if it cannot, the first compiled run of the rows is JT-7's and JT-6's Completion says so [A 8.2]. The messages the window rule widens are three, not four (13.6).
- Docs: native.md 「行の下ろし方」; lir.md 「実行の前提」, 「エンジンの約束」 R-5, 「yieldの確認までの間」, the message list; stdlib.md 「`Std.Atomic`」; runtime.md 「`Std.Atomic`の数の表」; docs/future/native.md loses the D-15 bullet.
- Review: Fable (a word used as an address: what the verifier rule and `TypeRow.address` guarantee, and what a word outside the table does in fast code).

#### JT-7: `Run a task natively`

- Work: `task_rows!`; every row that `start_task`'s handler and `io_wait` hold: `AsyncPark`, `AsyncReady`, `AsyncParkTime`, `AsyncParkDrain`, `AsyncParkSend`, `AsyncParkRecv`, `AsyncParkIo`, `AsyncParkIoUntil`, `AsyncOpReady`, `AsyncParkSignal`; and of start, finish, take and the root (`AsyncStartRaw`, `AsyncStartInRaw`, `AsyncRootStart`, `AsyncRootResult`, `AsyncFinishOk`, `AsyncFinishIo`, `AsyncFinishPanic`, `AsyncTaskCell`, `AsyncTakeResult`, `AsyncDetach`) the rows that the eight UI files of 13.2 need; the others of that second list move to JT-9 (the Steward fixes the two lists from the matrix before JT-7's brief) [A 8.2: P1 adopted, JG-12 not weakened]; compiled code reaches the `start` and `resume` doors; `Item::Root(Result)` natively (the entry called with the kept handle; the native `root_result` does not wait); lowering of task rows (`lower/tasks.rs`: a called row with its Repr; held arguments); `root_start` calls `set_root`; `start` asks `next_owner(false)`; the task doors [A 18.2]: thunks over the compiled functions `Std.Async.start_task` (door `start`: `argv[0]` the closure the start row passed), `Std.Async.resume_task` (door `resume`: `argv[0]` the continuation, `argv[1]` the wake) and `Std.Async.resume_io` (a third door `resume_io`: `argv[0]`, `argv[1]`, `argv[2]` the operation number); `enter` routes `Resume` to `resume` and `ResumeIo` to `resume_io`, so no door serves an item kind it is wrong for; each word of `argv` reaches compiled code in the Repr of the parameter that receives it (the thunk is made for the function's signature: the raw `Wake` tag meets an `enum` parameter and the raw operation number an `int` parameter, as on the VM; nothing in `eml_nrt` boxes them); the `Image` names the three functions' code only in a program that loads `Std.Async`, and the doors are `None` otherwise; one thunk per signature per machine (about 200,000 instructions each under valgrind: stated in the unit's record; the unit may consider whether these three fixed signatures need generated thunks at all); `empty` loads no `Std.Async` and must not move; where `NativeExec` builds `Root(Main)` and `Root(Result)` it makes the same check as the VM for a program with `root` (the start function takes no parameter, the entry exactly one), in every build, with a stand-in test [A 9.2].
- Tests: `tasks::` stand-ins for each row; each park row lands with a stand-in test in which the task parks, the matching `cells` call wakes it and the resume receives that wake; `AsyncParkSignal` calls `Registry::watch` in the registering section, with `tasks::the_watched_word_has_the_kind_after_a_signal_park` (moved from JT-13); `tests/ui/run/std/std_atomic.em` and `tests/ui/run/async/counter.em` natively, fast and checked (moved from JT-6); `limits::a_raise_at_a_clause_entry_nests`; the first Miri row-script line; `unsupported.rs`'s three tests deleted (7.4.1); the UI files of the matrix (13.2, P1's column).
- Docs: native.md 「タスク」 (born), 「断る形」 (the two false sentences go), 「`Image`」 (the task doors and when they are present); runtime.md 「操作の予算」 only if a mark's list changes.
- Gates: Miri both models; ASan.
- Review: Fable (7.5's row checklist; `enter`'s duties; the eight moved park rows by the row checklist, as code that lands here; the three task doors against 18.2: each word of `argv` reaches compiled code in the Repr of the parameter that receives it, and a started closure runs under the `Async` handler, with three compiled tests: a cancelled task's resume receives `Cancelled`; a task whose first operation is an `Async` operation (it fails without the handler); a `ResumeIo` whose continuation reads the operation number; whether a value a `finish_ok` row deposits must already be shared to the task's ID: the depositing row's duty under JG-6, settled here and not in `enter` [A 17.2]). If the staged diff is too large to review whole against the checklist, the unit is split: JT-7a `Run a task natively` (the rows, `enter`'s use of them, the stand-ins, the Miri line), JT-7b `Lower the task rows` (the lowering, the doors reached by compiled code, the UI files), both Fable (approved by the user, 2026-12-02; 9.7's limit is 26).

#### JT-8: `Run par natively`

- Work: 5.3 H-3 whole; `lower/par.rs`; `Done::Join` items end with `set_end`; the `par` form leaves `unsupported`.
- `SAFETY` at the `fork` call and at the job item's `set_end` cites object-model.md 「evidence の3つの物体」 (5.3 H-3).
- Tests: 5.3 H-3's; `unsupported::par_is_rejected` deleted; `cli.rs`'s two E0004 tests and `api.rs`'s `compile_native_reports_each_rejected_form_once` re-pointed to a blocking C program (7.4.2 row 9); restated `par` (one worker).
- Docs: native.md 「`par`」 (born, with the Architect's two sentences), 「エントリ」「記述子の表」 (the three `par` entries); testing.md (`shared_objects`, `reuses` schedule-dependent natively at N > 1).
- Gates: the CLIF pin; ASan; TSan on the stand-ins.
- Review: Fable (the job door [A 18.2]: what compiled code a job's closure is entered through, with the argument and result in the Reprs that code expects; if it is an application of a closure to `()`, the unit says which compiled function performs it, and no hand-emitted stub comes back without its Reprs shown against a compiled job).

#### CP-0 (after JT-8)

Owed at CP-0 [A 14.5]: one measurement by an Opus researcher: both bench gates between 3033068c and JT-3b's tip built with one code-generation unit against the default, the build times, and whether the differences then equal the work that G-R attributes; if they do, the Architect proposes gate builds with one unit. Also owed before CP-0 passes: the `Script` tests of a foreign END and exit code (5.3 H-6).

Full G of 9.2; the Critic on JT-2 to JT-8 (the unsafe core: the root handle, the pointer rule, `enter`'s duties, the settle table, the `par` record); the Architect's direction check, the 5.6 table, the freeze of A-1's form. The implementers' reports list every place they wanted something `eml_sched` does not give; this is the last cheap point for such an escalation.

#### JT-9: `Add the remaining Async rows`

- Work: scopes, cancel, shield, budget, time and the rest of the 38 (`AsyncOpenScope` .. `AsyncCancelMembers`, `AsyncParkTime`, `AsyncCancelPoint`, `AsyncSpendBudget`, `AsyncShieldEnter` / `Leave`, `AsyncStartMainRaw` / `OffMainRaw` wait for JT-15, `AsyncParkSend` / `Recv` for JT-11, `AsyncParkIo` / `IoUntil` / `OpReady` for JT-12, `AsyncParkSignal` for JT-13, the job rows for JT-14; of these the park rows `AsyncParkTime`, `AsyncParkDrain` are JT-7's code; `AsyncCancelRaw` and the start and take rows JT-7 does not need are here); H-9's budget rule and the spending marks.
- Tests: `tasks::` per row; `rows::the_spending_marks_are_runtime_mds_list`; Miri scripts; the matrix's UI files. Its park rows were written at JT-7 [A 8.2]: this unit runs them with real waits (the Miri row script, TSan where the unit has it, the restated tests and the UI files); its Fable reviewer re-reads those rows against the group's rules, and a change to one of them is part of this unit's diff.
- Docs: stdlib.md 「操作の予算」; native.md 「タスク」, 「VMとの違い」 item 2.
- Review: Fable.

#### JT-10: `Restate the task tests on native code`

- Work: the helper module `eml_native/tests/common/vm_names.rs` (the VM tests' helper names over `execute_native`); restated `tasks`, `roots`, `run`, `api` (one worker), as 7.4.4; the first native task lines of TSan and ASan in `ci.yml`.
- Tests: the restated names; `-j 1` timing of each new file.
- Docs: testing.md (the restated files; the sanitizer lines).
- Review: Opus (each restated test against its original), Steward.

#### JT-11: `Run channels natively`

- Work: the 6 `Chan` rows (`AsyncParkSend`, `AsyncParkRecv` are JT-7's code;Its park rows were written at JT-7 [A 8.2]: this unit runs them with real waits (the Miri row script, TSan where the unit has it, the restated tests and the UI files); its Fable reviewer re-reads those rows against the group's rules, and a change to one of them is part of this unit's diff.); H-9's answer 3 on a spent item budget. Tests: `chan::` stand-ins and Miri scripts (a value crossing two workers' heaps); restated `chan`; `chan::a_spent_budget_answers_three_before_it_reserves` (stand-in, seeded; the mutant "answer 3 after the reservation" is killed; no test asserts "never twice in a row"). Docs: native.md 「タスク」; stdlib.md 「操作の予算」 (the sentence on seeded runs). Gates: Miri; TSan. Review: Fable (`share`, `reclaim_if_due`, the receiver's `transfer_back`).

#### JT-12: `Run streams and child processes natively`

- Work: `Stream` 15, `Exec` 11 (`AsyncParkIo`, `AsyncParkIoUntil`, `AsyncOpReady` are JT-7's code;Its park rows were written at JT-7 [A 8.2]: this unit runs them with real waits (the Miri row script, TSan where the unit has it, the restated tests and the UI files); its Fable reviewer re-reads those rows against the group's rules, and a change to one of them is part of this unit's diff.); H-9's answer 2 at `AsyncOpReady` if it changes nothing `cells` counts for the wait, else the reason in native.md 「VMとの違い」 item 2. Tests: `io::` stand-ins on the test driver; restated `io` (its `Stream` / `Exec` part, one worker). Docs: native.md 「タスク」. Gates: Windows cross clippy; ASan. Review: Fable (lent memory, `RawBuf`, `own_driver`).

#### JT-13: `Run sockets, TLS and signals natively`

- Work: `Net` 19, `Tls` 3 (`AsyncParkSignal` with `Registry::watch` in the registering section is JT-7's code;Its park rows were written at JT-7 [A 8.2]: this unit runs them with real waits (the Miri row script, TSan where the unit has it, the restated tests and the UI files); its Fable reviewer re-reads those rows against the group's rules, and a change to one of them is part of this unit's diff.); the harness honours the clock and signal marks natively.
- Tests: restated `io` (the rest), `signal` (one worker); the injected-driver restatements, merged, the `HoldingDriver` tests among them [A]; the `tls_off` run.
- Docs: native.md 「タスク」; testing.md (the marks natively).
- Review: Fable.

#### JT-14: `Run compute jobs natively`

- Work: `AsyncForkJob` (`fork_cell`), `AsyncTakeJob` (`transfer_back(end, id)`, `retire_worker(id)` under the task's ID), `AsyncDropJob`; `Done::Cell` items.
- Tests: `tasks::compute_` stand-ins; `par::a_join_wait_with_a_compute_and_a_task` [A: here, the later of the `par` unit and this one]; Miri; TSan.
- Review: Fable (`fork_cell`'s `g` and its `SAFETY` citation, 5.3 H-3; `transfer_back` / `retire_worker` under the task's ID).

#### JT-15: `Run pinned tasks and the GUI natively`

- Work: `AsyncStartMainRaw`, `AsyncStartOffMainRaw`, `next_owner(true)`; `gate.rs`; the 5 `Gui` rows; SC-4's error at the first pinned start on a small calling thread; the harness honours the gui marks natively; `eml_native` declares the feature `gui-native = ["eml_rows/gui-native"]` for the `cfg`s of its `tests/gui.rs` and nothing in `src/`, with its `FEATURES` row in `nix/crate-graph.sh`, architecture.md's sentence on which crates declare features, and a line of CI's `gui-native` job that runs `eml_native`'s tests with the feature on the three OSes, so all 21 `gui` tests are restated [A 8.3]; every native UI run and the restated `pinned` / `gui` files reach the run through the 16 MiB helper (H-1).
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
- Tests: `cli::native_runs_at_four_workers`, `cli::native_takes_eml_workers`, `cli::native_opens_the_stub_gui`, `cli::native_takes_eml_gui`, `cli::native_prints_stats`; `native_refuses_workers_other_than_one_and_gui` deleted; `cli::native_clamps_the_first_thread_under_an_unlimited_stack` (the `gui-native` job on Linux: `sh -c 'ulimit -s unlimited; exec eml run --native <file>'` with a pinned task that recurses past 8 MiB ends with the depth error's exit code and message, not with a signal; if the job cannot change the limit, the Architect is told) [A 10.8]; `cli::native_runs_a_deep_pinned_task` (a pinned task recursing past 8 MiB and well under the macOS linked stack passes under `eml run --native --gui stub`: on Linux and Windows it takes the started thread in any build; on macOS the first thread keeps the run and the test holds the `-stack_size` flag and the stack query; a failure on macOS whose cause is the flag or the query stops for the user) **[JT-1: whether such a UI file exists]**.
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
  - The two `rt.sh` rows that are over their stated budgets on the present measure, `slice-short` and `read-all-bytes`, are examined on this machine (the real-time ratio against the reference without valgrind, and where the instructions are); the result goes to the Architect; then either the budget is restated for the measure with its reason in benchmarks.md, or the cost becomes a roadmap item with its number; no budget is changed before that [A 9.5].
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
8. From JT-3 on, when a file with per-OS code or a `build.rs` changed: the cross-target clippy lines of testing.md 「よく使うコマンド」 through `.#cross` for every target that devShell carries; and the unit is pushed and CI's `test` jobs (and `asan` where the code is on its lines) for each OS this machine does not build are green on the commit before the next unit is committed. Two rounds of CI that do not explain a failure seen on one OS only stop for the user. Under 9.3's fallback, a commit held unpushed owes its CI run together with its ruling, and no other unit follows it while that run is owed.
9. A push and one CI run after every Fable-marked unit; a red job is fixed by a follow-up commit, never by a retry.

#### 7.3.2 Standing checks

- K-1: S-15's diff lists only K1 files of units done.
- K-2: S-2's and S-5's greps (from JT-3), S-7's grep.
- K-3: `git --no-pager diff --no-ext-diff --stat <base> -- crates/eml_sched/src` lists nothing before JT-3, `config.rs` from JT-3, `sequence.rs` from JT-3b (the doc comment of `run`, no code line [A 11.1]), and `config.rs`, `sequence.rs`, `core.rs`, `run.rs` from JT-4.
- K-4: on the staged diff, no added Japanese line has a space between Japanese and Latin text or inline code (`.git/nc-keep/sc/ja-space.sh`); a hit judged false is dismissed in the gate record by file and line.
- G-R [A 14.2, adopted per the user's standing rule]: how a row over a bench gate's bound is read. The scripts, the rows and the bounds do not change, and a gate that passes has passed. For a row over the bound: (1) attribute: the per-function difference of instructions between the two sides (builds with line tables, clones of equal path length), and for every function that accounts for more than 1 % of the row's difference how often its body is entered on each side (callgrind); the files are kept under `.git/nc-keep/jt/` and summarised in the commit message. (2) A function's difference is **displacement** only if all hold: (a) no commit between the two sides changes its source, a caller of it on the measured path, or a type whose layout it reads; (b) its body is entered the same number of times on both sides; (c) if it is a libc routine that copies, compares or allocates, its callers also call it the same number of times; (d) one independent sign: the difference is reproduced by a change that does nothing, or it disappears with one code-generation unit, or it lies wholly in libc or in the bench program's own code. Anything else is **work**; if more than 5 % of the row's difference is unattributed, or a criterion cannot be shown, it is work. (3) The row is judged on its work (the measured difference less its displacement) against the unchanged bound. (4) The Steward classifies on the evidence without waiting; each digest lists every displaced row with its amount, the functions, the sign under (d) and the evidence files; work over the bound is a stop for the Architect. (5) On the native gate a row carries at most +1.0 % of displacement, every carried row is attributed again at each checkpoint and at the Close, and a row over the cap goes to the Architect; on `bench/rt-gate.sh` nothing is carried. (6) Section 13.11 lists the displaced rows; the Close's message gives the stage's measured table beside that list. (7) Work in libc that depends on the allocator's or the layout's luck is not classified away: the exposure is removed in our code. (8) `rt-gate.sh` and `native-gate.sh` gain `--displaced 'row=instructions ...'`, `native-gate.sh` its shorter default, and benchmarks.md 「命令の数の測り方」 the paragraph of this rule, in a commit of their own, `Read a failed bench gate by attribution` (bench scripts and one document; Opus implementer, the Steward's review; not a row of 7.1; before or after JT-3c) [A 16]; until then the Steward subtracts by hand and shows the numbers. D-23's sentences on G-R and on the shorter gate ride with the next commit that edits 00.
- K-6 [A 12.1]: every digest of a gated unit states the `empty` row's difference from B (3033068c) in instructions; a unit that would take it past 90,000 tells the Architect before its gate is read (the bound on `empty` is about 120,000 over B for the whole stage; the design's own part after JT-3b is about 30,000 to 40,000: the run sequence, the monitor thread, the main worker's state). The gate is never relaxed and B is never moved to pass.
- K-5: the mutation list: the implementer's report names the mutants tried per new rule and the test that kills each; a hang-only kill is marked.

#### 7.3.3 Sanitizer, Miri and other lines

| Line | Added | Command (local; both Miri settings) |
|---|---|---|
| Miri, `eml_nrt` `exec::` | JT-3 | `cargo miri test -p eml_nrt --lib -- exec::` (joins today's `--lib` line) |
| Miri, `eml_nrt` row scripts | JT-7, widened by each row unit | `... -p eml_nrt --lib -- scripts::`; 120 s `user` per setting, split before 100 s |
| ASan, native task tests | JT-10 | CLAUDE.md's ASan command, `-p eml_native -- --skip fatal::` (existing) and `-p eml_nrt -- --skip fatal::` |
| TSan, native task tests | JT-10 (JT-8 by hand on the stand-ins) | CLAUDE.md's TSan command with `-p eml_nrt --test integration` and the `eml_native` task modules **[JT-1: the module filter, after JT-3's probe]** |
| TSan, `eml_nrt` lib `exec::tasks::` | JT-3c | the TSan command of testing.md 「よく使うコマンド」 with `-p eml_nrt --lib -- exec::tasks::` (CI's seventh `tsan` step). **Rule [A 17.1]: a unit that adds a test with more than one worker adds, in the same commit, the sanitizer line that runs that test, and its report names the line.** |
| stress | JT-17 | `cargo nextest run -p eml_cli --release --run-ignored only -E 'test(stress::par_at_eight_workers_checked)'` **[JT-1: the crate that holds it]** |
| native gate | JT-3 on, units that change native code or a run path | `bench/native-gate.sh <JT-1b>`: 00 §D D-21 (f) as restated by D-23, `Ir` under valgrind, B = JT-1b's commit. JT-3b's own gate runs as D-21 (f) is written. From the next gate on, if JT-3b's report shows no gated row spreading over 0.05 % in three passes: one pass of B and one of HEAD; a row over +0.5 % is re-measured in three alternating pairs, and if its median stays over, over the 15 rounds, failing if it stays over (approved by the user in advance, 2026-12-02; in force from JT-3c; `bench/native-gate.sh`'s default and benchmarks.md follow in `Read a failed bench gate by attribution`; until that commit the Steward passes `1` as the pair count) [A 11.5, 16] |
| `eml_rt` gate | once: `Reserve a page's block list before filling it`, its own commit before JT-3b, followed by `Keep the pin path live in the runtime benches` (the three runtime bench programs pin one page after the measured case, so that they contain the large-object free path that `eml` ships; bench code and one finding of benchmarks.md 「所見」; Opus review) [A 13, 14.3: the reservation first, then the pin; each gate read by G-R], and by `Let a HostRef flush its host` (the second and last change to `eml_rt` admitted for JT-3b) [A 15.2]; none is a row of 7.1 (`Pages::blocks_in` reserves once; no change to its `requires` / `ensures`, no new trust item; `eml_rt`'s full gate; Fable review) [A 12.3]; otherwise never expected: a need is an escalation | `bench/rt-gate.sh <the commit before the change>` |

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
| VM tests not restated | 13.1's class column ("not restated"; counted in 7.4.4's column N) | none now | deleted with their files at VR-2 |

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
| 9c | `eml_native` `machine::fatal::a_stop_bit_stops_at_the_next_entry` | `crates/eml_native/tests/machine.rs` | JT-3b | the expected message `interrupted in entry$main` becomes `interrupted in <native code>`, and the test is renamed `a_stop_bit_set_before_the_run_stops_it_before_any_code`: the loop takes a stop before it opens the root item, no code has run, and native code names a function only where it knows a code address (native.md 「VMとの違い」 item 4). Approved by the user on 2026-12-02. A new test keeps the cover with compiled code: `machine::fatal::an_interrupt_during_the_run_names_the_function_at_its_safepoint` (the test's host raises the interrupt from its write; no timing), if the helpers can inject such a host [A 10.2] |
| 9d | withdrawn [A 18.1]: no stub is defined, so `machine::symbols_cover_adapters_and_helpers` keeps its expectation |  |  |  |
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

Counts by JT-1 (a) (13.1): R restated natively, J left to `jit-repl`, N not restated (with the reason per test in 13.1). The "Unit" column is this plan's as approved; where JT-1's classification places tests elsewhere, the last column says so and 13.10 holds the item (recorded, not applied).

| VM file | Tests | Native file (final) | Unit | R | J | N | Restated by unit (13.1) |
|---|---|---|---|---|---|---|---|
| `run.rs` | 20 | `vm_run.rs` | JT-3 (sync), JT-10 | 14 | 0 | 6 | JT-10 14 (JT-3 or JT-10: 13.10) |
| `api.rs` | 33 | `vm_api.rs` | JT-10, JT-13 (2 `with_driver`), JT-17 | 17 | 2 | 14 | JT-10 4, JT-12 2, JT-13 10, JT-17 1 (13.10) |
| `tasks.rs` | 29 | `tasks.rs` | JT-10 | 29 | 0 | 0 | JT-10 25, JT-14 4 (13.10) |
| `roots.rs` | 8 | none (0 restated) | JT-10 | 0 | 7 | 1 | none (13.10) |
| `par.rs` | 19 | `par.rs` | JT-8, JT-17 | 9 | 0 | 10 | JT-8 9; no test at N > 1 (13.10) |
| `chan.rs` | 17 | `chan.rs` | JT-11 | 17 | 0 | 0 | JT-11 11, JT-17 6 |
| `io.rs` | 41 | `io.rs` | JT-12, JT-13 (8 `with_driver`), JT-17 | 41 | 0 | 0 | JT-12 1, JT-13 26, JT-17 14 (13.10) |
| `signal.rs` | 11 | `signal.rs` | JT-13 (1 `with_driver`), JT-17 | 10 | 0 | 1 | JT-13 5, JT-17 5 |
| `pinned.rs` | 34 | `pinned.rs` | JT-15 | 32 | 1 | 1 | JT-15 22, JT-17 10 |
| `seat.rs` | 9 | `seat.rs` | JT-15 (1 `with_driver`) | 2 | 1 | 6 | JT-15 2; the `with_driver` test not restated (13.10) |
| `eml_rows/tests/gui.rs` | 21 | `gui.rs` | JT-15 | 21 | 0 | 0 | JT-15 17, JT-17 4 (four `gui-native` tests: 13.10) |
| `ffi.rs` | 34 | `ffi.rs` | JT-16 (1 `with_driver`) | 29 | 3 | 2 | JT-16 26, JT-17 3 |
| `ffi_abandon.rs` | 12 | `ffi_abandon.rs` | JT-16 | 10 | 2 | 0 | JT-16 6, JT-17 4 |
| `workers.rs` | 34 | `workers.rs` | JT-17 | 23 | 4 | 7 | JT-17 23 |
| total | 322 | 13 files | | 254 | 20 | 48 | of the 254: 70 at N > 1 (all JT-17), 32 `fatal::`; 84 of the 322 real-time in the original |

Final names (JT-1 (a)): none collides with the existing `crates/eml_native/tests/{abi, abort, apply, calls, c, checked, clif, data, effects, evidence, machine, placement, raise, rc, reuse, rows, unsupported}.rs`, `common/`, `ir/`. `io.rs` keeps its name and `io::child_main` its path (the `Exec` tests start the test binary with `--exact io::child_main`); `par.rs` also holds the CLIF pin `par::the_sequence_has_no_unwind_point`. The source counts per file match this table's "Tests"; the Linux `cargo nextest list` shows 318 (13.10).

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
| `src/lib.rs` (`Loaded` gains the start function's index; `run_recovering` / `run_entry` start the `Task` on it with `keep_result`; `entry_body` runs the entry with the handle in slot 0; the plumbing between them inside the file: `Start`, `run_scheduled`, `EntryArgs`, `Then`) [JT-1 (h), 13.8] | K1-b | JT-2 |
| `src/vm.rs`: one comment at the `AsyncRootStart` arm ("translate calls it only from the entry function"), no code line [A 8.1] | K1-b | JT-2 |
| `src/lib.rs` (`run_recovering`: the refusal of an entry whose parameters are not what the run passes; a soundness gap behind `Trusted::new`, found at JT-2, decided by a Fable advisor and the Architect) and `tests/machine.rs` (its regression tests) [A 9.2, 9.3] | K1-d | JT-2 |
| `tests/miri/blocking.lir` (the text `miri::a_blocking_call_runs_on_the_test_driver` and `miri::a_blocking_call_lends_a_large_array_on_the_test_driver` run; its checker `tests/miri.rs` does not change) [JT-1 (h), (f), 13.6] | K1-a (expected value) | JT-2 |
| `src/lib.rs` (the `Finished` literal: three zero fields) | K1-a | JT-3 |
| `tests/spawns.rs` (the site list) | K1-a (expected value) | JT-3, JT-18 |
| none: no file under `crates/eml_vm` pins a window message (`tests/structs.rs` and `tests/miri/blocking.lir` hold `prim yield_to` statements, not messages) [JT-1 (f), 13.6] | (none) | JT-6 |
| `tests/bench.rs` (`bench/atomic.em`'s pin) | K1-e | JT-20 |

### 7.5 Soundness points and what holds each

| # | Point | Held by |
|---|---|---|
| P-1 | the borrow pattern of `with` / entry / `with` | H-2's rule; Miri `exec::`; the placement tests; Fable at JT-3 |
| P-2 | `ctx.runtime` is this run's `Worker` | one setter and one clearing site |
| P-3 | nothing fallible in `on_worker` outside `run` | review at JT-3; `end::` |
| P-4 | constants and slots before any code | the start barrier; review |
| P-5 | the end checks see every heap | `end::a_leak_in_a_peers_heap_is_reported` |
| P-6 | a panicked worker's heap is never read or dropped | `end::fatal::an_entry_panic_reads_nothing` (nothing is flushed, and a `Foreign` object left in that heap never has its destructor run) |
| P-7 | the `cells` contract per row (C1 to C4, JG-6, JG-7) | the row checklist in every row unit's review; Miri scripts; `eml_sched`'s placement rules over `eml_nrt` |
| P-8 | a published value reaches no evidence that needs a positive rc: `g` of `fork`, `g` of `fork_cell`, the end of a `Done::Join` item | object-model.md 「evidence の3つの物体」 (the verifier's rule), cited in the three `SAFETY` comments; Fable at JT-8 and JT-14 |
| P-13 | the root's `Task` between the two root items | H-11: one reference, held by worker 0's `Worker`, never crossing a thread; Fable at JT-2 and JT-3 |
| P-9 | the lend of blocking C | T16's two rules; ASan; the checked byte compare |
| P-10 | fast code and an address word | the verifier rule; `TypeRow.address`; Fable at JT-6 |
| P-11 | isolation across workers | checked-mode audits; the stress test. TSan and ASan do not see generated code (testing.md says so) |
| P-12 | the N-worker stop path through `eml_fatal` | plain runs; TSan only if JT-3's probe passes |

Review checklist for every unit that adds `unsafe` [A 16]: each function, private ones included, whose `unsafe` block relies on a parameter or on state the caller sets up is an `unsafe fn` with a `# Safety` section, and each of its call sites names the clause it relies on.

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
| docs/implementation/benchmarks.md | the measure and all tables; 「ネイティブの数値」 | JT-1b; JT-20, JT-22 |
| docs/implementation/status.md, docs/future/{native, multicore, roadmap}.md | | JT-6, JT-20, JT-21, JT-22 |
| CLAUDE.md, `nix/crate-graph.sh`, `.github/workflows/ci.yml` | pointers, tables, lines | the unit that changes the fact |

vm.md is untouched (DIR-13, K1): not for the root split, not for `Finished`'s three fields, not for Q-2 (native only) [A]. `Start jit-tasks` waits for the docs-trim merge, which edits testing.md, architecture.md, roadmap.md and CLAUDE.md.

## 9. Execution flow (the Steward drives; the orchestrator relays)

### 9.1 Per unit (the Steward drives)

1. The Steward writes `.git/nc-keep/jt/JT-<n>-brief.md` from 7.2 (work, tests, docs, completion, the JG-n in force, section 6, the unit's soundness points of 7.5, "This machine"). A brief for a Fable-marked unit that differs from the plan's Work line in more than tooling goes to the Architect first. The Steward checks `ps` for cargo, `git status` and `git stash list`, then starts one implementer in the main working tree: `ecoskills:implementer` on Opus. One agent that builds at a time.
2. The implementer works test-first, runs G items 1 to 3 and the unit's own lines, stages, and reports: the red step, commands with results, the mutation list, that the Japanese was written with the `natural-japanese` skill (and the lint's result), every place it wanted something `eml_sched` does not give, open questions. It does not commit.
3. Gates: a gate runner (`general-purpose` on Sonnet; it runs and records, and fixes nothing) runs G in full and the standing checks. Its only source of commands is `.git/nc-keep/jt/gates.md`, which holds every line as the exact string that runs on this machine. It writes `.git/nc-keep/jt/JT-<n>-gates.md` (each command, its exit status and totals, and the party that ran it: this machine, or the CI job) and keeps each command's raw output beside it. The Steward reads it; a line that cannot run here is run by CI and named so, never waived.
4. Review on the staged diff by a fresh agent that is given the diff, the plan sections and the brief, and not the Steward's conclusion: `ecoskills:reviewer` on Opus for 7.1's "Opus" units, `ecoskills:reviewer` on Fable for the Fable-marked units; then the Steward. No unit is reviewed only by the agent that drove it. Findings go to `.git/nc-keep/jt/JT-<n>-review.md`; the Steward judges each (accept, modify, reject with the reason). A soundness finding of any reviewer, accepted or rejected, goes to the Architect at once, and no fix for it is settled before a Fable advisor (`ecoskills:advisor` on Fable) or the Architect has answered. Accepted findings are fixed by a fresh implementer (Opus; Sonnet only when the fix is specified exactly and touches no `unsafe` code), and the fix is reviewed by a fresh reviewer of the unit's class, by Fable for a Fable-marked unit and for any fix to `unsafe` code or to a soundness finding. A soundness finding the Steward rejects stays in the file marked `rejected`; the Critic and the Architect read every such entry at the next checkpoint.
5. The Steward commits (`git commit -F`, the session's trailers), adds the row to `log.md`, and pushes `plan/jit-tasks` after a Fable-marked unit, after one that 7.3.1 item 8 names, after JT-1, JT-1b and JT-10, then dispatches CI (`gh workflow run CI --ref plan/jit-tasks`) and reads its jobs. A dispatch waits for the previous run on the branch to end (CI cancels a run in progress on the same ref). The Steward never pushes or merges `main`.
6. The Steward appends the unit's digest to `.git/nc-keep/jt/digest.md` (at most a page): the unit and its commit; the reviewer's findings with the verdict on each, every rejected one with its reason; every place the implementer wanted something `eml_sched` does not give; every new `unsafe` block's contract clause; files touched outside 5.4; the gates, by whom, with results; the count of unit commits against 25; what is owed (`owed.md`); the amendments applied since the last digest. The orchestrator relays it to the Architect, who answers "no objection" or a ruling before the next Fable-marked unit starts.

Sonnet is used only for work a brief specifies exactly: gate runs, mechanical renames, a restatement checked against its original, table filling, applying an amendment's exact text. A unit of 7.1 is never implemented by Sonnet and never reviewed by Sonnet.

The Steward's state is in files (`log.md`, `digest.md`, `owed.md`, `amendments.md`, the briefs, reviews and gate records), so a fresh Steward resumes from them and this plan.

### 9.2 Checkpoints

CP-0 after JT-8, CP-A after JT-15, CP-B after JT-17, the Close at JT-22. Order: fixes, the Critic, fixes, the full G and CI, then the Architect on that tip. The Steward prepares the tip and the record; the orchestrator launches the Critic and the Architect and relays their findings; the Steward answers each finding and has the accepted ones fixed as in 9.1. The full G of a checkpoint: `cargo nextest run --no-fail-fast` (alone on the machine; its time here is the one JT-1 records in `.git/nc-keep/jt/log.md`); every Miri line in both settings; every TSan and ASan line; `cargo verus verify` of `eml_rt` and `eml_steps` after `cargo clean -p` (a cached run prints only "Finished"); the stress line once it exists; the native gate against JT-1b; the ledger pass. Each writes `.git/nc-keep/jt/cp-<x>.md`, and `handoff/jit-tasks` is refreshed from `.git/nc-keep/`.

### 9.3 Review cadence

- Fresh Fable on the staged diff: the 14 Fable-marked units of 7.1 (15 if JT-3b is split).
- Opus on the staged diff, then the Steward: JT-1, JT-1b, JT-3a, JT-5, JT-10, JT-18, JT-19, JT-20, JT-21.
- The Critic: this plan's amendment set at Start, CP-0, CP-A, CP-B, JT-22 (whole branch).
- The Architect: every digest; CP-0, CP-A, CP-B, JT-22; 9.6; its own sampling of the `unsafe` of JT-3b, JT-8 and one unit between each later pair of checkpoints.
- Fable limit (user, Q-3 (a), with the Architect's detail; the Steward, the Critic and the Architect are all Fable). While the Steward is out, whoever carries on is an Opus session and follows these rules and no others:
  - (i) "A unit whose review column has no Fable mark may be committed on its Opus review with the Steward's ruling owed. It is committed locally and not pushed; the owed ruling is a listed item; at most two units are outstanding that way; the Steward's findings land as follow-up commits. A unit marked Fable does not start." The list is `.git/nc-keep/jt/owed.md`.
  - (ii) "Only the next unit in order runs. No unit runs ahead of an unfinished one, and no partial unit is left in the tree."
  - (iii) "No checkpoint (CP-0, CP-A, CP-B, Close) passes while a ruling is owed or while its Critic or Architect is out, and no unit after a checkpoint starts before it has passed."
  - Gate runs continue. Opus never reviews in place of Fable (CLAUDE.md's soundness rule). In practice the fallback covers JT-1b, JT-3a, JT-5, JT-10 and JT-18 to JT-21, each only when it is the next unit; no unit that reads the bench gate starts before JT-1b's owed ruling; a unit that 7.3.1 item 8 names is not followed by another unit while its CI run is owed.

### 9.4 Mid-stage re-examination and amendments

At CP-0 the Steward re-reads JT-9 to JT-15 against section 13 and what JT-3 to JT-8 built; at CP-A, JT-16 to JT-22. Every amendment to this plan is listed in `.git/nc-keep/jt/amendments.md` before it is applied: the section, the old and new text, and its class: (t) tooling or wording, (d) touching section 5, 7.4, 7.5 or a JG-n, (u) touching section 11 or 9.7. A (t) item is applied and listed; a (d) item is applied after the Architect's answer; a (u) item after the Architect's answer and the user's. A (t) item the Architect finds to be (d) is reverted until ruled.

### 9.5 Artefacts

Briefs, reviews, checkpoint records, gate outputs, the digest: `.git/nc-keep/jt/`. JT-1's tables are section 13 of this plan. Planning records stay in `.git/nc-keep/jt-plan/`; the copy of this plan there is kept `cmp`-equal to the committed file. The Steward runs `git stash list` and `git status` before starting the next agent and never starts two agents that build. One cargo, Miri, sanitizer, Verus, valgrind or bench process on the machine at a time; no `docs/` edit while a full run is going (tests read `docs/`). `git diff --no-ext-diff` always; `command ls`.

### 9.6 Escalate to the Architect (stop the unit; the Steward writes the question to `.git/nc-keep/jt/` and the orchestrator relays it)

A JG-n or S-n cannot be met as written; a frozen item of `eml_sched` changes or a third item is wanted beside A-1's two; `cells.rs`, `park.rs` or a kernel of `eml_steps` needs a change; a restated test needs another expected value natively (K2's stop rule); the VM cannot pass the start function's result to the entry by changing its run entry only; the new window rule rejects LIR today's passes emit; the pointer rule cannot be kept or its Miri test cannot be written; a new trust row, crate edge beyond 7.2's, feature, `unsafe impl` or `surface.rs` `Reason`; a file enters or leaves 5.4; `eml_vm` needs a change no K1 clause covers, or vm.md must change; a need to change `eml_rt`; a ledger row would become "dropped"; the multi-worker wave needs a scheduler change; the settle table gains a row; a soundness finding of any reviewer; a gate that cannot run here and that no CI job runs; a unit about to be split, merged or reordered; a gated bench row whose spread passes 0.1 %; a bench total over a day; a question that would need a record left on the first machine.

### 9.7 Stop for the user

A push to `main` and the merge; a kind 1 or kind 2 test change outside 7.4; a major soundness problem (a Fable advisor first); a disagreement between the Architect and the Steward; more than 26 unit commits (7.1's rows, 24 with JT-1b, one more if JT-3b is split and one more if JT-7 is split, each by 7.2's rule; fix and checkpoint follow-ups and the one tooling commit of section 6 do not count); fewer than half of the `run/async/` files with `reorders > 0` at the Close; the manual GUI check on Windows with the native backend fails on the started thread (H-1 (b)); two rounds of CI that do not explain a failure seen on one OS only; `cli::native_runs_a_deep_pinned_task` failing on macOS because of the flag or the query; an existing test that exceeds the 1 s rule on this machine; a disagreement between the Architect and the Steward after one exchange.

## 10. Risks and open items

| Item | Default |
|---|---|
| JT-1's matrix shows the entry wrapper or a std wrapper reaches a later group's row | the Steward reorders JT-9 to JT-15; `par` stays JT-8; no user stop |
| JT-7 or JT-13 exceeds a reviewable diff (about 1,500 lines without tests) | JT-7: split as 7.2 says (JT-7a / JT-7b, both Fable; approved); JT-13: a split stops for the user |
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

Answered by JT-1 (evidence in 13.7; the items for the Architect and the Steward in 13.10):
1. Classification: 254 restated, 20 `jit-repl`, 48 not restated; 13 native files, no `roots.rs` (7.4.4, 13.1); 101 rows, one unit each, `AsyncCancelRaw` at JT-9 PROPOSED (13.9).
2. Matrix: ten park rows sit in every program that loads `Std.Async`, so no task-row UI file turns on before JT-13 in this order; P1 (those eight rows to JT-7) PROPOSED; JT-9 to JT-15's order confirmed, order B an option (13.2, 13.10).
3. Yes: `yield_now` is counted in `RunStats.parks` (the registry's `ready`; `yield_now.em` gives `parks=15` for 12 yields and 3 awaits); H-9's second number stays.
4. `crates/eml_vm/src/lib.rs` alone; yes for the code, but vm.md goes false in up to six sentences: a question to the Architect (13.8, 13.10).
5. No LIR that today's passes emit is rejected (high confidence by reading; checked on every program once JT-6 adds the rule); 11 `eml_lir` tests pin the three messages built on `crosses` (13.6).
6. Default kept: a held argument reaches its entry as any `obj` (held changes the Kind rule, not the Repr).
7. 64 MiB (`-Wl,-stack_size,0x4000000`) in `crates/eml_cli/build.rs`, beside its MSVC `/STACK:8388608`; the MSVC default reserve is 1 MB.
8. Default kept: SC-4's text (not in the tree yet; JT-3 writes it with its test).
9. Default kept: the TSan filter waits for JT-3's probe (a proposal in 13.7); the stress test is `eml_cli`'s.
10. `the_worker_stack_is_reserved` kept on worker 0 of a separate run; the VM's `exit` gives the counts at the stop with no end check, as row 3 of the settle table; pinned by `run/async/exit_in_task.em` and `run/async/run_on_main_exit.em`.
11. Dev-edges need no `crate-graph.sh` row; `eml_sched`, `eml_gui`, `libc` are needed beside `eml_io` and `eml_rows` (13.10); `mem.rs` re-exports `IoDriver` (one `REEXPORTS` row) [I].
12. 10 UI files run pinned tasks and none recurses deeply (JT-18 writes its own program; about 500,000 levels [I]); one test pins the VM's collect inside a task and is VM-only (13.9).
13. Yes: E0004 ends the command before `link_program`, with `--load-only` too (read in `eml_cli/src/main.rs` and run).

## 11. User decisions

Decided 2026-12-01:
- Q-1 (a): one stage of 22 units; checkpoints CP-0 after JT-8, CP-A after JT-15, CP-B after JT-17, then the Close.
- Q-2 (d): `eml run` starts one large-stack thread as the calling thread where the toolkit does not need the process's first thread, plus the macOS link flag (`-stack_size`) for the first thread there.
- Q-3 (a): when the Fable limit is reached mid-stage, Opus continues the units not marked Fable and all gate runs; Fable-marked units and Fable reviews wait.
- Benchmarks (2026-12-01, second machine): the scripts are ported to Linux, this machine is the one of record, D-21 (f) is restated (D-23), every table is re-measured at JT-1b, a 23rd unit approved with it. The restatement, verbatim in D-23: "D-21 (f) is restated (user, 2026-12-01, the second machine). The native gate's measure is valgrind's instruction count (`Ir`, cachegrind without cache or branch simulation) on Linux, as `bench/native.sh` reads it, in place of macOS's `instructions retired`; the bench scripts run on Linux only. The machine of record of docs/implementation/benchmarks.md is the Linux x86_64 development machine, and every table of 「今の数値」 and 「ネイティブの数値」 is re-measured on it by `jit-tasks` JT-1b. In `jit-tasks`, B is JT-1b's commit, whose `crates/*/src` and `std/` are the stage base's; from the next stage on B is the stage's base. The pairs, the rounds and the +0.5 % bound stand, as do `bench/rt-gate.sh`'s."
- Japanese (2026-12-01, second machine): written with the natural-japanese skill, without PLaMo.
- The chain of supervision (2026-12-01): the Architect supervises the Steward; the Steward drives the execution with Opus and Sonnet agents (section 9).
- The conditional split of JT-3b into JT-3b / JT-3c (2026-12-02): approved on 7.2's condition. The conditional split of JT-7 into JT-7a / JT-7b (2026-12-02): approved when its diff is too large to review whole; 9.7's limit is 26 unit commits; a further split stops for the user.
- Trailer (2026-12-02): from the tooling commit on, every commit ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; the two commits before it keep theirs.
- Standing: N-5 (a) (CI runs an `#[ignore]` test only on a line listed in testing.md); K1, K2; no push to `main` without asking.

### Decisions the user approves with the plan

1. **00 §D D-10 (b), restated (Y-15).** The root split keeps the `Task` handle as a value: `root$main ()` returns it, `entry$main t` takes it, the engine holds it between the two calls, and the rows `root_start` / `root_result` keep their signatures. Alternative not taken: `root_result ()` without the handle, which changes two row signatures, `std`, the held-argument list and two VM arms.
2. **Native code does not collect inside a running task; the VM does (Y-14, a fifth item of 「VMとの違い」).** Visible consequences [A]: (i) a worker inside one item takes no forwarded operation, completion or relayed signal until the item ends; with another worker asleep that worker collects; with one worker, or every worker inside an item, they wait; (ii) Ctrl-C with a signal waiter during one long computation at one worker: on the VM the first signal reaches its waiter at a safepoint; natively it waits, and a second signal of the same kind ends the process at once (buffered output is lost, as stdlib.md already says of that exit); (iii) I/O latency: a task whose stream is hosted by a worker inside a long item waits for that item. Alternative not taken: a collect at the native safepoint, which is a second place where the loop's steps run (DIR-4) and needs `collect` given to the engine.
3. **Q-2's refinements [A].** The large-stack thread is native only (the VM's `eml run` stays on the first thread). It is not used on macOS, not on Linux with the native Qt backend (the first thread keeps the run with its smaller stack; the docs say so), and on Windows with the native backend only after a manual GUI check, whose failure stops for the user. A pinned task's depth is a few MiB wherever the first thread keeps the run.
4. **Q-3's refinements [A].** While Fable is out: a non-Fable unit may be committed locally on its Opus review with the Steward's ruling owed, at most two outstanding, not pushed; only the next unit in order runs; no checkpoint passes while a ruling is owed or Fable is out.
5. **The test changes of 7.4**, kinds 1 and 2, and the K1 table 7.4.6 (the only VM files the stage touches).
6. **JT-2 is Fable-reviewed** (14 Fable-marked units) and **JT-3 is two commits by default**; the stage stays 22 units, and the user stop is at more than 25 unit commits.
7. **The seed budget natively (H-9; reworded on the user's yes to the Architect's deep-dive A-1, 2026-12-01):** native seed runs cover the ready-queue order, the yields std already has on a row's answer (the channel fast paths at `reserve_send` / `reserve_recv`, and the `Std.Net` waits at `op_ready` if JT-12 finds it changes nothing `cells` counts), and the checkpoints a program writes itself; a run without a seed is unchanged; the VM's preemption inside an entry has no native counterpart.

## 12. Changes to other plans (committed by JT-1)

| File | Change |
|---|---|
| `2026-11-17-jit-repl.md` | "`jit-tasks`:" received item: the merged seat exists natively for injected-driver runs; `eml_nrt::run` honours `config.seat`; the session opens it with `Workers::session`. Add: the transcript `async/counter.repl` natively is this stage's (Y-12). Add: `Scripts::lending`, `Workers::session` with no production caller at `Close jit-repl` are deleted there [A-6] |
| `2026-11-17-vm-retire.md` | VR-2's file list follows 7.4.4's native names; the helper module `vm_names.rs` is renamed or folded at VR-2; `task_rows!`'s rows move into `extern_rows!`'s `task` group when `eml_rows` merges into `eml_nrt` (RA-12) |
| `2026-11-22-native-prof.md` | `Signs::stack` exists from JT-4 with its "not set" form; the sampler is its first production reader |
| `2026-11-17-sched-proofs.md` | none |
| 00 §D | D-23 (JT-1) |
| direction.md | already carries DIR-9's exception, RA-16's rule, RA-17 [A]; the Architect's file, not edited by a unit |

## 13. Appendices (JT-1's tables)

JT-1's tables, committed so that a later unit reads them without `.git/nc-keep/`. A unit order or row set marked `PROPOSED` is a proposal for the Architect and the Steward: 7.2 is not reordered and 5.3 is not changed by this section (13.10 lists what is open). Tags inside the tables: [V] read or derived from the tree at `<base>`, [I] inferred.

### 13.1 The classification of the 322 VM tests (JT-1 (a))

Source: JT-1 (a): the classification of the 322 VM tests (the working file under `.git/nc-keep/jt/`, copied whole; its headings demoted).

Read at f1f843d2 (branch `plan/jit-tasks`, JT-1 part 2). Every test read in its file: its body, the helpers it calls and the program it runs. Nothing was run natively. Tags: a cell or note marked `[I]` is inferred (from the spec and the code read, not from a run); everything else is derived from the test's text.

Throwaway files (`.git/nc-keep/jt/work/p2/`): `extract.py` (finds every `#[test]` with its module path and line range), `tests.json` (its output), `classes.py` (the hand classification, one entry per test), `render_a.py` (checks that every test has exactly one entry and renders the tables below), `nextest-list.txt` (`cargo nextest list -p eml_vm -p eml_rows`), `nextest-list-rows-gui.txt` (`cargo nextest list -p eml_rows --features gui,tls`).

#### Rules applied

- By construct (the plan's JT-1 (a)): a `Machine::new(..)` / `execute` that loads and runs one program is restated on `NativeMachine` (through `execute_native` or the native `with_driver`); `Machine::extend`, session roots (`root_get` / `root_set`, `run_lir_merged`), recovery, `run_shown` and a merged `Machine` at N > 1 are `jit-repl`; `with_driver` is restated at one worker in the merged seat (the 13 sites of the plan, all found: api.rs 449, 552; ffi.rs 528; io.rs 384, 436, 610, 660, 1001, 1065, 1071, 1794; signal.rs 310; seat.rs 68); `placed` / `placed_jobs` are read as `claims` or as what the job did (`[I]`: that native `claims` count what these tests mean), or the test is not restated; `preemptions`, `Seeded` preemption and `Seat` internals are not restated.
- Also not restated (the plan's "not restated: reason"): a test that runs no program (type properties, `RunConfig` builders, `RuntimeError` methods), a VM disassembly, a VM `CodeBase` check, a test that pins `Limits.max_depth` (native.md 「VMとの違い」 item 1), a test whose expected error names a function where native code names `<native code>` (item 4), the VM-only collect of (i), and two tests whose native twin already exists with the same name and program (`checked::`). Seeded tests that read only schedule-free fields are restated (native runs take a seed through `Standard::of`, JT-3); a seeded test about preemption is not.
- Unit: the unit 7.4.4 gives the file, except that a test runs at N > 1 goes to JT-17, and a test whose program reaches a row of a later unit goes to that unit (4 `tasks.rs` tests call `Async.compute`, JT-14; marked `[I]` because the rows were read from the program's text, not compiled). `run.rs` (all 20 tests synchronous) is placed at JT-10, the unit whose Work restates it; 7.4.4 also names "JT-3 (sync)" for it, and JT-3's Work does not list it: open question 1.
- N: the `Limits.workers` the original sets (or `1` by default). A test that runs at both 1 and N workers is N > 1. A pinned or GUI run at `workers = 1` has two threads (worker 0 and the main worker) and is `1` here.
- `fatal::` (section 6): a restated run that ends early (error, stop, interrupt, `exit`) at N > 1, or through an entry's error at one worker. At one worker an uncaught fault, `panic`, safepoint stop or the root's failure is recorded by an entry (`worker::record`, native.md 「externの失敗」 step 4) and ends through `eml_fatal`, so it is `fatal::`; a leak found at the end, an `exit` (unwound normally), a `Deadlock`, and a stop the loop takes while every task waits are not (`[I]` where the note says so). An `exit` or error in a pinned run at `workers = 1` is marked `fatal::` `[I]`: two threads run.
- Real time: the original runs on `Clock::Real` (or a real-clock helper: `run_real*`, `run_on_files`, `run_exec`, `machine()` of `ffi_abandon.rs`), or waits on wall time (`thread::sleep`, `Instant`, `recv_timeout` watchdogs). 7.4.5: the restatements of these are the only real-time tests the stage may add.

#### Counts per file

Plan = the plan's 7.4.4 column. `nextest list` = the Linux listing at f1f843d2: `api.rs` lists 32 (its `a_stream_open_of_a_device_fails_at_once` is `cfg(windows)`); `gui.rs` needs `--features gui` (default features list `gui_off::` instead) and lists 18: of its 21 source tests, the three backend tests are `cfg(gui-native)` per OS and `a_failed_backend_creation_fails_each_run_and_lowers_the_holds` is `cfg(not(gui-native))`, so a Linux build with `gui-native` lists 18 too (the Qt test in place of that one). Every source count matches the plan's; no count was adjusted.

| VM file | Tests (source) | Plan | `nextest list` (Linux) | Restated | `jit-repl` | Not restated | Restated by unit | of them N > 1 | of them `fatal::` | Real time (all classes) | Native file |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `crates/eml_vm/tests/run.rs` | 20 | 20 | 20 | 14 | 0 | 6 | JT-10 14 | 0 | 3 | 0 | `vm_run.rs` |
| `crates/eml_vm/tests/api.rs` | 33 | 33 | 32 | 17 | 2 | 14 | JT-10 4, JT-12 2, JT-13 10, JT-17 1 | 1 | 1 | 14 | `vm_api.rs` |
| `crates/eml_vm/tests/tasks.rs` | 29 | 29 | 29 | 29 | 0 | 0 | JT-10 25, JT-14 4 | 0 | 2 | 0 | `tasks.rs` |
| `crates/eml_vm/tests/roots.rs` | 8 | 8 | 8 | 0 | 7 | 1 |  | 0 | 0 | 0 | (none) |
| `crates/eml_vm/tests/par.rs` | 19 | 19 | 19 | 9 | 0 | 10 | JT-8 9 | 0 | 3 | 0 | `par.rs` |
| `crates/eml_vm/tests/chan.rs` | 17 | 17 | 17 | 17 | 0 | 0 | JT-11 11, JT-17 6 | 6 | 0 | 0 | `chan.rs` |
| `crates/eml_vm/tests/io.rs` | 41 | 41 | 41 | 41 | 0 | 0 | JT-12 1, JT-13 26, JT-17 14 | 14 | 1 | 12 | `io.rs` |
| `crates/eml_vm/tests/signal.rs` | 11 | 11 | 11 | 10 | 0 | 1 | JT-13 5, JT-17 5 | 5 | 3 | 11 | `signal.rs` |
| `crates/eml_vm/tests/pinned.rs` | 34 | 34 | 34 | 32 | 1 | 1 | JT-15 22, JT-17 10 | 10 | 5 | 13 | `pinned.rs` |
| `crates/eml_vm/tests/seat.rs` | 9 | 9 | 9 | 2 | 1 | 6 | JT-15 2 | 0 | 0 | 1 | `seat.rs` |
| `crates/eml_rows/tests/gui.rs` | 21 | 21 | 18 | 21 | 0 | 0 | JT-15 17, JT-17 4 | 4 | 1 | 2 | `gui.rs` |
| `crates/eml_vm/tests/ffi.rs` | 34 | 34 | 34 | 29 | 3 | 2 | JT-16 26, JT-17 3 | 3 | 2 | 13 | `ffi.rs` |
| `crates/eml_vm/tests/ffi_abandon.rs` | 12 | 12 | 12 | 10 | 2 | 0 | JT-16 6, JT-17 4 | 4 | 4 | 12 | `ffi_abandon.rs` |
| `crates/eml_vm/tests/workers.rs` | 34 | 34 | 34 | 23 | 4 | 7 | JT-17 23 | 23 | 7 | 6 | `workers.rs` |
| total | 322 | 322 | 318 | 254 | 20 | 48 | | 70 | 32 | 84 | |

#### Where the classification differs from what 7.4.4 expected (reported, not adjusted)

1. `roots.rs`: 7.4.4 has 8 tests -> native `roots.rs` at JT-10. All 8 use session roots (`run_lir_merged`, or `extend` with recovery in `run_inputs`) or a disassembly: 7 `jit-repl`, 1 not restated, 0 restated. No native `roots.rs` this stage.
2. `par.rs`: 7.4.4 names JT-8 and JT-17. Every `par.rs` run is at one worker (`Limits::default()`), so JT-17 gets none from it; 6 of its 19 tests pin `max_depth` and are not restated (open question 2).
3. `seat.rs`: 7.4.4 has "JT-15 (1 `with_driver`)". The site (seat.rs:68) is `a_separate_machine_refuses_an_injected_driver`, which has no native form (the native seat follows from `with_driver`, H-1): not restated. Restated: 2 of 9.
4. `tasks.rs`: 4 tests reach the job rows (`Async.compute`) and go to JT-14, not JT-10 `[I]`.
5. `api.rs`: two `Std.Stream` tests on the real clock go to JT-12, a unit 7.4.4 does not name for `api.rs`; one test runs at 1 and 4 workers (JT-17).
6. `io.rs`: its one-worker `Std.Stream` tests all run on an injected driver (`FileWatch`, `with_driver`), so they go to JT-13 with the other injected-driver restatements; its `Std.Exec` tests all run at 4 workers (JT-17). JT-12 restates from `io.rs` only `io::child_main` (the child process of the `Exec` tests, a `#[test]` that returns at once without its variable). JT-12's "restated `io` (its `Stream` / `Exec` part, one worker)" is therefore empty but for that helper; JT-12's restated tests are `api.rs`'s two `Stream` tests.
7. `ffi_abandon.rs`: H-5's ASan test `ffi_abandon::a_call_the_run_abandoned_still_reads_its_lent_argument` has no original to restate: the nearest original that reads a lent argument after the run abandoned the call is `a_large_string_lent_to_an_abandoned_call_is_read_after_recovery` (`jit-repl`: `extend` after recovery); the one-worker `a_large_array_lent_to_an_abandoned_call_keeps_its_page` is restated. So the ASan test is a new test (the re-examination's "if not, it is a new test").
8. Six restated tests carry a K2 risk the plan should know before their unit (their expected value may differ natively; by K2's stop rule the unit then stops and the test becomes VM-only by amendment): `run::a_heap_fault_inside_an_extern_with_a_position_carries_it`, `tasks::a_root_failure_names_main`, `tasks::await_raises_the_panic_of_the_task_again` (the native name of a re-raised root failure must be `main`), `par::a_child_does_not_reach_the_handler_of_its_parent` (the native message of a missing evidence), and `workers::stats_at_two_workers_equal_one_worker` (`schedule_independent` keeps `shared_objects`, which 7.4.2 row 12 makes schedule-dependent natively at N > 1). Also at K2 risk, from H-9 itself: `io::the_budget_runs_out_at_the_same_point_in_every_schedule` (JT-13; the reason is in 13.10 item 6). The ten `placed` / `placed_jobs` readers are not a K2 risk: they are the ten of 13.10's OPEN item 12 (7.5 T-3 refuses the form that reads `claims` or the job's thread).

9. The units in this table assume the plan's row -> unit map. (b) finds that every program that loads `Std.Async` holds ten rows of JT-7, JT-9, JT-11, JT-12 and JT-13 (the `Async` handler's park clauses and `io_wait`), so `[I]` no restated test whose program loads `Std.Async` can load natively before JT-13 in the plan's order: the JT-10 (`tasks.rs`, `vm_api.rs`, the async `vm_run.rs`: none) and JT-11 (`chan.rs`) restatements are blocked unless (b)'s PROPOSED P1 is taken. `par.rs` (hand-written LIR without `Std.Async`) and the synchronous `vm_run.rs` / `vm_api.rs` tests are not affected.

None of these is a kind-1 or kind-2 change outside 7.4: the not-restated and `jit-repl` tests are 7.4.1's last row ("VM tests not restated: 13.1's class column", deleted at VR-2), and a restated test's value is never changed (K2).

#### Proposed final native file names

Under `crates/eml_native/tests/`, none colliding with the existing `abi, abort, apply, calls, c, checked, clif, data, effects, evidence, machine, placement, raise, rc, reuse, rows, unsupported` (`.rs`), `common/`, `ir/`: `vm_run.rs`, `vm_api.rs`, `tasks.rs`, `par.rs`, `chan.rs`, `io.rs`, `signal.rs`, `pinned.rs`, `seat.rs`, `gui.rs`, `ffi.rs`, `ffi_abandon.rs`, `workers.rs` (13 files; no `roots.rs`). Constraints found: `io.rs` must keep that name and `child_main` its path, because the `Exec` tests start the test binary with `--exact io::child_main`; `par.rs` also holds the plan's CLIF pin `par::the_sequence_has_no_unwind_point` (no name clash with the 9 restated names); `gui.rs` needs `eml_rows` with `gui` as a dev-dependency of `eml_native` (deliverable (e)). The VM's `run.rs` / `api.rs` keep the `vm_` prefix the plan proposed because `eml_nrt/tests` has `run::` and the names read better apart; nothing forces it.

#### Lists

##### Real-time tests (84)

- `api::an_interrupt_wakes_a_sleeping_worker` (restated)
- `api::a_real_run_with_a_doorbell_has_a_monitor_from_its_start` (restated)
- `api::a_real_connection_is_accepted` (restated)
- `api::a_real_connection_carries_bytes_between_tasks` (restated)
- `api::a_real_read_after_a_finished_probe_does_not_wait` (restated)
- `api::a_real_read_chunk_within_keeps_the_stream` (restated)
- `api::a_real_read_line_reads_lines_split_across_writes` (restated)
- `api::a_real_write_of_8_mib_arrives_whole` (restated)
- `api::an_interrupt_stops_a_run_blocked_in_a_real_accept` (restated)
- `api::an_interrupt_stops_a_run_waiting_on_a_lookup` (restated)
- `api::a_timeout_around_a_slow_lookup_returns_none` (restated)
- `api::a_real_file_is_written_and_read_back` (restated)
- `api::a_stream_open_of_a_fifo_or_a_socket_fails_at_once` (restated)
- `api::a_stream_open_of_a_device_fails_at_once` (restated)
- `io::a_stream_closed_on_worker_1_reaches_its_peer` (restated)
- `io::a_stream_accepted_and_closed_on_worker_1_reaches_its_peer` (restated)
- `io::a_stream_closed_by_its_busy_host_reaches_its_peer_on_worker_1` (restated)
- `io::an_echo_between_two_workers_completes` (restated)
- `io::an_accepted_stream_is_used_on_the_worker_of_its_first_task` (restated)
- `io::a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host` (restated)
- `io::an_accepted_stream_closed_before_any_op_reaches_its_peer` (restated)
- `io::an_accepted_stream_left_at_an_exit_is_closed` (restated)
- `io::child_main` (restated)
- `io::a_child_pipe_is_adopted_by_another_worker` (restated)
- `io::a_wait_from_a_task_placed_on_worker_2_ends` (restated)
- `io::a_cancelled_exec_wait_kills_the_child` (restated)
- `signal::a_relayed_signal_without_a_waiter_stops_the_run` (restated)
- `signal::a_pending_signal_reaches_a_waiter_through_the_monitor` (restated)
- `signal::a_waiter_keeps_an_otherwise_idle_run_alive` (restated)
- `signal::an_unheard_scheduled_terminate_stops_the_run` (restated)
- `signal::a_busy_worker_collects_a_signal_and_a_second_one_stops_it` (not restated)
- `signal::an_injected_driver_does_not_listen_for_os_signals` (restated)
- `signal::a_pending_signal_reaches_a_waiter_on_two_workers` (restated)
- `signal::a_pending_signal_reaches_a_waiter_on_worker_1` (restated)
- `signal::a_second_terminate_stops_a_run_on_two_workers` (restated)
- `signal::an_interrupt_stops_a_run_on_two_workers` (restated)
- `signal::the_memory_limit_wakes_a_worker_sleeping_on_a_long_deadline` (restated)
- `pinned::a_pinned_timer_fires_on_the_real_clock` (restated)
- `pinned::a_pinned_listener_serves_a_worker_0_client` (restated)
- `pinned::a_socket_moves_from_a_pinned_task_to_worker_0` (restated)
- `pinned::an_error_in_main_ends_a_run_with_a_pinned_read_in_flight` (restated)
- `pinned::a_pinned_task_closing_a_socket_wakes_a_sleeping_worker_0` (restated)
- `pinned::a_main_park_runs_on_the_caller_thread` (restated)
- `pinned::a_holding_park_defers_the_deadlock_verdict` (restated)
- `pinned::a_park_that_never_runs_pending_still_ends_main` (restated)
- `pinned::a_park_that_returns_at_its_timeout_collects_a_pinned_timer` (restated)
- `pinned::an_interrupt_reaches_a_main_worker_in_a_custom_park` (restated)
- `pinned::a_pinned_socket_read_completes_under_the_default_park` (restated)
- `pinned::io_source::a_park_waiting_on_the_io_source_finishes_a_pinned_exchange` (restated)
- `pinned::io_source::a_wake_with_nothing_in_flight_does_not_leave_the_source_ready` (restated)
- `seat::a_separate_machine_runs_twice` (restated)
- `ffi::a_blocking_call_copies_mixed_object_arguments_on_the_pool` (restated)
- `ffi::a_blocking_call_writes_an_array_on_the_pool` (restated)
- `ffi::another_task_runs_during_a_blocking_call` (restated)
- `ffi::a_blocking_call_runs_on_the_driver_of_worker_one` (restated)
- `ffi::a_cancelled_blocking_call_resumes_after_its_job` (restated)
- `ffi::a_failing_scope_waits_for_its_cancelled_blocking_call` (restated)
- `ffi::a_cancelled_blocking_call_writes_its_array_back` (restated)
- `ffi::a_blocking_call_receives_a_large_array_itself` (restated)
- `ffi::a_blocking_call_receives_a_copy_of_a_small_array` (restated)
- `ffi::a_blocking_call_fills_a_large_array_on_the_pool` (restated)
- `ffi::another_task_allocates_while_a_blocking_call_writes_a_large_array` (restated)
- `ffi::a_blocking_call_reads_a_large_string_shared_with_another_worker` (restated)
- `ffi::a_blocking_call_reads_a_large_constant_string` (restated)
- `ffi_abandon::an_exit_during_a_blocking_call_keeps_its_code` (restated)
- `ffi_abandon::an_exit_during_a_blocking_call_keeps_its_code_on_worker_one` (restated)
- `ffi_abandon::two_hung_workers_share_one_budget` (restated)
- `ffi_abandon::an_interrupt_during_a_blocking_call_recovers` (restated)
- `ffi_abandon::an_interrupt_during_a_blocking_call_recovers_on_worker_one` (restated)
- `ffi_abandon::a_machine_that_abandoned_a_job_runs_again` (jit-repl)
- `ffi_abandon::a_handle_lent_to_an_abandoned_call_is_destroyed_after_it_returns` (restated)
- `ffi_abandon::an_array_lent_to_an_abandoned_call_is_written_to_a_copy` (restated)
- `ffi_abandon::execute_keeps_the_exit_code_of_a_run_that_abandoned_a_job` (restated)
- `ffi_abandon::a_large_array_lent_to_an_abandoned_call_keeps_its_page` (restated)
- `ffi_abandon::a_large_array_lent_on_worker_one_keeps_its_page` (restated)
- `ffi_abandon::a_large_string_lent_to_an_abandoned_call_is_read_after_recovery` (jit-repl)
- `workers::an_interrupt_ends_a_run_with_idle_workers` (restated)
- `workers::an_interrupt_stops_a_child_on_another_worker` (restated)
- `workers::an_interrupt_reaches_worker_0_parked_in_join_wait` (restated)
- `workers::an_interrupt_reaches_a_parked_worker_without_a_doorbell` (restated)
- `workers::a_timer_on_worker_1_fires_on_the_real_clock` (restated)
- `workers::tasks_on_other_workers_run_while_main_blocks_in_an_extern` (restated)
- `gui::quit_after_the_run_returned_interrupts_the_program` (restated)
- `gui::pinned_net_io_completes_inside_a_gui_run_on_the_real_clock` (restated)

##### Restated at N > 1 (70, all JT-17)

- `api::a_real_file_is_written_and_read_back`
- `chan::producers_on_both_workers_feed_the_root_task`
- `chan::parked_receivers_on_both_workers_are_woken_by_the_root`
- `chan::lin_items_cross_workers_and_come_back`
- `chan::receivers_cancelled_on_both_workers_leave_the_queue`
- `chan::every_item_reaches_one_receiver_on_eight_workers`
- `chan::counters_add_atomically_across_workers`
- `io::a_forwarded_submit_is_settled_by_its_host`
- `io::a_shutdown_on_worker_1_is_done_by_its_host`
- `io::a_forwarded_control_in_a_cancelled_scope_completes`
- `io::a_stream_closed_on_worker_1_reaches_its_peer`
- `io::a_stream_accepted_and_closed_on_worker_1_reaches_its_peer`
- `io::a_stream_closed_by_its_busy_host_reaches_its_peer_on_worker_1`
- `io::an_echo_between_two_workers_completes`
- `io::an_accepted_stream_is_used_on_the_worker_of_its_first_task`
- `io::a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host`
- `io::an_accepted_stream_closed_before_any_op_reaches_its_peer`
- `io::an_accepted_stream_left_at_an_exit_is_closed` (`fatal::`)
- `io::a_child_pipe_is_adopted_by_another_worker`
- `io::a_wait_from_a_task_placed_on_worker_2_ends`
- `io::a_cancelled_exec_wait_kills_the_child`
- `signal::a_pending_signal_reaches_a_waiter_on_two_workers`
- `signal::a_pending_signal_reaches_a_waiter_on_worker_1`
- `signal::a_second_terminate_stops_a_run_on_two_workers` (`fatal::`)
- `signal::an_interrupt_stops_a_run_on_two_workers` (`fatal::`)
- `signal::the_memory_limit_wakes_a_worker_sleeping_on_a_long_deadline` (`fatal::`)
- `pinned::children_of_a_pinned_task_stay_on_the_main_worker`
- `pinned::par_in_a_pinned_task_is_placed_on_a_worker`
- `pinned::compute_in_a_pinned_task_is_placed_on_a_worker`
- `pinned::pinned_tasks_are_counted`
- `pinned::spawn_off_main_from_a_pinned_task_runs_on_a_worker`
- `pinned::closing_a_pinned_scope_waits_for_an_unpinned_child`
- `pinned::cancelling_a_pinned_scope_reaches_an_unpinned_child`
- `pinned::a_park_that_never_runs_pending_still_ends_main`
- `pinned::an_interrupt_reaches_a_main_worker_in_a_custom_park` (`fatal::`)
- `pinned::worker_panic::a_park_whose_drop_panics_ends_the_run`
- `ffi::c_calls_on_two_workers`
- `ffi::a_blocking_call_runs_on_the_driver_of_worker_one`
- `ffi::a_blocking_call_reads_a_large_string_shared_with_another_worker`
- `ffi_abandon::an_exit_during_a_blocking_call_keeps_its_code_on_worker_one` (`fatal::`)
- `ffi_abandon::two_hung_workers_share_one_budget` (`fatal::`)
- `ffi_abandon::an_interrupt_during_a_blocking_call_recovers_on_worker_one` (`fatal::`)
- `ffi_abandon::a_large_array_lent_on_worker_one_keeps_its_page` (`fatal::`)
- `workers::a_run_with_workers_starts_them_at_the_start`
- `workers::the_workers_exist_before_the_first_fork`
- `workers::an_interrupt_ends_a_run_with_idle_workers` (`fatal::`)
- `workers::a_child_runs_on_another_worker`
- `workers::stats_at_two_workers_equal_one_worker`
- `workers::an_interrupt_stops_a_child_on_another_worker` (`fatal::`)
- `workers::an_interrupt_reaches_worker_0_parked_in_join_wait` (`fatal::`)
- `workers::an_interrupt_reaches_a_parked_worker_without_a_doorbell` (`fatal::`)
- `workers::exit_abandons_a_child_on_another_worker` (`fatal::`)
- `workers::a_job_is_placed_on_an_idle_worker`
- `workers::exit_abandons_a_job_on_another_worker` (`fatal::`)
- `workers::a_cancelled_job_on_another_worker_counts_one_cancel`
- `workers::a_timer_task_and_a_child_on_other_workers_agree`
- `workers::the_first_start_places_on_worker_1`
- `workers::exit_in_a_task_on_another_worker` (`fatal::`)
- `workers::a_timer_on_worker_1_advances_the_virtual_clock`
- `workers::a_timer_on_worker_1_fires_on_the_real_clock`
- `workers::handles_dropped_on_every_worker_are_freed_once`
- `workers::the_fast_mode_runs_tasks_on_four_workers`
- `workers::a_try_send_loop_takes_in_the_frees_of_its_receiver`
- `workers::a_spawn_loop_takes_in_the_frees_of_its_tasks`
- `workers::the_fast_mode_runs_the_data_parallel_functions_on_four_workers`
- `workers::tasks_on_other_workers_run_while_main_blocks_in_an_extern`
- `gui::a_program_without_a_gui_runs_as_under_the_default_park`
- `gui::posts_from_other_tasks_wait_for_room_and_all_arrive`
- `gui::quit_after_the_run_returned_interrupts_the_program` (`fatal::`)
- `gui::progress_posts_from_off_main_work`

#### Open questions

1. `run.rs`: JT-10 (as placed here, the unit whose Work restates `run`) or JT-3 (7.4.4's "JT-3 (sync)")? Every `run.rs` test is synchronous and could pass at JT-3.
2. The `max_depth` tests (6 in `par.rs`, 5 in `workers.rs`, 1 in `pinned.rs`) recurse without end; natively they would stop at the worker stack with the same message but after a 1 GiB recursion. Not restated here by item 1; restating them would need the stack sized down or a run-time cost the 1 s rule may not allow.

#### Per-test tables

##### `crates/eml_vm/tests/run.rs` (20)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `hello_prints_a_line` | restated | JT-10 | `vm_run::hello_prints_a_line` | 1 |  |  |
| 2 | `a_call_returns_its_result_to_the_caller` | restated | JT-10 | `vm_run::a_call_returns_its_result_to_the_caller` | 1 |  |  |
| 3 | `an_int_wider_than_the_immediate_is_a_constant` | restated | JT-10 | `vm_run::an_int_wider_than_the_immediate_is_a_constant` | 1 |  |  |
| 4 | `a_tail_call_reuses_the_frame_header` | restated | JT-10 | `vm_run::a_tail_call_reuses_the_frame_header` | 1 |  |  |
| 5 | `a_division_by_zero_carries_the_position_of_the_extern` | restated | JT-10 | `vm_run::fatal::a_division_by_zero_carries_the_position_of_the_extern` | 1 |  | uncaught fault recorded by `eml_nrt_failed` (native.md 「externの失敗」 step 4) |
| 6 | `output_before_an_error_is_flushed` | restated | JT-10 | `vm_run::fatal::output_before_an_error_is_flushed` | 1 |  | ends in an uncaught fault |
| 7 | `an_entry_that_returns_an_object_does_not_leak` | restated | JT-10 | `vm_run::an_entry_that_returns_an_object_does_not_leak` | 1 |  |  |
| 8 | `a_forgotten_object_is_a_leak` | not restated |  |  |  |  | [I] its fast half asserts success; a native fast run ends with the census (`native_options`), which reports the leak |
| 9 | `an_abort_through_a_refused_frame_releases_nothing` | not restated |  |  |  |  | a native test of the same name and program exists: `checked::an_abort_through_a_refused_frame_releases_nothing` |
| 10 | `an_abort_through_a_marked_apply_of_a_refused_frame_releases_nothing` | not restated |  |  |  |  | a native test of the same name and program exists: `checked::an_abort_through_a_marked_apply_of_a_refused_frame_releases_nothing` |
| 11 | `an_unused_call_result_does_not_overwrite_a_live_value` | restated | JT-10 | `vm_run::an_unused_call_result_does_not_overwrite_a_live_value` | 1 |  |  |
| 12 | `swapped_block_arguments_arrive_swapped` | restated | JT-10 | `vm_run::swapped_block_arguments_arrive_swapped` | 1 |  |  |
| 13 | `a_call_resumes_at_the_next_statement_of_its_block` | restated | JT-10 | `vm_run::a_call_resumes_at_the_next_statement_of_its_block` | 1 |  |  |
| 14 | `a_fault_outside_an_extern_has_no_position` | not restated |  |  |  |  | native.md 「VMとの違い」 item 4: a `decref` fault found by the checked audit names `<native code>`, the test expects `main` |
| 15 | `a_heap_fault_inside_an_extern_with_a_position_carries_it` | restated | JT-10 | `vm_run::fatal::a_heap_fault_inside_an_extern_with_a_position_carries_it` | 1 |  | [I] the fault is raised by the row (`faults`), so native code names `main` with the site position; at risk of K2 if the checked row entry records it as `<native code>` |
| 16 | `a_dup_of_a_file_is_a_runtime_error` | not restated |  |  |  |  | native.md 「VMとの違い」 item 4: the `dup` audit names `<native code>`, the test expects `f` |
| 17 | `leaks_are_displayed_with_the_object_counts` | not restated |  |  |  |  | runs no program: `RuntimeError::Leak`'s `Display` (shared type, engine-independent) |
| 18 | `boxed_float_survives_a_list` | restated | JT-10 | `vm_run::boxed_float_survives_a_list` | 1 |  |  |
| 19 | `zero_and_negative_zero_constants_stay_distinct` | restated | JT-10 | `vm_run::zero_and_negative_zero_constants_stay_distinct` | 1 |  |  |
| 20 | `thaw_copies_only_shared_arrays` | restated | JT-10 | `vm_run::thaw_copies_only_shared_arrays` | 1 |  |  |

##### `crates/eml_vm/tests/api.rs` (33)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_code_base_is_shared_and_a_task_moves` | not restated |  |  |  |  | VM types only (`CodeBase`, `Task`); runs nothing |
| 2 | `a_finished_moves` | not restated |  |  |  |  | a type property; runs nothing |
| 3 | `a_policy_moves_and_a_sched_is_shared` | not restated |  |  |  |  | VM policy types (`Normal`, `Ready`, `Entry`); runs nothing |
| 4 | `the_default_config_is_fast_with_a_fresh_unbounded_control` | not restated |  |  |  |  | `RunConfig` defaults; runs nothing |
| 5 | `with_debug_heap_sets_the_flag` | not restated |  |  |  |  | `RunConfig` builder; runs nothing |
| 6 | `the_default_sched_is_sequential` | not restated |  |  |  |  | `RunConfig` defaults; runs nothing |
| 7 | `the_default_clock_is_virtual` | not restated |  |  |  |  | `RunConfig` defaults; runs nothing |
| 8 | `with_control_replaces_the_control` | not restated |  |  |  |  | `RunConfig` builder; runs nothing |
| 9 | `a_cloned_config_shares_its_control` | not restated |  |  |  |  | `RunConfig`/`Control`; runs nothing |
| 10 | `a_seeded_run_of_one_task_does_not_preempt` | not restated |  |  |  |  | reads `preemptions` (`Seeded` preemption, VM-only) |
| 11 | `an_interrupted_control_stops_at_the_first_safepoint` | restated | JT-10 | `vm_api::fatal::an_interrupted_control_stops_at_the_first_safepoint` | 1 |  | stop at `main`'s entry safepoint |
| 12 | `an_interrupt_inside_read_all_is_an_interrupt` | not restated |  |  |  |  | [I] every native function starts at an entry safepoint (native.md 「安全点」), so the native run stops at `main`'s entry with `RunFault::Stopped`, not inside `read_all` with `RunFault::Extern`: another expected value (K2) |
| 13 | `only_an_interrupt_is_interrupted` | not restated |  |  |  |  | `RuntimeError::interrupted`; runs nothing |
| 14 | `only_a_terminate_is_terminated` | not restated |  |  |  |  | `RuntimeError::terminated`; runs nothing |
| 15 | `an_exit_is_written_to_the_end_field` | restated | JT-10 | `vm_api::an_exit_is_written_to_the_end_field` | 1 |  | `exit` at one worker unwinds normally (native.md 「巻き戻しの地点」) |
| 16 | `a_machine_runs_again_after_an_exit` | jit-repl |  |  |  |  | `Machine::extend` (appending) |
| 17 | `an_exit_from_a_task_recovers_and_reports_the_code` | jit-repl |  |  |  |  | `Machine::extend` and recovery |
| 18 | `an_interrupt_wakes_a_sleeping_worker` | restated | JT-10 | `vm_api::an_interrupt_wakes_a_sleeping_worker` | 1 | yes | [I] fatal: the stop is taken by the loop while every task sleeps, not by an entry |
| 19 | `an_injected_driver_waits_until_its_deadline` | restated | JT-13 | `vm_api::an_injected_driver_waits_until_its_deadline` | 1 |  | `with_driver` (site api.rs:449), one merged worker |
| 20 | `a_real_run_with_a_doorbell_has_a_monitor_from_its_start` | restated | JT-10 | `vm_api::a_real_run_with_a_doorbell_has_a_monitor_from_its_start` | 1 | yes | Linux only; [I] the doorbell reaches the native run through `RunConfig`; fatal as above [I] |
| 21 | `a_real_connection_is_accepted` | restated | JT-13 | `vm_api::a_real_connection_is_accepted` | 1 | yes |  |
| 22 | `a_real_connection_carries_bytes_between_tasks` | restated | JT-13 | `vm_api::a_real_connection_carries_bytes_between_tasks` | 1 | yes |  |
| 23 | `a_real_read_after_a_finished_probe_does_not_wait` | restated | JT-13 | `vm_api::a_real_read_after_a_finished_probe_does_not_wait` | 1 | yes | `with_driver` (site api.rs:552, `run_real_on`), one merged worker |
| 24 | `a_real_read_chunk_within_keeps_the_stream` | restated | JT-13 | `vm_api::a_real_read_chunk_within_keeps_the_stream` | 1 | yes |  |
| 25 | `a_real_read_line_reads_lines_split_across_writes` | restated | JT-13 | `vm_api::a_real_read_line_reads_lines_split_across_writes` | 1 | yes |  |
| 26 | `a_real_write_of_8_mib_arrives_whole` | restated | JT-13 | `vm_api::a_real_write_of_8_mib_arrives_whole` | 1 | yes |  |
| 27 | `an_interrupt_stops_a_run_blocked_in_a_real_accept` | restated | JT-13 | `vm_api::an_interrupt_stops_a_run_blocked_in_a_real_accept` | 1 | yes | [I] not fatal: the interrupt is read by the idle loop |
| 28 | `an_interrupt_stops_a_run_waiting_on_a_lookup` | restated | JT-13 | `vm_api::an_interrupt_stops_a_run_waiting_on_a_lookup` | 1 | yes | `with_driver` (site api.rs:552, `run_real_on`), one merged worker |
| 29 | `a_timeout_around_a_slow_lookup_returns_none` | restated | JT-13 | `vm_api::a_timeout_around_a_slow_lookup_returns_none` | 1 | yes | `with_driver` (site api.rs:552, `run_real_on`), one merged worker |
| 30 | `a_real_file_is_written_and_read_back` | restated | JT-17 | `vm_api::a_real_file_is_written_and_read_back` | N>1 | yes | runs at 1 and 4 workers |
| 31 | `a_stream_open_of_a_fifo_or_a_socket_fails_at_once` | restated | JT-12 | `vm_api::a_stream_open_of_a_fifo_or_a_socket_fails_at_once` | 1 | yes | unix |
| 32 | `a_stream_open_of_a_device_fails_at_once` | restated | JT-12 | `vm_api::a_stream_open_of_a_device_fails_at_once` | 1 | yes | windows; not in the Linux `nextest list` |
| 33 | `the_stats_fields_follow_the_declaration` | not restated |  |  |  |  | `RunStats::fields`; runs nothing |

##### `crates/eml_vm/tests/tasks.rs` (29)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `scope_returns_the_value_of_its_body` | restated | JT-10 | `tasks::scope_returns_the_value_of_its_body` | 1 |  |  |
| 2 | `main_is_the_root_task` | restated | JT-10 | `tasks::main_is_the_root_task` | 1 |  |  |
| 3 | `a_root_failure_names_main` | restated | JT-10 | `tasks::fatal::a_root_failure_names_main` | 1 |  | [I] at risk of K2: the native `root_result` must name `main` as vm.md says the VM does |
| 4 | `run_waits_for_the_tasks_started_in_its_scope` | restated | JT-10 | `tasks::run_waits_for_the_tasks_started_in_its_scope` | 1 |  |  |
| 5 | `the_seeded_runs_agree_with_the_sequential_run` | restated | JT-10 | `tasks::the_seeded_runs_agree_with_the_sequential_run` | 1 |  | seeded, but reads only schedule-free fields (no `preemptions`) |
| 6 | `await_returns_the_value_before_and_after_the_task_ends` | restated | JT-10 | `tasks::await_returns_the_value_before_and_after_the_task_ends` | 1 |  |  |
| 7 | `yield_now_takes_turns` | restated | JT-10 | `tasks::yield_now_takes_turns` | 1 |  |  |
| 8 | `await_raises_the_panic_of_the_task_again` | restated | JT-10 | `tasks::fatal::await_raises_the_panic_of_the_task_again` | 1 |  | its first half ends in the root failure; [I] same naming risk as `a_root_failure_names_main` |
| 9 | `an_unawaited_lin_result_does_not_leak` | restated | JT-10 | `tasks::an_unawaited_lin_result_does_not_leak` | 1 |  |  |
| 10 | `await_returns_a_lin_result` | restated | JT-10 | `tasks::await_returns_a_lin_result` | 1 |  |  |
| 11 | `a_task_result_is_marked_before_it_is_deposited` | restated | JT-10 | `tasks::a_task_result_is_marked_before_it_is_deposited` | 1 |  |  |
| 12 | `the_second_failure_of_a_scope_is_counted_as_dropped` | restated | JT-10 | `tasks::the_second_failure_of_a_scope_is_counted_as_dropped` | 1 |  |  |
| 13 | `the_task_counts_do_not_depend_on_the_schedule` | restated | JT-10 | `tasks::the_task_counts_do_not_depend_on_the_schedule` | 1 |  | seeded, but reads only schedule-free fields (no `preemptions`) |
| 14 | `a_dropped_handle_cancels_a_parked_task` | restated | JT-10 | `tasks::a_dropped_handle_cancels_a_parked_task` | 1 |  |  |
| 15 | `the_budget_yields_once_every_128_checks` | restated | JT-10 | `tasks::the_budget_yields_once_every_128_checks` | 1 |  |  |
| 16 | `a_task_sleeps_and_prints` | restated | JT-10 | `tasks::a_task_sleeps_and_prints` | 1 |  |  |
| 17 | `sleeps_registered_together_end_in_the_order_of_their_lengths` | restated | JT-10 | `tasks::sleeps_registered_together_end_in_the_order_of_their_lengths` | 1 |  | seeded, but reads only schedule-free fields (no `preemptions`) |
| 18 | `a_sleep_of_zero_or_less_yields` | restated | JT-10 | `tasks::a_sleep_of_zero_or_less_yields` | 1 |  |  |
| 19 | `a_dropped_handle_cancels_a_sleeping_task` | restated | JT-10 | `tasks::a_dropped_handle_cancels_a_sleeping_task` | 1 |  |  |
| 20 | `a_shielded_sleep_is_not_cancelled` | restated | JT-10 | `tasks::a_shielded_sleep_is_not_cancelled` | 1 |  |  |
| 21 | `the_longest_sleeps_saturate` | restated | JT-10 | `tasks::the_longest_sleeps_saturate` | 1 |  |  |
| 22 | `a_long_sleep_on_the_virtual_clock_does_not_wait` | restated | JT-10 | `tasks::a_long_sleep_on_the_virtual_clock_does_not_wait` | 1 |  |  |
| 23 | `timeout_runs_the_body_in_the_calling_task` | restated | JT-10 | `tasks::timeout_runs_the_body_in_the_calling_task` | 1 |  |  |
| 24 | `race_decides_the_winner_in_one_claim` | restated | JT-10 | `tasks::race_decides_the_winner_in_one_claim` | 1 |  |  |
| 25 | `drain_within_waits_until_the_scope_has_no_task` | restated | JT-10 | `tasks::drain_within_waits_until_the_scope_has_no_task` | 1 |  |  |
| 26 | `a_task_parked_on_a_job_lets_the_worker_run_other_tasks` | restated | JT-14 | `tasks::a_task_parked_on_a_job_lets_the_worker_run_other_tasks` | 1 |  | [I] unit: the program calls `Async.compute` (job rows, JT-14), later than the file's JT-10 |
| 27 | `a_cancel_reaches_a_task_parked_on_a_job_only_after_the_job` | restated | JT-14 | `tasks::a_cancel_reaches_a_task_parked_on_a_job_only_after_the_job` | 1 |  | [I] unit: the program calls `Async.compute` (job rows, JT-14), later than the file's JT-10 |
| 28 | `a_cancelled_compute_counts_one_park_and_one_cancel_under_every_schedule` | restated | JT-14 | `tasks::a_cancelled_compute_counts_one_park_and_one_cancel_under_every_schedule` | 1 |  | [I] unit as above; seeded, reads `parks` and `cancels` only |
| 29 | `exit_abandons_a_queued_job` | restated | JT-14 | `tasks::exit_abandons_a_queued_job` | 1 |  | [I] unit as above; `exit` at one worker |

##### `crates/eml_vm/tests/roots.rs` (8)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_value_set_in_a_root_is_read_back` | jit-repl |  |  |  |  | session roots through a merged `Machine` (`run_lir_merged`) |
| 2 | `reading_an_empty_root_is_an_error` | jit-repl |  |  |  |  | session roots through a merged `Machine` (`run_lir_merged`) |
| 3 | `root_primitives_name_their_root` | not restated |  |  |  |  | a VM disassembly snapshot |
| 4 | `a_right_child_reads_a_root` | jit-repl |  |  |  |  | session roots, `extend` and recovery (`run_inputs`) |
| 5 | `a_par_after_a_child_error_reads_the_roots_again` | jit-repl |  |  |  |  | session roots, `extend` and recovery (`run_inputs`) |
| 6 | `a_root_shared_by_an_earlier_fork_is_read_again` | jit-repl |  |  |  |  | session roots, `extend` and recovery (`run_inputs`) |
| 7 | `a_nested_right_child_reads_a_root` | jit-repl |  |  |  |  | session roots, `extend` and recovery (`run_inputs`) |
| 8 | `a_root_set_below_the_shared_ones_is_shared_at_the_next_fork` | jit-repl |  |  |  |  | session roots, `extend` and recovery (`run_inputs`) |

##### `crates/eml_vm/tests/par.rs` (19)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `both_children_return_values` | restated | JT-8 | `par::both_children_return_values` | 1 |  |  |
| 2 | `a_child_panic_is_caught_by_the_child_try_panic` | restated | JT-8 | `par::a_child_panic_is_caught_by_the_child_try_panic` | 1 |  |  |
| 3 | `an_uncaught_child_panic_is_a_runtime_error` | restated | JT-8 | `par::fatal::an_uncaught_child_panic_is_a_runtime_error` | 1 |  |  |
| 4 | `a_child_does_not_reach_the_handler_of_its_parent` | restated | JT-8 | `par::fatal::a_child_does_not_reach_the_handler_of_its_parent` | 1 |  | [I] the native message for a missing evidence must be the VM's (`... in `fail7``) |
| 5 | `nested_pars_return_nested_pairs` | restated | JT-8 | `par::nested_pars_return_nested_pairs` | 1 |  |  |
| 6 | `a_right_depth_error_ends_the_run` | not restated |  |  |  |  | pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1) |
| 7 | `a_left_depth_error_stops_at_once` | not restated |  |  |  |  | pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1) |
| 8 | `one_of_two_failing_children_ends_the_run` | not restated |  |  |  |  | pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1) |
| 9 | `a_right_child_error_ends_the_run_with_its_own_child_unrun` | not restated |  |  |  |  | pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1) |
| 10 | `recursion_through_par_hits_the_depth_limit` | not restated |  |  |  |  | pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1) |
| 11 | `an_interrupt_stops_the_run_before_the_right_child_runs` | restated | JT-8 | `par::fatal::an_interrupt_stops_the_run_before_the_right_child_runs` | 1 |  |  |
| 12 | `a_transferred_mut_array_is_written_by_both` | restated | JT-8 | `par::a_transferred_mut_array_is_written_by_both` | 1 |  |  |
| 13 | `a_captured_value_the_parent_keeps_is_marked_and_shared` | restated | JT-8 | `par::a_captured_value_the_parent_keeps_is_marked_and_shared` | 1 |  |  |
| 14 | `a_lin_result_moves_back_to_the_parent` | restated | JT-8 | `par::a_lin_result_moves_back_to_the_parent` | 1 |  |  |
| 15 | `a_child_that_leaks_fails_at_its_join` | not restated |  |  |  |  | [I] item 4: the join is a runtime entry, so the `TransferLeak` names `<native code>`; the test expects `main` |
| 16 | `seeds_preempt_long_children_and_sequential_never_preempts` | not restated |  |  |  |  | reads `preemptions` (`Seeded` preemption) |
| 17 | `a_seed_reruns_the_same_schedule` | not restated |  |  |  |  | compares whole `Finished` of two `Seeded` runs of a program built for preemption (`LONG`); `Seeded` preemption |
| 18 | `the_run_stats_do_not_depend_on_the_schedule` | not restated |  |  |  |  | its subject is that a preemption touches no RC (`Seeded` preemption); natively there is no preemption |
| 19 | `source::a_left_panic_does_not_rescue_a_right_error` | not restated |  |  |  |  | pins `max_depth` = 1000 (native.md 「VMとの違い」 item 1) |

##### `crates/eml_vm/tests/chan.rs` (17)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `send_waits_for_room_and_recv_waits_for_items` | restated | JT-11 | `chan::send_waits_for_room_and_recv_waits_for_items` | 1 |  |  |
| 2 | `waiting_senders_are_woken_in_order` | restated | JT-11 | `chan::waiting_senders_are_woken_in_order` | 1 |  |  |
| 3 | `waiting_receivers_are_woken_in_order` | restated | JT-11 | `chan::waiting_receivers_are_woken_in_order` | 1 |  |  |
| 4 | `close_wakes_every_waiter` | restated | JT-11 | `chan::close_wakes_every_waiter` | 1 |  |  |
| 5 | `a_cancelled_waiting_sender_leaves_the_queue_and_frees_its_value` | restated | JT-11 | `chan::a_cancelled_waiting_sender_leaves_the_queue_and_frees_its_value` | 1 |  |  |
| 6 | `a_woken_receiver_waits_again_when_the_item_was_taken` | restated | JT-11 | `chan::a_woken_receiver_waits_again_when_the_item_was_taken` | 1 |  |  |
| 7 | `a_sender_woken_for_a_cancelled_receiver_waits_again` | restated | JT-11 | `chan::a_sender_woken_for_a_cancelled_receiver_waits_again` | 1 |  |  |
| 8 | `a_woken_receiver_receives_before_its_cancellation_is_raised` | restated | JT-11 | `chan::a_woken_receiver_receives_before_its_cancellation_is_raised` | 1 |  |  |
| 9 | `a_refused_value_is_not_marked` | restated | JT-11 | `chan::a_refused_value_is_not_marked` | 1 |  |  |
| 10 | `the_fast_paths_spend_the_budget` | restated | JT-11 | `chan::the_fast_paths_spend_the_budget` | 1 |  |  |
| 11 | `the_channels_left_at_the_end_are_swept` | restated | JT-11 | `chan::the_channels_left_at_the_end_are_swept` | 1 |  |  |
| 12 | `producers_on_both_workers_feed_the_root_task` | restated | JT-17 | `chan::producers_on_both_workers_feed_the_root_task` | N>1 |  | reads `placed_tasks` (a `Counts` field, filled natively) |
| 13 | `parked_receivers_on_both_workers_are_woken_by_the_root` | restated | JT-17 | `chan::parked_receivers_on_both_workers_are_woken_by_the_root` | N>1 |  | reads `placed_tasks` (a `Counts` field, filled natively) |
| 14 | `lin_items_cross_workers_and_come_back` | restated | JT-17 | `chan::lin_items_cross_workers_and_come_back` | N>1 |  | reads `placed_tasks` (a `Counts` field, filled natively) |
| 15 | `receivers_cancelled_on_both_workers_leave_the_queue` | restated | JT-17 | `chan::receivers_cancelled_on_both_workers_leave_the_queue` | N>1 |  | reads `placed_tasks` (a `Counts` field, filled natively) |
| 16 | `every_item_reaches_one_receiver_on_eight_workers` | restated | JT-17 | `chan::every_item_reaches_one_receiver_on_eight_workers` | N>1 |  | reads `placed_tasks` (a `Counts` field, filled natively) |
| 17 | `counters_add_atomically_across_workers` | restated | JT-17 | `chan::counters_add_atomically_across_workers` | N>1 |  | reads `placed_tasks` (a `Counts` field, filled natively) |

##### `crates/eml_vm/tests/io.rs` (41)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_write_counts_one_completion` | restated | JT-13 | `io::a_write_counts_one_completion` | 1 |  |  |
| 2 | `a_read_at_the_peer_eof_returns_the_buffer_unchanged` | restated | JT-13 | `io::a_read_at_the_peer_eof_returns_the_buffer_unchanged` | 1 |  |  |
| 3 | `a_listen_counts_one_completion` | restated | JT-13 | `io::a_listen_counts_one_completion` | 1 |  |  |
| 4 | `an_accept_and_a_connect_count_three_completions` | restated | JT-13 | `io::an_accept_and_a_connect_count_three_completions` | 1 |  |  |
| 5 | `a_net_write_and_read_count_three_more_completions_than_setup` | restated | JT-13 | `io::a_net_write_and_read_count_three_more_completions_than_setup` | 1 |  |  |
| 6 | `a_timed_out_net_read_counts_one_completion_and_one_timer` | restated | JT-13 | `io::a_timed_out_net_read_counts_one_completion_and_one_timer` | 1 |  |  |
| 7 | `a_buffered_read_line_counts_no_completion` | restated | JT-13 | `io::a_buffered_read_line_counts_no_completion` | 1 |  |  |
| 8 | `a_read_line_that_is_not_utf8_raises_not_utf8` | restated | JT-13 | `io::a_read_line_that_is_not_utf8_raises_not_utf8` | 1 |  |  |
| 9 | `a_cancelled_net_write_wait_raises_cancelled` | restated | JT-13 | `io::a_cancelled_net_write_wait_raises_cancelled` | 1 |  | `with_driver` (site io.rs:384), one merged worker |
| 10 | `a_read_cancelled_during_its_transfer_raises_cancelled` | restated | JT-13 | `io::a_read_cancelled_during_its_transfer_raises_cancelled` | 1 |  | `with_driver` (site io.rs:436), one merged worker |
| 11 | `an_op_record_left_at_an_exit_does_not_leak` | restated | JT-13 | `io::an_op_record_left_at_an_exit_does_not_leak` | 1 |  | `exit` at one worker |
| 12 | `one_task_of_finished_ops_never_waits_on_the_driver` | restated | JT-13 | `io::one_task_of_finished_ops_never_waits_on_the_driver` | 1 |  | `with_driver` (site io.rs:610), one merged worker |
| 13 | `a_shutdown_and_nodelay_are_ops_that_end_at_submit` | restated | JT-13 | `io::a_shutdown_and_nodelay_are_ops_that_end_at_submit` | 1 |  | `with_driver` (site io.rs:660), one merged worker |
| 14 | `many_controls_spend_no_budget` | restated | JT-13 | `io::many_controls_spend_no_budget` | 1 |  |  |
| 15 | `write_bytes_returns_the_same_buffer` | restated | JT-13 | `io::write_bytes_returns_the_same_buffer` | 1 |  |  |
| 16 | `echo_counts_do_not_depend_on_the_seed` | restated | JT-13 | `io::echo_counts_do_not_depend_on_the_seed` | 1 |  | seeded, schedule-free fields only; [I] H-9: the item budget refills at the extra yields under a seed |
| 17 | `a_fast_path_loop_yields_to_another_task_under_sequential` | restated | JT-13 | `io::a_fast_path_loop_yields_to_another_task_under_sequential` | 1 |  |  |
| 18 | `a_cancelled_fast_path_loop_stops_at_its_next_wait` | restated | JT-13 | `io::a_cancelled_fast_path_loop_stops_at_its_next_wait` | 1 |  |  |
| 19 | `the_budget_runs_out_at_the_same_point_in_every_schedule` | restated | JT-13 | `io::the_budget_runs_out_at_the_same_point_in_every_schedule` | 1 |  | seeded, schedule-free fields only; [I] H-9: the item budget refills at the extra yields under a seed; at risk of K2: its `parks` depend on where `AsyncSpendBudget` answers true (note 8, 13.10 item 6) |
| 20 | `a_spent_budget_looks_at_the_os_and_goes_on_alone` | restated | JT-13 | `io::a_spent_budget_looks_at_the_os_and_goes_on_alone` | 1 |  | `with_driver` (site io.rs:1001), one merged worker |
| 21 | `a_read_into_room_does_not_probe` | restated | JT-13 | `io::a_read_into_room_does_not_probe` | 1 |  | `with_driver` (site io.rs:1065, 1071), one merged worker |
| 22 | `a_read_into_word_slack_probes_first` | restated | JT-13 | `io::a_read_into_word_slack_probes_first` | 1 |  | `with_driver` (site io.rs:1065, 1071), one merged worker |
| 23 | `a_read_into_empty_bytes_probes_first` | restated | JT-13 | `io::a_read_into_empty_bytes_probes_first` | 1 |  | `with_driver` (site io.rs:1065, 1071), one merged worker |
| 24 | `a_probe_done_at_submit_reads_at_once` | restated | JT-13 | `io::a_probe_done_at_submit_reads_at_once` | 1 |  | `with_driver` (site io.rs:1065, 1071), one merged worker |
| 25 | `a_forwarded_submit_is_settled_by_its_host` | restated | JT-17 | `io::a_forwarded_submit_is_settled_by_its_host` | N>1 |  |  |
| 26 | `a_shutdown_on_worker_1_is_done_by_its_host` | restated | JT-17 | `io::a_shutdown_on_worker_1_is_done_by_its_host` | N>1 |  |  |
| 27 | `a_forwarded_control_in_a_cancelled_scope_completes` | restated | JT-17 | `io::a_forwarded_control_in_a_cancelled_scope_completes` | N>1 |  |  |
| 28 | `a_stream_closed_on_worker_1_reaches_its_peer` | restated | JT-17 | `io::a_stream_closed_on_worker_1_reaches_its_peer` | N>1 | yes |  |
| 29 | `a_stream_accepted_and_closed_on_worker_1_reaches_its_peer` | restated | JT-17 | `io::a_stream_accepted_and_closed_on_worker_1_reaches_its_peer` | N>1 | yes |  |
| 30 | `a_stream_closed_by_its_busy_host_reaches_its_peer_on_worker_1` | restated | JT-17 | `io::a_stream_closed_by_its_busy_host_reaches_its_peer_on_worker_1` | N>1 | yes | (i): restatable, `main` calls `Async.yield_now` every round |
| 31 | `an_echo_between_two_workers_completes` | restated | JT-17 | `io::an_echo_between_two_workers_completes` | N>1 | yes |  |
| 32 | `an_accepted_stream_is_used_on_the_worker_of_its_first_task` | restated | JT-17 | `io::an_accepted_stream_is_used_on_the_worker_of_its_first_task` | N>1 | yes |  |
| 33 | `a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host` | restated | JT-17 | `io::a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host` | N>1 | yes |  |
| 34 | `an_accepted_stream_closed_before_any_op_reaches_its_peer` | restated | JT-17 | `io::an_accepted_stream_closed_before_any_op_reaches_its_peer` | N>1 | yes |  |
| 35 | `an_accepted_stream_left_at_an_exit_is_closed` | restated | JT-17 | `io::fatal::an_accepted_stream_left_at_an_exit_is_closed` | N>1 | yes | `exit` at two workers |
| 36 | `an_open_cancelled_while_it_waits_closes_its_file` | restated | JT-13 | `io::an_open_cancelled_while_it_waits_closes_its_file` | 1 |  | `with_driver` (site io.rs:1794), one merged worker |
| 37 | `a_cancelled_reopening_task_leaves_no_file_open` | restated | JT-13 | `io::a_cancelled_reopening_task_leaves_no_file_open` | 1 |  | `with_driver` (site io.rs:1794), one merged worker |
| 38 | `child_main` | restated | JT-12 | `io::child_main` | 1 | yes | not a test of its own: the child process of the `Std.Exec` tests (`--exact io::child_main`), restated with them under the same path |
| 39 | `a_child_pipe_is_adopted_by_another_worker` | restated | JT-17 | `io::a_child_pipe_is_adopted_by_another_worker` | N>1 | yes | 4 workers, `Std.Exec` |
| 40 | `a_wait_from_a_task_placed_on_worker_2_ends` | restated | JT-17 | `io::a_wait_from_a_task_placed_on_worker_2_ends` | N>1 | yes | 4 workers, `Std.Exec` |
| 41 | `a_cancelled_exec_wait_kills_the_child` | restated | JT-17 | `io::a_cancelled_exec_wait_kills_the_child` | N>1 | yes | runs at 1 and 4 workers, `Std.Exec` |

##### `crates/eml_vm/tests/signal.rs` (11)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_relayed_signal_without_a_waiter_stops_the_run` | restated | JT-13 | `signal::a_relayed_signal_without_a_waiter_stops_the_run` | 1 | yes | [I] not fatal: the stop is taken by the idle loop |
| 2 | `a_pending_signal_reaches_a_waiter_through_the_monitor` | restated | JT-13 | `signal::a_pending_signal_reaches_a_waiter_through_the_monitor` | 1 | yes | Sequential, Normal and Seeded(1); one worker |
| 3 | `a_waiter_keeps_an_otherwise_idle_run_alive` | restated | JT-13 | `signal::a_waiter_keeps_an_otherwise_idle_run_alive` | 1 | yes |  |
| 4 | `an_unheard_scheduled_terminate_stops_the_run` | restated | JT-13 | `signal::an_unheard_scheduled_terminate_stops_the_run` | 1 | yes | [I] not fatal: the stop comes from the timer wheel while `main` sleeps |
| 5 | `a_busy_worker_collects_a_signal_and_a_second_one_stops_it` | not restated |  |  |  | yes | VM-only (JT-1 (i), 7.4.2 row 16): the VM collects at a safepoint inside a running task |
| 6 | `an_injected_driver_does_not_listen_for_os_signals` | restated | JT-13 | `signal::an_injected_driver_does_not_listen_for_os_signals` | 1 | yes | `with_driver` (site signal.rs:310), one merged worker; ends in `Deadlock` [I] not fatal |
| 7 | `a_pending_signal_reaches_a_waiter_on_two_workers` | restated | JT-17 | `signal::a_pending_signal_reaches_a_waiter_on_two_workers` | N>1 | yes |  |
| 8 | `a_pending_signal_reaches_a_waiter_on_worker_1` | restated | JT-17 | `signal::a_pending_signal_reaches_a_waiter_on_worker_1` | N>1 | yes |  |
| 9 | `a_second_terminate_stops_a_run_on_two_workers` | restated | JT-17 | `signal::fatal::a_second_terminate_stops_a_run_on_two_workers` | N>1 | yes |  |
| 10 | `an_interrupt_stops_a_run_on_two_workers` | restated | JT-17 | `signal::fatal::an_interrupt_stops_a_run_on_two_workers` | N>1 | yes |  |
| 11 | `the_memory_limit_wakes_a_worker_sleeping_on_a_long_deadline` | restated | JT-17 | `signal::fatal::the_memory_limit_wakes_a_worker_sleeping_on_a_long_deadline` | N>1 | yes |  |

##### `crates/eml_vm/tests/pinned.rs` (34)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `run_on_main_runs_on_the_caller_thread` | restated | JT-15 | `pinned::run_on_main_runs_on_the_caller_thread` | 1 |  |  |
| 2 | `children_of_a_pinned_task_stay_on_the_main_worker` | restated | JT-17 | `pinned::children_of_a_pinned_task_stay_on_the_main_worker` | N>1 |  |  |
| 3 | `par_in_a_pinned_task_is_placed_on_a_worker` | restated | JT-17 | `pinned::par_in_a_pinned_task_is_placed_on_a_worker` | N>1 |  | [I] reads `claims` in place of `placed`; OPEN: 7.5 T-3 refuses this form and K2 wants the same expected values; the Steward rules (13.10 item 12) |
| 4 | `compute_in_a_pinned_task_is_placed_on_a_worker` | restated | JT-17 | `pinned::compute_in_a_pinned_task_is_placed_on_a_worker` | N>1 |  | [I] reads what the job did (its thread) in place of `placed_jobs`; OPEN: 7.5 T-3 refuses this form and K2 wants the same expected values; the Steward rules (13.10 item 12) |
| 5 | `exit_in_a_pinned_task_ends_the_run` | restated | JT-15 | `pinned::fatal::exit_in_a_pinned_task_ends_the_run` | 1 |  | [I] fatal: `exit` with two threads (worker 0 and the main worker) running or parked; `Limits.workers` = 1 |
| 6 | `exit_in_main_ends_a_run_with_a_sleeping_pinned_task` | restated | JT-15 | `pinned::fatal::exit_in_main_ends_a_run_with_a_sleeping_pinned_task` | 1 |  | [I] fatal: `exit` with two threads (worker 0 and the main worker) running or parked; `Limits.workers` = 1 |
| 7 | `a_fatal_error_on_worker_1_ends_a_run_with_a_sleeping_pinned_task` | not restated |  |  |  |  | pins `max_depth` = 4096 in a `compute` job (item 1) |
| 8 | `run_on_main_in_a_merged_machine_runs_on_worker_0` | jit-repl |  |  |  |  | a merged `Machine` at 2 workers (the session seat) |
| 9 | `a_pinned_timer_advances_the_virtual_clock` | restated | JT-15 | `pinned::a_pinned_timer_advances_the_virtual_clock` | 1 |  |  |
| 10 | `a_pinned_timer_fires_on_the_real_clock` | restated | JT-15 | `pinned::a_pinned_timer_fires_on_the_real_clock` | 1 | yes |  |
| 11 | `a_pinned_listener_serves_a_worker_0_client` | restated | JT-15 | `pinned::a_pinned_listener_serves_a_worker_0_client` | 1 | yes |  |
| 12 | `a_socket_moves_from_a_pinned_task_to_worker_0` | restated | JT-15 | `pinned::a_socket_moves_from_a_pinned_task_to_worker_0` | 1 | yes |  |
| 13 | `an_error_in_main_ends_a_run_with_a_pinned_read_in_flight` | restated | JT-15 | `pinned::fatal::an_error_in_main_ends_a_run_with_a_pinned_read_in_flight` | 1 | yes | [I] fatal as above |
| 14 | `a_pinned_task_closing_a_socket_wakes_a_sleeping_worker_0` | restated | JT-15 | `pinned::a_pinned_task_closing_a_socket_wakes_a_sleeping_worker_0` | 1 | yes |  |
| 15 | `pinned_tasks_are_counted` | restated | JT-17 | `pinned::pinned_tasks_are_counted` | N>1 |  | runs at 1 and 2 workers; reads `pinned_tasks` (a `Counts` field) |
| 16 | `spawn_off_main_from_a_pinned_task_runs_on_a_worker` | restated | JT-17 | `pinned::spawn_off_main_from_a_pinned_task_runs_on_a_worker` | N>1 |  |  |
| 17 | `closing_a_pinned_scope_waits_for_an_unpinned_child` | restated | JT-17 | `pinned::closing_a_pinned_scope_waits_for_an_unpinned_child` | N>1 |  |  |
| 18 | `cancelling_a_pinned_scope_reaches_an_unpinned_child` | restated | JT-17 | `pinned::cancelling_a_pinned_scope_reaches_an_unpinned_child` | N>1 |  |  |
| 19 | `a_main_park_runs_on_the_caller_thread` | restated | JT-15 | `pinned::a_main_park_runs_on_the_caller_thread` | 1 | yes |  |
| 20 | `a_park_that_returns_at_once_changes_nothing` | restated | JT-15 | `pinned::a_park_that_returns_at_once_changes_nothing` | 1 |  |  |
| 21 | `a_holding_park_defers_the_deadlock_verdict` | restated | JT-15 | `pinned::a_holding_park_defers_the_deadlock_verdict` | 1 | yes |  |
| 22 | `a_holding_park_defers_the_deadlock_verdict_on_the_virtual_clock` | restated | JT-15 | `pinned::a_holding_park_defers_the_deadlock_verdict_on_the_virtual_clock` | 1 |  |  |
| 23 | `a_park_that_raises_holds_once_a_window_is_open_defers_the_verdict` | restated | JT-15 | `pinned::a_park_that_raises_holds_once_a_window_is_open_defers_the_verdict` | 1 |  | ends in `Deadlock`; [I] not fatal: the verdict is taken with every worker idle |
| 24 | `a_park_that_raises_holds_before_run_defers_the_verdict` | restated | JT-15 | `pinned::a_park_that_raises_holds_before_run_defers_the_verdict` | 1 |  | ends in `Deadlock`; [I] not fatal: the verdict is taken with every worker idle |
| 25 | `a_window_opened_by_the_first_pinned_task_is_held` | restated | JT-15 | `pinned::a_window_opened_by_the_first_pinned_task_is_held` | 1 |  | ends in `Deadlock`; [I] not fatal: the verdict is taken with every worker idle |
| 26 | `a_park_that_never_runs_pending_still_ends_main` | restated | JT-17 | `pinned::a_park_that_never_runs_pending_still_ends_main` | N>1 | yes |  |
| 27 | `a_park_that_returns_at_its_timeout_collects_a_pinned_timer` | restated | JT-15 | `pinned::a_park_that_returns_at_its_timeout_collects_a_pinned_timer` | 1 | yes |  |
| 28 | `an_interrupt_reaches_a_main_worker_in_a_custom_park` | restated | JT-17 | `pinned::fatal::an_interrupt_reaches_a_main_worker_in_a_custom_park` | N>1 | yes |  |
| 29 | `a_pinned_socket_read_completes_under_the_default_park` | restated | JT-15 | `pinned::a_pinned_socket_read_completes_under_the_default_park` | 1 | yes |  |
| 30 | `worker_panic::a_park_that_ignores_stopping_fails_in_debug_builds` | restated | JT-15 | `pinned::worker_panic::a_park_that_ignores_stopping_fails_in_debug_builds` | 1 |  | `#[should_panic]`, `cfg(debug_assertions)`: the main worker's check is `eml_sched`'s; [I] not `fatal::` (a Rust panic, no `eml_fatal`) |
| 31 | `worker_panic::a_park_whose_drop_panics_ends_the_run` | restated | JT-17 | `pinned::worker_panic::a_park_whose_drop_panics_ends_the_run` | N>1 |  | a panic of the `Park` (`eml_sched`), re-raised by the run sequence |
| 32 | `io_source::a_park_waiting_on_the_io_source_finishes_a_pinned_exchange` | restated | JT-15 | `pinned::io_source::a_park_waiting_on_the_io_source_finishes_a_pinned_exchange` | 1 | yes |  |
| 33 | `io_source::a_wake_with_nothing_in_flight_does_not_leave_the_source_ready` | restated | JT-15 | `pinned::io_source::a_wake_with_nothing_in_flight_does_not_leave_the_source_ready` | 1 | yes |  |
| 34 | `an_error_of_the_park_stops_the_run_as_a_park_failure` | restated | JT-15 | `pinned::fatal::an_error_of_the_park_stops_the_run_as_a_park_failure` | 1 |  | [I] fatal as above; the error is `eml_sched`'s (`<main worker>`) |

##### `crates/eml_vm/tests/seat.rs` (9)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_separate_run_refuses_session_roots` | jit-repl |  |  |  |  | session roots |
| 2 | `a_separate_machine_refuses_an_injected_driver` | not restated |  |  |  |  | [I] `Seat` internals: natively the seat follows from `with_driver` (5.3 H-1), so no separate run with an injected driver exists; JT-3's `run::an_injected_driver_at_two_workers_is_refused` is the native refusal |
| 3 | `a_separate_machine_runs_twice` | restated | JT-15 | `seat::a_separate_machine_runs_twice` | 1 | yes | one `NativeMachine`, the same program run twice (not appending); [I] fatal: the second run is interrupted by a virtual signal while sleeping, not fatal |
| 4 | `worker_0_is_a_spawned_thread_in_a_separate_run` | restated | JT-15 | `seat::worker_0_is_a_spawned_thread_in_a_separate_run` | 1 |  |  |
| 5 | `worker_panic::a_panic_on_worker_0_ends_a_separate_run` | not restated |  |  |  |  | [I] a Host panic inside a row is caught by the native `shim` (native.md 「包みの本体」) and is not re-raised with its payload |
| 6 | `worker_panic::a_machine_refuses_use_after_a_run_panicked` | not restated |  |  |  |  | VM `Machine` state after a panic (merged seat) |
| 7 | `worker_panic::a_panic_on_worker_1_reaches_the_caller_of_a_merged_run` | not restated |  |  |  |  | merged seat at 2 workers; Host panic re-raised (as above) |
| 8 | `worker_panic::a_panicked_heap_runs_its_finalizers_when_the_machine_drops` | not restated |  |  |  |  | [I] needs the Host panic re-raised (as above) |
| 9 | `worker_panic::a_panicked_heap_on_worker_1_runs_its_finalizers_when_the_machine_drops` | not restated |  |  |  |  | [I] as above |

##### `crates/eml_rows/tests/gui.rs` (21)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `counter` | restated | JT-15 | `gui::counter` | 1 |  |  |
| 2 | `a_program_without_a_gui_runs_as_under_the_default_park` | restated | JT-17 | `gui::a_program_without_a_gui_runs_as_under_the_default_park` | N>1 |  |  |
| 3 | `two_sequential_runs_share_one_loop_and_one_holds_period` | restated | JT-15 | `gui::two_sequential_runs_share_one_loop_and_one_holds_period` | 1 |  |  |
| 4 | `a_widget_from_an_earlier_gui_run_fails_not_found` | restated | JT-15 | `gui::a_widget_from_an_earlier_gui_run_fails_not_found` | 1 |  |  |
| 5 | `a_post_from_the_gui_task_fails_when_the_queue_is_full` | restated | JT-15 | `gui::a_post_from_the_gui_task_fails_when_the_queue_is_full` | 1 |  |  |
| 6 | `posts_from_other_tasks_wait_for_room_and_all_arrive` | restated | JT-17 | `gui::posts_from_other_tasks_wait_for_room_and_all_arrive` | N>1 |  |  |
| 7 | `a_panicking_run_is_reaped_and_a_later_deadlock_is_reported` | restated | JT-15 | `gui::a_panicking_run_is_reaped_and_a_later_deadlock_is_reported` | 1 |  | ends in `Deadlock` or a virtual interrupt with every worker idle; [I] not fatal |
| 8 | `a_cancelled_run_is_reaped_and_a_later_deadlock_is_reported` | restated | JT-15 | `gui::a_cancelled_run_is_reaped_and_a_later_deadlock_is_reported` | 1 |  | ends in `Deadlock` or a virtual interrupt with every worker idle; [I] not fatal |
| 9 | `a_run_cancelled_before_the_open_leaves_the_gui_usable` | restated | JT-15 | `gui::a_run_cancelled_before_the_open_leaves_the_gui_usable` | 1 |  |  |
| 10 | `native_events_come_before_posted_messages` | restated | JT-15 | `gui::native_events_come_before_posted_messages` | 1 |  |  |
| 11 | `a_virtual_interrupt_ends_a_run_with_an_open_ui` | restated | JT-15 | `gui::a_virtual_interrupt_ends_a_run_with_an_open_ui` | 1 |  | ends in `Deadlock` or a virtual interrupt with every worker idle; [I] not fatal |
| 12 | `quit_with_an_open_ui_requests_every_window_to_close` | restated | JT-15 | `gui::quit_with_an_open_ui_requests_every_window_to_close` | 1 |  |  |
| 13 | `quit_after_the_run_returned_interrupts_the_program` | restated | JT-17 | `gui::fatal::quit_after_the_run_returned_interrupts_the_program` | N>1 | yes |  |
| 14 | `a_second_concurrent_run_fails` | restated | JT-15 | `gui::a_second_concurrent_run_fails` | 1 |  |  |
| 15 | `without_the_gui_park_the_gui_is_not_available` | restated | JT-15 | `gui::without_the_gui_park_the_gui_is_not_available` | 1 |  |  |
| 16 | `a_failed_backend_creation_fails_each_run_and_lowers_the_holds` | restated | JT-15 | `gui::a_failed_backend_creation_fails_each_run_and_lowers_the_holds` | 1 |  | cfg: not `gui-native`; ends in `Deadlock` [I] not fatal |
| 17 | `the_appkit_backend_is_made_only_when_a_run_asks_for_a_gui` | restated | JT-15 | `gui::the_appkit_backend_is_made_only_when_a_run_asks_for_a_gui` | 1 |  | cfg: `gui-native` on macOS |
| 18 | `the_qt_backend_is_made_only_when_a_run_asks_for_a_gui` | restated | JT-15 | `gui::the_qt_backend_is_made_only_when_a_run_asks_for_a_gui` | 1 |  | cfg: `gui-native` on Linux |
| 19 | `the_winui_backend_is_made_only_when_a_run_asks_for_a_gui` | restated | JT-15 | `gui::the_winui_backend_is_made_only_when_a_run_asks_for_a_gui` | 1 |  | cfg: `gui-native` on Windows |
| 20 | `progress_posts_from_off_main_work` | restated | JT-17 | `gui::progress_posts_from_off_main_work` | N>1 |  |  |
| 21 | `pinned_net_io_completes_inside_a_gui_run_on_the_real_clock` | restated | JT-15 | `gui::pinned_net_io_completes_inside_a_gui_run_on_the_real_clock` | 1 | yes |  |

##### `crates/eml_vm/tests/ffi.rs` (34)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_c_function_returns_an_int_in_both_modes` | restated | JT-16 | `ffi::a_c_function_returns_an_int_in_both_modes` | 1 |  | a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one |
| 2 | `an_i32_argument_is_range_checked_before_the_call` | restated | JT-16 | `ffi::an_i32_argument_is_range_checked_before_the_call` | 1 |  | a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one |
| 3 | `an_uncaught_range_panic_is_a_runtime_error_at_the_call` | restated | JT-16 | `ffi::fatal::an_uncaught_range_panic_is_a_runtime_error_at_the_call` | 1 |  | synchronous C call |
| 4 | `a_null_handle_raises_panic_and_allocates_nothing` | restated | JT-16 | `ffi::a_null_handle_raises_panic_and_allocates_nothing` | 1 |  | a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one |
| 5 | `a_handle_runs_its_dtor_once_when_dropped` | restated | JT-16 | `ffi::a_handle_runs_its_dtor_once_when_dropped` | 1 |  | a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one |
| 6 | `a_c_function_reads_and_writes_raw_arrays` | restated | JT-16 | `ffi::a_c_function_reads_and_writes_raw_arrays` | 1 |  | a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one |
| 7 | `strings_and_bytes_pass_their_payload_pointer` | restated | JT-16 | `ffi::strings_and_bytes_pass_their_payload_pointer` | 1 |  | a synchronous C call (accepted natively today); [I] `c::` has similar programs, not compared one by one |
| 8 | `loading_the_same_c_function_twice_keeps_one_entry` | jit-repl |  |  |  |  | `Machine::extend` (appending) |
| 9 | `a_redeclared_c_function_with_another_signature_is_a_mismatch` | jit-repl |  |  |  |  | `Machine::extend` (appending) |
| 10 | `a_misaligned_linked_table_is_a_programming_error` | not restated |  |  |  |  | the VM's `CodeBase::load` check (`should_panic`) |
| 11 | `c_calls_on_two_workers` | restated | JT-17 | `ffi::c_calls_on_two_workers` | N>1 |  | [I] reads `claims` in place of `placed`; OPEN: 7.5 T-3 refuses this form and K2 wants the same expected values; the Steward rules (13.10 item 12) |
| 12 | `the_disassembly_names_the_c_function` | not restated |  |  |  |  | a VM disassembly |
| 13 | `a_blocking_call_is_submitted_as_a_job` | restated | JT-16 | `ffi::a_blocking_call_is_submitted_as_a_job` | 1 |  | `with_driver` (site ffi.rs:528, `run_counting`), one merged worker |
| 14 | `a_cancelled_task_submits_no_job` | restated | JT-16 | `ffi::a_cancelled_task_submits_no_job` | 1 |  | `with_driver` (site ffi.rs:528, `run_counting`), one merged worker |
| 15 | `a_cancelled_blocking_call_destroys_its_handle_result` | restated | JT-16 | `ffi::a_cancelled_blocking_call_destroys_its_handle_result` | 1 |  |  |
| 16 | `a_blocking_call_whose_job_cannot_run_fails_with_io` | restated | JT-16 | `ffi::a_blocking_call_whose_job_cannot_run_fails_with_io` | 1 |  | `with_driver` (site ffi.rs:528, `run_counting`), one merged worker |
| 17 | `a_blocking_range_panic_creates_no_record` | restated | JT-16 | `ffi::a_blocking_range_panic_creates_no_record` | 1 |  | `with_driver` (site ffi.rs:528, `run_counting`), one merged worker |
| 18 | `a_blocking_null_handle_panics` | restated | JT-16 | `ffi::a_blocking_null_handle_panics` | 1 |  |  |
| 19 | `two_loads_of_a_blocking_row_compare_equal` | jit-repl |  |  |  |  | `Machine::extend` (appending) |
| 20 | `a_blocking_call_copies_mixed_object_arguments` | restated | JT-16 | `ffi::a_blocking_call_copies_mixed_object_arguments` | 1 |  |  |
| 21 | `a_blocking_call_copies_mixed_object_arguments_on_the_pool` | restated | JT-16 | `ffi::a_blocking_call_copies_mixed_object_arguments_on_the_pool` | 1 | yes |  |
| 22 | `a_blocking_call_writes_an_array_on_the_pool` | restated | JT-16 | `ffi::a_blocking_call_writes_an_array_on_the_pool` | 1 | yes |  |
| 23 | `another_task_runs_during_a_blocking_call` | restated | JT-16 | `ffi::another_task_runs_during_a_blocking_call` | 1 | yes |  |
| 24 | `a_blocking_call_runs_on_the_driver_of_worker_one` | restated | JT-17 | `ffi::a_blocking_call_runs_on_the_driver_of_worker_one` | N>1 | yes |  |
| 25 | `a_cancelled_blocking_call_resumes_after_its_job` | restated | JT-16 | `ffi::a_cancelled_blocking_call_resumes_after_its_job` | 1 | yes |  |
| 26 | `a_failing_scope_waits_for_its_cancelled_blocking_call` | restated | JT-16 | `ffi::fatal::a_failing_scope_waits_for_its_cancelled_blocking_call` | 1 | yes | ends in the re-raised `Panic` |
| 27 | `a_cancelled_blocking_call_writes_its_array_back` | restated | JT-16 | `ffi::a_cancelled_blocking_call_writes_its_array_back` | 1 | yes |  |
| 28 | `a_blocking_call_receives_a_large_array_itself` | restated | JT-16 | `ffi::a_blocking_call_receives_a_large_array_itself` | 1 | yes |  |
| 29 | `a_blocking_call_receives_a_copy_of_a_small_array` | restated | JT-16 | `ffi::a_blocking_call_receives_a_copy_of_a_small_array` | 1 | yes |  |
| 30 | `a_blocking_call_fills_a_large_array_on_the_pool` | restated | JT-16 | `ffi::a_blocking_call_fills_a_large_array_on_the_pool` | 1 | yes |  |
| 31 | `another_task_allocates_while_a_blocking_call_writes_a_large_array` | restated | JT-16 | `ffi::another_task_allocates_while_a_blocking_call_writes_a_large_array` | 1 | yes |  |
| 32 | `a_blocking_call_reads_a_large_string_shared_with_another_worker` | restated | JT-17 | `ffi::a_blocking_call_reads_a_large_string_shared_with_another_worker` | N>1 | yes |  |
| 33 | `a_blocking_call_reads_a_large_constant_string` | restated | JT-16 | `ffi::a_blocking_call_reads_a_large_constant_string` | 1 | yes |  |
| 34 | `a_job_dropped_at_the_cancellation_point_releases_its_pin` | restated | JT-16 | `ffi::a_job_dropped_at_the_cancellation_point_releases_its_pin` | 1 |  |  |

##### `crates/eml_vm/tests/ffi_abandon.rs` (12)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `an_exit_during_a_blocking_call_keeps_its_code` | restated | JT-16 | `ffi_abandon::an_exit_during_a_blocking_call_keeps_its_code` | 1 | yes | `exit` at one worker |
| 2 | `an_exit_during_a_blocking_call_keeps_its_code_on_worker_one` | restated | JT-17 | `ffi_abandon::fatal::an_exit_during_a_blocking_call_keeps_its_code_on_worker_one` | N>1 | yes | `exit` at 2 or 3 workers |
| 3 | `two_hung_workers_share_one_budget` | restated | JT-17 | `ffi_abandon::fatal::two_hung_workers_share_one_budget` | N>1 | yes | `exit` at 2 or 3 workers |
| 4 | `an_interrupt_during_a_blocking_call_recovers` | restated | JT-16 | `ffi_abandon::an_interrupt_during_a_blocking_call_recovers` | 1 | yes | one load, run and close; natively the `Unrecovered` check holds trivially; [I] not fatal (the interrupt is read while the task waits) |
| 5 | `an_interrupt_during_a_blocking_call_recovers_on_worker_one` | restated | JT-17 | `ffi_abandon::fatal::an_interrupt_during_a_blocking_call_recovers_on_worker_one` | N>1 | yes |  |
| 6 | `a_machine_that_abandoned_a_job_runs_again` | jit-repl |  |  |  | yes | `Machine::extend` after recovery |
| 7 | `a_handle_lent_to_an_abandoned_call_is_destroyed_after_it_returns` | restated | JT-16 | `ffi_abandon::a_handle_lent_to_an_abandoned_call_is_destroyed_after_it_returns` | 1 | yes | `exit` at one worker |
| 8 | `an_array_lent_to_an_abandoned_call_is_written_to_a_copy` | restated | JT-16 | `ffi_abandon::an_array_lent_to_an_abandoned_call_is_written_to_a_copy` | 1 | yes | `exit` at one worker |
| 9 | `execute_keeps_the_exit_code_of_a_run_that_abandoned_a_job` | restated | JT-16 | `ffi_abandon::execute_keeps_the_exit_code_of_a_run_that_abandoned_a_job` | 1 | yes | `exit` at one worker |
| 10 | `a_large_array_lent_to_an_abandoned_call_keeps_its_page` | restated | JT-16 | `ffi_abandon::a_large_array_lent_to_an_abandoned_call_keeps_its_page` | 1 | yes | `exit` at one worker; [I] the nearest original of H-5's new `a_call_the_run_abandoned_still_reads_its_lent_argument` |
| 11 | `a_large_array_lent_on_worker_one_keeps_its_page` | restated | JT-17 | `ffi_abandon::fatal::a_large_array_lent_on_worker_one_keeps_its_page` | N>1 | yes | `exit` at 2 or 3 workers |
| 12 | `a_large_string_lent_to_an_abandoned_call_is_read_after_recovery` | jit-repl |  |  |  | yes | `Machine::extend` after recovery |

##### `crates/eml_vm/tests/workers.rs` (34)

| # | Test | Class | Unit | Native path | N | Real time | Note |
|---|---|---|---|---|---|---|---|
| 1 | `a_run_with_workers_starts_them_at_the_start` | restated | JT-17 | `workers::a_run_with_workers_starts_them_at_the_start` | N>1 |  |  |
| 2 | `the_workers_exist_before_the_first_fork` | restated | JT-17 | `workers::the_workers_exist_before_the_first_fork` | N>1 |  |  |
| 3 | `code_with_roots_starts_no_worker` | jit-repl |  |  |  |  | session roots and `Machine::extend` |
| 4 | `an_interrupt_ends_a_run_with_idle_workers` | restated | JT-17 | `workers::fatal::an_interrupt_ends_a_run_with_idle_workers` | N>1 | yes |  |
| 5 | `a_child_runs_on_another_worker` | restated | JT-17 | `workers::a_child_runs_on_another_worker` | N>1 |  | [I] reads `claims` in place of `placed`; OPEN: 7.5 T-3 refuses this form and K2 wants the same expected values; the Steward rules (13.10 item 12) |
| 6 | `stats_at_two_workers_equal_one_worker` | restated | JT-17 | `workers::stats_at_two_workers_equal_one_worker` | N>1 |  | [I] reads `claims` in place of `placed`; at risk of K2: 7.4.2 row 12 makes `shared_objects` and `reuses` schedule-dependent natively at N > 1; OPEN: 7.5 T-3 refuses this form and K2 wants the same expected values; the Steward rules (13.10 item 12) |
| 7 | `a_shown_result_from_a_child_is_released_before_the_checks` | jit-repl |  |  |  |  | `Machine::run_shown` (the REPL's shown result) |
| 8 | `an_interrupt_stops_a_child_on_another_worker` | restated | JT-17 | `workers::fatal::an_interrupt_stops_a_child_on_another_worker` | N>1 | yes |  |
| 9 | `an_interrupt_reaches_worker_0_parked_in_join_wait` | restated | JT-17 | `workers::fatal::an_interrupt_reaches_worker_0_parked_in_join_wait` | N>1 | yes |  |
| 10 | `an_interrupt_reaches_a_parked_worker_without_a_doorbell` | restated | JT-17 | `workers::fatal::an_interrupt_reaches_a_parked_worker_without_a_doorbell` | N>1 | yes |  |
| 11 | `exit_abandons_a_child_on_another_worker` | restated | JT-17 | `workers::fatal::exit_abandons_a_child_on_another_worker` | N>1 |  | `exit` at 2 workers |
| 12 | `a_heap_error_in_a_placed_child_ends_the_run` | not restated |  |  |  |  | [I] item 4: the checked audit names `<native code>`; the test expects `twice` |
| 13 | `a_depth_error_in_a_placed_child_ends_the_run` | not restated |  |  |  |  | pins `max_depth` (item 1) |
| 14 | `a_depth_error_in_a_job_stops_the_run` | not restated |  |  |  |  | pins `max_depth` (item 1) |
| 15 | `a_job_is_placed_on_an_idle_worker` | restated | JT-17 | `workers::a_job_is_placed_on_an_idle_worker` | N>1 |  | [I] reads what the job did in place of `placed_jobs`; OPEN: 7.5 T-3 refuses this form and K2 wants the same expected values; the Steward rules (13.10 item 12) |
| 16 | `exit_abandons_a_job_on_another_worker` | restated | JT-17 | `workers::fatal::exit_abandons_a_job_on_another_worker` | N>1 |  | `exit` at 3 workers; [I] reads what the job did in place of `placed_jobs`; OPEN: 7.5 T-3 refuses this form and K2 wants the same expected values; the Steward rules (13.10 item 12) |
| 17 | `a_cancelled_job_on_another_worker_counts_one_cancel` | restated | JT-17 | `workers::a_cancelled_job_on_another_worker_counts_one_cancel` | N>1 |  | [I] reads what the job did in place of `placed_jobs`; OPEN: 7.5 T-3 refuses this form and K2 wants the same expected values; the Steward rules (13.10 item 12) |
| 18 | `recovery_after_an_error_drops_n_heaps` | jit-repl |  |  |  |  | recovery of a `Machine` |
| 19 | `recovery_after_a_child_error_on_another_worker` | jit-repl |  |  |  |  | recovery of a `Machine` |
| 20 | `a_child_error_ends_the_run_while_the_other_child_runs` | not restated |  |  |  |  | pins `max_depth` (item 1) |
| 21 | `two_failing_children_on_two_workers_report_the_first_error` | not restated |  |  |  |  | pins `max_depth` (item 1) |
| 22 | `the_first_error_written_wins_on_either_worker` | not restated |  |  |  |  | pins `max_depth` (item 1) |
| 23 | `a_timer_task_and_a_child_on_other_workers_agree` | restated | JT-17 | `workers::a_timer_task_and_a_child_on_other_workers_agree` | N>1 |  | [I] reads `claims` in place of `placed`; OPEN: 7.5 T-3 refuses this form and K2 wants the same expected values; the Steward rules (13.10 item 12) |
| 24 | `nested_children_place_on_eight_workers` | not restated |  |  |  |  | [I] pins exactly 7 `placed` forks (the VM's placement rule); a native fork is placed only when another worker claims it |
| 25 | `the_first_start_places_on_worker_1` | restated | JT-17 | `workers::the_first_start_places_on_worker_1` | N>1 |  |  |
| 26 | `exit_in_a_task_on_another_worker` | restated | JT-17 | `workers::fatal::exit_in_a_task_on_another_worker` | N>1 |  | `exit` at 2 workers |
| 27 | `a_timer_on_worker_1_advances_the_virtual_clock` | restated | JT-17 | `workers::a_timer_on_worker_1_advances_the_virtual_clock` | N>1 |  |  |
| 28 | `a_timer_on_worker_1_fires_on_the_real_clock` | restated | JT-17 | `workers::a_timer_on_worker_1_fires_on_the_real_clock` | N>1 | yes |  |
| 29 | `handles_dropped_on_every_worker_are_freed_once` | restated | JT-17 | `workers::handles_dropped_on_every_worker_are_freed_once` | N>1 |  |  |
| 30 | `the_fast_mode_runs_tasks_on_four_workers` | restated | JT-17 | `workers::the_fast_mode_runs_tasks_on_four_workers` | N>1 |  |  |
| 31 | `a_try_send_loop_takes_in_the_frees_of_its_receiver` | restated | JT-17 | `workers::a_try_send_loop_takes_in_the_frees_of_its_receiver` | N>1 |  | [I] (i): holds if native code takes in remote frees at `share` as the VM does |
| 32 | `a_spawn_loop_takes_in_the_frees_of_its_tasks` | restated | JT-17 | `workers::a_spawn_loop_takes_in_the_frees_of_its_tasks` | N>1 |  | [I] (i): holds if native code takes in remote frees at `share` as the VM does |
| 33 | `the_fast_mode_runs_the_data_parallel_functions_on_four_workers` | restated | JT-17 | `workers::the_fast_mode_runs_the_data_parallel_functions_on_four_workers` | N>1 |  | [I] reads `claims` in place of `placed`; OPEN: 7.5 T-3 refuses this form and K2 wants the same expected values; the Steward rules (13.10 item 12) |
| 34 | `tasks_on_other_workers_run_while_main_blocks_in_an_extern` | restated | JT-17 | `workers::tasks_on_other_workers_run_while_main_blocks_in_an_extern` | N>1 | yes |  |

### 13.2 The matrix: refused UI files, their rows, and the UI files per unit (JT-1 (b))

Source: JT-1 (b): the matrix "refused UI file -> what its compiled program reaches" (the working file under `.git/nc-keep/jt/`, copied whole; its headings demoted).

Read at f1f843d2 (branch `plan/jit-tasks`, JT-1 part 2). Derived from the compiled programs; no file was run.

#### How it was derived

- Harness: `.git/nc-keep/jt/work/p2/jt1_matrix.rs`, copied to `crates/eml_cli/examples/jt1_matrix.rs` (an untracked file; no tracked file was touched), run once with `bash .git/nc-keep/jt/dev.sh timeout 900 cargo run -q -p eml_cli --example jt1_matrix` (exit 0), then the `examples/` directory was removed (`git status --short` afterwards showed only part 1's two staged files). It walks `tests/ui/run` and `tests/ui/run-fail` with the UI harness's own `marked_files` (`#[path]` to `crates/eml_cli/tests/common/mod.rs`), skips `-- native: skip` files as `for_each_native_file` does, compiles each entry with `Session::compile` as `ui.rs`'s `compile` does, calls `eml_native::unsupported` on it, and for every refused file prints each LIR function with the task rows (`Extern::is_async`, the 101 rows) its `let`s call, its `par` calls and its blocking C calls (`ExternRef::CSubmit` / `CTake`), and the `FnIdx`es its `Debug` text names. Output: `work/p2/matrix-raw.txt`. Analysis: `work/p2/analyze_b.py` (row -> unit from `i-rows.md`, 101 rows), output `work/p2/b-files.json`.
- Check against the count snapshots (`crates/eml_cli/tests/snapshots/integration__ui__run_native.snap`, `..._run_fail_native.snap`): the harness found `run` 492 accepted, 5 skipped, 148 refused (first form: `async row` 123, `par` 25) and `run-fail` 47 accepted, 2 skipped, 35 refused (`async row` 34, `par` 1): the snapshots' numbers exactly. 183 refused files.
- "Reaches" = the program contains the row anywhere, which is what decides refusal (`unsupported` scans every function; `NativeMachine::load`'s doc says a refused form panics in the lowering, and the lowering lowers every function). The `FnIdx` closure from the entry is not used: it misses the handler clauses (159 of the 159 files with a task row hold rows outside it).
- "Turns on" = the last unit among: the units of its rows (i), JT-8 for `par`, JT-16 for blocking C, and the unit whose harness change a mark needs (JT-13 for `-- clock: real` and `-- signal:`, "the harness honours the clock and signal marks natively"; JT-15 for `-- gui: stub`). The marks move no file: every marked file reaches a row of that unit or a later one anyway.

#### The finding: ten rows are in every program that loads `Std.Async`

Every one of the 159 refused files that holds any task row holds these ten, and no file holds only some of them:

| Row | Unit (i) | Held by |
|---|---|---|
| `AsyncPark` | JT-7 | `Std.Async.start_task$handle0$await_cell` |
| `AsyncReady` | JT-7 | `Std.Async.start_task$handle0$reschedule` |
| `AsyncParkTime` | JT-9 | `Std.Async.start_task$handle0$await_time` |
| `AsyncParkDrain` | JT-9 | `Std.Async.start_task$handle0$await_drain` |
| `AsyncParkSend` | JT-11 | `Std.Async.start_task$handle0$await_send` |
| `AsyncParkRecv` | JT-11 | `Std.Async.start_task$handle0$await_recv` |
| `AsyncParkIo` | JT-12 | `Std.Async.start_task$handle0$await_io` |
| `AsyncParkIoUntil` | JT-12 | `Std.Async.start_task$handle0$await_io_until` |
| `AsyncParkSignal` | JT-13 | `Std.Async.start_task$handle0$await_signal` |
| `AsyncOpReady` | JT-12 | `Std.Async.io_wait` |

`Std.Async.start_task`, `resume_task`, `io_wait` and `resume_io` are the engine's entry functions of vm.md 「`Async`のタスク」; they are placed in every program that loads `Std.Async`, also when nothing starts a task (`std/Atomic.em` says it imports `Async` for that reason). `start_task` installs the `Async` handler, whose nine clauses each call one park row. Example: `run/std/std_atomic.em` (`main : Unit -> <IO> Unit`, four `Atomic` calls, no task) holds the four `Atomic` rows and these ten; `run/io/try_io_pipe_stderr_on_proc.em` (no `Async` at all in its text; `Exec` loads it) holds only these ten.

Consequences, by the plan's row -> unit map (i) and its unit order:

1. **No refused file with a task row turns on before JT-13.** JT-6 turns on 0 files, JT-7 0, JT-8 24 (the `par` files with no task row), JT-9 to JT-12 0, JT-13 133, JT-14 9, JT-15 10, JT-16 7.
2. JT-6's Tests line "`std_atomic.em` natively" and S-13's "`tests/ui/run/std/std_atomic.em` and `tests/ui/run/async/counter.em` pass natively" cannot hold at JT-6: both files hold `AsyncParkSignal` (JT-13). This is a plan item that cannot be met as written (for the Architect, 9.6).
3. `[I]` The same holds for the restated tests: a VM test's program that loads `Std.Async` (every `tasks.rs`, `chan.rs`, `io.rs`, `signal.rs`, `pinned.rs`, `gui.rs` program, and the `Std.Async` ones of `api.rs`, `ffi.rs`, `ffi_abandon.rs`, `workers.rs`) contains the same ten rows, so `NativeMachine::load` cannot lower it until the last of the ten has a lowering. JT-10 (restated `tasks`, after JT-9) and JT-11 (restated `chan`) cannot run their restated tests in the plan's order. Inferred: the test programs were not compiled by the harness, but they load `Std.Async` and the mechanism is the same.
4. The stand-in tests of `eml_nrt` (Rust thunks, no compiled program) are not affected.

#### The smallest row set that turns a first UI file on (JT-7's set)

- The smallest set is the ten rows above: they alone turn on `run/io/try_io_pipe_stderr_on_proc.em` (no mark, no `par`, no other task row). Next, with 15 rows (the ten and `AsyncRootStart`, `AsyncRootResult`, `AsyncFinishOk`, `AsyncFinishIo`, `AsyncFinishPanic`): `run/io/try_io_lin_pair_after_yield.em` and `run-fail/async/limit_memory_ends_the_run.em` (an `Async` `main` that starts no task). With the plan's 12 JT-7 rows and the ten: 8 files (list under P1 below). No set without all ten turns any file on.
- Of the plan's 12 JT-7 rows, `AsyncStartInRaw` is needed by none of these 8 files (it comes with scopes: `Std.Async.timeout`, `try_panic` specialisations of `Async.scope`); the other 11 are each needed by at least one of them. `AsyncPark` and `AsyncReady` are among the ten.

#### Does the entry wrapper or a std wrapper reach a later group's row?

- The entry wrapper: no. `entry$main` holds `AsyncRootStart`, `AsyncRootResult`; `Std.Async.bottom` holds `AsyncFinishOk`, `AsyncFinishIo`, `AsyncFinishPanic`: all JT-7 (156 files).
- The engine's `Async` entry functions: yes, the ten rows above (JT-9, JT-11, JT-12, JT-13 rows), in every program that loads `Std.Async`.
- Std wrappers a program calls (by function name; optimize's specialised copies of `Prelude.try_panic` / `try_io` carry user code, so only `Std.` names are cited): `Std.Async.timeout` holds `AsyncCancelPoint`, `AsyncCancelScopeRaw`, `AsyncOpenScope`, `AsyncCloseScope`, `AsyncLeaveScope`, `AsyncShieldEnter`, `AsyncShieldLeave` (JT-9) and `AsyncStartInRaw` (JT-7); every `Std.Net` operation (`listen`, `connect`, `accept`, `read_chunk`, `write_bytes`, ...) holds `AsyncCancelPoint` (JT-9) and `AsyncOpReady` (JT-12); `Std.Tls.close` holds `AsyncShieldEnter` / `Leave` (JT-9) and `Net` rows (JT-13); `Std.Gui.run_here` / `next_message` hold `Chan` rows (JT-11); `Std.Chan.start_forwarders` holds `AsyncStartRaw`, `AsyncDetach` (JT-7); `Std.Exec.output` holds `StreamSource` (JT-12); `Std.Http.exchange` holds `TlsSubmitClient` (JT-13). `Std.Async.start` holds only `AsyncStartRaw` (JT-7); `Std.Async.race` `AsyncTakeResult` (JT-7); `Std.Async.arm` `AsyncClaimScope` (JT-9). None of these moves a file later than its own groups already put it, except through the ten rows.

#### PROPOSED (for the Architect and the Steward; 7.2 is not reordered)

**P1: the eight later rows among the ten move to JT-7**: `AsyncParkTime`, `AsyncParkDrain` (from JT-9), `AsyncParkSend`, `AsyncParkRecv` (from JT-11), `AsyncParkIo`, `AsyncParkIoUntil`, `AsyncOpReady` (from JT-12), `AsyncParkSignal` (from JT-13). Each is a park row of the handler (its body parks the continuation with `cells` and a wait kind) or the readiness probe of `io_wait`; what each wait waits on (the timer, the channel reservation, the driver op, the watched signal) is set up by other rows or registry calls that stay in their units, `[I]`: whether each park row's body can be written at JT-7 without that unit's machinery (JT-13's `Registry::watch` "in the registering section" is named with `AsyncParkSignal`; `AsyncParkTime`'s deadline and `AsyncOpReady`'s H-9 answer belong to JT-9 and JT-12) is the Architect's to rule. With P1, by unit (cumulative in brackets): JT-6 0, JT-7 8 (8), JT-8 24 (32), JT-9 42 (74), JT-11 14 (88), JT-12 10 (98), JT-13 59 (157), JT-14 9 (166), JT-15 10 (176), JT-16 7 (183).

Without P1 (or another change the Architect rules), the plan's per-unit UI steps of 7.4.2 row 10 are 0 for JT-6, JT-7, JT-9, JT-11, JT-12, JT-6's `std_atomic.em` test and S-13's JT-6 reading cannot hold, and (consequence 3) JT-10's and JT-11's restated tests cannot load. The alternatives I can see, not evaluated: a row lowering that ends the run with an internal error until its unit (a temporary stub reachable from a real program), or not placing the handler's clauses for a program that starts no task (a translate change outside the plan's file map, and of no help to a program that starts a task).

**The order JT-9 to JT-15.** Under P1, the sets of units the 183 files need are (count, units): 50 {7, 9, 13}; 42 {7, 9}; 24 {8}; 13 {7, 9, 11}; 10 {7, 9, 12}; 6 {7}; 5 {7, 9, 12, 13}; 4 {7, 16}; 4 {7, 14}; 4 {7, 9, 15}; 4 {7, 9, 11, 15}; 3 {7, 9, 14}; 2 {7, 13, 16}; 2 {7, 8, 14}; 2 {6, 7}; 2 {7, 13}; 1 each {7, 9, 13, 16}, {7, 9, 11, 12, 13}, {7, 9, 12, 13, 15}, {7, 9, 11, 14, 15}, {7, 11}, {7, 9, 11, 13}. JT-9 is needed by 136 files and stays first. Summing each file's turn-on position over the 720 orders of JT-9, JT-11 .. JT-15 (lower turns files on earlier): the plan's order scores 848; JT-9, JT-12, JT-13, JT-11, JT-14, JT-15 scores 809 (JT-12 +10, JT-13 +57, JT-11 +16); the best, 767, puts JT-13 right after JT-9 (JT-13 +52, then JT-11 +15, JT-12 +16). JT-13 builds on JT-12's I/O row pattern (`own_driver`, `RawBuf`, lent memory, the op record: JT-12's review line), so I do not propose putting it before JT-12. Proposal: **confirm the order JT-9, JT-11, JT-12, JT-13, JT-14, JT-15**, or, if the Steward wants the 45 `Net` files earlier, **PROPOSED order B: JT-9, JT-12, JT-13, JT-11, JT-14, JT-15** (no dependency of JT-12 or JT-13 on the `Chan` rows was found in the matrix: no `Net`, `Stream` or `Exec` std wrapper holds a `Chan` row; the GUI's `Chan` use is JT-15's, still after JT-11). Without P1 the order of JT-9 to JT-12 makes no difference to the UI files (all wait for JT-13).

#### `AsyncCancelRaw` (part 1: JT-9, PROPOSED)

It is in 10 refused files, always through user code calling `Async.cancel` (held by `Prelude.try_panic` specialisations, `drainers`), never through a std wrapper. 9 of the 10 also hold JT-9 rows (scopes, `AsyncCancelPoint`, `AsyncSpendBudget`, `AsyncCancelMembers`); the tenth, `run/async/cancel_persists.em`, holds no other row beyond JT-7's. Under the plan's map the 10 turn on at JT-13 (9) and JT-16 (1). Under P1 with `AsyncCancelRaw` at JT-9: JT-9 6, JT-12 2, JT-13 1, JT-16 1; with it at JT-7 instead, `cancel_persists.em` alone moves from JT-9 to JT-7. The matrix supports JT-9 (it travels with the scope and cancel rows) and does not require it; JT-7 would buy one file.

#### UI files per unit

##### By the plan's map and order

- JT-8 (24): `run-fail/par/uncaught_child_panic.em`, `run/par/both.em`, `run/par/collections.em`, `run/par/continuation_reaches_live_handler.em`, `run/par/fresh_result.em`, `run/par/handlers_inside_children.em`, `run/par/leftmost_panic_wins.em`, `run/par/lin_result_dropped_on_panic.em`, `run/par/lin_through_children.em`, `run/par/map_boxed_input.em`, `run/par/nested.em`, `run/par/pair_of_values.em`, `run/par/panic_in_child.em`, `run/par/panic_reaches_nearest_try_panic.em`, `run/par/par_as_value.em`, `run/par/poly_lin_resend.em`, `run/par/poly_lin_resend_shared_elements.em`, `run/par/range_panics.em`, `run/par/reduce_float_bits.em`, `run/par/rewound_continuation_reaches_live_handler.em`, `run/par/shared_capture.em`, `run/par/spine_shape.em`, `run/par/try_map_leftmost_err.em`, `run/par/unboxed_shared.em`
- JT-13 (133): `run-fail/async/await_rethrows_panic.em`, `run-fail/async/cancelled_run.em`, `run-fail/async/caught_await_still_fails_run.em`, `run-fail/async/chan_deadlock.em`, `run-fail/async/drain_own_scope.em`, `run-fail/async/exec_needs_the_real_driver.em`, `run-fail/async/exec_pipe_stderr_on_run.em`, `run-fail/async/exec_write_after_exit.em`, `run-fail/async/limit_memory_ends_the_run.em`, `run-fail/async/main_failure_names_main.em`, `run-fail/async/net_accept_deadlock.em`, `run-fail/async/net_read_deadlock.em`, `run-fail/async/signal_instead_of_deadlock.em`, `run-fail/async/signal_interrupt_unheard.em`, `run-fail/async/signal_terminate_unheard.em`, `run-fail/async/signal_wait_deadlock.em`, `run-fail/async/spawned_failure_fails_run.em`, `run-fail/async/stream_missing_file.em`, `run-fail/http/downgrade.em`, `run-fail/http/too_many_redirects.em`, `run-fail/http/truncated.em`, `run-fail/tls/bad_ca.em`, `run-fail/tls/cancelled_setup.em`, `run-fail/tls/line_too_long.em`, `run-fail/tls/no_roots.em`, `run-fail/tls/server_closes_before_handshake.em`, `run-fail/tls/truncated.em`, `run-fail/tls/unknown_ca.em`, `run-fail/tls/write_after_shutdown.em`, `run/async/await_cancelled.em`, `run/async/cancel.em`, `run/async/cancel_persists.em`, `run/async/cancel_reaches_open_scopes.em`, `run/async/cancel_requested.em`, `run/async/cancelled_file.em`, `run/async/cancelled_kind.em`, `run/async/chan_cancel_points.em`, `run/async/chan_cancelled_sender.em`, `run/async/chan_close.em`, `run/async/chan_many.em`, `run/async/chan_merge.em`, `run/async/chan_mut_unboxed_array.em`, `run/async/chan_mutarray.em`, `run/async/chan_rendezvous.em`, `run/async/chan_reply.em`, `run/async/chan_send_recv.em`, `run/async/chan_unclosed.em`, `run/async/chan_woken_retry.em`, `run/async/check_cancelled.em`, `run/async/closed_scope.em`, `run/async/counter.em`, `run/async/drain_within.em`, `run/async/drain_within_cancelled.em`, `run/async/drain_within_cancelled_at_deadline.em`, `run/async/drain_within_deadline_coincides.em`, `run/async/drop_cancels.em`, `run/async/drop_handle.em`, `run/async/exec_child_released_on_abort.em`, `run/async/exec_pipeline.em`, `run/async/exec_stderr_split.em`, `run/async/exec_stdin_text.em`, `run/async/exec_wait_all.em`, `run/async/exit_in_task.em`, `run/async/failed_child_cancels_siblings.em`, `run/async/handle_outlives_scope.em`, `run/async/lin_result.em`, `run/async/main_is_the_root.em`, `run/async/net_accept_within.em`, `run/async/net_cancel_read.em`, `run/async/net_connect_errors.em`, `run/async/net_controls_not_cancellation_points.em`, `run/async/net_echo.em`, `run/async/net_failed_child_cancels_accept.em`, `run/async/net_listen_connect.em`, `run/async/net_read_before_write.em`, `run/async/net_read_chunk_within.em`, `run/async/net_read_line.em`, `run/async/net_read_line_within.em`, `run/async/net_server_try_all.em`, `run/async/net_shutdown_write.em`, `run/async/net_write_after_close.em`, `run/async/race.em`, `run/async/race_failure.em`, `run/async/scope_cancel.em`, `run/async/scope_cancel_reaches_body.em`, `run/async/scope_child_failure_wins.em`, `run/async/scope_stays_open.em`, `run/async/shield.em`, `run/async/shield_boundary.em`, `run/async/shield_marking.em`, `run/async/signal_cancelled_wait.em`, `run/async/signal_many_waiters.em`, `run/async/signal_race.em`, `run/async/signal_repeat.em`, `run/async/signal_scheduled_keeps_the_run_alive.em`, `run/async/spawn_grandchild.em`, `run/async/start_await.em`, `run/async/start_in_flagged.em`, `run/async/stream_cancelled_reader.em`, `run/async/stream_open_cancelled.em`, `run/async/stream_open_special.em`, `run/async/stream_read_file.em`, `run/async/stream_read_line_bytes.em`, `run/async/stream_timeout_after_job.em`, `run/async/stream_write_read_back.em`, `run/async/timeout.em`, `run/async/timeout_cancelled.em`, `run/async/timeout_nested.em`, `run/async/try_all_isolates.em`, `run/async/yield_now.em`, `run/http/chunked.em`, `run/http/content_length.em`, `run/http/eof_body.em`, `run/http/failures.em`, `run/http/https_get.em`, `run/http/no_body.em`, `run/http/post.em`, `run/http/redirect_methods.em`, `run/http/redirects.em`, `run/http/url.em`, `run/io/try_io_lin_pair_after_yield.em`, `run/io/try_io_pipe_stderr_on_proc.em`, `run/std/proc_child_released_on_abort.em`, `run/std/std_atomic.em`, `run/std/std_chan.em`, `run/tls/close_after_peer_closed.em`, `run/tls/close_notify_eof.em`, `run/tls/echo.em`, `run/tls/large_body.em`, `run/tls/read_line.em`, `run/tls/read_line_mixed.em`, `run/tls/shutdown_write.em`, `run/tls/timeout_connect.em`
- JT-14 (9): `run-fail/async/compute_out_of_range.em`, `run/async/compute_after_par_wait.em`, `run/async/compute_cancelled.em`, `run/async/compute_lin_result.em`, `run/async/compute_many_tasks.em`, `run/async/compute_nested_par.em`, `run/async/compute_panic_caught.em`, `run/async/compute_timeout.em`, `run/async/compute_value.em`
- JT-15 (10): `run-fail/async/run_on_main_panics.em`, `run-fail/gui/wait_without_window.em`, `run/async/exec_child_signals_unblocked.em`, `run/async/run_on_main_exit.em`, `run/async/run_on_main_nested_start.em`, `run/async/run_on_main_returns.em`, `run/gui/counter.em`, `run/gui/form.em`, `run/gui/progress.em`, `run/gui/twice.em`
- JT-16 (7): `run-fail/async/blocking_fixture_null_handle.em`, `run-fail/async/blocking_fixture_range_panic.em`, `run/async/blocking_fixture_add.em`, `run/async/blocking_fixture_cancelled.em`, `run/async/blocking_fixture_fill.em`, `run/async/blocking_fixture_gate.em`, `run/async/blocking_fixture_many.em`

##### By PROPOSED P1 (the plan's order)

- JT-7 (8): `run-fail/async/limit_memory_ends_the_run.em`, `run-fail/async/main_failure_names_main.em`, `run/async/counter.em`, `run/async/main_is_the_root.em`, `run/async/yield_now.em`, `run/io/try_io_lin_pair_after_yield.em`, `run/io/try_io_pipe_stderr_on_proc.em`, `run/std/std_atomic.em`
- JT-8 (24): `run-fail/par/uncaught_child_panic.em`, `run/par/both.em`, `run/par/collections.em`, `run/par/continuation_reaches_live_handler.em`, `run/par/fresh_result.em`, `run/par/handlers_inside_children.em`, `run/par/leftmost_panic_wins.em`, `run/par/lin_result_dropped_on_panic.em`, `run/par/lin_through_children.em`, `run/par/map_boxed_input.em`, `run/par/nested.em`, `run/par/pair_of_values.em`, `run/par/panic_in_child.em`, `run/par/panic_reaches_nearest_try_panic.em`, `run/par/par_as_value.em`, `run/par/poly_lin_resend.em`, `run/par/poly_lin_resend_shared_elements.em`, `run/par/range_panics.em`, `run/par/reduce_float_bits.em`, `run/par/rewound_continuation_reaches_live_handler.em`, `run/par/shared_capture.em`, `run/par/spine_shape.em`, `run/par/try_map_leftmost_err.em`, `run/par/unboxed_shared.em`
- JT-9 (42): `run-fail/async/await_rethrows_panic.em`, `run-fail/async/cancelled_run.em`, `run-fail/async/caught_await_still_fails_run.em`, `run-fail/async/drain_own_scope.em`, `run-fail/async/signal_wait_deadlock.em`, `run-fail/async/spawned_failure_fails_run.em`, `run/async/await_cancelled.em`, `run/async/cancel.em`, `run/async/cancel_persists.em`, `run/async/cancel_reaches_open_scopes.em`, `run/async/cancel_requested.em`, `run/async/cancelled_file.em`, `run/async/cancelled_kind.em`, `run/async/check_cancelled.em`, `run/async/closed_scope.em`, `run/async/drain_within.em`, `run/async/drain_within_cancelled.em`, `run/async/drain_within_cancelled_at_deadline.em`, `run/async/drain_within_deadline_coincides.em`, `run/async/drop_cancels.em`, `run/async/drop_handle.em`, `run/async/exit_in_task.em`, `run/async/failed_child_cancels_siblings.em`, `run/async/handle_outlives_scope.em`, `run/async/lin_result.em`, `run/async/race.em`, `run/async/race_failure.em`, `run/async/scope_cancel.em`, `run/async/scope_cancel_reaches_body.em`, `run/async/scope_child_failure_wins.em`, `run/async/scope_stays_open.em`, `run/async/shield.em`, `run/async/shield_boundary.em`, `run/async/shield_marking.em`, `run/async/spawn_grandchild.em`, `run/async/start_await.em`, `run/async/start_in_flagged.em`, `run/async/timeout.em`, `run/async/timeout_cancelled.em`, `run/async/timeout_nested.em`, `run/async/try_all_isolates.em`, `run/std/proc_child_released_on_abort.em`
- JT-11 (14): `run-fail/async/chan_deadlock.em`, `run/async/chan_cancel_points.em`, `run/async/chan_cancelled_sender.em`, `run/async/chan_close.em`, `run/async/chan_many.em`, `run/async/chan_merge.em`, `run/async/chan_mut_unboxed_array.em`, `run/async/chan_mutarray.em`, `run/async/chan_rendezvous.em`, `run/async/chan_reply.em`, `run/async/chan_send_recv.em`, `run/async/chan_unclosed.em`, `run/async/chan_woken_retry.em`, `run/std/std_chan.em`
- JT-12 (10): `run-fail/async/exec_needs_the_real_driver.em`, `run-fail/async/exec_pipe_stderr_on_run.em`, `run-fail/async/stream_missing_file.em`, `run/async/stream_cancelled_reader.em`, `run/async/stream_open_cancelled.em`, `run/async/stream_open_special.em`, `run/async/stream_read_file.em`, `run/async/stream_read_line_bytes.em`, `run/async/stream_timeout_after_job.em`, `run/async/stream_write_read_back.em`
- JT-13 (59): `run-fail/async/exec_write_after_exit.em`, `run-fail/async/net_accept_deadlock.em`, `run-fail/async/net_read_deadlock.em`, `run-fail/async/signal_instead_of_deadlock.em`, `run-fail/async/signal_interrupt_unheard.em`, `run-fail/async/signal_terminate_unheard.em`, `run-fail/http/downgrade.em`, `run-fail/http/too_many_redirects.em`, `run-fail/http/truncated.em`, `run-fail/tls/bad_ca.em`, `run-fail/tls/cancelled_setup.em`, `run-fail/tls/line_too_long.em`, `run-fail/tls/no_roots.em`, `run-fail/tls/server_closes_before_handshake.em`, `run-fail/tls/truncated.em`, `run-fail/tls/unknown_ca.em`, `run-fail/tls/write_after_shutdown.em`, `run/async/exec_child_released_on_abort.em`, `run/async/exec_pipeline.em`, `run/async/exec_stderr_split.em`, `run/async/exec_stdin_text.em`, `run/async/exec_wait_all.em`, `run/async/net_accept_within.em`, `run/async/net_cancel_read.em`, `run/async/net_connect_errors.em`, `run/async/net_controls_not_cancellation_points.em`, `run/async/net_echo.em`, `run/async/net_failed_child_cancels_accept.em`, `run/async/net_listen_connect.em`, `run/async/net_read_before_write.em`, `run/async/net_read_chunk_within.em`, `run/async/net_read_line.em`, `run/async/net_read_line_within.em`, `run/async/net_server_try_all.em`, `run/async/net_shutdown_write.em`, `run/async/net_write_after_close.em`, `run/async/signal_cancelled_wait.em`, `run/async/signal_many_waiters.em`, `run/async/signal_race.em`, `run/async/signal_repeat.em`, `run/async/signal_scheduled_keeps_the_run_alive.em`, `run/http/chunked.em`, `run/http/content_length.em`, `run/http/eof_body.em`, `run/http/failures.em`, `run/http/https_get.em`, `run/http/no_body.em`, `run/http/post.em`, `run/http/redirect_methods.em`, `run/http/redirects.em`, `run/http/url.em`, `run/tls/close_after_peer_closed.em`, `run/tls/close_notify_eof.em`, `run/tls/echo.em`, `run/tls/large_body.em`, `run/tls/read_line.em`, `run/tls/read_line_mixed.em`, `run/tls/shutdown_write.em`, `run/tls/timeout_connect.em`
- JT-14 (9): `run-fail/async/compute_out_of_range.em`, `run/async/compute_after_par_wait.em`, `run/async/compute_cancelled.em`, `run/async/compute_lin_result.em`, `run/async/compute_many_tasks.em`, `run/async/compute_nested_par.em`, `run/async/compute_panic_caught.em`, `run/async/compute_timeout.em`, `run/async/compute_value.em`
- JT-15 (10): `run-fail/async/run_on_main_panics.em`, `run-fail/gui/wait_without_window.em`, `run/async/exec_child_signals_unblocked.em`, `run/async/run_on_main_exit.em`, `run/async/run_on_main_nested_start.em`, `run/async/run_on_main_returns.em`, `run/gui/counter.em`, `run/gui/form.em`, `run/gui/progress.em`, `run/gui/twice.em`
- JT-16 (7): `run-fail/async/blocking_fixture_null_handle.em`, `run-fail/async/blocking_fixture_range_panic.em`, `run/async/blocking_fixture_add.em`, `run/async/blocking_fixture_cancelled.em`, `run/async/blocking_fixture_fill.em`, `run/async/blocking_fixture_gate.em`, `run/async/blocking_fixture_many.em`

#### Per-file table (183)

"The ten" are the ten rows of the finding; every file with a task row holds all ten (column 6 lists its other rows by unit). Turns on (plan) uses (i)'s map; (PROPOSED P1) moves the eight to JT-7.

| # | File | Marks | `par` | Blocking C | Task-row groups beyond the ten (unit: rows) | Turns on (plan) | Turns on (PROPOSED P1) |
|---|---|---|---|---|---|---|---|
| 1 | `run/async/await_cancelled.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 2 | `run/async/blocking_fixture_add.em` |  |  | yes | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell | JT-16 | JT-16 |
| 3 | `run/async/blocking_fixture_cancelled.em` | clock: real |  | yes | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCancelRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-16 | JT-16 |
| 4 | `run/async/blocking_fixture_fill.em` |  |  | yes | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell | JT-16 | JT-16 |
| 5 | `run/async/blocking_fixture_gate.em` | clock: real |  | yes | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell | JT-16 | JT-16 |
| 6 | `run/async/blocking_fixture_many.em` | clock: real |  | yes | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell | JT-16 | JT-16 |
| 7 | `run/async/cancel.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 8 | `run/async/cancel_persists.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelRaw | JT-13 | JT-9 |
| 9 | `run/async/cancel_reaches_open_scopes.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw; JT-9: AsyncCancelRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 10 | `run/async/cancel_requested.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave, AsyncSpendBudget | JT-13 | JT-9 |
| 11 | `run/async/cancelled_file.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 12 | `run/async/cancelled_kind.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 13 | `run/async/chan_cancel_points.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend | JT-13 | JT-11 |
| 14 | `run/async/chan_cancelled_sender.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend | JT-13 | JT-11 |
| 15 | `run/async/chan_close.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend | JT-13 | JT-11 |
| 16 | `run/async/chan_many.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend | JT-13 | JT-11 |
| 17 | `run/async/chan_merge.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend | JT-13 | JT-11 |
| 18 | `run/async/chan_mut_unboxed_array.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCancelPoint; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend | JT-13 | JT-11 |
| 19 | `run/async/chan_mutarray.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCancelPoint; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend | JT-13 | JT-11 |
| 20 | `run/async/chan_rendezvous.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-11: ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend | JT-13 | JT-11 |
| 21 | `run/async/chan_reply.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend | JT-13 | JT-11 |
| 22 | `run/async/chan_send_recv.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCancelPoint; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend | JT-13 | JT-11 |
| 23 | `run/async/chan_unclosed.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-11: ChanNewRaw, ChanPushRaw, ChanReserveSend | JT-13 | JT-11 |
| 24 | `run/async/chan_woken_retry.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend | JT-13 | JT-11 |
| 25 | `run/async/check_cancelled.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCancelPoint, AsyncCancelRaw, AsyncSpendBudget | JT-13 | JT-9 |
| 26 | `run/async/closed_scope.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw; JT-9: AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 27 | `run/async/compute_after_par_wait.em` |  | yes |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-14: AsyncDropJob, AsyncForkJob, AsyncTakeJob | JT-14 | JT-14 |
| 28 | `run/async/compute_cancelled.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-14: AsyncDropJob, AsyncForkJob, AsyncTakeJob | JT-14 | JT-14 |
| 29 | `run/async/compute_lin_result.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-14: AsyncDropJob, AsyncForkJob, AsyncTakeJob | JT-14 | JT-14 |
| 30 | `run/async/compute_many_tasks.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-14: AsyncDropJob, AsyncForkJob, AsyncTakeJob | JT-14 | JT-14 |
| 31 | `run/async/compute_nested_par.em` |  | yes |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-14: AsyncDropJob, AsyncForkJob, AsyncTakeJob | JT-14 | JT-14 |
| 32 | `run/async/compute_panic_caught.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-14: AsyncDropJob, AsyncForkJob, AsyncTakeJob | JT-14 | JT-14 |
| 33 | `run/async/compute_timeout.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-14: AsyncDropJob, AsyncForkJob, AsyncTakeJob | JT-14 | JT-14 |
| 34 | `run/async/compute_value.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-14: AsyncDropJob, AsyncForkJob, AsyncTakeJob | JT-14 | JT-14 |
| 35 | `run/async/counter.em` |  |  |  | JT-6: AtomicAdd, AtomicLoad, AtomicNew, AtomicStore; JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell | JT-13 | JT-7 |
| 36 | `run/async/drain_within.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelMembers, AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 37 | `run/async/drain_within_cancelled.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncTakeResult; JT-9: AsyncCancelMembers, AsyncCancelPoint, AsyncCancelRaw, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 38 | `run/async/drain_within_cancelled_at_deadline.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncTakeResult; JT-9: AsyncCancelMembers, AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 39 | `run/async/drain_within_deadline_coincides.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncTakeResult; JT-9: AsyncCancelMembers, AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 40 | `run/async/drop_cancels.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 41 | `run/async/drop_handle.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 42 | `run/async/exec_child_released_on_abort.em` | clock: real |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCancelPoint, AsyncCancelRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-11: ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend; JT-12: ExecFinish, ExecOpChild, ExecOpOutcome, ExecOpPrefix, ExecReap, ExecSpawnRaw, ExecStageCount, ExecStdin, ExecSubmitWait | JT-13 | JT-13 |
| 43 | `run/async/exec_child_signals_unblocked.em` | clock: real |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-12: ExecFinish, ExecOpChild, ExecOpOutcome, ExecOpPrefix, ExecReap, ExecSpawnRaw, ExecStageCount, ExecStdout, ExecSubmitWait, StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamOpReader, StreamSource, StreamSubmitRead, StreamTakeBytes; JT-15: AsyncStartMainRaw | JT-15 | JT-15 |
| 44 | `run/async/exec_pipeline.em` | clock: real |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-12: ExecFinish, ExecOpChild, ExecOpOutcome, ExecOpPrefix, ExecReap, ExecSpawnRaw, ExecStageCount, ExecStdout, ExecSubmitWait, StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamOpReader, StreamSource, StreamSubmitRead, StreamTakeBytes | JT-13 | JT-13 |
| 45 | `run/async/exec_stderr_split.em` | clock: real |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-12: ExecFinish, ExecOpChild, ExecOpOutcome, ExecOpPrefix, ExecReap, ExecSpawnRaw, ExecStageCount, ExecStderr, ExecStdout, ExecSubmitWait, StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamOpReader, StreamSource, StreamSubmitRead, StreamTakeBytes | JT-13 | JT-13 |
| 46 | `run/async/exec_stdin_text.em` | clock: real |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-12: ExecFinish, ExecOpChild, ExecOpOutcome, ExecOpPrefix, ExecReap, ExecSpawnRaw, ExecStageCount, ExecStdout, ExecSubmitWait, StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamOpReader, StreamSource, StreamSubmitRead, StreamTakeBytes | JT-13 | JT-13 |
| 47 | `run/async/exec_wait_all.em` | clock: real |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-12: ExecFinish, ExecOpChild, ExecOpOutcome, ExecOpPrefix, ExecReap, ExecSpawnRaw, ExecStageCount, ExecStdout, ExecSubmitWait, StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamOpReader, StreamSource, StreamSubmitRead, StreamTakeBytes | JT-13 | JT-13 |
| 48 | `run/async/exit_in_task.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 49 | `run/async/failed_child_cancels_siblings.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 50 | `run/async/handle_outlives_scope.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 51 | `run/async/lin_result.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 52 | `run/async/main_is_the_root.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell | JT-13 | JT-7 |
| 53 | `run/async/net_accept_within.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-13: NetFinish, NetLocalPort, NetOpListener, NetOpOutcome, NetPeerAddr, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 54 | `run/async/net_cancel_read.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetTakeBytes, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 55 | `run/async/net_connect_errors.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-13: NetFinish, NetLocalPort, NetOpOutcome, NetSubmitConnect, NetSubmitListen, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 56 | `run/async/net_controls_not_cancellation_points.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitSetNodelay, NetSubmitShutdownWrite, NetTakeBytes, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 57 | `run/async/net_echo.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-13: NetFinish, NetLocalPort, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 58 | `run/async/net_failed_child_cancels_accept.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetOpListener, NetOpOutcome, NetSubmitAccept, NetSubmitListen, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 59 | `run/async/net_listen_connect.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-13: NetFinish, NetLocalPort, NetOpListener, NetOpOutcome, NetPeerAddr, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 60 | `run/async/net_read_before_write.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-13: NetFinish, NetLocalPort, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 61 | `run/async/net_read_chunk_within.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-13: NetFinish, NetLocalPort, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 62 | `run/async/net_read_line.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-13: NetFinish, NetLocalPort, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 63 | `run/async/net_read_line_within.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-13: NetFinish, NetLocalPort, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitReadLine, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 64 | `run/async/net_server_try_all.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 65 | `run/async/net_shutdown_write.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 66 | `run/async/net_write_after_close.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-13: NetFinish, NetLocalPort, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 67 | `run/async/race.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncTakeResult; JT-9: AsyncCancelScopeRaw, AsyncClaimScope, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 68 | `run/async/race_failure.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncTakeResult; JT-9: AsyncCancelScopeRaw, AsyncClaimScope, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 69 | `run/async/run_on_main_exit.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-15: AsyncStartMainRaw | JT-15 | JT-15 |
| 70 | `run/async/run_on_main_nested_start.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-15: AsyncStartMainRaw | JT-15 | JT-15 |
| 71 | `run/async/run_on_main_returns.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-15: AsyncStartMainRaw | JT-15 | JT-15 |
| 72 | `run/async/scope_cancel.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 73 | `run/async/scope_cancel_reaches_body.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 74 | `run/async/scope_child_failure_wins.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 75 | `run/async/scope_stays_open.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 76 | `run/async/shield.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 77 | `run/async/shield_boundary.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave, AsyncSpendBudget | JT-13 | JT-9 |
| 78 | `run/async/shield_marking.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw; JT-9: AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 79 | `run/async/signal_cancelled_wait.em` | signal |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-13 |
| 80 | `run/async/signal_many_waiters.em` | signal |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell | JT-13 | JT-13 |
| 81 | `run/async/signal_race.em` | signal |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncClaimScope, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-13 |
| 82 | `run/async/signal_repeat.em` | signal |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell | JT-13 | JT-13 |
| 83 | `run/async/signal_scheduled_keeps_the_run_alive.em` | signal |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-13 |
| 84 | `run/async/spawn_grandchild.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 85 | `run/async/start_await.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 86 | `run/async/start_in_flagged.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 87 | `run/async/stream_cancelled_reader.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCancelPoint, AsyncCancelRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-12: StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamOpReader, StreamSubmitOpen, StreamSubmitRead, StreamTakeBytes, StreamTakeReader | JT-13 | JT-12 |
| 88 | `run/async/stream_open_cancelled.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCancelPoint, AsyncCancelRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-12: StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamSubmitOpen, StreamTakeReader | JT-13 | JT-12 |
| 89 | `run/async/stream_open_special.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-12: StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamSubmitOpen, StreamTakeReader, StreamTakeWriter | JT-13 | JT-12 |
| 90 | `run/async/stream_read_file.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-12: StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamOpReader, StreamSource, StreamSubmitOpen, StreamSubmitRead, StreamSubmitReadLine, StreamTakeBytes, StreamTakeLine, StreamTakeReader | JT-13 | JT-12 |
| 91 | `run/async/stream_read_line_bytes.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-12: StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamOpReader, StreamOpWriter, StreamSubmitOpen, StreamSubmitReadLine, StreamSubmitWrite, StreamTakeBytes, StreamTakeLine, StreamTakeLineBytes, StreamTakeReader, StreamTakeWriter | JT-13 | JT-12 |
| 92 | `run/async/stream_timeout_after_job.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-12: StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamOpReader, StreamSubmitOpen, StreamSubmitRead, StreamTakeBytes, StreamTakeReader | JT-13 | JT-12 |
| 93 | `run/async/stream_write_read_back.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-12: StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamOpReader, StreamOpWriter, StreamSource, StreamSubmitOpen, StreamSubmitRead, StreamSubmitWrite, StreamTakeBytes, StreamTakeReader, StreamTakeWriter | JT-13 | JT-12 |
| 94 | `run/async/timeout.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncTakeResult; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 95 | `run/async/timeout_cancelled.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncTakeResult; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 96 | `run/async/timeout_nested.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw, AsyncTakeResult; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 97 | `run/async/try_all_isolates.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 98 | `run/async/yield_now.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell | JT-13 | JT-7 |
| 99 | `run/gui/counter.em` | gui |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanReserveRecv; JT-15: AsyncStartMainRaw, GuiAbandonRaw, GuiOpenUiRaw, GuiWantRaw | JT-15 | JT-15 |
| 100 | `run/gui/form.em` | gui |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanReserveRecv; JT-15: AsyncStartMainRaw, GuiAbandonRaw, GuiOpenUiRaw, GuiWantRaw | JT-15 | JT-15 |
| 101 | `run/gui/progress.em` | gui |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend; JT-14: AsyncDropJob, AsyncForkJob, AsyncTakeJob; JT-15: AsyncStartMainRaw, AsyncStartOffMainRaw, GuiAbandonRaw, GuiIsGuiTaskRaw, GuiOpenUiRaw, GuiPokeRaw, GuiWantRaw | JT-15 | JT-15 |
| 102 | `run/gui/twice.em` | gui |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanReserveRecv; JT-15: AsyncStartMainRaw, GuiAbandonRaw, GuiOpenUiRaw, GuiWantRaw | JT-15 | JT-15 |
| 103 | `run/http/chunked.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 104 | `run/http/content_length.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 105 | `run/http/eof_body.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 106 | `run/http/failures.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 107 | `run/http/https_get.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 108 | `run/http/no_body.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 109 | `run/http/post.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 110 | `run/http/redirect_methods.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 111 | `run/http/redirects.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 112 | `run/http/url.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 113 | `run/io/try_io_lin_pair_after_yield.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart | JT-13 | JT-7 |
| 114 | `run/io/try_io_pipe_stderr_on_proc.em` |  |  |  | (none) | JT-13 | JT-7 |
| 115 | `run/par/both.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 116 | `run/par/collections.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 117 | `run/par/continuation_reaches_live_handler.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 118 | `run/par/fresh_result.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 119 | `run/par/handlers_inside_children.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 120 | `run/par/leftmost_panic_wins.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 121 | `run/par/lin_result_dropped_on_panic.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 122 | `run/par/lin_through_children.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 123 | `run/par/map_boxed_input.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 124 | `run/par/nested.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 125 | `run/par/pair_of_values.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 126 | `run/par/panic_in_child.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 127 | `run/par/panic_reaches_nearest_try_panic.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 128 | `run/par/par_as_value.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 129 | `run/par/poly_lin_resend.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 130 | `run/par/poly_lin_resend_shared_elements.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 131 | `run/par/range_panics.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 132 | `run/par/reduce_float_bits.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 133 | `run/par/rewound_continuation_reaches_live_handler.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 134 | `run/par/shared_capture.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 135 | `run/par/spine_shape.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 136 | `run/par/try_map_leftmost_err.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 137 | `run/par/unboxed_shared.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 138 | `run/std/proc_child_released_on_abort.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 139 | `run/std/std_atomic.em` |  |  |  | JT-6: AtomicAdd, AtomicLoad, AtomicNew, AtomicStore | JT-13 | JT-7 |
| 140 | `run/std/std_chan.em` |  |  |  | JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend | JT-13 | JT-11 |
| 141 | `run/tls/close_after_peer_closed.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 142 | `run/tls/close_notify_eof.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 143 | `run/tls/echo.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetPeerAddr, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 144 | `run/tls/large_body.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 145 | `run/tls/read_line.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 146 | `run/tls/read_line_mixed.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 147 | `run/tls/shutdown_write.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 148 | `run/tls/timeout_connect.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncTakeResult; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpOutcome, NetOpStream, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 149 | `run-fail/async/await_rethrows_panic.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 150 | `run-fail/async/blocking_fixture_null_handle.em` |  |  | yes | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell | JT-16 | JT-16 |
| 151 | `run-fail/async/blocking_fixture_range_panic.em` |  |  | yes | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart | JT-16 | JT-16 |
| 152 | `run-fail/async/cancelled_run.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 153 | `run-fail/async/caught_await_still_fails_run.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 154 | `run-fail/async/chan_deadlock.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-11: ChanNewRaw, ChanPopRaw, ChanReserveRecv | JT-13 | JT-11 |
| 155 | `run-fail/async/compute_out_of_range.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-14: AsyncDropJob, AsyncForkJob, AsyncTakeJob | JT-14 | JT-14 |
| 156 | `run-fail/async/drain_own_scope.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw, AsyncTakeResult; JT-9: AsyncCancelMembers, AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 157 | `run-fail/async/exec_needs_the_real_driver.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-12: ExecSpawnRaw | JT-13 | JT-12 |
| 158 | `run-fail/async/exec_pipe_stderr_on_run.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart; JT-9: AsyncCancelPoint; JT-12: ExecFinish, ExecOpChild, ExecOpOutcome, ExecOpPrefix, ExecReap, ExecSpawnRaw, ExecStageCount, ExecSubmitWait | JT-13 | JT-12 |
| 159 | `run-fail/async/exec_write_after_exit.em` | clock: real |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-12: ExecFinish, ExecOpChild, ExecOpOutcome, ExecOpPrefix, ExecReap, ExecSpawnRaw, ExecStageCount, ExecStdin, ExecSubmitWait, StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamOpWriter, StreamSubmitWrite, StreamTakeBytes | JT-13 | JT-13 |
| 160 | `run-fail/async/limit_memory_ends_the_run.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart | JT-13 | JT-7 |
| 161 | `run-fail/async/main_failure_names_main.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw | JT-13 | JT-7 |
| 162 | `run-fail/async/net_accept_deadlock.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetOpListener, NetOpOutcome, NetSubmitAccept, NetSubmitListen, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 163 | `run-fail/async/net_read_deadlock.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetTakeBytes, NetTakeListener, NetTakeStream | JT-13 | JT-13 |
| 164 | `run-fail/async/run_on_main_panics.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-15: AsyncStartMainRaw | JT-15 | JT-15 |
| 165 | `run-fail/async/signal_instead_of_deadlock.em` | signal |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanReserveRecv | JT-13 | JT-13 |
| 166 | `run-fail/async/signal_interrupt_unheard.em` | signal |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-13 |
| 167 | `run-fail/async/signal_terminate_unheard.em` | signal |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-13 |
| 168 | `run-fail/async/signal_wait_deadlock.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 169 | `run-fail/async/spawned_failure_fails_run.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw; JT-9: AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave | JT-13 | JT-9 |
| 170 | `run-fail/async/stream_missing_file.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-12: StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamSubmitOpen, StreamTakeReader | JT-13 | JT-12 |
| 171 | `run-fail/gui/wait_without_window.em` | gui |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint; JT-11: ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanReserveRecv; JT-15: AsyncStartMainRaw, GuiAbandonRaw, GuiOpenUiRaw, GuiWantRaw | JT-15 | JT-15 |
| 172 | `run-fail/http/downgrade.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 173 | `run-fail/http/too_many_redirects.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 174 | `run-fail/http/truncated.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 175 | `run-fail/par/uncaught_child_panic.em` |  | yes |  | (no task row) | JT-8 | JT-8 |
| 176 | `run-fail/tls/bad_ca.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpOutcome, NetOpStream, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 177 | `run-fail/tls/cancelled_setup.em` |  |  |  | JT-7: AsyncDetach, AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartInRaw; JT-9: AsyncCancelPoint, AsyncCancelScopeRaw, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpOutcome, NetOpStream, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 178 | `run-fail/tls/line_too_long.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 179 | `run-fail/tls/no_roots.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpOutcome, NetOpStream, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 180 | `run-fail/tls/server_closes_before_handshake.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 181 | `run-fail/tls/truncated.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 182 | `run-fail/tls/unknown_ca.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpOutcome, NetOpStream, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |
| 183 | `run-fail/tls/write_after_shutdown.em` |  |  |  | JT-7: AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncRootResult, AsyncRootStart, AsyncStartRaw, AsyncTakeResult, AsyncTaskCell; JT-9: AsyncCancelPoint, AsyncCloseScope, AsyncFailScopeIo, AsyncFailScopePanic, AsyncLeaveScope, AsyncOpenScope, AsyncShieldEnter, AsyncShieldLeave; JT-13: NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeListener, NetTakeStream, TlsSubmitClient, TlsSubmitPush, TlsTakeConn | JT-13 | JT-13 |

### 13.3 The frozen items of `eml_sched` (JT-1 (c))

5.6 holds the full table (63 rows from `sc/cp-a.md` and `sc/cp-b.md`); nothing is left for this subsection.

### 13.4 The ledger rows (JT-1 (d))

Source: JT-1 (d): the ledger rows (the working file under `.git/nc-keep/jt/`, copied whole; its headings demoted).

Read at f1f843d2 (branch `plan/jit-tasks`, JT-1 part 3): `docs/plans/2026-11-17-runtime/02-ledger.md` (111 rows) and the old design-level plan (`docs/plans/2026-11-17-jit-tasks.md` at f1f843d2, whose unit numbers JT-1..JT-16 the ledger cites). Tags: [V] read; [I] inferred.

#### 1. The DIR-14 row (new, row 112)

| # | Section | Rule | Fate | Where | VM copy deleted at |
|---|---|---|---|---|---|
| 112 | (the VM's test files; DIR-14, 00 §D D-21 (b)) | The tests of `crates/eml_vm/tests/{run, api, tasks, par, chan, io, signal, pinned, seat, ffi, ffi_abandon, workers}.rs` and `crates/eml_rows/tests/gui.rs` that `jit-tasks` restates on native code exist twice, with the same names and expected values, until the VM's files go: 254 tests (the `jit-tasks` plan's 7.4.4 and its appendix 13.1) | kept | `crates/eml_native/tests/{vm_run, vm_api, tasks, par, chan, io, signal, pinned, seat, gui, ffi, ffi_abandon, workers}.rs`, restated in `jit-tasks` JT-8 to JT-17 (K2: a test that needs another value natively stops its unit and stays VM-only); the 20 `jit-repl` tests are restated by `jit-repl`; the 48 not restated are deleted with their files (kind 1, listed one by one by VR-2) | vm-retire (VR-2) |

#### 2. Rows whose test or unit is "at jit-tasks" (old unit number -> this plan's unit)

The old numbers are the design-level plan's (JT-1..JT-16, replaced by this plan; 5.2 Y-8). Every row below keeps its fate except row 55.

| Row | Section | Old "Where" (jit-tasks part) | New unit | Discharging test | New text of the jit-tasks part of "Where" |
|---|---|---|---|---|---|
| 3 | 誤り、止めること、終わり | "the registry's task check stays with the engine's end (JT-5)" | JT-3 | `end::` (the settle table, H-6: `Engine::end` over every heap on success) [V] | the registry's task check stays with the engine's end (`jit-tasks` JT-3: the settle table's first row; `end::`) |
| 13 | 誤り、止めること、終わり | "X-2: `eml_nrt` runs the mode's end checks over `Outcome.retired` (JT-5)" | JT-3 | `end::a_leak_in_a_peers_heap_is_reported`, `end::fatal::an_entry_panic_reads_nothing` [V] | X-2: `eml_nrt` runs the mode's end checks over `Outcome.retired` (`jit-tasks` JT-3; `end::a_leak_in_a_peers_heap_is_reported`) |
| 15 | 上限と割り込み; `Async` のタスク (タスクの上限) | "...; JT-3" | JT-4 (the safepoint's `limit::hit`, `limits.rs`) | `limits::a_task_over_real_raises`, `limits::fatal::a_job_over_real_stops` [V] | `jit-tasks` JT-4 (`limits::a_task_over_real_raises`, `limits::fatal::a_job_over_real_stops`) |
| 18 | 上限と割り込み | "JT-5 (`spawns.rs`' site list)" | JT-3 (`Masked::new` in `eml_cli` goes), JT-18 (the calling thread's spawn) | `spawns.rs`' site list (7.4.2 row 2) [V] | `jit-tasks` JT-3 and JT-18 (`spawns.rs`' site list) |
| 39 | タスクとスケジュール | "...; JT-5" | JT-3 | S-11 (`Finished.{claims, join_waits, reorders}` from `Outcome.counts`); `run::` [I for the test name] | `jit-tasks` JT-3 (`Finished.claims`, `join_waits`, `reorders` filled from `Outcome.counts`) |
| 55 | タスクとスケジュール | "the engine's safepoint (JT-3)", fate `kept` | JT-3 (`take_notice(core.index())` at the safepoint) | the fate becomes `changed` by 00 §D D-23 (Y-14, A-2): native code lowers NOTICE and collects nothing inside an item; `signal::a_busy_worker_collects_a_signal_and_a_second_one_stops_it` stays VM-only (13.8 / (i)) [V] | fate `changed`; Where: 00 §D D-23 (Y-14, the Architect's A-2): an item lowers its worker's NOTICE at a safepoint and collects nothing; the loop collects between items (runtime.md 「workerのループ」); a stop bit still wins at the safepoint's `poll`; `jit-tasks` JT-3; `signal::a_busy_worker_collects_a_signal_and_a_second_one_stops_it` stays VM-only |
| 69 | GUIのPark | "JT-6 (the native `GateHost` implementer)" | JT-15 (`gate.rs`) | restated `gui::` (13.1) [V] | `jit-tasks` JT-15 (`gate.rs`, the native `GateHost` implementer; restated `gui::`) |
| 92 | `par` の fork と join | "JT-8 (native `par` errors)" | JT-8 | restated `par::` and `par::fatal::a_failing_taken_child_ends_the_run` [I: which test pins the function and position] | `jit-tasks` JT-8 (native `par` errors; the restated `par::` tests) |
| 93 | `par` の fork と join | "...; JT-3" | JT-4 (`limits::set` at `NativeExec::enter` and the three `par` entries, H-8) | `limits::fatal::a_job_over_real_stops` [V] | `jit-tasks` JT-4 (the class set at `enter` and the `par` entries; `limits::fatal::a_job_over_real_stops`) |
| 97 | `par` の fork と join (`compute` の仕事) | "JT-6 (the take row)" | JT-14 (`AsyncTakeJob`) | `tasks::compute_` stand-ins [V] | `jit-tasks` JT-14 (`AsyncTakeJob`; `tasks::compute_`) |
| 101 | `Async` のタスク (終わり) | "JT-6 (the task rows' bottom)" | JT-3 (`enter` calls `cells::finish` with `Current`'s outcome and schedules what it wakes, H-2) and JT-7 (the `finish_*` rows deposit in `Current`) | `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled` (JT-3), `tasks::` stand-ins (JT-7) [V] | `jit-tasks` JT-3 (`enter` hands the end to `cells::finish`; `tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled`) and JT-7 (the `finish_*` rows) |
| 105 | `Async` のタスク (取り消しの届け方) | "...; JT-6" | JT-14 (`AsyncTakeJob`, the `Done::Cell` wait). `woke_from_job` is set only for a `Wait::Job` on a `compute` job cell (`crates/eml_sched/src/cells.rs` `park_job` and `finish_job`; job cells come only from `fork_cell`); a blocking C call waits through an op record and `AsyncParkIo` (H-5), not `Wait::Job` [V] | restated `tasks::a_cancel_reaches_a_task_parked_on_a_job_only_after_the_job` (13.1, JT-14); `run/async/compute_cancelled.em` natively [V] | `jit-tasks` JT-14 (`AsyncTakeJob`, the `Done::Cell` wait; `tasks::a_cancel_reaches_a_task_parked_on_a_job_only_after_the_job`, `run/async/compute_cancelled.em` natively) |
| 111 | `Async` のタスク (セルと登録表) | "the rows are JT-6's" | JT-6 (same number in this plan) | `tasks::a_counter_word_outside_the_table_is_an_internal_error`, `atomic::checked_calls_the_entry` [V] | the rows are `jit-tasks` JT-6's (`tasks::a_counter_word_outside_the_table_is_an_internal_error`) |

Not "at jit-tasks": row 85 ("the roots: jit-repl"), row 13's "X-3: recovery is session-side (jit-repl JR-4)" (kept as is). No row becomes `dropped` (9.6).

### 13.5 The edges and dev-edges (JT-1 (e))

Source: JT-1 (e): the edges and dev-edges the stage adds (the working file under `.git/nc-keep/jt/`, copied whole; its headings demoted).

Read at f1f843d2 (branch `plan/jit-tasks`, JT-1 part 3): `nix/crate-graph.sh` (tables `EDGES`, `FEATURES`, `REEXPORTS` and the `--check` closures), `crates/{eml_nrt, eml_native, eml_vm, eml_rows}/Cargo.toml`, architecture.md 「crate の依存関係」, `crates/eml_native/tests/placement.rs` (the `[dependencies]` scan), and the imports of the 13 VM test files and `crates/eml_rows/tests/gui.rs`. Tags: [V] read; [I] inferred.

How the script sees an edge [V]: `EDGES` lists only `eml_*` crates on `cargo tree -e normal --depth 1 --all-features --target all`, so a non-workspace crate (`libc`, `windows-sys`) and a dev-dependency have no `EDGES` row. `FEATURES` copies each crate's `[features]` section. `REEXPORTS` lists `pub use eml_...` lines outside `eml_cli` / `eml_test_support`. The `--check` closures that bear on the stage: "the runtime closure needs a C toolchain" (`-p eml_nrt -e normal,build`, patterns `cc|cmake|cxx-build|bindgen|nasm|pkg-config`) and "the runtime closure holds a compiler, an engine or a tool" (`-p eml_nrt -e normal`).

The three strata [V, architecture.md 「crate の依存関係」]: the runtime closure (`eml_rt`, `eml_extern`, `eml_io`, `eml_cabi`, `eml_sched`, `eml_steps`, `eml_rows`, `eml_nrt`, and `eml_tls`, `eml_gui` under features), the compilers and engines (front end, `eml_lir`, `eml_core_ir`, `eml_vm`, `eml_native`, `eml_clink`), the artifacts (`eml_cli`; `eml_test_support` dev-only). No edge from the runtime closure to a compiler or engine.

| Edge | Unit | Kind | `nix/crate-graph.sh` row | Strata rule |
|---|---|---|---|---|
| `eml_nrt -> eml_steps` | JT-4 (the safepoint calls `eml_steps::limit::hit`; 00 §D D-22 N-2 (b)) | normal | `EDGES`: `eml_nrt: eml_extern eml_rows eml_rt eml_sched` becomes `eml_nrt: eml_extern eml_rows eml_rt eml_sched eml_steps` (and `eml_cabi` from JT-16, below) | admitted: both in the runtime closure; `eml_steps` depends only on `vstd` (the `eml_steps` closure check is unchanged) |
| `eml_nrt -> eml_cabi` | JT-16 (`CRow { call: CCall, dtor }`, `rows/blocking.rs`, H-5) | normal | `EDGES`: `eml_nrt: eml_cabi eml_extern eml_rows eml_rt eml_sched eml_steps` (final form) | admitted: both in the runtime closure; `eml_cabi` depends only on `eml_extern` |
| `eml_nrt -> libc` (cfg unix) | JT-3a (`stack.rs`: `pthread_getattr_np`, `pthread_get_stackaddr_np`, `pthread_get_stacksize_np`, H-1) | normal, target-specific | none (`EDGES` lists `eml_*` only); the C-toolchain check is unaffected: `libc` has a build script but no `cc` [I: `libc`'s build script reads `rustc`'s version only] | admitted: an external crate, no compiler or engine; `eml_sched` already has the same edge on unix [V] |
| `eml_nrt -> windows-sys` (cfg windows) | JT-3a (`GetCurrentThreadStackLimits`, H-1) | normal, target-specific | none; the workspace already has `windows-sys` (`eml_cli`) [V]; the feature list of `windows-sys` gains `Win32_System_Threading` if it lacks it [I] | admitted: external, no C toolchain |
| `eml_native` dev -> `eml_io` | JT-13 first (the injected-driver restatements use `eml_io::TestDriver`, `eml_io::RealDriver::with_lookup`) [V: the VM tests name `eml_io::TestDriver` / `RealDriver`] | dev | none (dev-dependencies are not in `EDGES`); `placement.rs` reads only `[dependencies]` of `eml_native` [V], so the dev-edge does not break `eml_native`'s placement rule | admitted: a dev-edge from an engine down to the runtime closure |
| `eml_native` dev -> `eml_rows` with feature `gui` | JT-15 (restated `gui.rs`) | dev; `eml_rows` is already a dev-dependency without features [V] | none for the edge; `FEATURES` unchanged as long as `eml_native` declares no feature | admitted as an edge. See the open point below on `gui-native` |
| `eml_native` dev -> `eml_sched` | JT-10 first (the restated tests name `eml_sched::driver::{Clock, Signal, VirtualSignal}`, `config::{Sched, Seat, RunStats}`, `error::RunFault`, `park::{ParkFactory, DefaultPark, PollSource}`, `doorbell::Doorbell`, `Control`, `Limits`) [V: grep of the 14 VM test files] | dev | none | admitted; NOT in the plan's list (JT-1 (e) names `eml_io` and `eml_rows` only): recorded in 13.10 |
| `eml_native` dev -> `eml_gui` | JT-15 (`gui.rs` names `eml_gui::{Backend, Script, stub}`) [V] | dev | none | admitted; NOT in the plan's list: 13.10 |
| `eml_native` dev -> `libc` (cfg unix) | JT-13 / JT-15 (`api.rs` and `pinned.rs` call `libc::` to send signals) [V: grep] | dev, target-specific | none | admitted; NOT in the plan's list: 13.10 |

Re-export (10.1 item 11) [I]: `NativeMachine::with_driver` (JT-3b) names `IoDriver` in `eml_native`'s public signature. Two forms: (1) `eml_nrt` re-exports it (`crates/eml_nrt/src/lib.rs: pub use eml_rt::IoDriver;`, one `REEXPORTS` row, if `eml_nrt::run::run` names it, which it must to fill `Start.driver`) and `eml_native/src/lib.rs` re-exports `eml_nrt::IoDriver` (a second `REEXPORTS` row); (2) `crates/eml_native/src/mem.rs: pub use eml_rt::IoDriver;` (one `REEXPORTS` row; `only_mem_names_eml_rt` stays true) and `lib.rs` `pub use mem::IoDriver` (not a `pub use eml_` line, so no row). Form (2) is the smaller diff by one table row; both satisfy the rule "re-export only a type of the own public signature". Decided by JT-3b's implementer by the plan's rule "the smaller diff wins"; default (2).

Open point (13.10): `crates/eml_rows/tests/gui.rs` has four tests under a `gui-native` `cfg` (`a_failed_backend_creation_fails_each_run_and_lowers_the_holds` under `cfg(not(..))` at line 622, and the three per-OS backend tests at lines 721, 730, 739, with their helper at line 672) [V]. Restated in `eml_native`, those `cfg`s need a feature `gui-native` declared by `eml_native` (architecture.md: a non-artifact crate declares a feature only for a `cfg` in its own `src/` or `tests/`; today `eml_vm`, `eml_nrt`, `eml_native`, `eml_sched` declare none) and a `FEATURES` row `[eml_native] gui-native = ["eml_rows/gui-native"]`, or the four tests are not restated. A new feature is a 9.6 escalation. 13.1's classification restates all 21 (`gui` 21 restated: JT-15 17, JT-17 4) [V: a-classification.md]; this point is for the Architect before JT-15.

### 13.6 The lists 7.4 leaves to JT-1 (JT-1 (f))

Source: JT-1 (f): the lists 7.4 leaves to JT-1 (the working file under `.git/nc-keep/jt/`, copied whole; its headings demoted).

Read at f1f843d2 (branch `plan/jit-tasks`, JT-1 part 3). Tags: [V] read or grepped; [I] inferred.

#### 1. Tests that pin one of the verifier's window messages (7.4.2 row 7, 7.4.6 row 5)

The messages that name `` `prim yield_to` `` are three, all in `crates/eml_lir/src/verify.rs` [V]: (M1) line 1989 `` {..} it runs an unwind point or `prim yield_to` before `prim yield_finish` `` (the landing check, `Landed::Crosses`); (M2) line 2020 `` {what} may yield, but an unwind point or `prim yield_to` follows it before `prim yielding()` ``; (M3) line 2058 `` the slow path after {what} runs an unwind point or `prim yield_to`, or does not return ``. All three use the one predicate `crosses` (`verify.rs` line 510: `unwind::point(stmt, ..)` or `prim yield_to`), which D-15's rule widens. docs/spec/lir.md 「verifier」 lists four messages of the yieldable-call check (lines 738 to 741); two of them (M2, M3) name `prim yield_to`, and the other two (`.. its block ends with neither ..`, `the `prim yielding()` after .. is not the last statement ..`) do not. D-15's "the four messages gain ', or a row that reads an address' after '`prim yield_to`'" therefore reads as: the messages built on `crosses`, M1 to M3 (three, not four). Recorded in 13.10 as wording, not a change of scope.

| Test | File | Message |
|---|---|---|
| `verify::yield_point_followed_by_a_faulting_row_is_refused` | `crates/eml_lir/tests/verify.rs` (line 3463) | M2 |
| `verify::yield_point_followed_by_a_call_is_refused` | same (3472) | M2 |
| `verify::yield_point_followed_by_yield_to_is_refused` | same (3481) | M2 |
| `verify::yield_point_whose_slow_path_runs_a_row_is_refused` | same (3510) | M3 |
| `verify::yield_point_is_found_for_apply_clause_and_multi_value_let` | same (3528) | M2 |
| `verify::yield_point_is_checked_at_every_level` | same (3584) | M2 |
| `verify::a_landing_enters_a_call_before_the_status_is_refused` | same (3690, through the helper `crossing_before_finish`, 3635) | M1 |
| `verify::a_landing_enters_a_row_before_yield_finish_is_refused` | same (3700, through `crossing_before_finish`) | M1 |
| `verify::a_landing_enters_a_function_that_returns_in_flight_only_when_it_is_marked_yields` | same (3673) | M2 |
| `verify::a_landing_enters_yield_to_on_the_default_path_is_refused` | same (3725) | M1 |
| `verify::a_landing_enters_a_bad_function_at_every_level` | same (3768) | M1 |

Searched: `grep -rln 'prim yield_to`' crates/*/tests docs tests` (hits: `crates/eml_lir/tests/verify.rs`, `docs/spec/lir.md`, `docs/spec/core-ir.md`, the plan) and `grep -rn 'unwind point' crates/*/tests`. Under `crates/eml_vm`: `tests/structs.rs` line 298 and `tests/miri/blocking.lir` contain `prim yield_to` statements, not messages; no VM test pins a window message. So 7.4.6's row "tests that pin one of the verifier's four window messages (`tests/structs.rs`, `tests/miri/blocking.lir` if they do)" has no file: K1 lists nothing for JT-6. Docs that quote the messages: lir.md lines 736, 738, 741 (JT-6 edits them with the rule).

#### 2. Core IR / LIR texts of `Async` mains (shared with (h), 7.4.2 row 1, 7.4.6 row 2)

| Test | File | Change at JT-2 | K1 |
|---|---|---|---|
| `r#async::the_entry_of_an_async_main_takes_the_root_task` (renamed at JT-2 from `an_async_main_is_wrapped_in_root`) | `crates/eml_core_ir/tests/async.rs` (inline snapshot) | the split pair `root$main` / `entry$main t` | no |
| `miri::a_blocking_call_runs_on_the_test_driver`, `miri::a_blocking_call_lends_a_large_array_on_the_test_driver` | `crates/eml_vm/tests/miri/blocking.lir` (checked against the pipeline by `crates/eml_vm/tests/miri.rs`, `BLOCKING_LIR`) | `entry$main` (lines 142 to 144) rewritten from the pipeline's output, with the `root` line | yes: K1-a expected value (7.4.6 row 2) |
| `lowering::every_program_lowers_to_the_same_text` | `crates/eml_core_ir/tests/lowering.rs` | none pinned (both printers print `root` alike) | no |

No VM disassembly prints an `Async` main's entry [V, (h)].

#### 3. `grep -rn 'E0004\|unsupported\|compile_native'` over `crates/*/tests`, `bench/`, `docs/`, by the unit that changes each hit

Run: `grep -rn 'E0004\|unsupported\|compile_native' crates/*/tests bench/ docs/ --exclude-dir=plans` (65 lines; `docs/plans/` excluded: the plan files are this stage's own and may name anything). Raw output: `.git/nc-keep/jt/work/p3/e0004.txt`.

| Unit | Hits |
|---|---|
| JT-7 / JT-8 / JT-16 (7.4.1) | `crates/eml_native/tests/unsupported.rs:3, 8, 88` (the file: three tests deleted at JT-7, `par_is_rejected` at JT-8, the file at JT-16); `crates/eml_native/tests/main.rs:18` (`mod unsupported;`, JT-16) |
| JT-8 (program re-pointed to a blocking C call, 7.4.2 row 9), deleted JT-16 | `crates/eml_cli/tests/cli.rs:1923, 1931` (`native_rejects_with_e0004_and_exit_1`), `cli.rs:1987, 1995` (`load_only_with_native_still_rejects_with_e0004`); `crates/eml_cli/tests/api.rs:1360, 1363, 1365, 1368` (`compile_native_reports_each_rejected_form_once`) |
| JT-16 (`compile_native` deleted; harness and bench stop reading `unsupported`, 7.4.2 row 11) | `crates/eml_cli/tests/api.rs:1399, 1401` (`compile_native_keeps_an_accepted_program`, 7.4.1); `crates/eml_cli/tests/ui.rs:843, 867`; `crates/eml_native/tests/common/native.rs:473` (`run_source_stats` asserts `unsupported` is empty: the assertion goes [I: 7.4 does not name this helper; it is a kind-3 follow-up of the deletion, no expected value changes]); `bench/native.sh:79, 92`; docs: `docs/spec/native.md:421` (「断る形」 deleted), `docs/spec/lir.md:958`, `docs/spec/diagnostics.md:56, 170, 174` (E0004's native use), `docs/implementation/architecture.md:125` (the files that may match `ExternRef::C*`: `unsupported.rs` leaves), `:454` (`unsupported.rs`), `:571`, `:581`, `:582` (`compile_native`), `docs/implementation/testing.md:588`, `docs/implementation/benchmarks.md:445` (`rejected`) |
| JT-18 (`--native` accepts workers and the GUI) | `crates/eml_cli/tests/cli.rs:2072` (inside `native_refuses_workers_other_than_one_and_gui`, deleted, 7.4.1); `docs/implementation/architecture.md:571` (its "1つのworker" clause) |
| JT-21 | `docs/implementation/status.md:46`; `docs/future/native.md:22, 161`; `docs/future/native.md:169` ("段階的に進める道は扱わない形を E0004 で断ることで得る", false once JT-16 lands; with JT-21's `docs/future` pruning) |
| JT-22 | `docs/future/roadmap.md:32` (the `jit-tasks` item, deleted at the Close) |
| none (vm.md is not edited, JG-1) | `docs/spec/vm.md:1135` ("`--native`の断り (E0004) はそのまま終了コード1で終わる"): false from JT-16; recorded in 13.10 with the root-split sentences |
| none (another meaning of the word) | `crates/eml_cli/tests/surface.rs:85` (`eml_nrt/src/arch/unsupported.rs`, the unsupported-ISA stub); `docs/implementation/architecture.md:484` (same); the syntax E0004 of `crates/eml_hir/tests/{data, item_tree, lower}.rs`, `crates/eml_syntax/tests/corpus.rs:46`, the three `check_fail` snapshots, `docs/spec/{declarations, types, grammar}.md`, `docs/spec/diagnostics.md:29, 168, 172, 173` (168, 172, 173: the syntax E0004), `docs/implementation/{diagnostics, status:59-60, testing:541, architecture:230}.md`, `docs/README.md:79`, `docs/future/roadmap.md:90` |

#### 4. UI files that run pinned tasks

From the compiled programs (b's harness output `work/p2/b-files.json`: the files whose program holds `AsyncStartMainRaw` or `AsyncStartOffMainRaw`) and `grep -rln 'run_on_main\|start_on_main\|start_off_main\|spawn_off_main\|Gui\.' tests/ui`, which agree [V]: 10 files.

| File | Marks | Pinned call | Deep recursion in the pinned task |
|---|---|---|---|
| `run/async/run_on_main_exit.em` | | `Async.start_on_main` | no (`spin 40` is a tail call) |
| `run/async/run_on_main_nested_start.em` | | `Async.start_on_main` | no |
| `run/async/run_on_main_returns.em` | | `Async.run_on_main` | no |
| `run-fail/async/run_on_main_panics.em` | | `Async.run_on_main` | no |
| `run/async/exec_child_signals_unblocked.em` | `windows: skip`, `clock: real` | `Async.start_on_main` | no |
| `run/gui/counter.em` | `gui: stub` | `Gui.run` (`start_main_raw`) | no [I: GUI loops are tail calls] |
| `run/gui/form.em` | `gui: stub` | same | no [I] |
| `run/gui/progress.em` | `gui: stub` | same, and `Async.spawn_off_main` | no: its only non-tail recursion, `chunk 1000`, runs in a `compute` job |
| `run/gui/twice.em` | `gui: stub` | same | no [I] |
| `run-fail/gui/wait_without_window.em` | `gui: stub` | same | no [I] |

No UI file recurses deeply in a pinned task (10.1 item 12; JT-18's `cli::native_runs_a_deep_pinned_task` needs its own program).

#### 5. The 7 `-- native: skip` files

`grep -rn 'native: skip' tests/ui` [V]: 7 files, every one with the same stated reason "the depth limit is the thread's stack, not a word count".

| File | Reason | Names item 1 of native.md 「VMとの違い」 |
|---|---|---|
| `run-fail/async/limit_depth_uncaught.em` | the depth limit is the thread's stack, not a word count | yes, by content (item 1: 「深さの上限はコードを走らせるスレッドのスタック」); not by number |
| `run-fail/async/limit_depth_par_child.em` | same | same |
| `run/async/limit_depth_repeated.em` | same | same |
| `run/async/limit_depth_fails_scope.em` | same | same |
| `run/async/limit_depth_after_cancel.em` | same | same |
| `run/async/limit_depth_caught.em` | same | same |
| `run/async/limit_depth_in_shield.em` | same | same |

All seven pin `max_depth` (`-- max-depth:` files run natively only by JT-19's `ui::limit_depth_native`). S-4's "every `-- native: skip` mark names item 1" holds by content today; JT-16 re-reads them (7.2).

### 13.7 The open items' evidence (JT-1 (g))

Source: JT-1 (g): the [JT-1] tags and the 13 open items of 10.1 (the working file under `.git/nc-keep/jt/`, copied whole; its headings demoted).

Read at f1f843d2 (branch `plan/jit-tasks`, JT-1 part 3); parts 1 and 2 answered items 1, 2, 4 and half of 12 (`h-root-split.md`, `i-rows.md`, `a-classification.md`, `b-matrix.md`). Tags: [V] read or run; [I] inferred. Runs: `target/debug/eml` built by `cargo build` through `dev.sh` (exit 0), each run under `timeout 20`.

#### The 13 items of 10.1

| # | Item | Answer | Evidence |
|---|---|---|---|
| 1 | Per-test classification, final native file names, "101 rows -> unit" | Answered: 322 tests, restated 254 / `jit-repl` 20 / not restated 48; 13 native files `vm_run, vm_api, tasks, par, chan, io, signal, pinned, seat, gui, ffi, ffi_abandon, workers` (no `roots.rs`); 101 rows, one unit each (`AsyncCancelRaw` JT-9 PROPOSED) | 13.1 (a), 13.9 (i); differences from 7.4.4 in 13.10 |
| 2 | UI-file matrix; JT-7's row set; the order of JT-9 to JT-15 | Answered: ten park rows are in every program that loads `Std.Async`, so under the plan no task-row file turns on before JT-13; PROPOSED P1 (the eight later park rows to JT-7); the order JT-9, JT-11 .. JT-15 confirmed, order B as an option | 13.2 (b); for the Architect: 13.10 |
| 3 | `yield_now` counted in `RunStats.parks` | Yes: the registry's `ready` (the row behind `reschedule`, which `yield_now` performs) counts `parks`; `cells.rs` is shared, so native code counts it the same. H-9's second number stays | vm.md 「`RunStats`」 (line 1159: "`parks`: ... `yield_now` ..."); `crates/eml_sched/src/cells.rs` (`ready` adds to `stats.parks`); run: `eml run --stats tests/ui/run/async/yield_now.em` printed `tasks=4 parks=15` for 12 `yield_now` calls (3 + 4 + 5) and 3 `await`s |
| 4 | K1-b files; the VM's run entry alone changes | `crates/eml_vm/src/lib.rs` only; yes for the code; vm.md goes false in up to six sentences (question to the Architect) | 13.8 (h); `JT-1-question-root.md` |
| 5 | Today's passes vs the new window rule; the tests that pin a window message | No: today's passes emit no extern statement inside a window. The windows hold only what translate's EP and the later passes put after a call: the yield check, result conversions, RC instructions and `return` (core-ir.md 「yield の確認のない呼び出しの後」, an invariant the verifier checks). A user's `Atomic.add` / `load` / `store` is a statement of its own, placed after the preceding call's check; boxing, flatten, contract, borrow, Perceus and reuse add no extern statement. How sure: high by reading; not verified on programs (the rule does not exist yet); JT-6 adds it and the debug-build verifier then checks every compiled UI program, so a miss stops JT-6 (9.6). The window-message tests: 11, all in `crates/eml_lir/tests/verify.rs` | core-ir.md 「yield の確認のない呼び出しの後」; lir.md 「yieldの確認までの間」; `verify.rs` `crosses` (line 510) and `check_yield_window`; 13.6 (f) section 1 |
| 6 | How a held argument's Repr reaches an entry | Default kept: as any `obj`. "Held" changes only the Kind rule (the type variable is not fixed to `Unr`) and the release obligation, not the Repr; the row's parameter Reprs come from the declared type like any row's, and `externs.rs` pins them | declarations.md 「`extern`」 (held arguments); `crates/eml_core_ir/tests/externs.rs` `only_the_listed_rows_hold_an_argument` (held => mark not `Unr`) and the std-signature Repr test; native.md line 432 (only task rows hold) [I: the lowering of a called task row, written at JT-7] |
| 7 | macOS `-stack_size`; Windows first-thread default | Value 64 MiB (`0x4000000`): ld64's `-stack_size` takes a hexadecimal page-size multiple and records it in `LC_MAIN`'s `stacksize`; without the flag the main thread gets 8 MiB; 64 MiB is the kernel's default auto-extend limit (`MAXSSIZ`), and a larger value makes a fixed `__UNIXSTACK` segment (Apple's ld64 unit test uses 0x05000000). Where: `crates/eml_cli/build.rs`, which exists and already passes one binary-only link argument (`cargo:rustc-link-arg-bin=eml=/STACK:8388608` for MSVC); macOS adds `cargo:rustc-link-arg-bin=eml=-Wl,-stack_size,0x4000000` under `CARGO_CFG_TARGET_OS == "macos"` and the `run` feature. `nix build` builds the binary with cargo, so the build script applies [I]. Windows: the MSVC linker's default stack reserve is 1 MB; `eml.exe` already reserves 8 MiB with `/STACK` (build.rs) | `crates/eml_cli/build.rs` [V]; ld64's man page text and unit tests (web, cited in the report); Microsoft's `/STACK` documentation (default 1 MB) [I: from the linker's documentation, not re-fetched] |
| 8 | Merged-seat wording for a too-small calling thread | Default kept: SC-4's text `the calling thread's stack is too small for main-thread tasks`. The text does not exist in the tree yet (grep over `crates`, `docs/spec`, `docs/implementation`: no hit); JT-3 writes it with `stack::a_small_calling_thread_refuses_a_merged_run`. Note: in the merged seat the calling thread runs worker 0, not "main-thread tasks"; JT-3 may word it for both seats ("... too small for the run") without a plan change if the test and native.md say the same [I] | grep [V] |
| 9 | TSan module filter after JT-3's probe; the crate of the stress test | Default kept for both. The filter cannot be decided before JT-3's probe (whether TSan runs `fatal::`); proposal: `-p eml_nrt --test integration` and `-p eml_native --test integration -- tasks:: par:: chan:: io:: signal:: pinned:: seat:: gui:: ffi:: ffi_abandon:: workers:: vm_api::` (the restated modules, mirroring the VM line of testing.md), with `--skip fatal::` if the probe fails. Stress test crate: `eml_cli` (its body is the UI harness's native runs of `par/`, which live in `crates/eml_cli/tests/ui.rs`) | testing.md 「よく使うコマンド」 (the VM's TSan line) [V]; JT-17's Work [V] |
| 10 | `the_worker_stack_is_reserved`; the VM's `Finished.stats` for `exit` under a task | (a) Default kept: on worker 0 of a separate run, which is a started thread of `Options.stack` (64 MiB in the test) [I: JT-3 builds it]. (b) The VM ends an `exit` run with `Finished { exit: Some(n), .. }` built "with the counts of that moment" after the flush, without `check_finished` or the invariants, before recovery (vm.md 「誤り、止めること、終わり」 line 352); that matches the settle table's row 3 (`Ok(Finished { exit: Some(n) })`, no end check, nothing swept); the stats are the counts at the stop (the native settle sums every retired worker's stats [I]). UI files that pin it (the native checked harness compares every `RunStats` field at one worker): `run/async/exit_in_task.em` (JT-13; JT-9 under P1) and `run/async/run_on_main_exit.em` (JT-15) | `crates/eml_nrt/tests/run.rs` line 421 [V]; vm.md line 352 [V]; `grep exit tests/ui/run*/async/*.em` [V] |
| 11 | `eml_native`'s dev-edges and their `nix/crate-graph.sh` rows; who re-exports `IoDriver` | Dev-edges need no `crate-graph.sh` row (`EDGES` is `-e normal` only; `placement.rs` reads only `[dependencies]`). Needed: `eml_io`, `eml_rows` with `gui` (the plan's), and also `eml_sched`, `eml_gui`, `libc` (cfg unix), which the plan does not list; the four `gui-native` tests of `gui.rs` would need a feature in `eml_native` (13.10). `IoDriver`: `mem.rs` re-exports it (one `REEXPORTS` row), the smaller diff by one row [I] | 13.5 (e) |
| 12 | Pinned-task UI files and deep recursion; tests pinning the VM's collect inside a task | 10 UI files run pinned tasks; none recurses deeply in the pinned task (13.6 (f) section 4), so JT-18's `cli::native_runs_a_deep_pinned_task` writes its own program. Depth [I]: a simple non-tail native recursion takes about 32 to 64 bytes per level [I: from Cranelift's frame of a call with a few spills; not measured]; to pass 8 MiB it must go at least 8 MiB / 32 B = 262,144 levels, and to stay well under 64 MiB less H-1's margins (the calling thread's `hard = base + 2 MiB`, `real = hard + 2 MiB`: about 60 MiB usable) at 64 B per level at most 983,040 levels; 500,000 levels (16 MiB at 32 B, 32 MiB at 64 B) passes 8 MiB and keeps half the room; JT-18 measures the bytes per level first (as JT-20 does for spine levels). The collect: one test, VM-only (13.9 (i) section 3) | 13.6 (f), 13.9 (i) |
| 13 | E0004 before a `link`ed library opens, with `--load-only` too | Yes. `eml_cli/src/main.rs` `run`: `session.compile_native()` returns no program on E0004 and the command exits 1 before `link_program` (the library opening) and before `execute_on`; `--load-only` only sets `RunConfig::load_only`, read inside `execute_on`. Run: `eml run --native --load-only --link fixture=/nonexistent/libnope.so tests/ui/run/async/blocking_fixture_add.em` printed two E0004 (`Std.Async.op_ready` in `Std.Async.io_wait`, and blocking C) and exit 1, with no link error; the same without `--native` printed `link error: --link names no library "fixture"`, exit 1 | `crates/eml_cli/src/main.rs` lines 149 to 169 [V]; the two runs [V] |

#### Every [JT-1] tag of the plan

| Plan place | Tag | Answer |
|---|---|---|
| 5.3 H-1 "Too small" | the merged wording | item 8: default kept |
| 5.3 H-1 Q-2 | `-stack_size` value and where | item 7: 64 MiB, `crates/eml_cli/build.rs` |
| 5.3 H-4 | held arguments as any `obj` | item 6: default kept |
| 5.3 H-9 | `yield_now` in `parks` | item 3: yes; the second number stays |
| 5.3 H-10 | today's passes vs the window rule | item 5: no LIR rejected (high confidence by reading) |
| 5.5 | `IoDriver` re-export | item 11: `mem.rs` [I] |
| 7.2 JT-18 | a UI file with a deep pinned task | item 12: none |
| 7.3.3 TSan | the module filter | item 9: default kept, proposal given |
| 7.3.3 stress | the crate | item 9: `eml_cli` |
| 7.4.1 `eml_nrt/tests/run.rs` | `the_worker_stack_is_reserved` | item 10 (a): kept |
| 7.4.2 row 9 | E0004 before the library opens | item 13: yes |
| 7.4.4 (14 rows), file names | the split and final names | item 1: 7.4.4 amended; 13.1 |
| 7.4.6 rows 1, 2, 5 | K1-b names; dumps of `Async` mains; window-message tests | `crates/eml_vm/src/lib.rs`; `crates/eml_vm/tests/miri/blocking.lir`; none |

### 13.8 The root split in the VM (JT-1 (h))

Source: JT-1 (h): the root split in the VM (K1-b) (the working file under `.git/nc-keep/jt/`, copied whole; its headings demoted).

Read at f1f843d2 (branch `plan/jit-tasks`). Tags: [V] read in the tree, [I] inferred, not run.

#### Answer

**Yes, for the code**: the VM can call the start function and pass its result to the entry by changing one file, `crates/eml_vm/src/lib.rs`, and in it the items `Loaded` (the start function's index), `Machine::load` / `extend` / `loaded` (its lookup by name), `run_recovering` / `run_entry` (the `Task` started on the start function) and `entry_body` (the second `vm::run`, on the entry with the handle). **OPEN, the Architect, before JT-2, with 13.10 item 1**: whether this set of items is the "run entry" of H-11's "The VM (K1-b, and nothing wider): its run entry calls the start function ..." (`.git/nc-keep/jt/JT-1-question-root.md` asks it). `root_result` and both VM root arms (`Extern::AsyncRootStart`, and `Extern::AsyncTakeResult | Extern::AsyncRootResult` in `vm.rs` `async_op`) stay as they are. No change to `vm.rs`, `code.rs`, `compile/`, `sched.rs`, `workers.rs` is needed [V for what each needs, I for the whole until JT-2 builds it].

**But for the docs: no.** vm.md has sentences that the split makes false (list below), and JG-1 says vm.md is not edited. That is a 9.6 item ("vm.md must change"); the question is in `JT-1-question-root.md`.

#### Where the VM's run enters the entry function today [V]

1. `Machine::load` / `Machine::extend` (`lib.rs`) call `CodeBase::load` / `extend` (`compile/mod.rs` `add`), which return the `CodeBase` index of `program.entry` (`links.functions[program.entry.0]`); `Machine::loaded` wraps it in `Loaded { machine, entry }`.
2. `Machine::run` -> `run_recovering` -> `run_entry(entry, shown)` (`lib.rs`): `Task::new(code, entry, max_depth)` builds the bottom frame (`FINISH`, one result slot) and the entry's frame, `pc = entry.start`; no argument is written (slots start as `Word::UNIT`).
3. `run_entry` -> `run_scheduled` (`lib.rs`) -> `entry_body` (`lib.rs`, on worker 0's thread in both seats) -> `vm::run(code, ctx, task, &mut sched, counts)` (`vm.rs`), which loops `step` until `Op::Finish` with `sched.current == ENTRY` calls `finish` (`vm.rs`: the end-of-run checks `take_slot`, `cells::drain`, `left_at_end`, `has_children`, then the `exit` branch or the release of the result when `ret_rc && !keep_result`) and returns `Ok(())`.
4. Today an `Async` main's `entry$main` calls `Std.Async.root` (`root f = root_result (root_start (bottom f))`). **The VM's wait is in the `root_start` arm, not in `root_result`**: `AsyncRootStart` opens the root scope, starts the root task on this worker, registers `WaitToken(sched.current)` on the root scope, writes the handle and `switch_away`s with `TaskState::WaitingCell(root)`; the entry's `Task` is resumed when the root scope closes. `root_result` then calls `cells::take(.., Take::Run, ..)`, which does not wait (`cells.rs` module doc: `Take::Run` is called after the root's wait woke with `closed`). H-11's phrase "`root_result` waits by token as today" is therefore inexact: on the VM the token wait stays where it is, inside `root_start`, which after the split runs in the start function.

#### The K1-b change, by name (all in `crates/eml_vm/src/lib.rs`)

- `Loaded`: one more hidden field, the start function's `CodeBase` index (`Option<u32>`), filled in `Machine::load` / `extend` / `loaded` from `program.root`: `self.code.index.functions[&program.function(root).name]` (`Index.functions` is `pub(crate)`, filled by `add` for every function of the program). Alternative: `CodeBase::load` / `extend` return both indices, which touches `compile/mod.rs` and `code.rs` too; the name lookup keeps the change in `lib.rs`.
- `run_recovering` / `run_entry`: with a start function, `Task::new(code, start, max_depth)` with `keep_result = true`, so that `finish` does not release the handle the start function returns (`keep_result` exists for `run_shown`).
- `entry_body` (the one caller of `vm::run` for worker 0): when the first `vm::run` returns `Ok(())` and `task.exit` is `None`, re-arm the `Task` on the entry (`Task::new(code, entry, max_depth)`, or the same `Task` with its fields reset so `peak_stack` keeps the first part's length), write the handle into slot 0 of the entry's frame (`task.stack[task.base]`; arguments live in slots `0..arity`, as `Task::enter_in_place` writes them), `keep_result` as the caller asked, and call `vm::run` again. An error or `exit` in the first part never reaches the entry: the handle is left in the heap that recovery drops, as H-11 says for every failed path.
- `Task`'s fields are `pub(crate)`, so no `vm.rs` item changes. The re-armed `Task.entry` must be the entry's index: `CodeBase::error` names a failure re-raised by `root_result` from `functions[task.entry].name` minus `entry$` (`code.rs`), which keeps vm.md line 343 true ("`main`").

What the change relies on and is not yet run [I]:
- `finish` runs at both `Finish`es. At the first one the root scope has closed, so every task of the run is `Phase::Finished`; `left_at_end` reads only unfinished task cells, submitted op cells and job cells, so it answers false; the root scope cell and the root task's untaken result are not "left" (they are released by `root_result`'s `take` in the second part). Today the same `finish` runs after `root_result` and `<after>`, which start no task, so the registry seen by the first `finish` differs from today's only by the untaken result and the unreleased root scope.
- `END` is raised only after `vm::run` returns to `entry_body` and `shutdown` drops, so workers 1..N-1 and the separate main worker are still live for the second part.
- `peak_stack`: `Scheduler::peak_stack` takes `max(peak_depth, task.depth_offset + task.stack.len())`; a fresh `Task::new` for the second part forgets the first part's length unless the `Task` is reused. The entry's own frames are small next to the root task's, so `peak_stack` is not expected to change, but no test pins an Async main's absolute `peak_stack` (searched: `peak_stack`, `allocations`, `rc_increments`, `evidence_steps`, `peak_objects` in the test files that mention `Async`; `eml_vm/tests/io.rs` compares differences between round counts, `eml_cli/tests/{ui, cli}.rs` drop `peak_stack`; `eml_vm/tests/bench.rs` pins no `Async` program).

#### vm.md sentences the split makes false (vm.md is not edited, JG-1) [V]

- line 68 (「追記」): "`Machine::run(loaded)`は、エントリの関数を`()`で実行する" — with `Program.root` set the run first calls the start function and then the entry with the handle.
- line 716 (「`Async`のタスク」): "`root_start`を呼んだエントリの関数の`Task`をスタックを持ったまま待たせること" — the caller of `root_start` becomes the start function.
- line 800 (the token wait): "`root_start`を呼んだエントリの関数のVMの`Task`が…エントリの関数はいつもスタックを持ったまま根を待つので" — same.
- line 817 (`root_start g`): "セルを持たないエントリの関数の`Task`の上でだけ動き" — readable as "the run's bottom `Task`", which stays true; borderline.
- line 870 (last sentence): "`root_start`はエントリの関数からしか呼ばれないので" — false (the start function calls it).
- line 871: "rowに`Async`を持つ`main`のエントリの関数は、`Std.Async.root`を通して`root_start`と`root_result`を呼ぶ" — false: the start function calls `root_start` and the entry calls `root_result`, neither through `Std.Async.root`.
- Code comment in `vm.rs`'s `AsyncRootStart` arm: "根はエントリの関数からだけ始まる。`root`はstdの外から呼べず、translateはエントリの関数からだけ呼ぶ" — stale after JT-2, and `vm.rs` is outside K1-b.
- line 343 stays true [V: `code.rs` names it from `task.entry`, provided the re-armed `Task.entry` is the entry]: the re-raised failure is named from the entry (`entry$main` -> `main`).

#### Kind-2 list of 7.4.2 row 1 (texts that print the entry of an `Async` main)

Searched: `grep -rn 'Async.root\|root_start\|root_result\|root@' crates/*/tests --include=*.rs --include=*.snap --include=*.lir --include=*.txt`; `grep -rln 'root_start\|root_result\|Async.root@\|entry\$main' tests docs/spec bench`; `grep -rn 'Async.bottom\|bottom@' crates/*/tests`; every `disasm` / `disassemble` user in `crates/eml_vm/tests` for an `Async` program.

| Test | File | What changes | Crate (K1?) |
|---|---|---|---|
| `r#async::the_entry_of_an_async_main_takes_the_root_task` (renamed at JT-2 from `an_async_main_is_wrapped_in_root`) | `crates/eml_core_ir/tests/async.rs` | the inline snapshot of `entry$main` after Translate (`call "Std.Async.root@[Unit]"(&main)`) becomes the split pair; its doc comment cites core-ir.md 「変換の規則」 | `eml_core_ir` |
| `miri::a_blocking_call_runs_on_the_test_driver` (and `miri::a_blocking_call_lends_a_large_array_on_the_test_driver`, which runs the same text) | `crates/eml_vm/tests/miri/blocking.lir`, checked against the pipeline's output by `crates/eml_vm/tests/miri.rs` (`BLOCKING_LIR`, not under Miri) | `entry$main` (lines 142-144: `root_start` and `root_result` in one function) is rewritten from the pipeline's output: a `root$main`, an `entry$main(t)` and the `root` line of the text form | `eml_vm` (K1-a, expected value) |
| `lowering::every_program_lowers_to_the_same_text` | `crates/eml_core_ir/tests/lowering.rs` | no pinned text: compares the Core IR and LIR printers over every UI program; it holds if both print `root` the same way | `eml_core_ir` (no expected value changes) |

No other test prints the Core IR or LIR of an `Async` main (`eml_lir/tests/text.rs` has none), and no VM dump prints an `Async` main's entry (the `disassemble` users in `eml_vm/tests/{machine, ffi, roots, codegen, apply, structs, scaling}.rs` load hand-written LIR without `Async` rows). Tests that must stay unchanged: those that pin the name `main` of a failure re-raised by `root_result` (vm.md line 343), the extern-table, std-signature and held-argument tests (`crates/eml_core_ir/tests/externs.rs` lines 625-722 name `root_start` / `root_result` only as rows).

For 7.4.6: the run-entry file of K1-b is `crates/eml_vm/src/lib.rs`; the test whose dump prints the entry of an `Async` main is `crates/eml_vm/tests/miri/blocking.lir` (with its checker `crates/eml_vm/tests/miri.rs`, whose code does not change).

### 13.9 The 101 task rows, H-9's rows, the VM-only tests (JT-1 (i))

Source: JT-1 (i): the 101 task rows -> unit, H-9's rows, and the VM-only tests (the working file under `.git/nc-keep/jt/`, copied whole; its headings demoted).

Read at f1f843d2 (branch `plan/jit-tasks`). Tags: [V] read in the tree, [I] inferred, not run.

#### 1. The 101 task rows -> unit

Source: the `task { .. }` group of `extern_rows!` in `crates/eml_rows/src/rows.rs` (lines 580-682), in its order [V]. Counts per name group: `Async` 38, `Chan` 6, `Atomic` 4, `Net` 19, `Stream` 15, `Exec` 11, `Tls` 3, `Gui` 5 = 101 [V, counted from the file]. Each row has exactly one unit. "Where" is the plan text (7.2) that places it.

Per unit: JT-6 4, JT-7 12, JT-9 15, JT-11 8, JT-12 29, JT-13 23, JT-14 3, JT-15 7 = 101. `Async` per unit: JT-7 12, JT-9 15, JT-11 2, JT-12 3, JT-13 1, JT-14 3, JT-15 2 = 38. JT-16 (blocking C) has no row of this group: `eml_x_c_submit` / `eml_x_c_take` are entries of their own and the wait between them is `AsyncParkIo` (5.3 H-5).

One row is not named by any list of the plan: `AsyncCancelRaw` (the row behind `Std.Async.cancel`). It is placed at JT-9 by JT-9's words "scopes, cancel, ... and the rest of the 38", and marked PROPOSED. JT-7's set is the plan's default list; part 2's matrix (b) gives the smallest set that turns a first UI file on, and may move rows between JT-7 and JT-9.

| # | Row | Unit | Where |
|---|---|---|---|
| 1 | `AsyncStartRaw` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 2 | `AsyncStartMainRaw` | JT-15 | JT-9 Work ("wait for JT-15"), JT-15 Work (named) |
| 3 | `AsyncStartOffMainRaw` | JT-15 | JT-9 Work ("wait for JT-15"), JT-15 Work (named) |
| 4 | `AsyncRootStart` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 5 | `AsyncPark` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 6 | `AsyncParkTime` | JT-9 | JT-9 Work (named) |
| 7 | `AsyncReady` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 8 | `AsyncFinishOk` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 9 | `AsyncFinishIo` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 10 | `AsyncFinishPanic` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 11 | `AsyncTaskCell` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 12 | `AsyncTakeResult` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 13 | `AsyncRootResult` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 14 | `AsyncDetach` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 15 | `AsyncCancelRaw` | JT-9 (PROPOSED) | not named in any list; JT-9's "cancel ... and the rest of the 38" covers it |
| 16 | `AsyncStartInRaw` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 17 | `AsyncOpenScope` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 18 | `AsyncCloseScope` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 19 | `AsyncLeaveScope` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 20 | `AsyncCancelScopeRaw` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 21 | `AsyncFailScopeIo` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 22 | `AsyncFailScopePanic` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 23 | `AsyncCancelPoint` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 24 | `AsyncSpendBudget` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 25 | `AsyncShieldEnter` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 26 | `AsyncShieldLeave` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 27 | `AsyncClaimScope` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 28 | `AsyncParkDrain` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 29 | `AsyncCancelMembers` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 30 | `AsyncParkSend` | JT-11 | JT-9 Work ("for JT-11"), JT-11 Work (named) |
| 31 | `AsyncParkRecv` | JT-11 | JT-9 Work ("for JT-11"), JT-11 Work (named) |
| 32 | `AsyncParkIo` | JT-12 | JT-9 Work ("for JT-12"), JT-12 Work (named) |
| 33 | `AsyncParkIoUntil` | JT-12 | JT-9 Work ("for JT-12"), JT-12 Work (named) |
| 34 | `AsyncParkSignal` | JT-13 | JT-9 Work ("for JT-13"), JT-13 Work (named) |
| 35 | `AsyncOpReady` | JT-12 | JT-9 Work ("for JT-12"), JT-12 Work (named) |
| 36 | `AsyncForkJob` | JT-14 | JT-9 Work ("the job rows for JT-14"), JT-14 Work (named) |
| 37 | `AsyncTakeJob` | JT-14 | JT-9 Work ("the job rows for JT-14"), JT-14 Work (named) |
| 38 | `AsyncDropJob` | JT-14 | JT-9 Work ("the job rows for JT-14"), JT-14 Work (named) |
| 39 | `ChanNewRaw` | JT-11 | JT-11 Work ("the 6 `Chan` rows") |
| 40 | `ChanReserveSend` | JT-11 | JT-11 Work ("the 6 `Chan` rows") |
| 41 | `ChanPushRaw` | JT-11 | JT-11 Work ("the 6 `Chan` rows") |
| 42 | `ChanReserveRecv` | JT-11 | JT-11 Work ("the 6 `Chan` rows") |
| 43 | `ChanPopRaw` | JT-11 | JT-11 Work ("the 6 `Chan` rows") |
| 44 | `ChanCloseRaw` | JT-11 | JT-11 Work ("the 6 `Chan` rows") |
| 45 | `AtomicNew` | JT-6 | JT-6 Work (5.3 H-10: the four entries in `rows/task/atomic.rs`) |
| 46 | `AtomicAdd` | JT-6 | JT-6 Work (5.3 H-10: the four entries in `rows/task/atomic.rs`) |
| 47 | `AtomicLoad` | JT-6 | JT-6 Work (5.3 H-10: the four entries in `rows/task/atomic.rs`) |
| 48 | `AtomicStore` | JT-6 | JT-6 Work (5.3 H-10: the four entries in `rows/task/atomic.rs`) |
| 49 | `NetSubmitListen` | JT-13 | JT-13 Work ("`Net` 19") |
| 50 | `NetSubmitAccept` | JT-13 | JT-13 Work ("`Net` 19") |
| 51 | `NetSubmitConnect` | JT-13 | JT-13 Work ("`Net` 19") |
| 52 | `NetSubmitRead` | JT-13 | JT-13 Work ("`Net` 19") |
| 53 | `NetSubmitReadLine` | JT-13 | JT-13 Work ("`Net` 19") |
| 54 | `NetSubmitWrite` | JT-13 | JT-13 Work ("`Net` 19") |
| 55 | `NetOpListener` | JT-13 | JT-13 Work ("`Net` 19") |
| 56 | `NetOpStream` | JT-13 | JT-13 Work ("`Net` 19") |
| 57 | `NetOpOutcome` | JT-13 | JT-13 Work ("`Net` 19") |
| 58 | `NetOpDone` | JT-13 | JT-13 Work ("`Net` 19") |
| 59 | `NetTakeListener` | JT-13 | JT-13 Work ("`Net` 19") |
| 60 | `NetTakeStream` | JT-13 | JT-13 Work ("`Net` 19") |
| 61 | `NetTakeBytes` | JT-13 | JT-13 Work ("`Net` 19") |
| 62 | `NetTakeLine` | JT-13 | JT-13 Work ("`Net` 19") |
| 63 | `NetFinish` | JT-13 | JT-13 Work ("`Net` 19") |
| 64 | `NetLocalPort` | JT-13 | JT-13 Work ("`Net` 19") |
| 65 | `NetPeerAddr` | JT-13 | JT-13 Work ("`Net` 19") |
| 66 | `NetSubmitShutdownWrite` | JT-13 | JT-13 Work ("`Net` 19") |
| 67 | `NetSubmitSetNodelay` | JT-13 | JT-13 Work ("`Net` 19") |
| 68 | `StreamSubmitOpen` | JT-12 | JT-12 Work ("`Stream` 15") |
| 69 | `StreamSubmitRead` | JT-12 | JT-12 Work ("`Stream` 15") |
| 70 | `StreamSubmitReadLine` | JT-12 | JT-12 Work ("`Stream` 15") |
| 71 | `StreamSubmitWrite` | JT-12 | JT-12 Work ("`Stream` 15") |
| 72 | `StreamOpReader` | JT-12 | JT-12 Work ("`Stream` 15") |
| 73 | `StreamOpWriter` | JT-12 | JT-12 Work ("`Stream` 15") |
| 74 | `StreamOpOutcome` | JT-12 | JT-12 Work ("`Stream` 15") |
| 75 | `StreamOpPrefix` | JT-12 | JT-12 Work ("`Stream` 15") |
| 76 | `StreamTakeReader` | JT-12 | JT-12 Work ("`Stream` 15") |
| 77 | `StreamTakeWriter` | JT-12 | JT-12 Work ("`Stream` 15") |
| 78 | `StreamTakeBytes` | JT-12 | JT-12 Work ("`Stream` 15") |
| 79 | `StreamTakeLine` | JT-12 | JT-12 Work ("`Stream` 15") |
| 80 | `StreamTakeLineBytes` | JT-12 | JT-12 Work ("`Stream` 15") |
| 81 | `StreamFinish` | JT-12 | JT-12 Work ("`Stream` 15") |
| 82 | `StreamSource` | JT-12 | JT-12 Work ("`Stream` 15") |
| 83 | `ExecSpawnRaw` | JT-12 | JT-12 Work ("`Exec` 11") |
| 84 | `ExecStdin` | JT-12 | JT-12 Work ("`Exec` 11") |
| 85 | `ExecStdout` | JT-12 | JT-12 Work ("`Exec` 11") |
| 86 | `ExecStderr` | JT-12 | JT-12 Work ("`Exec` 11") |
| 87 | `ExecStageCount` | JT-12 | JT-12 Work ("`Exec` 11") |
| 88 | `ExecSubmitWait` | JT-12 | JT-12 Work ("`Exec` 11") |
| 89 | `ExecOpChild` | JT-12 | JT-12 Work ("`Exec` 11") |
| 90 | `ExecOpOutcome` | JT-12 | JT-12 Work ("`Exec` 11") |
| 91 | `ExecOpPrefix` | JT-12 | JT-12 Work ("`Exec` 11") |
| 92 | `ExecFinish` | JT-12 | JT-12 Work ("`Exec` 11") |
| 93 | `ExecReap` | JT-12 | JT-12 Work ("`Exec` 11") |
| 94 | `TlsSubmitClient` | JT-13 | JT-13 Work ("`Tls` 3") |
| 95 | `TlsSubmitPush` | JT-13 | JT-13 Work ("`Tls` 3") |
| 96 | `TlsTakeConn` | JT-13 | JT-13 Work ("`Tls` 3") |
| 97 | `GuiWantRaw` | JT-15 | JT-15 Work ("the 5 `Gui` rows") |
| 98 | `GuiOpenUiRaw` | JT-15 | JT-15 Work ("the 5 `Gui` rows") |
| 99 | `GuiPokeRaw` | JT-15 | JT-15 Work ("the 5 `Gui` rows") |
| 100 | `GuiAbandonRaw` | JT-15 | JT-15 Work ("the 5 `Gui` rows") |
| 101 | `GuiIsGuiTaskRaw` | JT-15 | JT-15 Work ("the 5 `Gui` rows") |

#### 2. The rows behind H-9's names, and std's yields

The names H-9 uses are the exact `Extern` variants [V: `crates/eml_extern/src/lib.rs`]:

| H-9's name | `Extern` variant | std function | Table line |
|---|---|---|---|
| `ChanReserveSend` | `Extern::ChanReserveSend` | `Std.Chan.reserve_send : Chan a -> Bool -> <IO> Int` (`std/Chan.em` line 149) | `eml_extern/src/lib.rs` line 1560 |
| `ChanReserveRecv` | `Extern::ChanReserveRecv` | `Std.Chan.reserve_recv : Chan a -> Bool -> <IO> Int` (`std/Chan.em` line 151) | line 1572 |
| `AsyncOpReady` | `Extern::AsyncOpReady` | `Std.Async.op_ready : OpId -> Int -> <IO> (Int, OpId)` (`std/Async.em` line 400) | lines 1537-1542 |
| `AsyncSpendBudget` | `Extern::AsyncSpendBudget` | `Std.Async.spend_budget : Unit -> <IO> Bool` (`std/Async.em` line 390) | line 1461 |

Where std turns the answer into a yield [V: `std/Chan.em`, `std/Async.em`]. A yield is `Async.yield_now ()` (`std/Async.em` lines 130-134), which performs `reschedule ()`, handled at line 53 by `ctl reschedule () k -> ready k` (the row `AsyncReady`); a `Cancelled` wake raises.

| Row | Call site and `yields` passed | Answer 3 / 2 turned into a yield | Retry after the yield | Retry after a wake |
|---|---|---|---|---|
| `ChanReserveSend` | `send_loop` (`std/Chan.em` lines 80-92): `let r = reserve_send c yields` (line 82); `send` enters with `send_loop x c True` (line 34); `try_send` calls `reserve_send c False` (line 43) and has no retry | line 87: `else if r == 3 then` / line 88: `Async.yield_now ()` | line 89: `send_loop x c True` (`yields = true`) | line 91: `Async.Woke -> send_loop x c False` (`yields = false`) |
| `ChanReserveRecv` | `recv_loop` (lines 94-104): `let r = reserve_recv c yields` (line 96); `recv` enters with `recv_loop c True` (line 38); `try_recv` calls `reserve_recv c False` (line 53) and has no retry | line 99: `else if r == 3 then` / line 100: `Async.yield_now ()` | line 101: `recv_loop c True` | line 103: `Async.Woke -> recv_loop c False` |
| `AsyncOpReady` | `io_wait` (`std/Async.em` lines 319-326): `let (step, op) = op_ready op 0` (line 321); `io_wait_until` (lines 337-344): `op_ready op ms` (line 339). `op_ready` has no `yields` argument: its second argument is the deadline in ms (0 for `io_wait`) | line 323 / 341: `else if step == 2 then` / line 324 / 342: `let _ = reschedule ()` (no `yield_now`; the `Wake` is dropped, so a cancel during the yield is not raised here) | none: after the yield std returns `(Woke, op)` (lines 325 / 343); `op_ready` is not called again for that wait | answer 1 goes to `await_io op` / `await_io_until op ms` (lines 326 / 344), handled by `park_io` / `park_io_until` (lines 58-59) |
| `AsyncSpendBudget` | `check_cancelled` (`std/Async.em` lines 138-142), its one caller | line 141: `else if spend_budget () then yield_now ()` | none | none |

The comment at `std/Chan.em` lines 143-146 states the protocol: 0 reserved (commit next), 1 wait, 2 closed, 3 "yield first", and 3 only when the second argument is true. `io_wait` is called from `std/{Net, Stream, Exec, Proc, Tls}.em` [V: grep].

#### 3. Tests whose expected value depends on the VM collecting at a safepoint inside a running task

VM-only for that reason (vm.md 「タスクとスケジュール」: the VM collects at the safepoint's `NOTICE`; native code collects only between items, 5.3 H-8 / A-2):

| Test | File | Why |
|---|---|---|
| `signal::a_busy_worker_collects_a_signal_and_a_second_one_stops_it` | `crates/eml_vm/tests/signal.rs` | one worker (`run_real` = `run_real_on(1, ..)`); `main` runs `spin 0` (no yield) inside the root task while the relayed `TERMINATE` must be delivered to the `Signal.wait` task; the test's `poke` waits for `control.watched() == 0`, which only a collect inside the running item can bring about. Natively the item never ends, so `poke` times out, interrupts, and the test fails ("the signal was not collected"). This is consequence (ii) of section 11 item 2. Listed VM-only (not restated), per 7.4.2 row 16 |

Read and judged not dependent [I unless marked]:
- `signal::a_second_terminate_stops_a_run_on_two_workers` (`eml_vm/tests/signal.rs`): two workers; the waiter is placed on worker 1, which is idle in its wait and collects the relayed signal while `main` spins on worker 0 (consequence (i): another worker asleep collects). Restatable at N = 2 (JT-17).
- `signal::an_interrupt_stops_a_run_on_two_workers`, `cli::an_interrupt_stops_a_running_program_with_130`, `cli::an_interrupt_stops_a_par_program_with_130` and the other stop tests: a stop bit is read by `poll` at the native safepoint (5.3 H-8 step 1); no collect needed.
- `cli::a_terminate_reaches_a_waiting_task`, `cli::an_interrupt_after_a_delivered_one_ends_the_program_with_130`, `cli::a_second_ctrl_c_ends_a_program_whose_waiter_cannot_be_reached`, `cli::a_second_terminate_ends_a_program_whose_waiter_cannot_be_reached` (`eml_cli/tests/cli.rs`): `main` awaits or blocks in a read; the signal is collected in the idle wait or after the read, between items [V for the programs].
- `signal::a_pending_signal_reaches_a_waiter_through_the_monitor`, `a_waiter_keeps_an_otherwise_idle_run_alive`, `a_pending_signal_reaches_a_waiter_on_two_workers`, `a_pending_signal_reaches_a_waiter_on_worker_1`: every worker is idle when the signal arrives.
- `io::a_stream_closed_by_its_busy_host_reaches_its_peer_on_worker_1` (`eml_vm/tests/io.rs`): the busy `main` calls `Async.yield_now ()` every round, which ends the native item, so the loop collects between items.
- `io::a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host`, `io::the_budget_runs_out_at_the_same_point_in_every_schedule` (its `spin 40` is a delay before a wait), `io::a_wait_from_a_task_placed_on_worker_2_ends`: no task waits inside a running item for a collect on its own worker.
- `workers::a_try_send_loop_takes_in_the_frees_of_its_receiver`, `workers::a_spawn_loop_takes_in_the_frees_of_its_tasks` (`eml_vm/tests/workers.rs`): `main` never yields and spins on an `Atomic` the worker-1 task raises; the task is started and woken by notices to worker 1, which is idle and collects; the frees come back through `reclaim_if_due` at the next `share` (JG-6), not at a collect. Restatable at N = 2 if native code takes in remote frees at `share` as the VM does; JT-17 confirms (the page bound `< 4 MiB` is the expected value at stake).
- UI files: every `-- signal:` file (`tests/ui/run/async/signal_*.em`, `tests/ui/run-fail/async/signal_*.em`) runs on the virtual clock, which worker 0 advances only when every worker is idle (vm.md 「タスクとスケジュール」, invariant I1/I2 paragraph), so a scheduled signal is never delivered inside a running item; their `spin 40` is a delay before a wait. [V for the rule, I for every file]

What was searched: `spin`, `busy`, `NOTICE`, `集める地点`, `安全点で` in `crates/eml_vm/tests/*.rs`, `crates/eml_rows/tests/*.rs`, `crates/eml_cli/tests/{cli, terminal}.rs`; every `Signal.` program and every `SIGINT` / `SIGTERM` sender in `crates/eml_cli/tests/cli.rs`; every `Atomic.load` in `tests/ui`, `crates/eml_vm/tests`, `crates/eml_cli/tests`, `crates/eml_rows/tests`; every `-- signal:` file under `tests/ui`. Not searched: the `pinned.rs` and `gui.rs` programs one by one (their waits go through `Park`, between items, [I]).

### 13.10 Open after JT-1 (for the Architect and the Steward)

What JT-1's tables show that differs from this plan. Recorded, not applied: 7.2's units, 5.3, 7.4.1 and 7.4.2 are as approved. `OPEN`: a question with no proposal; `PROPOSED`: a proposal awaiting a ruling. Each names who rules and before which unit.

1. **OPEN, the Architect, before JT-2: vm.md made false by the root split** (9.6 "vm.md must change"; `.git/nc-keep/jt/JT-1-question-root.md`, 13.8). The code answer is yes (`crates/eml_vm/src/lib.rs` alone). After JT-2 these sentences of docs/spec/vm.md are false and JG-1 forbids editing vm.md: line 68 (「追記」: `Machine::run(loaded)`は、エントリの関数を`()`で実行する), line 716 and line 800 (the entry function's `Task` as the caller of `root_start`), line 870's last sentence (`root_start`はエントリの関数からしか呼ばれない), line 871 (the entry function calls `root_start` and `root_result` through `Std.Async.root`); line 817 borderline; and the code comment of the `AsyncRootStart` arm in `crates/eml_vm/src/vm.rs`, outside K1-b. Options in the question: a JG-1 exception at JT-2, the sentences left false until `vm-retire` with a ledger row, or another reading. Also docs/spec/vm.md line 1135 ("`--native`の断り (E0004) はそのまま終了コード1で終わる"), false from JT-16 (13.6 section 3), for the same ruling.
2. **OPEN, the Architect, with item 1: H-11's wording** "`root_result` waits by token as today" (Y-15, 5.3 H-11) is inexact: the VM's token wait is in the `root_start` arm (`WaitingCell(root)`), and `root_result`'s `cells::take(.., Take::Run, ..)` does not wait; after the split the VM's `finish` runs at both `Finish`es of an `Async` run [I: harmless, `left_at_end` is false at the first]. The outcome of the design is unchanged; JT-2's Fable review checks the double `finish`.
3. **ADOPTED [A 8.2, 2026-12-02; 7.2's JT-6, JT-7, JT-9, JT-11, JT-12, JT-13 are amended; read the P1 columns of 13.2 and move the eight park rows to JT-7 and `AsyncCancelRaw` to JT-9 in 13.9] P1: the ten park rows** (9.6 "a unit about to be reordered"; `.git/nc-keep/jt/JT-1-question-order.md`, 13.2). Every program that loads `Std.Async` holds ten rows from five units in `Std.Async.start_task`'s handler and `Std.Async.io_wait`: `AsyncPark`, `AsyncReady` (JT-7), `AsyncParkTime`, `AsyncParkDrain` (JT-9), `AsyncParkSend`, `AsyncParkRecv` (JT-11), `AsyncParkIo`, `AsyncParkIoUntil`, `AsyncOpReady` (JT-12), `AsyncParkSignal` (JT-13). With one predicate (JG-12), no UI file with a task row turns on before JT-13; JT-6's "`std_atomic.em` natively" and S-13's two files cannot pass at JT-6; [I] JT-10's and JT-11's restatements cannot load before JT-13. P1 moves the eight later rows to JT-7 (or a narrower form: the rows land at JT-7 and each later unit keeps their stand-in tests, Miri scripts and review), and moves the `std_atomic.em` line (and S-13's files) to JT-7. UI files turned on per unit (183 in all):

   | Unit | JT-6 | JT-7 | JT-8 | JT-9 | JT-10 | JT-11 | JT-12 | JT-13 | JT-14 | JT-15 | JT-16 |
   |---|---|---|---|---|---|---|---|---|---|---|---|
   | this plan's order and map | 0 | 0 | 24 | 0 | 0 | 0 | 0 | 133 | 9 | 10 | 7 |
   | under P1 (this plan's order) | 0 | 8 | 24 | 42 | 0 | 14 | 10 | 59 | 9 | 10 | 7 |

   JT-7 grows by eight rows (near section 10's 1,500-line row; a split of JT-7 now stops for the user, 9.7). With P1, `AsyncOpReady`'s H-9 change (answer 2) is a JT-12 change to a JT-7 row.
4. **PROPOSED, the Steward: `AsyncCancelRaw` at JT-9** (no unit's list names it; 13.9). In 10 refused files, always from user code calling `Async.cancel`; at JT-7 it would move one file (`run/async/cancel_persists.em`).
5. **PROPOSED (option), the Steward: order B** JT-9, JT-12, JT-13, JT-11, JT-14, JT-15 under P1 (the `Net` files earlier; scores 809 against the plan's 848, 13.2). The default is to confirm this plan's order; without P1 the order of JT-9 to JT-12 changes no UI file.
6. **OPEN, the Steward: the restatement per file differs from 7.4.4's units** (13.1 "Where the classification differs"):
   - `roots.rs` restates 0 tests (7 `jit-repl`: session roots or recovery; 1 not restated: a disassembly), so JT-10 restates no `roots` file and no native `roots.rs` exists.
   - `par.rs` has no test at N > 1 (every run at `Limits::default()`), so JT-17 gets none from it.
   - `seat.rs`'s `with_driver` test (`a_separate_machine_refuses_an_injected_driver`) is not restated: the native seat follows from `with_driver` (H-1).
   - Four `tasks.rs` tests call `Async.compute` and go to JT-14, not JT-10 [I].
   - JT-12's restatement is small: from `io.rs` only `io::child_main` (the `Exec` child, a `#[test]` that returns at once), since `io.rs`'s one-worker `Stream` tests run on an injected driver (JT-13) and its `Exec` tests at 4 workers (JT-17); JT-12's restated tests are `api.rs`'s two `Stream` tests.
   - `run.rs`: all 20 tests are synchronous; 13.1 places the 14 restated at JT-10 (the unit whose Work restates `run`), while this table's "Unit" says "JT-3 (sync), JT-10" and JT-3's Work does not list them. JT-3 or JT-10?
   - The 12 `max_depth` tests (6 in `par.rs`, 5 in `workers.rs`, 1 in `pinned.rs`) are not restated (native.md 「VMとの違い」 item 1): natively they would recurse to the 1 GiB worker stack, against the 1 s rule.
   - Six restated tests carry a K2 risk (their value may differ natively; K2's stop rule then makes them VM-only by amendment): `run::a_heap_fault_inside_an_extern_with_a_position_carries_it`, `tasks::a_root_failure_names_main`, `tasks::await_raises_the_panic_of_the_task_again` (the native name of a re-raised root failure must be `main`), `par::a_child_does_not_reach_the_handler_of_its_parent` (the native message of a missing evidence), and `workers::stats_at_two_workers_equal_one_worker` (`shared_objects` is schedule-dependent natively at N > 1, 7.4.2 row 12). The ten `placed` / `placed_jobs` readers are not a K2 risk: they are the ten of item 12 (7.5 T-3 refuses the form that reads `claims` or the job's thread). Also at K2 risk, from H-9 itself: `io::the_budget_runs_out_at_the_same_point_in_every_schedule` (JT-13). Its loop calls `Async.check_cancelled`, and it asserts that `parks` is equal under `Sequential`, `Seeded(1)`, `Seeded(2)` and `Seeded(7)` (`crates/eml_vm/tests/io.rs`), so its `parks` depend on where `AsyncSpendBudget` answers true; natively that row answers "the cell's budget ran out, or `core.spend()`", and under a seed the task budget is refilled at the extra yields, so its positions differ from the unseeded run (5.3 H-9). `io::echo_counts_do_not_depend_on_the_seed` calls no `check_cancelled` and is not affected.
   - H-5's ASan test `ffi_abandon::a_call_the_run_abandoned_still_reads_its_lent_argument` has no original to restate (its nearest original is `jit-repl`'s): it is a new test.
7. **OPEN, the Steward: the Linux `cargo nextest list` count** is 318, not 322: `api.rs`'s `a_stream_open_of_a_device_fails_at_once` is `cfg(windows)`, and `gui.rs` lists 18 of 21 with `--features gui` (three per-OS `gui-native` tests; one `cfg(not(gui-native))` test lists in its place on a `gui-native` build). Every source count matches 7.4.4.
8. **OPEN, the Architect, before JT-10 / JT-15: dev-edges and a feature the plan does not list** (13.5). The restated tests also need `eml_native` dev-dependencies on `eml_sched` (they name `Clock`, `Sched`, `Seat`, `Doorbell`, `ParkFactory`, `PollSource`, `RunFault`, `Control`, `Limits`), `eml_gui` (`gui.rs` names `Backend`, `Script`, `stub`) and `libc` (cfg unix; `api.rs`, `pinned.rs` send signals); none needs a `crate-graph.sh` row. The four `gui-native` tests of `gui.rs` need a feature `gui-native` declared by `eml_native` (a `FEATURES` row; architecture.md says `eml_native` declares none), which is a new feature (9.6), or they are not restated.
9. **RULED [A 8.4]: three messages; 00's D-15 gets half a sentence at the next 00 edit (JT-22 at the latest). D-15's "four messages"**: the messages built on `verify.rs`'s `crosses` that name `` `prim yield_to` `` are three (the landing message and two of the four yieldable-call messages, 13.6 section 1). JT-6 widens those three; no other test is affected.
10. **Applied from D-23 (Y-14), for the Steward's review: ledger row 55's fate** becomes `changed` (an item lowers NOTICE and collects nothing; the VM-only test of 13.9), and the ledger's old unit numbers (the design-level plan's JT-3, JT-5, JT-6) are rewritten to this plan's units (13.4).
11. **Applied with section 12's edit, for the Steward's review: `2026-11-17-vm-retire.md`** said `crates/eml_rows/tests/gui.rs` is "restated at JT-6" (its Kind 3 line, an old unit number); JT-1 wrote "`jit-tasks` JT-15" (Y-16) in the same commit as section 12's three clauses, which edit the neighbouring D-VR-2 and D-VR-5.
12. **OPEN, the Steward, at CP-0's re-read, before JT-15 and JT-17: the ten `placed` / `placed_jobs` readers** (13.1's rows marked with this item). The originals assert `finished.placed >= 1` or `placed_jobs == 1`: `pinned::par_in_a_pinned_task_is_placed_on_a_worker`, `pinned::compute_in_a_pinned_task_is_placed_on_a_worker`, `ffi::c_calls_on_two_workers`, and `workers::{a_child_runs_on_another_worker, stats_at_two_workers_equal_one_worker, a_job_is_placed_on_an_idle_worker, fatal::exit_abandons_a_job_on_another_worker, a_cancelled_job_on_another_worker_counts_one_cancel, a_timer_task_and_a_child_on_other_workers_agree, the_fast_mode_runs_the_data_parallel_functions_on_four_workers}`. These ten cannot be restated by asserting `claims` or which thread ran the job (7.5 T-3 refuses both; K2 wants the same expected values), so each is either not restated or restated on its schedule-free facts only. Until the Steward decides, the counts of 7.4.4 (R 254, N 48), 13.1's totals and ledger row 112's 254 stand as written, with this note.
13. **OPEN (JT-6): where the atomic instructions may appear.** S-13 expects `atomic_rmw` / `atomic_load` / `atomic_store` only in `crates/eml_native/src/lower/rows.rs`, while the existing test `placement::memory_is_touched_only_in_mem_and_thunk` allows memory instructions (`ins().atomic_` among them) only in `mem.rs` and `thunk.rs`, and JT-1's `placement::heap_stores_have_three_sites` counts `ins().atomic_` at zero in every file. JT-6 changes one of them (S-13's grep or the two tests' lists; a kind 2 change of `eml_native/tests/placement.rs` lists, covered by 7.4.2 row 4) and says which in its brief.

### 13.11 Displaced rows (G-R, 7.3.2)

| Row | Gate | Compared | Amount | Functions | Sign (d) | Commit | Evidence |
|---|---|---|---:|---|---|---|---|
| `concat-copy` | `bench/rt-gate.sh` | 403a6d05 -> 20bef471 | +18,000,123 (the whole of the row's difference; +18 per iteration) | `return_page` (+14) and `release_large` (+4): no commit changes their source; `release_large` is entered once per iteration on both sides, `return_page` is its inlined body on one side | reproduced by a `black_box` that allocates nothing; 58 instructions in all with one code-generation unit | `Reserve a page's block list before filling it` (20bef471) | `.git/nc-keep/jt/RT-reserve-bench/{rt-gate.txt, diagnosis.md}` |
| `find-bytes-1mib-windows` | `bench/rt-gate.sh` | 20bef471 -> 6b0540e6 | +6,758,400 of the row's +6,764,518 (+0.194 %); the remaining 6,118 are the pin's one-off cost: work, +0.0002 % | libc `__memcmp_avx2_movbe`: entered 104,856,100 times on both sides; its caller, the bench program's `main`, entered once on both sides with its own instructions unchanged (1,153,419,819 against 1,153,419,893); no source on the measured path changes (the pin is called after the case) | it lies wholly in libc | `Keep the pin path live in the runtime benches` (6b0540e6) | `.git/nc-keep/jt/RT-pin-bench/rt-gate.txt`, `.git/nc-keep/jt/RT-pin-report-2.md` (the callgrind numbers), `.git/nc-keep/jt/RT-reserve-bench/pin-variants.md` |
