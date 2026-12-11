# Stage native-process: one process layer and one thread structure for `eml run`, the REPL and built apps

- Stage name: `native-process` (proposed; approved with this plan). Unit prefix `NP`.
- Created: 2026-12-11.
- Base: main @ ca47ddd5. Every `file:line` in this plan describes that state. Tags: [V] verified read-only at ca47ddd5 (how stated), [I] inferred.
- Status: executable now. No spike gates any unit.
- Stage branch: `plan/native-process`. One unit is one commit, and every unit is reviewed (section 4).
- Planned together with `native-aot` (user ruling R5). The two plan files and the shared appendix directory `docs/plans/2026-12-11-native-aot/` go in with this stage's first commit (NP-S). This stage closes first, and `native-aot` names it as its prerequisite. `Close native-process` deletes only this file; the appendix and the `native-aot` plan stay.
- Appendix (shared; the designs are authoritative for decisions, this file for units, order, gates, test changes and acceptance):
  - `runtime.md`: design S2. This stage carries its units U1-U6, decisions D-S2-7 (minus `run_app` and `start`), D-S2-10, D-S2-11 (the parser), D-S2-13 (first bullet), D-S2-14 and D-S2-15, and conformance criteria G-S2-3, G-S2-4, G-S2-8, G-S2-9 and G-S2-11 (the `eml` half).
  - `build.md`: design S3. This stage carries its unit S3-U1, decision D-S3-6 and criterion G-S3-4 (the tool half).
  - Where this file and a design's unit list or wording disagree, this file wins; section 9 lists the seams it settles.

Mapping from design units to plan units:

| design unit | plan unit |
|---|---|
| runtime.md U1 | NP-1 |
| runtime.md U2 | NP-2 |
| runtime.md U3 | NP-3 (part 1) and NP-4 (part 2) |
| runtime.md U4 | NP-5 |
| runtime.md U5 | NP-6 |
| runtime.md U6 | NP-7 |
| build.md S3-U1 | NP-8 |

runtime.md U7-U9 and every other design unit belong to `docs/plans/2026-12-11-native-aot.md`.

The WinUI first-thread record (runtime.md U5, D-S2-13 first bullet) belongs here. runtime.md groups it with U1-U6, which depend on no spike, on no unit of object.md or build.md, and on none of U7-U9. Its first caller, `eml_cli`'s `fn main`, exists now. Its second caller, `process::start`, comes in `native-aot`.

## 0. Goal, scope, rulings

### 0.1 Goal

`eml run`, `eml repl` and, from `native-aot` on, a built app share one process layer and one thread structure:
- The process-level pieces live in `eml_io` (OS state) and `eml_runtime::process` (limits, workers, handlers, configuration, exit code):
  - `Doorbell`;
  - the interrupt handlers;
  - the physical-memory query;
  - the driver factory;
  - the limits;
  - the worker count from `EML_WORKERS`;
  - the GUI `Park`;
  - the exit code of a run's result.
- `eml run` runs its main worker on the process's first thread on every OS. This is the place a built app will run it.
- The `eml` tool's exit codes follow one rule: 1 means the program has error diagnostics or its run ended in a runtime error, and 2 means any other failure of the tool.

This prepares `native-aot`, whose app start (`process::start`) is one call into this layer. It also makes run and built behaviour the same by construction.

### 0.2 Scope

In this stage:
- `Doorbell` moves to `eml_io`. So do the `interrupt` module (the SIGINT/SIGTERM handlers and the Windows console handler) and `physical_memory`.
- `eml_io::Clock` becomes the opaque driver factory, with a sealed `Timebase` (`RunClock::Made(Arc<dyn Timebase>)`). `RunConfig::new(clock)` replaces `RunConfig::default()`.
- New module `eml_runtime::process`: `Process`, `parse_workers`, `workers_from_env`, `default_limits` and `exit_code`, plus the edge `eml_runtime -> eml_io`.
- `eml_gui::claim_first_thread` and the WinUI check against the record it makes.
- `eml run` (including `--prof`) runs on the first thread. The thread `eml-run` remains only on the REPL's path.
- The tool's exit-code rule.
- Every consequence of these in code, tests, `bench/` and docs.

Not in this stage:
- `process::run_app`, `process::start`, `eml_io::process::adopt`;
- the `eml_rtlib` crate;
- anything of `object.md`;
- `eml build`.

These are `native-aot`'s.

### 0.3 Rulings and amendments that apply

The user's rulings of 2026-12-11:
- **R1:** `eml run`, including `eml run --prof`, runs its main worker on the process's first thread on every OS and for every `--gui` value, as a built app will. The REPL keeps `on_the_run_thread` and its thread named `eml-run`. `eml` keeps its link arguments: `-Wl,-stack_size,0x4000000` on macOS and `/STACK:8388608` on Windows [V: `crates/eml_cli/build.rs:17,20`].
- **R5:** the work is split into this stage and `native-aot`. This stage closes first.

The amendments it implements are approved with this plan. Their full text is in the appendix:
- runtime.md A-S2-4: `eml run` on the first thread (ruling R1).
- runtime.md A-S2-5: `Clock` is the opaque driver factory in `eml_io`, and `RunConfig` loses `Default`.
- runtime.md A-S2-6: `Doorbell` moves to `eml_io`; `default_limits` and the worker parsing move to `eml_runtime::process`; new edge `eml_runtime -> eml_io`.
- runtime.md A-S2-7: the WinUI first-thread test reads the record the process entry makes.
- build.md A1: the tool's exit codes. Link failures, `eml prof` I/O failures and the REPL's failures to start its thread or read its input exit 2. A profile-write failure turns only a 0 into 2.

