# Stage native-prof: a time profiler for native runs on Linux and macOS

- Created: 2026-11-22; refreshed 2026-12-10 against main @ 6efc662c (design-level).
- Base: the `Close ir-origins` commit.
- User decisions (2026-12-10): the guideline amendments GA-1..GA-12 of the refresh are approved with their defaults: GA-4 (a), `Phase::Io` is deleted; GA-9, `Signs::stack` and `WorkerCore::set_stack` stay; GA-10 and GA-11 acknowledged; GA-8 applied by `Start ir-origins`.
- Status: design-level. Installed by `Start ir-origins` together with the appendix; `Start native-prof` replaces this file with an executable plan.
- Appendix: `docs/plans/2026-11-22-profiler/sampler.md` (the mechanism and its safety argument; written to be read alone; the directory's only file). `Close native-prof` deletes the directory. The design does not read `docs/plans/2026-11-17-runtime/`.

## 1. Goal and completion conditions

- Goal: `eml run --prof FILE` records a time profile of a native fast-mode run on Linux and macOS without changing generated code, and `eml prof report`, `eml prof folded` and `eml prof export` attribute it to source functions, lines, inlined frames and roles.
- Completion conditions:
  - C-1: the tests of sampler.md section 9 pass on x86_64 Linux, aarch64 Linux and aarch64 macOS.
  - C-2: on aarch64 macOS and x86_64 Linux a profile of each `bench/` program and of a deep-recursion probe has at least 98 % rooted and trusted samples (`#[ignore]` measurement, recorded in benchmarks.md). NP-0 measures this before any commit; the stage does not start its units on a figure below it (K-1).
  - C-3: measured overhead at 1 kHz is at most 2 % wall on `bench/fib.em` and `bench/rbtree.em` sized to 2 s, and at most 7 % on the deep probe, on both machines (`#[ignore]`, recorded). This is a measured condition; the design bounds only the walk (D-NP-11).
  - C-4: the fast CLIF pins are byte-identical; no runtime entry gains an instruction (`bench/run-gate.sh` on the commits after NP-1 passes).
  - C-5: `bash nix/crate-graph.sh --check` passes with its `eml_sched` greps unchanged; `crates/eml_sched/tests/trust.rs`' file list is unchanged; `eml_prof`'s `trust` test passes (sampler.md G-1).
  - C-6: `--prof` is a usage error on Windows and on a target without a sampler, and with `--debug-heap` or `--stats`; it fails with exit 1 when SIGPROF already has a handler or FILE cannot be created. With `--load-only` it writes `Header` and the `Load` record and no sample.
  - C-7: a file left by a second Ctrl-C, `exit`, a fatal error or a kill is read up to its last complete record.
  - C-8: sampler.md G-3 holds (the handler's path: its lints pass, and the disassembly check of NP-3 is recorded).
  - C-9: the `EINTR` ledger (D-NP-16) is complete: every row has one of the verdicts "restarts", "retried here", "returns early, harmless", each with its reason, or "tested" with the test's name; no row is open.
  - C-10: for each program of `bench/run.sh`, `eml run --workers 1 --load-only --prof /dev/null F` costs at most 3 % more instructions (valgrind `Ir`) than `eml run --workers 1 --load-only F`. The figure covers building the tables, `ready`, `Origins::encode()`, starting the sampler and writing `Header` and `Load`. `bench/prof-load.sh` (new; the same `valgrind` call as `bench/run.sh`'s load column) prints both columns; the table goes into benchmarks.md. Over 3 %: K-11.

## 2. Scope

- In: the crate `eml_prof` (table, scoped registration, handler, walk, reader, rings, ticker, records and their reader); `NativeMachine::ready` in `eml_native` (D-NP-18); `bench/prof-load.sh`; `RunConfig::with_prof`, the registration in the worker thread body and the `eml-prof` thread in `eml_sched`; the `EINTR` audit and the fixes it finds (in `eml_io`, `eml_runtime`; in `eml_heap` only by a plan row, under its gate); `--prof`, `--prof-hz` and the `Load` records in `eml_cli`; `eml prof report` (function, line, role, worker, `--user`, `--split`, `--top`), `eml prof folded`, `eml prof export` (Firefox Profiler JSON); the frame-pointer flag for x86_64 Linux; docs/spec/profile.md with trust rows PR-1..PR-4; the user's guide; `Phase::Io` as the user decides (GA-4).
- Out: Windows (`prof-windows`); counts (`prof-counts`); task events, per-task views, pool threads (`prof-tasks`); heap (`prof-heap`); built apps (`prof-aot`); backtraces (`native-backtrace`); the REPL (`prof-repl`); the exit anchor at C calls (K-1); `eml_steps` (no change); the monitor thread (no change); the origins and `eml_native::Origins` (`ir-origins`).

## 3. Received from earlier stages (names at 6efc662c and in the ir-origins plan; NP-S re-checks)

- `ir-origins` (its reader interface and role table): `RunConfig::with_origins`; `NativeMachine::origins() -> &[Origins]`, one per load; `Origins::{functions, function(symbol), encode, decode}`; `FnOrigins::{symbol, root, resolve(offset), rows}`; `Point { role, callee }` with `frames()` innermost first; `Source { name, kind, std, span }`; `Role` with eight fixed numbers; `Callee::{Entry, C, Helper}`; a return address resolves at `ra - 1 - address` and a sampled `pc` at `pc - address`, through `NativeMachine::symbols()`; `function` is `None` for helpers and `resolve` is `None` in prologues and epilogues; code is identical with tables on or off (checked by that stage in debug builds on every load with origins); `Source.std` is true exactly for a source whose declaration is in a standard-library module, and `Generated` sources with no declaration behind them (`entry$..`, `root$..`, the evidence-passing helpers) have `std == false`; every returning call instruction of a program function resolves, at its return address minus one, to a point with role `Call` or with a callee (a debug-build check of the lowering refuses a load otherwise): eml-to-eml calls have `Call` and no callee, a runtime entry's call `Callee::Entry` (the `par` sequence included), a user C function's `Callee::C`, the `eml$raise` call `Callee::Helper` under role `Check`.
- The scheduler: `eml_sched::run::Signs` with `phase(k)`; the worker thread body `sequence::own_worker` around `Workers::on_worker`; `sequence::start_threads` and `driver::spawn_masked`; `RunConfig` (`#[non_exhaustive]`, `with_*`, in `config.rs`); the monitor thread (unchanged); `Signs::stack` exists and this stage does not read it.
- Threads and stacks: worker stacks of `Options.stack` (1 GiB reserved), `hard = base + 2 MiB`, `real = hard + 2 MiB` (`crates/eml_runtime/src/run.rs:33-41`); spawned stacks mapped by `eml_io::threads` with a 64 KiB guard and no alternate signal stack. The run's calling thread (the main worker under `eml run`) is the started `eml-run` thread, or the process's first thread on macOS and in a `gui-native` build with the `native` backend (`eml_cli/src/main.rs` `on_a_started_thread`).
- Signals: SIGINT and SIGTERM handlers in `eml_cli/src/interrupt/unix.rs` (`SA_NODEFER`, no `SA_RESTART`); every thread but worker 0 masks those two (`crates/eml_cli/tests/spawns.rs`).
- Native code: `preserve_frame_pointers`, the stubs' frame records, the test `the_frame_chain_reaches_eml_enter`, `Class` with fixed numbers and names, `NativeMachine::{new, load, run, close, symbols}` (public) and `prepare` (crate-private; it defines the entry thunks and pushes their symbols; thunks are cached by kinds).
- The CLI: `run` flags `--debug-heap`, `--stats`, `--load-only`, `--workers`, `--link`, `--gui`; exit codes 0, 1, 2, 130, 143.

## 4. Decisions

Long-term (changing one needs a new soundness review):

- D-NP-1 (mechanism): a directed `SIGPROF`; the handler walks its own thread's frame chain. The handler's source calls no function outside `eml_prof` and `core`: no libc, no allocation, no lock, no thread-local, no clock.
- D-NP-2 (placement): the leaf crate `eml_prof` (runtime closure; `libc` only), with a safe public API. `unsafe`, the one `extern "C" fn` and the two `asm!` (read `sp`; load one word) are in `eml_prof/src/sys.rs` only. `eml_sched` and `eml_cli` depend on it; nothing else does.
- D-NP-3 (table): `SLOTS: [AtomicPtr<Reg>; 256]`, process-wide. A `Reg` is allocated and fully written by the registering thread, then published by one store into a free slot; it is never freed and never describes another registration. Its `hi`, ring, owner, id and thread handle are plain immutable fields; `live`, `lo`, `tick`, `walked`, `lost`, `below` are atomics. Unregistering stores `live = false`, then null into the slot. Rings come from a pool and return to it; none is freed. Every atomic operation in `table.rs` and on a `Reg` is `SeqCst`.
- D-NP-4 (bounds): registration is the scoped function `Sampler::registered(id, body)`. On the calling thread it takes `hi` from its own stack pointer and `lo` from the OS: `pthread_getattr_np`'s lower end on a Linux thread other than the first; the start of the readable `/proc/self/maps` line containing `hi - 1` on the Linux first thread; `pthread_get_stackaddr_np - pthread_get_stacksize_np` on macOS. A thread whose OS range does not contain `hi` runs unregistered. Only the ticker changes `lo`, only downward, only for a first-thread `Reg`, under the table's mutex, after finding that same `Reg` still in its slot.
- D-NP-5 (read): the handler takes a `Reg` whose pointer it loaded from a slot, whose `live` is true and for which `lo <= sp < hi`, and reads only aligned words of `[sp, hi)` through `Live`. Values are compared and stored, never used as addresses except as the next record address under the same test. The walk is safe code over the `Words` seam.
- D-NP-6 (signal state): `SA_SIGINFO | SA_RESTART`, empty mask, no `SA_ONSTACK`, no `SA_NODEFER`; installed once over `SIG_DFL`, `SIG_IGN` or the sampler's own handler and never removed; otherwise the recording is refused. `registered` unblocks SIGPROF for its body and restores the previous mask after unregistering.
- D-NP-7 (who signals): the ticker thread `eml-prof`, under the table's mutex, stores its tick number into the `Reg` and signals each of its sampler's registrations whose worker is in phase `Run`; other phases are recorded as states without a signal. There is no file I/O under the mutex. The monitor thread is unchanged. The ticker is masked like the monitor and never registered.
- D-NP-8 (the scheduler's part): `RunConfig::with_prof(Arc<Sampler>)`; `own_worker` wraps `Workers::on_worker` in `registered(k, ..)`; `start_threads` starts the ticker with `spawn_masked`, and the run stops and joins it where it stops the monitor. The table's mutex is outside the scheduler's lock ranks: a worker takes it holding no scheduler lock, and the ticker's phase closure takes no lock.
- D-NP-9 (trust): PR-1..PR-4 in docs/spec/profile.md. `eml_heap`'s and the scheduler's trust lists do not change.

Short-term:

- D-NP-10 (frame pointers): `.cargo/config.toml` gets `[target.'cfg(all(target_arch = "x86_64", target_os = "linux"))'] rustflags = ["-C", "force-frame-pointers=yes"]`. Cargo joins it with the dev shell's `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS`; `RUSTFLAGS` replaces it, so the CI lines that set `RUSTFLAGS` (ASan, TSan) carry the flag too. The commit that adds it re-measures `bench/run.sh` and `bench/heap.sh` and replaces 「今の数値」; `bench/run-gate.sh`'s bound does not apply to that commit, and applies again from the next.
- D-NP-11 (walk and governor): to the root, at most 4,000,000 records; 48 leaf and 16 root slots with repeat counts; on aarch64 `lr` as a marked first slot. The handler stores the number of records it walked; the ticker then rests that worker for `walked * 100 ns / period` ticks (5 % of the worker's time at 5 ns per record; NP-0 sets the constant).
- D-NP-12 (file): self-delimiting records `Header`, `Load`, `Sample`, `Same`, `State`, `Beat`; no trailer. `Sample`, `Same` and `State` carry the worker's id and a tick number; `Sample` also carries the registration's `lost` count as the handler read it. `Beat` (one per drain) carries the tick number, the clock and the counts. A `State` is written when a worker's phase changes; a sample equal to the worker's previous one is written as `Same`. `Load` is an opaque payload to `eml_prof`.
- D-NP-13 (tool): a `Sample` or `Same` weighs the ticks since its worker's previous record, times the period: rested ticks, coalesced signals and descheduled time are in that gap by construction. If the `lost` count rose since the worker's previous sample, or the gap spans a registration's end, the gap is printed in the row `[lost]` instead. A state lasts from its `State` to the worker's next record; the recording lasts to the last `Beat`. The tool decides `rooted` and `trusted` and prints the broken and untrusted shares and the counts (`lost`, `foreign`, `below`, unregistered).
- D-NP-14 (CLI): `--prof FILE` and `--prof-hz N` (1..=1000, default 1000; outside is a usage error) are flags of `run` only. Usage errors (exit 2): Windows or a target without a sampler, `--debug-heap`, `--stats`, `--prof-hz` without `--prof`. Exit 1 with a message: FILE cannot be created; SIGPROF is owned. `--workers`, `--gui`, `--link`, `--load-only` combine freely. Under `--prof`, `eml_cli` sets `with_origins(true)` and `with_prof(sampler)`, starts the sampler after linking, and drives the machine itself in place of `eml_native::execute`: `NativeMachine::new`; `n = symbols().len()`; `load`; `ready`; write the `Load` record (the last of `origins()` encoded, `symbols()[n..]` with name, address and size, and the entry rows with `Class`); then `run` unless `--load-only`; `close`; `finish`.
- D-NP-15 (supported targets): x86_64 Linux, aarch64 Linux, aarch64 macOS. x86_64 macOS is a usage error unless NP-S finds a CI row for it.
- D-NP-16 (the `EINTR` audit): the executable plan carries a ledger of every call that can block on a registered thread (a worker in a row or a direct runtime call, a worker entering or inside its driver's wait, the main worker's `Park`): file and line, the call, whether `SA_RESTART` restarts it, what the code does with `EINTR` when no stop bit is set, the verdict. A row whose call the test can hold blocked (a read on a pipe the test holds, a wait with no event, a child that has not exited) gets a test: the real ticker runs, the test waits until the file shows 20 consecutive `Same` records of that worker (a blocked thread repeats its stack; the wait is a count, with a watchdog only), then releases the event and compares the run's output with an unprofiled run. A row whose call cannot be held (a 1 ms sleep, `connect`) is closed by reasoning written in the ledger. Seed rows [V: grep at 6efc662c; semantics to be read at NP-A]: `eml_heap/src/host.rs:688-701, 752-753` (reads), `:1753, :1761` (writes), `:966, :1022, :1271, :2091` (`wait`), `:2183` (`io_reason`; which calls reach it); `eml_io/src/sys/epoll.rs:130-141`, `sys/kqueue.rs:44, 147-159`, `sys/unix.rs:190-201` and its callers at `:245, :253, :485`, `:791-798` (`connect`); `eml_runtime/src/rows/task/exec/tasks.rs:272` (`thread::sleep`); the GUI `Park` in `eml_runtime/src/gui.rs` and `eml_gui`; `std`'s `Mutex`, `Condvar` and `park`. No engine code registers a worker before the ledger is complete (C-9).
- D-NP-17 (export): Firefox Profiler processed-profile JSON with a pinned version; threads are workers, categories are roles.
- D-NP-18 (the engine's part): `impl NativeMachine { pub fn ready(&mut self, loaded: Loaded) -> Result<(), RuntimeError> }` is `self.prepare(loaded).map(drop)`: it defines what a run of `loaded` enters (the entry thunks) and refuses what `run` would refuse before entering code. `run` after `ready` defines nothing more. `execute`'s load-only branch calls it. It names no runtime memory, so `surface.rs` gets no entry; architecture.md 「CLI と lib API」 lists it. Nothing else of `eml_native` changes.
- D-NP-19 (the config's sampler): `RunConfig.prof: Option<Arc<Sampler>>`, default `None`. A cloned config shares the one `Sampler`, as it shares the one `Control`; `RunConfig`'s rule that clones do not run two runs at once covers it. Breaking that rule with a sampler is still safe: both runs' workers register (a thread registers once; ids are labels) and the file mixes two runs' workers under the same ids. A `Sampler` is one recording into one file; `finish` ends it. The REPL's session never sets the field.

## 5. Units (design level, in order)

| Unit | Content |
|---|---|
| NP-0 | Prototype gate, no commit: the handler, `Live` and the walk on x86_64 Linux with the flag of D-NP-10 and on aarch64 macOS, on `fib`, `rbtree` and the deep probe: rooted and trusted share (C-2), cost per record (A-6), overhead (C-3); the macOS main thread's stack region against PR-2 (`vmmap`). The figures go into the executable plan |
| NP-S `Start native-prof` | The executable plan; the refresh of section 10; the std scan in the dev shell; the user's answer on GA-4 |
| NP-1 | The frame-pointer flag (D-NP-10), the test that a chain through a runtime entry reaches `eml_enter`, the re-measurement |
| NP-2 | `eml_prof`: the crate and the pin tables of section 6, `walk`/`Words` and the slice reader, the ring, the records and their reader, the table with its interleaving test, the `trust` test; the Miri line |
| NP-3 | `eml_prof/src/sys.rs`: installation, the handler, `Live`, `registered`, the ticker (`tick`, `drain`, `ticks`); the in-crate tests; the disassembly check (A-9); docs/spec/profile.md with PR-1..PR-4; the ASan and TSan lines. The safety argument is re-read against the executable plan before this unit |
| NP-A | The `EINTR` audit (D-NP-16): the ledger, the fixes, the tests |
| NP-4 | `eml_sched`: `with_prof`, the registration, the ticker thread, `Phase::Io` per GA-4; scheduler.md; the two-worker and state tests |
| NP-R | `eml_native`: `NativeMachine::ready` (D-NP-18) with its tests: after `load` and `ready`, `symbols()` holds the entry thunk and a `run` adds none; `ready` on another machine's `Loaded` and on a spent machine is refused as `run` refuses; architecture.md |
| NP-5 | `eml_cli`: `--prof`, `--prof-hz`, the errors of D-NP-14, `Header` and `Load` (also under `--load-only`); the engine-level sample resolved through `Origins`; `bench/prof-load.sh` and the load-cost table (C-10) |
| NP-6 | `eml prof report`, with the accounting tests on built record streams |
| NP-7 | `eml prof folded`, `eml prof export` |
| NP-8 | The `#[ignore]` measurements (C-2, C-3, the `io::`/`signal::`/FFI suites under a 1 kHz sampler), CI lines, docs/implementation/profiling.md |
| NP-9 `Close native-prof` | |

## 6. Test changes by kind, and the pin tables

- Kind 1: none.
- Kind 2 (scope): the pin tables below; the tables of benchmarks.md 「今の数値」 at NP-1.
- Kind 3: none expected.
- Pin tables edited in the commit that changes what they pin:
  - `nix/crate-graph.sh` `EDGES`: a row `eml_prof:`; `eml_sched: eml_heap eml_io eml_prof eml_steps`; `eml_prof` added to `eml_cli`'s row (and to `eml_test_support`'s only if its tests name it). `FEATURES`: `"dep:eml_prof"` in `eml_cli`'s `run`. `REEXPORTS`: `eml_sched` re-exports `eml_prof::Sampler` only if callers of `RunConfig::with_prof` would otherwise have no way to name it. The `expect_tree` closure checks need no new line; the `$TOOL` pattern must not match `eml_prof`.
  - docs/implementation/architecture.md 「crate の依存関係」: `eml_prof` in the runtime closure's list and in `eml_sched`'s dependency sentence.
  - `crates/eml_cli/tests/spawns.rs` `EXPECTED`: unchanged if the ticker uses `driver::spawn_masked`; otherwise one row.
  - `crates/eml_sched/tests/layers.rs`: no new module (the code goes into `config.rs` and `sequence.rs`). `tests/imports.rs` pins `cells.rs` only. `tests/trust.rs` `UNSAFE_FILES`: unchanged.
  - `crates/eml_cli/tests/surface.rs`: no entry (no public item of `eml_prof` names runtime memory).
  - `eml_steps`: untouched.
- New tests: sampler.md section 9; NP-R's tests; the report, folded and export tests; `eml_prof`'s `trust` test; the `#[ignore]` measurements.
- Frozen-crate edits (the executable plan carries these rows, refined to lines; the commit message of each unit repeats its row):

| # | Unit | Crate, files | Edit | Reason |
|---|---|---|---|---|
| F-1 | NP-4 | `eml_sched`: `Cargo.toml`, `src/config.rs` | the dependency on `eml_prof`; `RunConfig.prof`, its default, `with_prof` (beside `origins`, which `ir-origins` added to the same struct) | D-NP-8, D-NP-19 |
| F-2 | NP-4 | `eml_sched`: `src/sequence.rs` | `own_worker` wraps the worker's body in `registered`; `start_threads` starts `eml-prof`; the run stops it where it stops the monitor | D-NP-7, D-NP-8 |
| F-3 | NP-4 | `eml_sched`: `src/run.rs` | `Phase::Io` deleted, or its doc reworded (GA-4) | no writer |
| F-4 | NP-A | `eml_io`, `eml_runtime`: the files of the ledger rows whose verdict is "retried here" | a retry on `EINTR` where the audit finds visible behaviour | D-NP-16; the rows are known only after the audit and are added to this table by the unit |
| F-5 | NP-A | `eml_heap`: `src/host.rs` | none planned; a ledger row that needs one is a plan amendment under `eml_heap`'s gate | K-6 |
| F-6 | NP-R | `eml_native`: `src/jit.rs` | `NativeMachine::ready`; `execute`'s load-only branch | D-NP-18 |
| | all | `eml_steps`; `eml_sched/src/monitor.rs`; `eml_runtime`'s entries; `eml_native`'s lowering | none | G-2, G-12, G-14 |

## 7. docs written (each in the commit that implements the rule)

docs/spec/profile.md (new: the table and registration, the handler, the walk, the ticker, the file and its accounting, the limits, 「信頼の一覧」 PR-1..PR-4); docs/spec/scheduler.md (「フック」 per GA-4; a section for the ticker thread; one sentence in 「lockの順位」; 「信頼の一覧」 unchanged); docs/spec/native.md (the frame-pointer sentence names the flag); docs/implementation/profiling.md (new: the user's guide and the limits); architecture.md (`eml_prof`, 「CLI と lib API」); testing.md (the sampler's tests, the sanitizer and Miri lines, the commands); benchmarks.md; docs/README.md's map; CLAUDE.md (the crate list, the `run` line of Commands, a topic row).

## 8. Acceptance checks

- CLAUDE.md's gates on Linux and macOS; the Windows build passes with `--prof` refused.
- C-1..C-10.
- The conformance criteria G-1..G-24 of the stage (carried into the executable plan).
- Roadmap: the `native-prof` entry is deleted (its wording and the later items, `prof-repl` included, were already set to sampler.md section 10 by `Start ir-origins`; the Close checks they still match). `docs/plans/2026-11-22-profiler/` and this file are deleted.

## 9. Risks with defaults

| # | Item | Default |
|---|---|---|
| K-1 | Broken plus untrusted samples on x86_64 Linux exceed 2 % (at NP-0 or NP-8) | Stop; the measurement goes to the user with the exit anchor (a new `Native` field and a store before direct C calls) as the proposal. No change to `eml_heap` or fast code without the user |
| K-2 | The dev shell's std has no frame pointers on x86_64 Linux | Found at NP-S; the same stop |
| K-3 | The flag of D-NP-10 costs more than 2 % instructions on a `bench/run.sh` row | Record it and ask the user before NP-2 |
| K-4 | Overhead at 1 kHz exceeds C-3 on a machine | The measurement goes to the user with a lower default rate as the proposal |
| K-5 | The executable plan changes the table, the lookup, the bounds, the reader or the signal state | That part is reviewed for soundness again before its unit |
| K-6 | The audit finds a site in `eml_heap` that needs a change | A plan row and `eml_heap`'s gate; the user is told |
| K-7 | An OS report of PR-2 is wrong on a tested case | NP-3's registration tests assert `lo < sp`, and on Linux that `[lo, hi)` lies in readable lines of `/proc/self/maps` above the guard; on failure the unit stops for a ruling. The macOS main thread's region with a hole at NP-0: the stage stops before NP-3, and the ruling chooses between not registering that thread and a region query at registration |
| K-8 | The Firefox Profiler UI does not upgrade the pinned version | The export writes the Gecko format |
| K-9 | A run has more than 256 registered threads | The excess run unregistered; the report prints the count |
| K-10 | The kernel's signal frame exceeds the stack budget on some CPU | `Sampler::start` reads `AT_MINSIGSTKSZ` on Linux and refuses above 64 KiB |
| K-11 | The load under `--prof` costs more than C-10 | Record the table with the split valgrind gives (table building in `eml_native`'s `lower/origin.rs` and `origins.rs`; `encode`; the write). The user decides between accepting it (it is paid only under `--prof`) and a unit of this stage that makes the largest part cheaper; a change inside `eml_native`'s origin code is then a plan amendment with a frozen-crate row, checked by `ir-origins`' own tests |

## 10. Refresh at `Start native-prof`

Re-read against the base: `own_worker`, `start_threads`, `spawn_masked` and where the monitor is stopped; `Signs::phase` and its writers; `on_a_started_thread`; `NativeMachine::{load, prepare, run, thunk}` and every `symbols.push` (A-2); the seed rows of D-NP-16; `eml_cli`'s run flow and flags; `eml_native::Origins` as delivered; `nix/crate-graph.sh`'s tables; the CI sanitizer lines. Decide with the user whether `Signs::stack` and `WorkerCore::set_stack`, which have no reader outside tests, stay.