Execution decisions (user, 2026-12-11, at the start of execution):
- The plan is approved as written.
- Every push this plan names (CP-1's push of `plan/native-process` and the `ci.yml` dispatch) is approved in advance.
- After NP-C, `plan/native-process` is merged into `main` with `--no-ff`, `main` is pushed, and the branch is deleted locally and on origin. Its merge commit is `native-aot`'s M.
- `native-aot`'s spike run NA-0 starts only after this stage has closed (not in parallel, despite section 3).

Amendments made during execution (orchestrator, on review findings):
- NP-6: `eml_cli` gains an optional dependency on `eml_gui`, enabled by its feature `gui-native`, so that `fn main` calls `eml_gui::claim_first_thread()` by that name (architecture.md 「crate の依存関係」 forbids re-exporting functions from `eml_runtime`). The `nix/crate-graph.sh` EDGES and FEATURES rows of `eml_cli` change in NP-6. NP-6 also deletes the roadmap's deferred item 「WinUIのbackendのメインスレッドの確かめ」, which it resolves, and corrects status.md's sentence on where WinUI opens.
- Close step 7 also updates CLAUDE.md's `eml_runtime` crate row (it now holds the process layer).

runtime.md A-S2-3, A-S2-8 and A-S2-9 belong to `native-aot`:
- A-S2-9 is the macOS stack argument of the app's link row.
- `eml`'s own argument already exists, and it follows from R1.

---

Gate names used in every unit:

- **G0** (every unit; each command exits 0):
  - `cargo test --workspace -q`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo fmt --check`
  - `bash nix/crate-graph.sh --check`
- **GP** (the profiling build; the only gate that compiles `cfg(eml_prof)` code, such as `crates/eml_cli/src/prof/record.rs`):
  - `cargo test --config .cargo/prof.toml --target-dir target/prof -p eml_prof -p eml_sched -p eml_runtime -p eml_native -p eml_cli -p eml_test_support -q`
  - `cargo clippy --config .cargo/prof.toml --target-dir target/prof --all-targets -- -D warnings`
- **GX** (other targets, gui-native and feature combinations):
  - the four `nix develop .#cross -c cargo clippy …` lines of testing.md 「よく使うコマンド」 (Windows; Windows + gui-native; macOS + gui-native; Windows profiling build) [V: testing.md:940-943];
  - `nix develop .#base -c cargo clippy --all-targets --features eml_cli/gui-native -- -D warnings` (Linux + Qt);
  - the lines of the CI step "cargo clippy of the non-default features" [V: ci.yml:79-91].
- **GT** (the 1 s rule): `cargo nextest run --profile timing -j 1`.
- **GM** (Miri and the sanitizers): the lines of testing.md 「よく使うコマンド」 that section 4.2 names.
- **GN** (the native-code gate): `bench/run-gate.sh ca47ddd5` exits 0. benchmarks.md 「命令の数の測り方」 makes it the gate of a stage that changes the run path [V: benchmarks.md:184]. NP-4 routes every run's drivers through `dyn Timebase`, and NP-7 moves `eml run`'s main worker to the first thread.
- Every test filter in a criterion carries `--no-tests fail`, so that a filter matching nothing fails.

No unit is exempt from G0.

## 1. Unit list

### 1.1 Overview

| ID | carries | purpose | depends on | implementer | reviewer |
|---|---|---|---|---|---|
| NP-S | — | `Start native-process`: both plan files, the shared appendix and both roadmap items | user approval | executor | — |
| NP-1 | runtime.md U1 | `Doorbell` moves to `eml_io` | NP-S | Sonnet | Opus + Fable |
| NP-2 | runtime.md U2 | `interrupt` (signal and console handlers) and `physical_memory` move to `eml_io` | NP-1 | Sonnet | Opus + Fable |
| NP-3 | runtime.md U3, part 1 | `eml_io::Clock` (constructors), `RunConfig::new`; every call site | NP-S | Sonnet | Opus |
| NP-4 | runtime.md U3, part 2 | `Timebase`, `Made`, `RunClock::Made`: the sealed driver factory (R-3) | NP-3 | Opus | Opus + Fable |
| NP-5 | runtime.md U4 | `eml_runtime::process`; edge `eml_runtime -> eml_io`; `eml_cli` uses it | NP-2, NP-4 | Opus | Opus + Fable |
| NP-6 | runtime.md U5 | `eml_gui::claim_first_thread`; the WinUI check | NP-S | Sonnet | Opus + Fable |
| NP-7 | runtime.md U6 | R1: `eml run` (with `--prof`) on the first thread, and every consequence | NP-5, NP-6 | Opus | Opus + Fable |
| NP-8 | build.md S3-U1 | the tool's exit-code rule (build.md A1) | NP-5, NP-7 | Sonnet | Opus |
| — | CP-1 | checkpoint: the full local gate, GM, GN and CI | NP-8 | | Fable (branch) |
| NP-C | Close | `Close native-process` | CP-1 | Opus | Opus |

Review tiers: Fable reviews every unit that moves or changes signal handlers (NP-1, NP-2, NP-5), first-thread preconditions (NP-6, NP-7) or driver sealing (NP-4). A verbatim move lowers the implementer's tier, not the reviewer's. A Fable finding that changes a decision of the appendix is stop 5.

### 1.2 Unit details

Each block lists: the decisions it carries, the docs it writes in the same commit, its completion criteria beyond G0, and pitfalls. Every criterion is a command, run after the unit's commit unless it says otherwise.

**NP-S: `Start native-process`.**
- Adds:
  - `docs/plans/2026-12-11-native-process.md` (this file);
  - `docs/plans/2026-12-11-native-aot.md`;
  - `docs/plans/2026-12-11-native-aot/{object.md,runtime.md,build.md}`;
  - `docs/plans/2026-12-11-native-aot/spike/k-a/{Cargo.toml,main.c,src/main.rs}`;
  - `docs/plans/2026-12-11-native-aot/spike/k-b/{entries.patch,profile.patch,ref-fatal.c,ref-tls.c,eml_rtlib/Cargo.toml,eml_rtlib/src/lib.rs}`.
- Edits `docs/future/roadmap.md` 「段の列」. The Japanese text is drafted from the English below and written under CLAUDE.md's rule for Japanese text, with no space between Japanese and Latin text.
  1. New item, placed before `native-aot`. Its English content:
     > `native-process`: Give `eml run`, `eml repl` and, later, a built app one process layer and one thread structure.
     >
     > Decided:
     > - `Doorbell`, the interrupt handling (the handlers of SIGINT and SIGTERM and of the Windows console events, and the exit codes 130 and 143) and the query of physical memory move to `eml_io`.
     > - `eml_io::Clock` becomes the driver factory. It is opaque, and it starts a sealed time base that makes the run's drivers and reports whether they are real or virtual. `RunConfig` is built only by `RunConfig::new(clock)`. No code of `eml_sched` or `eml_runtime` names `TestDriver` or `RealDriver`.
     > - The new module `eml_runtime::process` holds what a process needs around a run: the limits from physical memory, the worker count from `EML_WORKERS`, the installation of the handlers, the run's configuration, the GUI's `Park` and the exit code of a run's result. `eml run` and `eml repl` use it.
     > - `eml run`, with and without `--prof`, runs its main worker on the process's first thread on every OS and for every `--gui` value. The REPL keeps its run thread.
     > - The WinUI backend decides whether it is on the first thread from a record that the process's entry makes, not from the thread's name.
     > - The `eml` tool exits with 1 only when the program has error diagnostics or its run ends with a runtime error, and with 2 for every other failure of the tool (130 and 143 for the signals). A failure of the tool never replaces the program's non-zero exit code.
     >
     > Prerequisite: none. (The item names no file under `docs/plans/`: `docs/` never cites it. The design is this plan's appendix.)
  2. The `native-aot` item [V: roadmap.md:36]:
     - Delete its sentence 「割り込みの扱いと物理メモリの問い合わせは`eml_cli`から`eml_io`へ移す。」.
     - Change its 「前提: なし」 to 「前提: `native-process`」.
     - Nothing else changes; the rest of the item is `native-aot`'s.
- Criteria:
  - `git show --stat --format= HEAD` lists exactly the 14 files above and `docs/future/roadmap.md`;
  - `git show HEAD -- docs/future/roadmap.md | grep -c '^+- `native-process`'` prints 1;
  - `git apply --check docs/plans/2026-12-11-native-aot/spike/k-b/entries.patch` exits 0 on ca47ddd5, and so does `git apply --check docs/plans/2026-12-11-native-aot/spike/k-b/profile.patch`;
  - G0 passes.
- The user approves the plan before this commit.

**NP-1 = runtime.md U1: `Doorbell` moves to `eml_io`.**
- Carries: D-S2-15 bullet 1. `eml_sched` names `eml_io::Doorbell` and keeps no re-export.
- Docs:
  - architecture.md 「`eml_sched`の内部」 and 「`eml_io` の内部」;
  - scheduler.md 「シグナルと監視のスレッド」.
- Criteria:
  - GX;
  - `test ! -e crates/eml_sched/src/doorbell.rs`;
  - `grep -rn "mod doorbell" crates/eml_sched/src` prints nothing [V: today `crates/eml_sched/src/lib.rs:8`];
  - `grep -rn "eml_sched::doorbell\|crate::doorbell" crates --include=*.rs` prints nothing [V: 10 hits today, in `eml_sched` src and tests, `eml_native/tests/{signal,api}.rs`, `eml_runtime/src/rows/task/async_/tasks.rs` and `eml_cli/src/lib.rs:34`];
  - `grep -n "Doorbell" crates/eml_cli/src/lib.rs` shows `pub use eml_io::Doorbell;`;
  - `git diff -M --color-moved=zebra HEAD~1 HEAD -- crates/eml_sched/src/doorbell.rs crates/eml_io/src/doorbell.rs` shows no changed line besides paths and `use` lines (the reviewer reads it; Fable reviews the ring path from a signal handler).
- Pitfalls: the tsan note of testing.md (:286) names `Doorbell::ring`; keep it true.

**NP-2 = runtime.md U2: `interrupt` and `physical_memory` move to `eml_io`.**
- Carries: D-S2-15 bullets 2-5. The move is verbatim:
  - `pub mod interrupt { enum Mode { Run, Repl }, INTERRUPT_EXIT_CODE, TERMINATE_EXIT_CODE, doorbell(), install(..) }`;
  - `pub fn eml_io::physical_memory() -> Option<usize>`;
  - `eml_io`'s `windows-sys` features gain `Win32_System_Console` and `Win32_System_SystemInformation`.
- Docs:
  - scheduler.md 「上限と割り込み」;
  - architecture.md 「公開の面と`unsafe`」 (the allowance sentence for `physical_memory`, whose comment is `crates/eml_cli/src/lib.rs:329` today [V]), 「`eml_io` の内部」 and 「CLI と lib API」.
- Criteria:
  - GX;
  - `command ls crates/eml_cli/src/interrupt` fails;
  - `grep -rln "sigaction\|SetConsoleCtrlHandler\|_SC_PHYS_PAGES\|GlobalMemoryStatusEx" crates --include=*.rs` lists only files under `crates/eml_io/` and `crates/eml_prof/` [V: today it also lists `crates/eml_cli/src/interrupt/{unix,windows}.rs` and `crates/eml_cli/src/lib.rs`];
  - the moved handler code is verbatim (`--color-moved`; Fable).
- Pitfalls:
  - If `libc` or `windows-sys` leave `eml_cli`, the FEATURES row `[eml_cli] run` of `nix/crate-graph.sh` (:38 [V]) changes in this commit. A remaining use, for example in `repl_limits`, keeps them.

**NP-3 = runtime.md U3, part 1 (a cut of the design unit).**
- Carries:
  - the final public surface of `eml_io::Clock`: private `virtual_time: bool`, `Clock::real()`, `Clock::virtual_time()`, `is_virtual()`;
  - `RunConfig::new(clock)`;
  - `impl Default for RunConfig` and `eml_sched::driver::Clock` are deleted;
  - every site is edited.
- In this unit `RunClock` keeps `Real`, `Virtual` and `Injected` and is built by `RunClock::start(clock)` from `is_virtual()`.
- Cut reason: part 1 is a large mechanical edit, and part 2 is small and soundness-relevant. Both are green alone, and part 2 touches no call site.
- Sites [V: grep at ca47ddd5]:
  - `RunConfig::default()`: 322 lines in 69 files;
  - `Clock::Real` or `Clock::Virtual` not preceded by `Run`: 112 lines in 33 files (`grep -rnE "(^|[^n])Clock::(Real|Virtual)\b" crates --include=*.rs`).
- Docs: io.md 「時計とdriver」 (the constructors); scheduler.md 「runの手順」 (`RunConfig::new`).
- Criteria:
  - GP and GX (the mass edit reaches `cfg(eml_prof)`, Windows and gui-native code);
  - `grep -rnE "RunConfig::default|(^|[^n])Clock::(Real|Virtual)\b|enum Clock\b" crates --include=*.rs` prints nothing;
  - `git diff HEAD~1 HEAD --name-only | grep -c '\.snap$'` prints 0;
  - `git diff HEAD~1 HEAD | grep -cE '^[-+].*@"'` prints 0;
  - `grep -n "Clock" crates/eml_cli/src/lib.rs` shows `pub use eml_io::Clock` (crate-graph's REEXPORTS table excludes `eml_cli` [V: crate-graph.sh:127], so no table row changes).
- Pitfalls: the non-test `match`es at `crates/eml_runtime/src/run.rs:155` and `crates/eml_runtime/src/session.rs:178` become `clock.is_virtual()`.

**NP-4 = runtime.md U3, part 2.**
- Carries: D-S2-14 in full and G-S2-3:
  - `Timebase: sealed::Sealed` with `is_virtual()`, `now()` and `driver(seed)`;
  - `Made`;
  - `Clock { virtual_time, start: fn() -> Arc<dyn Timebase> }`;
  - `RunClock::Made(Arc<dyn Timebase>)` and `Injected`;
  - `kind()` is derived from `base.is_virtual()` and stored nowhere else.
- Docs:
  - io.md 「時計とdriver」 (the factory, and why it cannot be forged);
  - scheduler.md (`RunConfig` and `Clock`);
  - lir.md R-3.
- Criteria:
  - GP and GX.
  - `grep -rn "TestDriver\|RealDriver" crates/eml_sched/src crates/eml_runtime/src` prints nothing [V: today 3 hits, all in `crates/eml_sched/src/driver.rs`].
  - G-S2-3's three code checks:
    1. `grep -rn "impl.* Timebase for\|impl sealed::Sealed for" crates --include=*.rs` hits only `crates/eml_io/src/clock.rs`; `grep -n "pub mod sealed" crates/eml_io/src/clock.rs` prints nothing; `grep -n "pub " crates/eml_io/src/clock.rs` shows no field of `Clock`.
    2. `grep -rn "Box<dyn IoDriver>" crates/eml_io/src crates/eml_sched/src crates/eml_runtime/src`: outside test code, every hit is one of `Made`'s field, a `Timebase::driver` body, a crate-private carrier, or the parameter or field of an R-3 `unsafe fn` (`sequence::Start::driver`, `run::run`'s `driver`) [V: today's hits are `hosting.rs:21,33`, `driver.rs:44`, `core.rs:79`, `sequence.rs:40,400`, `run.rs:136`]. The reviewer reads the list.
    3. `grep -rn "virtual_time: bool\|is_virtual: bool" crates/eml_sched/src crates/eml_runtime/src` prints nothing; `cargo nextest run -p eml_io --no-tests fail -E 'test(=clock::tests::a_clock_and_its_base_agree_on_the_kind)'` passes.
  - `grep -rn "virtual_time()" crates/eml_sched/src crates/eml_runtime/src crates/eml_cli/src crates/eml_native/src`: every hit is in test code. The commit message lists them.
  - Fable confirms `Clock`'s fields are private and `Timebase` is sealed.
  - Execution clarification (review of NP-4): a session run's kind is read from its carried base (`carried.clock.kind()` in `crates/eml_runtime/src/session.rs`), not from the per-run `config.clock`; `run::run` keeps `config.clock.is_virtual()`, because `sequence::run` starts its base from the same clock. This carries out D-S2-14's one source of a run's kind. G-S2-3 check 1's grep also matches `eml_heap/src/mode.rs`'s own sealed `Mode` trait, which is unrelated.
- Pitfalls:
  - `crates/eml_sched/tests/root.rs:632` and `crates/eml_runtime/src/session.rs:527` build `RunClock::Virtual(arc)` by hand. They keep the `RunClock::Made(base)` they started and compare it with `Arc::ptr_eq` on `base`; their set times go (expected-value change b7).
  - The `surface.rs` rows `("eml_sched/src/driver.rs: RunClock::driver", MakesDriver)` and `("…: RunClock::now", ReadsClock)` [V: surface.rs:63-64] are rewritten for the new items (expected-value, b4).

**NP-5 = runtime.md U4: `eml_runtime::process`.**
- Carries:
  - D-S2-7 without `run_app` and `start`: `MAX_WORKERS`, `parse_workers`, `workers_from_env`, `default_limits`, `Process { install, control, config, gui_park }` and `exit_code`;
  - D-S2-11's parser;
  - the edge `eml_runtime -> eml_io`;
  - G-S2-4.
- `eml run` and `eml repl` use `Process::install(.., Mode::Run | Mode::Repl)`, `process.config()`, `process.gui_park(..)` and `exit_code`. `repl_limits` stays in `eml_cli` and reads `eml_io::physical_memory()`.
- Docs:
  - architecture.md 「crate の依存関係」 and 「CLI と lib API」;
  - scheduler.md 「上限と割り込み」;
  - the crate-graph EDGES row `eml_runtime` gains `eml_io`.
- Criteria:
  - GP and GX.
  - `grep -rn "fn default_limits\|fn workers_from_env\|fn gui_park\|fn parse_workers" crates/eml_cli/src` prints nothing [V: today `main.rs:422,435,461` and `lib.rs:282`].
  - `grep -rn "INTERRUPT_EXIT_CODE\|TERMINATE_EXIT_CODE" crates --include=*.rs` hits only `crates/eml_io/src/interrupt/` and `crates/eml_runtime/src/process.rs` [V: today `eml_cli/src/interrupt/mod.rs` and `main.rs:319,321`].
  - `cargo nextest run -p eml_runtime --no-tests fail -E 'test(/^process::/)'` passes. It covers the `parse_workers` messages and `exit_code`: 0, `n & 255`, 1, 130, 143.
- Kept lib API (seam S-1): `eml_cli` re-exports `pub use eml_runtime::process::default_limits;`. Its test callers in `crates/eml_cli/tests/{api,repl,ui,tls}.rs` [V: grep] are unchanged. `gui_park` in `eml_cli/src/lib.rs:30` is already the re-export `eml_runtime::gui::park as gui_park` [V]; the deleted `fn gui_park` is the one in `main.rs`.
- Pitfalls:
  - `eml_io/tls` must not become enabled through `eml_runtime` (the feature check of ci.yml:96-102 [V]).
  - `Process::gui_park` is under `cfg(feature = "gui")`.

**NP-6 = runtime.md U5: the first-thread record.**
- Carries:
  - D-S2-13 first bullet, G-S2-9 and A-S2-7;
  - `eml_gui::claim_first_thread()`: on Windows a `OnceLock<u32>` of `GetCurrentThreadId()`, elsewhere a no-op;
  - `winui::create` compares the record with the current thread;
  - `eml_cli`'s `fn main` claims, under `cfg(feature = "gui-native")`, as its first statement.
- Docs:
  - architecture.md 「`eml_gui`の内部」 (the WinUI sentence);
  - future/native.md:121 (the sentence 「WindowsではGUIのbackendはRustのruntimeが`main`と名づけたスレッドでだけ開く」).
- Criteria:
  - GX (Windows + gui-native);
  - `grep -rn 'Some("main")' crates/eml_gui/src` prints nothing [V: today `winui/mod.rs:57,732`];
  - `grep -rn "claim_first_thread" crates --include=*.rs` shows the definition, its Windows test and `crates/eml_cli/src/main.rs`.
- Pitfalls: b1 (5b).

**NP-7 = runtime.md U6: ruling R1 in full.**
- Carries: D-S2-10, A-S2-4, the `eml` half of G-S2-11, and R1. `eml run`, including `eml run --prof`, runs its main worker on the process's first thread. The REPL keeps `on_the_run_thread` and the thread named `eml-run`. This unit owns every consequence in the tree:
- Code:
  - `crates/eml_cli/src/main.rs`: `on_a_started_thread` is deleted (:276, :487 [V]), and the run arm calls the JIT host's `execute` on the calling thread.
  - `crates/eml_cli/src/prof/mod.rs:75` (`_on_a_started_thread`) and `crates/eml_cli/src/prof/record.rs:24,39-40` (`on_a_started_thread`, the call of `on_the_run_thread`) [V] lose the parameter and the started-thread branch.
  - `bench/prof.sh` [V: :101-168, :184-185] stops looking for a thread named `eml-run`: `on_run_thread`, `seen` and the stop when `/proc` could not be read are removed. The `deep_main` row is labelled 「最初のスレッド」 and runs with `stub` instead of `native`.
  - ci.yml: the gui-native job's step "cargo nextest run of the first-thread profiles" and its comment [V: ci.yml:298-303] are deleted. After b2 the `prof` job runs `prof::first_thread` on all three unix runners in every build.
- Docs:
  - native.md: the stack line (:371) and 「メインのworker」 (:519);
  - stdlib.md: :25 (the depth limit) and :1001 (the `par`-in-pinned-tasks figure with the new sizes, A-S2-4);
  - scheduler.md :429-430 (`eml run`'s thread and the masks on the first thread);
  - architecture.md :406 (`thread_scope` users: the REPL's `eml-run`) and :594 (`eml run`);
  - profiling.md :11-12 (the main worker is on the first thread in every build);
  - testing.md :397 (`prof::first_thread`) and :869 (the gui-native job);
  - benchmarks.md :584-602 (the description of `bench/prof.sh` and the `deep_main` row's label) and the sentence at :617 that explains why the `eml-prof` table differs;
  - future/native.md decision 9 (:28).

  [V: every line found by `grep -rn "eml-run\|最初のスレッド" docs` at ca47ddd5.] The numbers of the `deep_main` rows are re-measured at Close (6.2 step 2).
- The `deep_main` rule (decided here so that the unit does not stop):
  - `bench/prof/deep_main.em` recurses `depth 100000` inside `run_on_main`, `rounds 3000` times [V]. At about 32 bytes a frame that is about 3.2 MB [I], against about 4 MiB usable on a Linux first thread, less what is already on it.
  - If the row ends with `ResourceLimit` on a unix target with the profiling `eml`, halve `depth` and double `rounds`: first 50000 and 6000, then 25000 and 12000. This keeps depth × rounds = 3 × 10^8, so the row's run time is unchanged. Take the first pair that runs.
  - The change of the two numbers is a listed bench change. If 25000 also fails, the cause is not depth: stop 8.
- The sweep for programs run through the `eml` binary that recurse deeply on the main worker or use `par` in a pinned task:
  - Found by:
    - `grep -rlE "run_on_main|start_on_main|spawn_on_main|Gui\.run" tests/ui bench crates/eml_cli/tests --include=*.em`
    - `grep -nE "run_on_main|start_on_main|spawn_on_main" crates/eml_cli/tests/*.rs`
  - The result [V at ca47ddd5], with what happens to each:
    - `bench/prof/deep_main.em`: the bench change above.
    - `crates/eml_cli/tests/cli.rs:2107` (`DEEP_PINNED`, 500000 frames): a1.
    - `crates/eml_cli/tests/cli.rs:1170` (a shallow `start_on_main` report): unchanged.
    - `crates/eml_cli/tests/prof.rs:451` (`DEEP`, 100000 frames, `mod first_thread`): b2.
    - `tests/ui/run/async/{exec_child_signals_unblocked,run_on_main_exit,run_on_main_nested_start,run_on_main_returns}.em`, `tests/ui/run-fail/async/run_on_main_panics.em` and `tests/ui/run{,-fail}/gui/*.em` (6): the UI harness runs these in-process on a thread of its own (`eml_test_support::on_run_thread` [V: ui.rs:249]), so R1 does not reach them.
  - Criterion for the five `async` files:
    1. Build the parent commit's `eml` in a scratch worktree: `git worktree add "$SCRATCH/np7" HEAD~1 && cargo build -p eml_cli --manifest-path "$SCRATCH/np7/Cargo.toml"`.
    2. Run `timeout 60 <eml> run <file>` with that binary and with this commit's `target/debug/eml`.
    3. Stdout, stderr and exit code are identical for each file.
    4. Remove the worktree.
  - The `gui/` files need the scripted stub of the UI harness and are covered by G0.
- `bench/prof.sh` criterion: on x86_64 Linux, after `cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof`, `bash bench/prof.sh` exits 0 and prints the `deep_main` row labelled 「最初のスレッド」, applying the rule above if needed.
- Criteria also:
  - GP and GX;
  - `grep -rn "on_a_started_thread" crates` prints nothing;
  - `grep -rn '"eml-run"' crates --include=*.rs` hits only `crates/eml_cli/src/lib.rs` (`on_the_run_thread`) [V: today `lib.rs:314`; `"eml-run-caller"` in `eml_test_support` does not match];
  - `grep -n "on_the_run_thread" crates/eml_cli/src/main.rs crates/eml_cli/src/prof/record.rs` shows only the `import` and the REPL arm of `main.rs` [V: today also `main.rs:281` and `record.rs:13,40`];
  - `grep -n "eml-run" bench/prof.sh` prints nothing;
  - test changes a1 and b2 are applied;
  - `nix shell nixpkgs#shellcheck -c nix run nixpkgs#actionlint -- .github/workflows/ci.yml` prints nothing.
- Pitfalls: GP is the only gate that compiles `prof/record.rs`.

**NP-8 = build.md S3-U1: the tool's exit-code rule.**
- Carries: D-S3-6, build.md A1, and G-S3-4 applied to every subcommand, including the REPL. Tool failures are:
  - link errors;
  - `eml prof` read and write failures;
  - a profile that cannot be created or written;
  - a `--prof` refusal other than "unsupported";
  - the REPL's failures to start its thread or to read input.

  They exit 2. Run results keep `exit_code`'s codes. In `eml run --prof`, a profile-write failure turns only a 0 into 2.
- Docs:
  - native.md 「`--link`」 and 「`--load-only`」;
  - profile.md 「コマンド」 and 「道具の表示」;
  - repl.md 「終わり方」 (a read failure exits 2);
  - architecture.md 「CLI と lib API」.
- Criteria:
  - GP.
  - `grep -n "ExitCode::from(1)" crates/eml_cli/src/main.rs` prints exactly two lines: the `has_errors` arm of `check` and the `compiled.program` `None` arm of `run` [V: today `main.rs:132` and `:258` are these two; `:179`, `:191`, `:271`, `:357`, `:369` and `:376` are tool failures].
  - `grep -n -B3 "ExitCode::from(1)" crates/eml_cli/src/terminal.rs | grep -c "cannot read input"` prints 0 [V: today 2, at terminal.rs:83 and :100]. `Flow::Broken`, the leak and the closed-session error stay 1 as run results.
  - `grep -nE "^\s*1,$|\(1, " crates/eml_cli/src/prof/record.rs` prints nothing [V: today the `Owned`, `Stack` and `Io` refusals at record.rs:83, :87, :94, :95 carry 1].
  - `grep -n "if code == 0 { 1 }" crates/eml_cli/src/main.rs` prints nothing [V: today main.rs:333].
  - `timeout 20 cargo run -q -p eml_cli -- run crates/eml_cli/tests/ffi/missing_library.em; echo $?` ends with `2`, and the stderr is unchanged.
  - `timeout 20 cargo run -q -p eml_cli -- prof report /nonexistent; echo $?` ends with `2`.
  - test change b3 is applied.
- Pitfalls:
  - `an_unwritable_profile_keeps_the_run_s_own_exit_code` stays 3 [V: cli.rs:2681-2692].
  - The `--prof` refusal `Unsupported` is already 2 [V: record.rs:81].

**NP-C = Close.** Section 6.2.

## 2. Order

Linear: NP-S, NP-1, …, NP-8, CP-1, NP-C.

Reasons:
- NP-1 comes before NP-2, because the handler rings the doorbell from the crate it lives in.
- NP-3 comes before NP-4 (the cut).
- NP-5 needs NP-2's `interrupt` and NP-4's `Clock`.
- NP-7 needs NP-5's `Process`, and NP-6's claim, so that a gui-native `eml run` on Windows keeps opening windows on the first thread.
- NP-8 comes after NP-5 and NP-7. After NP-7, `cannot start the run's thread` exists only on the REPL's path, and NP-8 edits tool failures, never `exit_code`.

Parallel in principle (still run linearly): {NP-1, NP-2} ∥ {NP-3, NP-4} ∥ NP-6.

Shared files:

| file | edited by |
|---|---|
| `crates/eml_cli/src/main.rs` | NP-5, NP-6, NP-7, NP-8 |
| `crates/eml_cli/src/lib.rs` re-exports | NP-1 (`Doorbell`), NP-2, NP-3 (`Clock`), NP-5 (`default_limits`) |
| `crates/eml_cli/tests/surface.rs` | NP-4; NP-2 and NP-5 if a moved item names runtime memory |
| `nix/crate-graph.sh` tables | NP-2 (features, if dependencies leave `eml_cli`), NP-5 (edge `eml_runtime -> eml_io`) |
| `.github/workflows/ci.yml` | NP-7 |
| `bench/prof.sh`, `bench/prof/deep_main.em` | NP-7 |

## 3. Spikes

None. No unit depends on a spike. Spike run NA-0 of `native-aot` is independent of this stage and may run while it is executed (`docs/plans/2026-12-11-native-aot.md` section 3).

## 4. Execution flow

### 4.1 Per unit

1. The implementer, at the tier of 1.1, works on the stage branch.
2. G0 and the unit's criteria pass.
3. A fresh reviewer, and Fable where 1.1 marks it, reviews the diff.
4. Commit with an English message: the decisions carried, test changes by kind with their reasons, and the numbers the criteria ask for.

Japanese text in `docs/` and code comments follows CLAUDE.md's rule for Japanese text, with no space between Japanese and Latin text. A soundness gap found in review is fixed in the stage. If the fix changes a decision of the appendix, stop (stop 5).

### 4.2 Checkpoint CP-1 (after NP-8)

- **Local full gate:**
  - G0, GP, GT and GX;
  - `cargo nextest run -p eml_io -p eml_runtime -E 'test(tls_off::) | test(gui_off::)'`;
  - `cargo nextest run --features eml_cli/gui-native` in the default devShell (Qt).
- **GM** (testing.md 「よく使うコマンド」):
  - Miri: the `eml_sched` lines `cells::`, `counters::` and the three integration lines; `eml_io --lib -- driver::tests::`.
  - ASan: `-p eml_io` and `-p eml_sched`.
  - TSan: the `eml_sched` integration line and the `eml_io` driver line.
- **GN:** `bench/run-gate.sh ca47ddd5` exits 0. A row over the bound is analysed as benchmarks.md 「命令の数の測り方」 says (`--displaced` only for layout differences proven there). Otherwise stop 2.
- **CI:**
  - Run `git push origin plan/native-process && gh workflow run ci.yml --ref plan/native-process`, then `gh run watch`.
  - Green means every job of ci.yml: test ×4, prof ×3, gui-native ×3, nix-build, fmt, verus, licenses, miri, asan, tsan, explore and stress.
  - The executor asks the user once before the first push.
- **Fable** reviews `git diff ca47ddd5..HEAD` of the branch. No finding may be open.

A red checkpoint, local or in CI:
- The executor fixes it in a commit `Fix <what> (after NP-n)`. The fix goes through the same implementer, reviewer and, if 1.1 marks the unit, Fable path, and through the gates of the unit it repairs.
- If the fix changes a decision, or an expected value outside section 5, stop.

Verus: no unit edits `eml_heap` or `eml_steps` [I]; `cargo verus verify` is not run. A needed edit is stop 4.

### 4.3 Stop conditions

1. A failing gate with no remedy decided in this plan.
2. GN fails after the analysis of benchmarks.md 「命令の数の測り方」.
3. A pass/fail test change not in 5(a), or an expected-value change outside 5(b).
4. A needed edit to `eml_heap`, `eml_steps`, `std/`, `eml_core_ir`, `eml_lir`, `eml_native`'s lowering or any `native-aot` scope (`run_app`, `start`, `eml_rtlib`, `object.md`).
5. A decision of the appendix turns out wrong, or a Fable finding changes one.
6. A missing prerequisite (section 7).
7. The REPL's or a test harness's thread structure would have to change.
8. `deep_main` fails at depth 25000 (NP-7's rule).

A unit that is only too large is split (the commit limit may grow), and the split is recorded.

## 5. Test changes by kind

### (a) Pass/fail changes

| # | unit | file | test | change | reason |
|---|---|---|---|---|---|
| a1 | NP-7 | `crates/eml_cli/tests/cli.rs:2114` | `runs_a_deep_pinned_task` | passes on every OS → restricted to `#[cfg(target_os = "macos")]`. On Linux and Windows the program now ends with the depth error, which the widened test below pins | R1: the main worker is the first thread (8 MiB on Linux and Windows) for every `eml run`, and the program needs about 16 MiB [V: cli.rs:2098-2099] |

With a1, for the same reason: `keeps_the_first_thread_for_the_native_backend` (cli.rs:2125-2127) widens its `cfg` from `all(feature = "gui-native", not(target_os = "macos"))` to `not(target_os = "macos")` and is renamed `keeps_the_first_thread`. Its expectations are unchanged: exit 1 and `runtime error: the call depth limit is exceeded`. It now runs in every build on Linux and Windows.

### (b) Expected-value changes (scopes)

| # | unit | scope | reason |
|---|---|---|---|
| b1 | NP-6 | `crates/eml_gui/src/winui/mod.rs:732`, test `off_the_main_thread_the_backend_is_not_available`: the thread-name assertion is removed and the `NotAvailable` expectation kept | A-S2-7 |
| b2 | NP-7 | (1) `clamps_the_first_thread_under_an_unlimited_stack` (cli.rs:2143): `cfg(all(target_os = "linux", feature = "gui-native"))` → `cfg(target_os = "linux")`; (2) `mod first_thread` of `crates/eml_cli/tests/prof.rs` (:359): `cfg(any(target_os = "macos", all(target_os = "linux", feature = "gui-native")))` → `cfg(unix)`, and `start` drops `"--gui", "native"` from its arguments (:392-393); (3) the doc comments of these tests and of a1's. Decided rule: if `the_first_thread_is_sampled_below_its_first_lower_end` fails on `ubuntu-24.04-arm` in CP-1's CI run with the depth error, `deep 100000` in `DEEP` and the bound `walked > 50_000` are halved together (50000 and 25_000), once; a second failure is stop 3 | R1 |
| b3 | NP-8 | exit 1 → 2 for tool failures: cli.rs `link_override_replaces_the_library` (the `written` half, :1738), `an_unknown_link_key_is_a_link_error` (:1750), `a_missing_library_is_a_link_error` (:1793), `a_missing_symbol_is_a_link_error` (:1804), `prof_report_fails_on_a_file_that_is_not_a_profile` (:2401), `recording::prof_fails_when_the_file_cannot_be_created` (:2514, profiling build), `recording::an_unwritable_profile_fails_a_run_that_succeeds` (:2671, profiling build); `crates/eml_cli/tests/prof.rs` `refusals::each_refusal_has_its_exit_code_and_message` (added during execution, profiling build: `Refusal` loses its `code` field, since every refusal exits 2, and the test is renamed `each_refusal_has_its_message`); `crates/eml_cli/tests/terminal.rs` `repl_ends_with_one_on_unreadable_input` (:315-317, renamed `repl_ends_with_two_on_unreadable_input`); the doc comments of these tests. No stderr text changes [V: the list is every `Some(1)` of cli.rs and terminal.rs that a tool failure produces; the other `Some(1)` assert diagnostics or runtime errors] | build.md A1, G-S3-4 |
| b4 | NP-4 (NP-2, NP-5 if needed) | `crates/eml_cli/tests/surface.rs` rows for moved or rewritten items: `RunClock::driver` and `RunClock::now` [V: :63-64], and rows for `eml_io` items that name runtime memory | D-S2-14, D-S2-15 |
| b5 | NP-1 (amendment during execution) | `crates/eml_sched/tests/placement.rs` `eml_io_is_named_only_in_driver`: its pinned file list `["driver.rs"]` gains `config.rs`, `monitor.rs` and `sequence.rs`, which name `eml_io` only as `eml_io::Doorbell` (asserted); the test is restated as a per-file list of the `eml_io` items each `eml_sched` file may name, and renamed to say so. NP-3 and NP-4 extend that list with the `eml_io` clock items they introduce (`Clock`, `Timebase`, `Made`), as part of this row. The trust and layer lists of `eml_sched/tests/{trust,layers}.rs` drop `doorbell` | D-S2-15 bullet 1 (no re-export); D-S2-14 |
| b6 | NP-3 (amendment during execution) | `crates/eml_sched/tests/config.rs` `the_default_clock_is_virtual`: its assertion on the deleted `RunConfig::default()` goes; the test is renamed `the_config_keeps_the_clock_it_was_given` and checks that `RunConfig::new` keeps the given clock (real and virtual) | A-S2-5 (`RunConfig` loses `Default`) |
| b7 | NP-4 (amendment during execution) | `crates/eml_sched/tests/root.rs` (`virtual_carried`) and `crates/eml_runtime/src/session.rs`: the hand-built clocks set to 7, 3 and 40 go, since a sealed time base cannot be set to a chosen time (a virtual base only moves forward, through its own drivers). The clock is `Clock::virtual_time().start()`; root.rs advances it from inside the first run (a timer on the virtual clock) and session.rs by waiting on a test driver made from the carried base, and the tests assert that the next run, and the refused run, read the advanced time from the carried base ("the session's time never goes back"). Both keep `Arc::ptr_eq` on the carried base | D-S2-14 (the time base is unforgeable and unsettable) |

### (c) Mechanical follow-ups (every expected value byte-identical)

- **NP-1, NP-2:** the doorbell and interrupt unit tests move crate with identical assertions. `use` paths change in `eml_sched/tests/{par,end,signals}.rs`, `eml_native/tests/{signal,api}.rs` and `eml_runtime/src/rows/task/async_/tasks.rs` [V], and in `eml_cli`'s `Doorbell` re-export.
- **NP-3:** `RunConfig::default()` → `RunConfig::new(Clock::virtual_time())` on 322 lines in 69 files. `Clock::Real`/`Clock::Virtual` → the constructors on 112 lines in 33 files [V]. Imports change, as does `eml_cli`'s `Clock` re-export.
- **NP-5:** `default_limits` is re-exported by `eml_cli` from `eml_runtime::process`; its callers in `api.rs`, `repl.rs`, `ui.rs` and `tls.rs` are unchanged.

### Bench changes

- **NP-7:** `bench/prof.sh` drops its thread-name detection, and its `deep_main` row runs with `stub` and is labelled 「最初のスレッド」. `bench/prof/deep_main.em`'s `depth` and `rounds` change only under NP-7's rule.
- The numbers are re-measured at Close.

### New tests

| test | where | unit | run by |
|---|---|---|---|
| `process::*` (`parse_workers` messages, `exit_code` rows) | `eml_runtime` unit tests | NP-5 | ordinary run, GP |
| `clock::tests::a_clock_and_its_base_agree_on_the_kind` | `eml_io` unit tests | NP-4 | ordinary run |
| the Windows test of `claim_first_thread` | `eml_gui` unit tests | NP-6 | CI gui-native (Windows) |

Every new test is pure and within the 1 s rule.

## 6. Docs and Close

### 6.1 Written per unit

| unit | docs/spec | docs/implementation | docs/future, CLAUDE.md, README |
|---|---|---|---|
| NP-S | — | — | roadmap.md 「段の列」 (both items) |
| NP-1 | scheduler.md 「シグナルと監視のスレッド」 | architecture.md 「`eml_sched`の内部」, 「`eml_io` の内部」 | — |
| NP-2 | scheduler.md 「上限と割り込み」 | architecture.md 「公開の面と`unsafe`」, 「`eml_io` の内部」, 「CLI と lib API」 | — |
| NP-3 | io.md 「時計とdriver」; scheduler.md 「runの手順」 | — | — |
| NP-4 | io.md 「時計とdriver」; scheduler.md; lir.md R-3 | — | — |
| NP-5 | scheduler.md 「上限と割り込み」 | architecture.md 「crate の依存関係」, 「CLI と lib API」 | — |
| NP-6 | — | architecture.md 「`eml_gui`の内部」 | future/native.md:121 |
| NP-7 | native.md :371, 「メインのworker」; stdlib.md :25, :1001; scheduler.md :429-430 | architecture.md :406, :594; profiling.md :11-12; testing.md :397, :869; benchmarks.md :584-602, :617 | future/native.md decision 9 |
| NP-8 | native.md 「`--link`」, 「`--load-only`」; profile.md 「コマンド」, 「道具の表示」; repl.md 「終わり方」 | architecture.md 「CLI と lib API」 | — |

### 6.2 Close (NP-C): roadmap 「進め方」 steps 1-9 in order, one commit `Close native-process`

1. **spec:** no stage name and no 「今は〜、後で〜」 notice is left in what the stage wrote. The reviewer walks the parts of runtime.md section 10 and build.md section 10 that this stage carries (G-S2-3, G-S2-4, G-S2-8, G-S2-9, G-S2-11 for `eml`, G-S3-4 for the tool) and finds each rule's spec sentence.
2. **Measure:**
   - The stage changed `bench/` (`bench/prof.sh`, and `bench/prof/deep_main.em` if NP-7's rule applied), so the measurement applies. No code of `eml_heap`, `eml_lir`, `eml_core_ir` or `std/` changed.
   - First run `bench/scripts.sh`. A row out of its range goes into a separate commit `Resize bench rows`.
   - Then run `bench/run.sh`, `bench/heap.sh` and `bench/scripts.sh` on the tree of the last code commit, and replace the tables of benchmarks.md 「今の数値」.
   - 「所見」 and tables that rest on a rule this stage changed are re-measured: the `bench/prof.sh` tables, whose `deep_main` row now always runs on the first thread. On x86_64 Linux, run `bash bench/prof.sh` with `target/prof/release/eml`. The `nix build .#eml-prof` table and the macOS table are re-measured where a machine exists. A table that cannot be re-measured gets its `deep_main` row's label corrected and its numbers marked as from the earlier rule, with the commit; it is not deleted.
   - If no environment can measure, only the table replacement goes into a following commit `Measure native-process`.
3. **status.md:** check that nothing it says about `eml run`'s threads, exit codes or the `eml_cli`/`eml_io` split is stale. [I: no hit today for `eml-run` or 「最初のスレッド」 in status.md.]
4. **architecture.md:** re-check the crate graph (`eml_runtime -> eml_io`) and the per-crate sections of `eml_io`, `eml_sched`, `eml_runtime`, `eml_gui` and `eml_cli`.
5. **roadmap.md:**
   - Delete the `native-process` item.
   - Deferred items: none planned. Any item the stage defers goes to 「その後の項目」 with 「後に回した理由」 and 「見直す条件」.
   - The `native-aot` item's 「前提: `native-process`」 becomes 「前提: なし」. `grep -n "native-process" docs/future/roadmap.md` then prints nothing.
6. **overview.md** decision-table rows and README 「文書の地図」's contents column: only what changed (for example `eml_io`'s contents).
7. **CLAUDE.md:** the crate list rows of `eml_io` (it now holds the clock, `Doorbell` and the interrupt handling) and `eml_sched` (it loses "clock choice"), and any topic-table pointer that moved. Nothing else.
8. **Delete** `docs/plans/2026-12-11-native-process.md` only. `docs/plans/2026-12-11-native-aot.md` and `docs/plans/2026-12-11-native-aot/` stay; the appendix is deleted at `Close native-aot`. First confirm that every decision this stage carried is in `docs/`.
9. **Commit message:**
   - what moved where;
   - test changes by kind with reasons (a1; b1-b7; the mechanical scope; the bench change);
   - notable measurement differences;
   - resized rows;
   - machine changes;
   - the dates of deferred decisions (the rulings of 2026-12-11).

## 7. Prerequisites and acceptance

### 7.1 Prerequisites

| what | for | how to check | if missing |
|---|---|---|---|
| Nix devShells default (Qt), `.#base`, `.#miri`, `.#cross` | all units; GX, GM | `nix develop .#base -c cargo --version` | stop |
| Qt 6 in the default devShell | CP-1 gui-native suite | `nix develop -c pkg-config --modversion Qt6Widgets` | stop |
| valgrind | GN, Close step 2 | `nix develop -c valgrind --version` | stop |
| `gh` with push and `workflow` scope; the user's approval of the push | CP-1 | `gh auth status` | stop |
| shellcheck and actionlint through `nix shell` | NP-7 | the testing.md:939 command | stop |
| the appendix files and the `native-aot` plan in the working tree | NP-S | `command ls docs/plans/2026-12-11-native-aot` | stop |

### 7.2 Baseline

- `git status` shows only the plan files untracked, on `main` @ ca47ddd5.
- G0 and GP pass before NP-1 [I: not run during planning]. If either is red, stop.
- Create branch `plan/native-process` from ca47ddd5.

### 7.3 Completion conditions

- C-1 One process layer:
  - `eml run` and `eml repl` take limits, worker count, handlers, configuration and run exit codes from `eml_runtime::process` (G-S2-4's greps);
  - OS process state lives in `eml_io` (NP-1 and NP-2 greps; G-S2-8).
- C-2 Drivers: `Clock` and `Timebase` are unforgeable outside `eml_io`; no runtime code names `TestDriver`/`RealDriver`; a run's kind is read from its time base (G-S2-3's three checks).
- C-3 Threads:
  - `eml run`, with or without `--prof`, runs the main worker on the first thread on every OS (a1, b2; the `prof` job runs `prof::first_thread` on three unix runners);
  - the REPL keeps `eml-run`;
  - the WinUI check reads the first-thread record (G-S2-9).
- C-4 Exit codes: G-S3-4 holds for every subcommand (b3; NP-8's greps).
- C-5 Gates: G0, GP, GT, GX, the CP-1 GM lines and GN against ca47ddd5 pass; CI is green on every job; Fable's branch review is closed.
- C-6 Docs per 6.1 and the sentences each unit's review found stale (recorded in the unit commits and the CP-1 fix commit). The Close per 6.2 deletes only this file.

### 7.4 Manual checks for the user

1. On Windows with `--features eml_cli/gui-native`: `eml run` of a `tests/ui/run/gui` program opens its window.
2. Ctrl-C during `eml run` of a long program exits 130 on each OS available.

## 8. Risks

| K | item | settled by | default |
|---|---|---|---|
| K-1 | `deep_main` exceeds the first thread's usable depth under the profiling build | NP-7 | NP-7's halving rule; stop 8 only at depth 25000 |
| K-2 | `prof::first_thread`'s `DEEP` (100000 frames) exceeds the first thread on aarch64 Linux, where it newly runs (prof job, `ubuntu-24.04-arm`) [I] | CP-1 CI | b2's halving rule |
| K-3 | process-wide instruction counts grow by more than 0.5 % (the `dyn Timebase` call per driver operation; the first thread no longer waiting on a join) [I] | GN at CP-1 | analysis per benchmarks.md; stop 2 |
| K-4 | a non-test `match` on the old `Clock` or `RunClock` arms hides in `cfg(eml_prof)`, Windows or gui-native code | GP and GX in NP-3/NP-4 | fixed in the unit |
| K-5 | Windows gui-native `eml run` opens no window after NP-7 because the claim is missing or late | NP-6 before NP-7; manual check 1 | fix in NP-7 |
| K-6 | `libc`/`windows-sys` remain needed in `eml_cli` after NP-2 | NP-2 | keep the dependency; tables unchanged |

## 9. Seams

| # | seam | resolution | ground |
|---|---|---|---|
| S-1 | runtime.md D-S2-7 deletes `eml_cli`'s `default_limits`, but `eml_cli`'s tests call it | `eml_cli` re-exports `eml_runtime::process::default_limits`; tests unchanged | the lib API stays one facade; no test-only change |
| S-2 | runtime.md U6's criterion `grep -rn "on_a_started_thread\|eml-run" crates` prints nothing, against R1's reading that the REPL keeps its `eml-run` thread | NP-7's greps: `on_a_started_thread` nowhere; `"eml-run"` only in `on_the_run_thread` | R1 as recorded in 0.3 |
| S-3 | build.md D-S3-6 says S3-U1 edits `main.rs` only; the `--prof` refusals that are tool failures live in `prof/record.rs`, and the REPL's read failures in `terminal.rs` | NP-8 edits all three files | G-S3-4 covers every subcommand |
| S-4 | the gui-native CI step that ran `prof::first_thread` under Linux gui-native | deleted in NP-7; the `prof` job runs the module on three unix runners after b2 | R1 makes the first thread the rule in every build |
| S-5 | runtime.md U3 is one design unit | NP-3 (surface and sites) and NP-4 (sealing) | reviewable size; each green alone |
