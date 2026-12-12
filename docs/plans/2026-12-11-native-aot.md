# Stage native-aot: `eml build` on three OSes, the runtime as a linkable artifact, and releases

- Created: 2026-12-11.
- Base: main @ M = 54b20f8c (the merge of `plan/native-process`). Every `file:line` in this plan describes M; NA-S re-found each one there (0.6, 0.7). The appendix (`object.md`, `runtime.md`, `build.md`) still describes ca47ddd5, the tree it was written against; where its `file:line` or a count differs at M, this file gives the value at M and wins. Tags: [V] verified read-only (at M unless the tag names ca47ddd5), [I] inferred.
- Prerequisite: stage `native-process`, closed and merged into `main` at M. Its commits are ca47ddd5..54b20f8c (fcbe0c52 start; 70e06a43, fb2e3d53, 824ef719, 455eda26, 643c0f43, 52ab8cb8, 14e11561, 97b43fb9, 22d6f239; 77906553 Close). Its plan file was deleted at its Close; what it built is cited here by code and `docs/`, not by that file.
- Status: executable. NA-0 ran; its record is `docs/plans/2026-12-11-native-aot/spikes.md`. Every criterion passed and no stop row of 3.3 applies; the rows that apply are written into the unit blocks (3.3, last paragraph). Open points have defaults (sections 8, 9). S-17 is ruled: amendment AM-2 (7.3).
- `Start native-aot` (NA-S) re-checked this file against M (0.6, findings in 0.7) and rewrote it into a plan executable on M, as roadmap 「進め方」 requires of a later stage planned together (「後の段は、その段の最初のコミットで、自分の計画を実行できる計画に書き直す」).
- Stage branch: `plan/native-aot`, from M. One unit is one commit, and every unit is reviewed (section 4).
- Unit numbers: NA-1..NA-8 are not used. That work is `native-process`'s NP-1..NP-8. The other numbers are kept, so that the cross-references of this file and the reviews stay valid.
- Appendix: `docs/plans/2026-12-11-native-aot/`, shared with `native-process`, which committed it in its first commit:
  - `object.md`: design S1, the object/runtime contract and the code generator's crates;
  - `runtime.md`: design S2, the runtime library, the app's start, drivers and crate moves;
  - `build.md`: design S3, `eml build`, the link, the distribution, notices, tests of built apps, releases and the signed JIT;
  - `spike/`: the sources of spikes K-A and K-B;
  - `spikes.md`: the record, written by NA-0 and committed in NA-S (copied unchanged; its paths under `~/.cache/eml-tmp/` name the raw files on the machine that ran NA-0). Two of its sentences are superseded: spikes.md:3 says the spike branch has not been deleted yet (it is deleted), and spikes.md:352 places `gui-link-check.sh` in NA-31 (the script belongs to NA-27).

  The designs hold the decisions (D-S1-n, D-S2-n, D-S3-n), the conformance criteria (G-S1-n, G-S2-n, G-S3-n), and their rationale and rejected alternatives. This file holds the units, their order, the gates, the test changes and the acceptance. Where this file and a design's unit list or wording disagree, this file wins; section 9 lists the seams it settles. `Close native-aot` deletes this file and the directory.

Mapping from design units to plan units:

| design unit | plan unit |
|---|---|
| runtime.md U1-U6, build.md S3-U1 | `native-process` NP-1..NP-8 (done before this stage) |
| object.md U1, U2, U3, U4 | NA-9, NA-10, NA-11, NA-12 |
| runtime.md U7, U8 | NA-13, NA-14 |
| object.md U5 | NA-15 |
| object.md U6 | NA-16 (part 1), NA-17 (part 2) |
| object.md U7, U8, U9 | NA-18, NA-19, NA-20 |
| build.md S3-U3, S3-U2, S3-U4, S3-U5 | NA-21, NA-22, NA-23, NA-24 |
| build.md S3-U6 | NA-25 (part a), NA-26 (part b), NA-27 (part c) |
| build.md S3-U7 | NA-28 |
| runtime.md U9 | NA-29 |
| build.md S3-U8a, S3-U8b | NA-30, NA-31 |
| build.md S3-U10 | NA-32 |
| build.md S3-U9 | NA-33 (Close) |
| object.md, build.md and runtime.md spikes | NA-0 |

## 0. Goal, scope, rulings, and the decisions on one page

### 0.1 Goal

`eml build [--profile console|gui] [-o PATH] FILE` makes a native executable on x86_64 and aarch64 Linux, aarch64 macOS and x86_64 Windows (MSVC):
- The compiler writes one object with `cranelift-object` and links it with the system linker against exactly one runtime static library that ships with eml.
- The distribution carries the runtime libraries, their manifests and their notices. It has two forms: the Nix package, and a release archive per platform built by CI.
- A built program behaves as under `eml run`: the same thread structure, stacks and exit codes, through the process layer `native-process` made.
- A built program needs neither rustc nor cargo on the user's machine, and contains only what it calls.

The completion conditions are in 7.4.

Self-hosting (roadmap 「最終の目標」): a compiler is one big image that recurses deeply, holds a big heap, uses many workers and spawns a linker. The design:
- keeps calls direct at any image size;
- gives every worker a 1 GiB stack reservation, in run and built form alike;
- takes limits from physical memory;
- lets a build system bound workers with `EML_WORKERS`;
- keeps the link description as data (`build::plan`);
- fixes symbol names, so that per-function reuse stays possible.

### 0.2 Scope

In this stage:
- the crates `eml_jit` (split from `eml_native`), `eml_aot` and `eml_rtlib`;
- `names::symbol`, and module data without symbols (anonymous);
- entries exported by name;
- `eml_runtime::abi` (the ABI identity, including the extern tables);
- the app's start (`process::run_app`, `process::start`, `eml_io::process::adopt`);
- the image as module data (`eml_app`);
- C symbols imported as themselves, with the reserved `eml_` prefix and the character rule, and bridges as generated code;
- `eml build`, `build::plan`, linker discovery;
- `nix/runtime.sh`, `nix/variants.sh`, `nix/dist.sh`;
- the runtime manifests and notices, and the standard-library notice section;
- the test layers `aot::library`, `aot::app`, `aot::link` and the end-to-end layer, and CI job `aot`;
- `.github/workflows/release.yml` and its dry run;
- docs/spec/build.md and the other docs of section 6.

Done by `native-process` and used here (at M): `Doorbell`, the interrupt handling and `physical_memory` in `eml_io`; `eml_io::Clock` and the sealed `Timebase` as the driver factory, with `RunClock::{Made(Arc<dyn Timebase>), Injected}` and `RunConfig::new(Clock)`; `eml_runtime::process` (`Process`, limits, workers, `exit_code`); `eml_gui::claim_first_thread`, which `eml_cli`'s `fn main` calls through its own edge `eml_cli → eml_gui` under `gui-native`; `eml run` with its main worker on the first thread (the REPL keeps its `eml-run` thread, `eml_cli::on_the_run_thread`); the tool's exit-code rule (97b43fb9: `prof::Refusal` has no `code`; every tool failure exits 2, diagnostics and runtime errors 1, signals 130/143).

Out of this stage (deferred with roadmap entries at Close, 6.2):
- profiling of built apps and shipping the profiling twins (`prof-aot`);
- unwind tables and debug info;
- cross-compilation;
- `.app` bundles;
- a checked-mode library;
- the per-function cache;
- publishing a real release (the workflow is built and only dry-run).

### 0.3 User rulings (2026-12-11)

- **R1:** `eml run` (including `eml run --prof`) runs its main worker on the process's first thread on every OS, like a built app. The REPL keeps its run thread. The macOS app link gets `-Wl,-stack_size,0x4000000`. The `eml run` half is `native-process`'s; the app half (A-S2-9, the link rows) is this stage's.
- **R2:** profiling twins are not shipped until `prof-aot`. This stage proves in CI that they build, and checks their symbols.
- **R3:** the release workflow is part of this stage. Publishing a real release is not part of executing the plan.
- **R4:** a Fable advisor ruled on the sentence 「ファイルのコードをコンパイラのプロセスに置く関数は、`unsafe fn`にする」:
  - A function that makes code from stored bytes (an object, a cache entry, a built app) executable in the compiler's process is an `unsafe fn`.
  - The libraries named by C declarations stay under R-13.
  - This stage adds no such function. The JIT entries stay safe functions that take `&Trusted` (object.md A5, G-S1-7).
  - The rule goes into docs/spec/lir.md 「エンジンの約束」 as R-18 (NA-19).
- **R5:** the work is split into `native-process` (runtime.md U1-U6 and build.md S3-U1) and this stage. `native-process` closes first. The two plans share this appendix, which is deleted at `Close native-aot`.
- **Four library variants** (`base`, `tls`, `gui`, `tls+gui`), as the roadmap decided. With entries exported, a `tls` library leaves aws-lc's constructor in every ELF app, so the tls axis cannot be left to dead-strip (object.md section 9, runtime.md G-S2-7).
- The amendments of the designs to the roadmap's 「決めたこと」 and to existing specs are approved by approving this plan:
  - object.md section 4: A1-A4, A6, A7, A8;
  - runtime.md section 4: A-S2-2, A-S2-3, A-S2-8, A-S2-9;
  - build.md section 4: A2-A9;
  - 7.3 of this file.

  runtime.md A-S2-4..A-S2-7 and build.md A1 are `native-process`'s.
- **R6 (outward actions):** the user approved:
  - pushing `plan/native-aot` and dispatching `ci.yml` on it at the checkpoints and in the units that need a CI run (4.2);
  - opening one draft PR `plan/native-aot` → `main` at NA-31 (its dry run);
  - pushing `spike/native-aot` and deleting it afterwards. This is done: the branch was pushed, the runs were taken, and the branch is deleted.

  This replaces the "ask the user once" step of 3.4.

### 0.4 The decisions on one page (the designs are authoritative)

| Area | Decision | Where |
|---|---|---|
| Names and symbols | A name stays what the lowering builds. Its symbol is `eml$` plus a byte escape, one-to-one up to 1024 bytes and hashed with an exact clash check above that. JIT and AOT use the same symbols. LIR functions are `Hidden`, the other functions `Local`. Module data has no symbol except the AOT root `eml_app`. An object exports nothing | object.md D-S1-1..3 |
| Entries | The `entries!` row is the single source; it also emits an exported `Fast` wrapper per row. Audit rows and checked mode are not exported, and an app is fast mode only. The JIT keeps its table and answers `eml_abi_<ID>` with `&abi::MARK` | D-S1-4..6 |
| The image | The lowering emits the tables as module data with relocations, in both hosts. There is one root, `eml_app: App { abi, image, doors }`, and one producer, `image::emit` (source-scan test `image::one_producer`). Constants are frozen at start-up | D-S1-7..9 |
| C functions | Generated code imports the C symbol itself, with the declaring item's signature. A C symbol follows one rule, `eml_extern::c_symbol`: it must not be `main` or start with `eml_`, `eml$`, `rust_eh_` or `__rust_`, and it may use only `[A-Za-z0-9_$.]` and not start with a digit. `eml_hir` checks the rule as a diagnostic, and `eml_native::program` checks it again as `Failure::CSymbol` for every `Trusted`. The repository's C test symbols are renamed (`eml_fixture_*` → `fixture_*`). One flat namespace per program; bridges are generated code in the program's module; `eml build` opens no library | D-S1-10, 11 |
| ABI identity | `eml_runtime::abi::ID` is a literal tied by a test to a canonical text. The text holds the workspace version, `REVISION`, the heap and `Ctx` constants, the image and `CCall` layouts, the entry rows and every row of the `eml_extern` function, type, effect and runtime-entry tables. The object references `eml_abi_<ID>`, so a mismatch is an undefined symbol at link time and fails an address check at start | D-S1-12, 13; amendment A8 |
| Crates | `eml_native` (the lowering, `forbid(unsafe_code)`), `eml_jit` (the JIT host), `eml_aot` (the AOT host, `forbid(unsafe_code)`). `eml_clink` loses Cranelift. The lowering learns its host only through `Module` and `Imports { Absolute, Linked }` | D-S1-14..17 |
| Target | AOT builds for the compiler's own target from a fixed table: no CPU detection, `is_pic=false` with everything colocated, no unwind tables, `has_lse` on macOS only | D-S1-16, 18 |
| The library | `eml_rtlib` is a symbol-only staticlib crate (`main` and one static), with no `cfg` and no assertion. `[profile.rtlib]`: fat LTO, 1 codegen unit, opt 3, `panic = "unwind"`, confirmed by measurement. Four variants. Exactly one Rust staticlib enters a link | runtime.md D-S2-1..6 |
| The start | `main` is one call of `process::start` over `native-process`'s layer. Step 0 refuses an unsupported target (exit 2). The app reads `EML_WORKERS` and nothing else. Exit codes are D-S2-20's table. Workers carry deep recursion on 1 GiB, and the first thread is the main worker | D-S2-7..13, 20 |
| The command | the `eml build` interface and errors; variant = profile (gui axis) × module graph (tls axis), chosen by one function | build.md D-S3-1..7 |
| The link | `build::plan` returns the linker's argv as data. The stack arguments are in `build/stack.rs`, which `crates/eml_cli/build.rs` `include!`s. The linker is resolved before code generation. The Windows CRT is hybrid (K-C passed) | D-S3-8..12 |
| Distribution | `lib/eml/runtime/<variant>/{archive, manifest, notice}` next to `bin/eml`. `nix/runtime.sh` is the only place that builds the library, and `nix/variants.sh` the only place a script names a variant. `nix/dist.sh` is the one recipe for the Nix package and the release archives | D-S3-13..16 |
| Notices | One notice per variant (eml's license, the variant's crates, the standard library, and system libraries for gui), generated and compared in CI, and copied next to the output. A twin's crate set is checked equal to its default's | D-S3-17..19 |
| Tests | Library-level symbol tests L-1..L-6 (runtime.md D-S2-19); app tests P-1..P-13 (runtime.md section 6); link tests; and the end-to-end layer over `tests/ui`, by rule, with the static lists `CHECKED_ONLY` and `EXCLUDED`. `EXCLUDED` grows only by plan amendment | D-S3-20 |
| CI and releases | Job `aot` on four runners. `release.yml`: four platforms; Linux is built on Ubuntu 22.04 and link-checked without development packages; a tag push drafts a release with checksums; other triggers are dry runs | D-S3-21, 22 |
| Signed JIT | Spike K-E gave outcome R: an ad-hoc signature does not enforce the hardened runtime, so D-S3-23 is recorded as untested; the roadmap item is rewritten with that and its revisit condition | D-S3-23 |

### 0.5 Gates used in every unit

- **G0** (every unit; each command exits 0):
  - `cargo test --workspace -q`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo fmt --check`
  - `bash nix/crate-graph.sh --check`
- **GP** (the profiling build; it compiles `cfg(eml_prof)` code):
  - `cargo test --config .cargo/prof.toml --target-dir target/prof -p eml_prof -p eml_sched -p eml_runtime -p eml_native -p eml_cli -p eml_test_support -q` (from NA-19 on, add `-p eml_jit`)
  - `cargo clippy --config .cargo/prof.toml --target-dir target/prof --all-targets -- -D warnings`
- **GX** (other targets, gui-native and feature combinations):
  - the four `nix develop .#cross -c cargo clippy …` lines of testing.md 「よく使うコマンド」 (Windows; Windows + gui-native; macOS + gui-native; Windows profiling build) [V: testing.md:940-943];
  - `nix develop .#base -c cargo clippy --all-targets --features eml_cli/gui-native -- -D warnings`;
  - the lines of the CI step "cargo clippy of the non-default features" [V: ci.yml:79-91].
- **GL** (notices): `nix develop .#base -c nix/third-party-licenses.sh --check` (CI job `licenses` [V: ci.yml:371-382]).
- **GT** (the 1 s rule): `cargo nextest run --profile timing -j 1`.
- **GM** (Miri and the sanitizers): the lines of testing.md 「よく使うコマンド」 named per checkpoint (4.2).
- **GN** (the native-code gate): `bench/run-gate.sh 54b20f8c` (M) exits 0 [V: benchmarks.md:184 makes it the gate of a stage that changes native code or the run path].
- Every test filter in a criterion carries `--no-tests fail`.

No unit is exempt from G0. NA-0 is not a commit of the stage branch.

### 0.6 What `Start native-aot` re-checks against M

Done by NA-S; the findings are in 0.7. The list is kept as the record of what was checked.

NA-S rewrites this file before it commits it. Each item below is checked, and the file is corrected where M differs from ca47ddd5. Decisions of the appendix are not changed; a needed change of a decision is stop 6.
1. **Base:**
   - "Base: main @ ca47ddd5" becomes M;
   - GN's base becomes M;
   - NA-12's H-5 worktree is cut at the parent of NA-12 as written;
   - the appendix keeps describing ca47ddd5, and every `file:line` cited from it is re-checked by item 2.
2. **Every `file:line` in sections 1, 5, 6, 7 and 9 of this file.** Each is re-found by the grep or `sed -n` its text implies and corrected:
   - ci.yml: the job ranges, :79-91, :101, :169, :201, :207, the asan and tsan lines (NP-7 deleted a step of the gui-native job, so later lines shift);
   - `nix/crate-graph.sh`: the EDGES, FEATURES and REEXPORTS rows and the `$TOOL`/`$TLS`/`$GUI` lines;
   - testing.md:939-943 and :972;
   - lir.md :1006 and the last R-number;
   - roadmap.md: the `native-aot` item (:37 after NP-S) and the items at :503, :512-514, :533-535, :542-543, :411 and :662 at ca47ddd5;
   - future/native.md :47, :103, :125, :145;
   - `crates/eml_native/src/lib.rs:5`, `lower/c.rs:291`, `crates/eml_native/tests/abi.rs:772`;
   - `crates/eml_clink/tests/bridge.rs:119,153`;
   - `crates/eml_cli/tests/cli.rs:1808`;
   - `crates/eml_heap/src/layout.rs:115,191`;
   - `crates/eml_cli/build.rs:17,20`.
3. **Names `native-process` shipped that this stage builds on.** Each is checked against runtime.md D-S2-7, D-S2-13 and D-S2-14 by `grep -rn` in `crates/`:
   - `eml_runtime::process::{MAX_WORKERS, parse_workers, workers_from_env, default_limits, Process, Process::install, Process::config, Process::gui_park, exit_code}`;
   - `eml_io::{Clock, Timebase, Made, Doorbell, interrupt::{Mode, install, doorbell}, physical_memory}`;
   - `RunConfig::new`, `RunClock::Made`;
   - `eml_gui::claim_first_thread`.

   A different shipped name or signature is written into NA-13's text. If the difference changes what `start` can do, stop 6.
4. **Counts and scopes:**
   - the fixture-rename scope: `grep -rlE 'eml_fixture_|eml_test_c_|eml_test_dtor|eml_no_such_symbol' crates tests docs/implementation` gives 32 files at ca47ddd5 [V];
   - the layer (c) counts of build.md D-S3-20(c), by its script;
   - the `no_mangle`/`export_name` list of NA-12, which must still be the two files of ca47ddd5 [V: `eml_heap/src/trust.rs`, `eml_prof/src/sys.rs`].
5. **Spike outcomes against M.** The spikes ran on a branch cut from ca47ddd5 (3.1). `native-process` changes no object, link, linker-discovery, CRT, Qt-token or Nix fact, so the K-A, K-C (except its symbol list), K-D and K-F records stand. Re-checked:
   - K-B's and K-E's symbol lists (L-1's Mach-O and COFF lists) stand if `grep -rln 'no_mangle\|export_name' crates/*/src` at M equals ca47ddd5's list. Otherwise rerun K-B and K-E's list step on a new branch `spike/native-aot-2` cut from M, and replace the lists.
   - K-B's `TestDriver` count is expected to drop to 0 at M (NP-4); it is not a K-B criterion.
6. **Roadmap:** the `native-aot` item's 「前提」 is 「なし」 after `Close native-process`; NA-33 step 5 works on the item as it is at M.
7. **The test-change rows of section 5** name the files and lines as they are at M.

The executor records in NA-S's commit message which items changed.

### 0.7 What NA-S found at M

1. **Base:** the header, GN (0.5) and 7.2 name M = 54b20f8c. NA-12's H-5 worktree is unchanged (the parent of NA-12).
2. **`file:line`.** Each citation of sections 1, 5, 6, 7 and 9 was re-found at M by grep or `sed -n`. Changed:
   - ci.yml job `licenses` :377-389 → :371-382 (the step 14e11561 deleted from job `gui-native` shifts every later job by 6 lines: `nix-build` :306, `licenses` :371, `miri` :385, `asan` :459, `tsan` :539);
   - roadmap.md :662 → :659 (52ab8cb8 deleted the three lines of the entry 「WinUIのbackendのメインスレッドの確かめ」);
   - `crates/eml_cli/src/main.rs` :517 → :441 (the `SUBCOMMANDS` reader; :118 holds).

   Confirmed unchanged: ci.yml :4-8, :35, :79-91, :101, :169, :201, :207; testing.md :321, :394, :550, :939-943, :972; lir.md :1006 (R-17 is still the last rule); roadmap.md :37, :411, :503, :512-514, :533-535, :542-543 (the `native-aot` item is :36); future/native.md :47, :103, :125, :145; `crates/eml_native/src/lib.rs:5` (`#![deny(unsafe_code)]`), `lower/c.rs:291` (a comment), `crates/eml_native/tests/abi.rs:772`, `crates/eml_clink/tests/bridge.rs:119,153`, `crates/eml_cli/tests/cli.rs:1808`, `crates/eml_heap/src/layout.rs:115,191`, `crates/eml_cli/build.rs:17,20`, benchmarks.md:184. `nix/crate-graph.sh`: the REEXPORTS rows NA-19 names are unchanged; EDGES `eml_cli` gained `eml_gui` and `eml_runtime` gained `eml_io`, FEATURES `[eml_cli] gui-native` gained `"dep:eml_gui"` (no unit's row edit depends on them).
   New citations: the asan steps that name `eml_native` are ci.yml :493-502, the tsan step :572-575 (NA-19).
3. **Names.** Every name of the list exists at M with the signature runtime.md D-S2-7, D-S2-13 and D-S2-14 give. The differences are of detail and are written into NA-13; none changes what `start` can do.
4. **Counts:**
   - the fixture-rename scope is the same 32 files at M as at ca47ddd5 (the two lists are equal);
   - layer (c) by D-S3-20(c)'s rule, counting a directory with `main.em` as one test: `run` 649 tests in 34 category directories, 117 excluded by category, 8 by `fixtures:` (5 in `run/ffi` and the 3 `run/async/blocking_fixture_*` files that carry `clock: real`), 524 included, of which 4 are `windows: skip`; `run-fail` 85, 36 by category, 1 by `fixtures:`, 48 candidates. build.md's "33 categories", "5 by `fixtures:`" and "527 included" missed the three async fixture files; `tests/ui` is the same at M as at ca47ddd5;
   - `grep -rln 'no_mangle\|export_name' crates/*/src` at M prints `crates/eml_heap/src/trust.rs` and `crates/eml_prof/src/sys.rs`, equal to ca47ddd5's list.
5. **Spikes against M:** the `no_mangle`/`export_name` list is unchanged, so the K-B and K-E lists stand and no `spike/native-aot-2` was needed.
6. **Roadmap:** the `native-aot` item (:36) already says 「前提: なし」 at M; NA-33 step 5 works on it as it is.
7. **Section 5** names the files and lines at M.

Other changes of `native-process` the plan relies on, checked where the plan mentions them: the exit-code rule of the tool (97b43fb9) is D-S3-6's, so `build::Error` exiting 2 needs no reconciliation (NA-24); `eml run` on the first thread and the REPL's `eml-run` thread are R1 as written; the bench tables of benchmarks.md were re-measured at `Close native-process`, but the `bench/prof.sh` tables (nix, macOS) were not (6.2 step 2).

---

## 1. Unit list

### 1.1 Overview

| ID | carries | purpose (one line) | depends on | impl | review |
|---|---|---|---|---|---|
| NA-0 | object.md K-A, K-B (with K-B-1); build.md K-C..K-F (with runtime.md K-C-1) | run the spikes; record the outcomes (done: `spikes.md`) | the user's push approval | Opus | Opus |
| NA-S | — | `Start native-aot`: the refresh of 0.6, the outcomes of NA-0, `spikes.md` | NA-0; `native-process` closed | executor | user approval |
| NA-9 | object.md U1 | `names::symbol`/`name`, cap, clash; `f:` `Hidden`; anonymous module data | NA-S | Opus | Opus + Fable |
| NA-10 | object.md U2 | C imports by C symbol; `d:` slots; `eml_extern::c_symbol` in `eml_hir` and the lowering; fixture rename; flat `Linker` (A1, A4); `eml_clink::library_order` | NA-9 | Opus | Opus + Fable |
| NA-11 | object.md U3 | the types `App`, `Doors`, `DoorRow`, `CRow` repr, `DATUM_C` index; the JIT fills `Doors` | NA-10 | Opus | Opus + Fable |
| NA-12 | object.md U4 | `entries!` export, `__export!`, `eml_runtime::abi` (full text), `entry_address` answers `eml_abi_<ID>` | NA-11 | Opus | Opus + Fable |
| NA-13 | runtime.md U7 | `eml_io::process::adopt`, `process::run_app`, `process::start` | NA-12 | Opus | Opus + Fable |
| NA-14 | runtime.md U8 | crate `eml_rtlib`, `[profile.rtlib]`, crate-graph rows; CI job `aot` with the `abi::` steps | NA-13 | Opus | Opus + Fable |
| — | CP-2 | checkpoint | NA-14 | | |
| NA-15 | object.md U5 | `bridge::define` in `eml_native`; `eml_clink` loses Cranelift (A2) | NA-14 | Opus | Opus + Fable |
| NA-16 | object.md U6, part 1 | `State`, `Lowering`, `program`; the checks of D-S1-15 (the shapes, `CSymbol`, `CMismatch`) move; R-17 stays the runtime's (AM-10) | NA-15 | Opus | Opus + Fable |
| NA-17 | object.md U6, part 2 | `image::emit`; root thunks and doors in `program`; the JIT reads `App`; `Tables` deleted; `walk.rs`; `image::one_producer` | NA-16 | Opus | Opus + Fable |
| NA-18 | object.md U7 | `Imports`, `abi::isa(cpu, imports)` (colocation and PIC flags) | NA-17 | Opus | Opus + Fable |
| NA-19 | object.md U8 | crate `eml_jit`; `forbid(unsafe_code)` in `eml_native`; tests move; R-18 | NA-18 | Opus | Opus + Fable |
| NA-20 | object.md U9 | crate `eml_aot` and its tests | NA-19, network | Opus | Opus + Fable |
| — | CP-3 | checkpoint (+ GN) | NA-20 | | |
| NA-21 | build.md S3-U3 | notices: std part, runtime notices, twin check; `nix/crate-patterns.sh`, `nix/variants.sh` | NA-14 | Opus | Opus |
| NA-22 | build.md S3-U2 | `build/{target,plan,runtime,stack}.rs`; layer (a) unit tests | NA-20, NA-21 | Opus | Opus |
| NA-23 | build.md S3-U4 | `nix/runtime.sh` (and `--prof`); `.cargo/rtlib.toml` (K-C passed) | NA-14, NA-21 | Opus | Opus |
| NA-24 | build.md S3-U5 | `build()`, subcommand `build`, `find-msvc-tools`; **the first run of a built app** | NA-22, NA-23 | Opus | Opus + Fable |
| — | CP-4 | checkpoint | NA-24 | | |
| NA-25 | build.md S3-U6, part a | `aot::library::*` (L-1..L-6); job `aot` runs them; nextest override | NA-24 | Opus | Opus |
| NA-26 | build.md S3-U6, part b | `aot::app::*` (P-1..P-13): the start on all four targets, and the fixes they force | NA-25 | Opus | Opus + Fable |
| NA-27 | build.md S3-U6, part c | `aot::link::*`; `nix/gui-link-check.sh`; size constants | NA-26 | Opus | Opus |
| NA-28 | build.md S3-U7 | layer (c) end to end; the scope table, `CHECKED_ONLY`, and its ordinary test | NA-27 | Opus | Opus |
| NA-29 | runtime.md U9 | measure and fix `[profile.rtlib]` | NA-28 | Opus | Opus |
| NA-30 | build.md S3-U8a | `nix/dist.sh`; `flake.nix`; `nix-build` job | NA-24, K-F | Opus | Opus |
| NA-31 | build.md S3-U8b | `nix/dist-check.sh`, `nix/eml.entitlements`, `release.yml`; dry run | NA-30, NA-29 | Opus | Opus |
| NA-32 | build.md S3-U10 | `bench/aot.sh`; the AOT-vs-JIT table | NA-29 | Sonnet | Opus |
| — | CP-5 | final gate and Fable final review of the branch | NA-32 | | Fable |
| NA-33 | Close + build.md S3-U9 | `Close native-aot` | CP-5 | Opus | Opus |

Cuts against the design units:
- object.md U6 → NA-16/NA-17;
- build.md S3-U6 → NA-25/26/27.

The cut reasons are in the unit blocks. Likely further splits if a diff is too large (the commit limit may grow): NA-10 (code / fixture rename), NA-19 (src move / test move), NA-28 (by category).

### 1.2 Unit details

Each block lists: the decisions it carries, the docs it writes in the same commit, its completion criteria beyond G0, and pitfalls. Criteria run after the unit's commit unless they say otherwise.

**NA-9 = object.md U1.**
- Carries: D-S1-1 (including anonymous data), D-S1-3 (`f:` `Hidden`), G-S1-1, A6, and K-A's length result.
- Docs: native.md 「関数の形」 → new 「記号の名前」.
- Criteria:
  - `cargo nextest run -p eml_native --no-tests fail -E 'test(/names::/)'` covers: the round trip over all 256 bytes; each refusal; a 1025-byte escape takes the hashed form; a forced clash is `SymbolClash`.
  - A source-scan test in `crates/eml_native/tests/placement.rs` checks that every `declare_function` with non-import linkage takes `names::symbol(..)`.
  - `grep -rn 'declare_data(' crates/eml_native/src` prints nothing.
  - `git diff HEAD~1 HEAD --name-only | grep -c '\.snap$'` prints 0.
- Pitfalls:
  - The FNV-1a-128 constants are D-S1-1's.
  - `cut` never splits a `$xx` escape.
  - K-A: anonymous data and symbols of 1024 and 4096 bytes link and run on all four targets, so D-S1-1 holds as written: module data stays anonymous (no `Local` fallback), and the cap stays 1024.

**NA-10 = object.md U2.**
- Carries: D-S1-2, D-S1-10 (the C symbol rule in two layers, and the two stated limits), A1, A4, G-S1-10, H-2 and H-7.
- One ordering function (seam S-2): `pub fn eml_clink::library_order(os, functions, handles, overrides) -> Vec<CLibrary>`. It gives the order of first appearance over the program's `CFunction`/`CHandleType` links, keeps host-OS items, applies the `--link` overrides and drops duplicates, including items that become one library after an override. `Linker` uses it now, and `build::library_args` uses it in NA-22, so the two callers share the override and duplicate rules too (changed at NA-10 review). The `--link` pairs become the override map through one function too, `eml_clink::link_overrides(pairs) -> HashMap<String, String>` (a repeated KEY: the last one wins); `Linker::new` and `library_args` both call it (after NA-10). In the REPL, symbols already linked in the session keep their address (AM-4).
- Until NA-16 introduces `program`, the lowering's existing failure type carries the C symbol check. It becomes `Failure::CSymbol` there.
- Docs:
  - native.md 「Cの関数の呼び出し」 and 「ライブラリと記号」;
  - declarations.md 「`extern "C"`」 (the rule, and limits (1) and (2) of D-S1-10 as AM-8 states them: promise 1 (platform names) and promise 2 (reserved names), each covering declarations and linked libraries. The per-format lists are not written here; NA-14 writes them in native.md) and 「`link`」;
  - diagnostics.md (the new code, the next free one in `eml_hir::codes`);
  - testing.md (the three lines that name the fixtures [V: testing.md:321, :394, :550]).
- Criteria:
  - `grep -rn 'eml_c\$\|eml_cd\$' crates docs/spec` prints nothing.
  - `grep -n 'func_addr' crates/eml_native/src/lower/c.rs` prints nothing.
  - `grep -rnE 'eml_fixture_|eml_test_c_|eml_test_dtor|eml_no_such_symbol' crates tests docs/implementation docs/spec` prints nothing.
  - New tests, each passing:
    - an `eml_extern` unit test of `c_symbol` (each reserved form, each malformed form, plain names pass);
    - an `eml_hir` test;
    - one `check-fail` UI file for `symbol "main"` and `drop "eml_x_free"`;
    - a lib-API test: a `Trusted` with `symbol: "eml_fatal"` is refused by the JIT host with the internal error;
    - a dtor and a function sharing a C symbol;
    - one symbol with two signatures;
    - a `library_order` unit test in `eml_clink`.
  - Test changes a2, b6 and the NA-10 rows of 5(c) are applied.
- Pitfalls:
  - The reserved set is exactly `main`, or a prefix `eml_`, `eml$`, `rust_eh_`, `__rust_`.
  - `eml_no_such_library` is a library name and stays.

**NA-11 = object.md U3.**
- Carries: D-S1-8.
- The JIT host fills `Doors` from the thunks it defines today, calls `Doors::entrances`, and builds the new `CRow`. It constructs no `App`, so no interim `abi` value exists. `App` is a type until NA-17; NA-13's hand-built test uses it.
- Docs: native.md 「`Image`」.
- Criteria:
  - `grep -n "CFunction" crates/eml_runtime/src/rows/blocking.rs crates/eml_runtime/src/c.rs` prints nothing.
  - `grep -rn "Entrances {" crates --include=*.rs` hits only `crates/eml_runtime/src/image.rs` and files under `tests/` or in `#[cfg(test)]` modules (the reviewer checks each).
  - `grep -rnE "\bApp \{" crates/eml_native/src` prints nothing.
  - `surface.rs` has entries for `App`, `Doors`, `DoorRow` and `Doors::entrances`.
- Pitfalls: `eml_cabi::CCall` gets `#[repr(C)]`; `DATUM_C`'s `bits` is an index.

**NA-12 = object.md U4.**
- Carries:
  - D-S1-4;
  - D-S1-6: the `entry_address` arm for `eml_abi_<ID>`, with a unit test of the lookup;
  - D-S1-12 with the full text of lines 1-6 (workspace version and `REVISION`; heap; ctx; layouts including `eml_cabi::CCall` and every type `image.rs` names in `offset_of!`/`size_of`; entries; one line per `Extern::ALL`, `ExternType::ALL`, `ExternEffect::ALL` and `RuntimeEntry::ALL` row, written from exhaustive destructuring);
  - D-S1-13, G-S1-5, G-S1-8, G-S1-9, H-5, and amendment A8.
- Docs: native.md 「エントリ」 and 「記述子の表」 (A7), and new 「ABIの識別子」 (the text's line kinds, what the ID proves and does not, where the test runs).
- Criteria:
  - GP (the ID test runs under the profiling build).
  - `cargo nextest run -p eml_runtime --no-tests fail -E 'test(/^abi::/)'`.
  - `cargo nextest run -p eml_native --no-tests fail -E 'test(=abi::the_text_names_every_shared_item)'`.
  - The `entry_address` unit test of `eml_abi_<ID>` passes.
  - `grep -nE 'FunctionRow \{|TypeRow \{|Address \{|EffectRow \{' crates/eml_runtime/src/abi.rs` shows each pattern without `..` (the reviewer reads the lines).
  - `grep -rn '#\[used\]' crates/eml_runtime/src` prints nothing.
  - `grep -rln 'no_mangle\|export_name' crates/eml_{runtime,sched,io,heap,steps,prof,cabi,extern,tls,gui}/src | sort` prints exactly `crates/eml_heap/src/trust.rs`, `crates/eml_prof/src/sys.rs`, `crates/eml_runtime/src/abi.rs` and `crates/eml_runtime/src/entries.rs` [V: the first two at M, as at ca47ddd5].
  - Miri: `nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test -p eml_runtime --lib -- entries:: census:: constants:: stack:: exec:: limits:: rows::task:: par::` (testing.md:972).
  - H-5, in a second worktree:
    1. `git worktree add "$SCRATCH/h5" HEAD~1`.
    2. In each tree, `touch crates/eml_runtime/src/lib.rs && time cargo build --release -p eml_cli`; take the median of 3.
    3. Growth is at most 10 %, or H-5's remedy is applied in this unit.
    4. The numbers go in the commit message, and the worktree is removed.
- Pitfalls:
  - `data_first(scanned, array)` takes two arguments [V: `eml_heap/src/layout.rs:115`]; sample both `array` values.
  - The scan test goes into the existing `crates/eml_native/tests/abi.rs`, which is split at NA-19.

**NA-13 = runtime.md U7.**
- Carries:
  - D-S2-7's `run_app` and `start`: `unsafe fn`s with their own preconditions; R4's rule does not cover them (seam S-3);
  - `start`'s step 0 (an unsupported target prints `error: native code is not supported on this machine` and returns 2);
  - D-S2-8, D-S2-9 and D-S2-12;
  - D-S2-13 per K-C-1;
  - D-S2-20, G-S2-5 and G-S2-10.

  It builds on `native-process`'s `Process`, `workers_from_env`, `default_limits` and `exit_code`.
- What shipped at M (0.6 item 3, `grep -rn` in `crates/`). Every name exists with D-S2-7's, D-S2-13's and D-S2-14's signature:
  - `crates/eml_runtime/src/process.rs`: `MAX_WORKERS`, `parse_workers`, `workers_from_env`, `default_limits`, `Process { control, doorbell }`, `Process::{install, control, config, gui_park}`, `exit_code`. `gui_park` is under `cfg(feature = "gui")`, and `Process::install` panics on a second call (D-S2-7's "install asserts").
  - `eml_io`: `Clock`, `Timebase`, `Made`, `Doorbell`, `script_host`, `physical_memory`, and `interrupt::{Mode, install, doorbell, INTERRUPT_EXIT_CODE, TERMINATE_EXIT_CODE}`. There is no `eml_io::process` module yet: this unit creates it with `adopt`.
  - `eml_sched`: `RunConfig::new(clock: Clock)`, `with_clock`, `with_control`, `with_doorbell`, `with_seat`, `with_main_park`; `RunClock::{Made(Arc<dyn Timebase>), Injected}`.
  - `eml_runtime::run::run::<M: Engine>(loads, entrances, config, host, options, driver)` is an `unsafe fn`, and so is `Loads::one` (`crates/eml_runtime/src/loads.rs:41`). `eml_runtime::SUPPORTED` exists (`lib.rs:33`).
  - `eml_gui::claim_first_thread()` (`crates/eml_gui/src/lib.rs:29`) does something only under `eml_gui/native` on Windows. `eml_runtime` reaches `eml_gui` through its optional dependency (feature `gui`; `gui-native` adds `eml_gui/native`), so step 1 of `start` calls it under `cfg(feature = "gui-native")`. `eml_cli`'s `fn main` calls it itself, through the edge `eml_cli → eml_gui` that `native-process` added under `gui-native` (`crates/eml_cli/src/main.rs:124`); that call stays.
  - Step 0's text and code are those of `eml run` at `crates/eml_cli/src/main.rs:216-218` (runtime.md cites :213-215 at ca47ddd5).
  - K-C-1 passed: (a) and (b) both exit 7, and `args_os` carries a non-ASCII argument intact. So D-S2-13's "no code" rule for console-less stdio stands, with no sink fallback, and step 3 reads `std::env::args_os()` on Windows as written.
- Docs:
  - native.md new 「アプリの始まり」: the start order including step 0, the arguments, `EML_WORKERS`, D-S2-20's table, D-S2-12's table, signals and loader threads, D-S2-10's table, H-3's precondition, and a hand-written `eml_app` being outside the promise;
  - object-model.md: the SIGPIPE sentence;
  - architecture.md 「公開の面と`unsafe`」: the classification of `process::start` and `process::run_app` (rule 4, their promises);
  - roadmap.md 「その後の項目」: the memory-limit item of runtime.md section 8.
- Criteria:
  - GX.
  - An `eml_runtime` unit test passes `run_app` a hand-built `App` (D-S1-8), whose `abi` is the address of a local byte, with an empty `Image` and six `DoorRow::ABSENT`; it gets `the app does not match its runtime`.
  - `grep -n "env::var" crates/eml_runtime/src/process.rs` shows `EML_WORKERS` only.
  - `surface.rs` has entries for `start` and `run_app`.
  - Every step of `start` runs inside its one `catch_unwind` (Fable).
- Pitfalls: `start` is compiled but not run until NA-24.

**NA-14 = runtime.md U8.**
- Carries: D-S2-1, D-S2-2 (the profile only), D-S2-4, D-S2-5, D-S2-6 (the crate-graph lines and the source check), D-S2-8, G-S2-1, G-S2-2 and G-S2-6.
- New CI job `aot` (seam S-4; NA-25 extends it):
  - matrix `ubuntu-24.04`, `ubuntu-24.04-arm`, `macos-15`, `windows-2025`; pinned actions as ci.yml; `shell: bash`;
  - Linux: `sudo apt-get install -y qt6-base-dev`;
  - steps: `cargo test -p eml_runtime --profile rtlib abi::`, then the same with `--features tls`, `--features gui-native` and `--features tls,gui-native`.

  This runs D-S1-12's ID test in the library's own configurations.
- Docs:
  - architecture.md: `eml_rtlib`, the artifact stratum, 「crate の依存関係」, and 「公開の面と`unsafe`」 (`eml_rtlib::main`);
  - native.md 「アプリの始まり」: the one-staticlib rule in D-S2-5's words, the symbol list, A-S2-3;
    - beside D-S2-5's sentence, K-B-1's outcome per platform (3.3): GNU ld (x86_64 and aarch64 Linux) and `link.exe` refuse the link with a duplicate `rust_eh_personality` (LNK2005/LNK1169 on Windows); ld64 only warns, links, and the executable runs. The wording stays "not supported; the link may fail or silently mix two copies of std";
    - the symbol list (D-S2-8's) names, besides D-S2-8's classes, what K-B, K-C and K-E found in the archives (`spikes.md` 「Unmangled defined globals」): on ELF, compiler-builtins' unprefixed libm names (`sqrt`, `floor`, `fma`, `fmod`, `cbrt`, `ceil`, `copysign*`, `fabs*`, `fdim*`, `fmax*`, `fmin*`, `fmaximum*`, `fmaximum_num*`, `fminimum*`, `fminimum_num*`, `rint*`, `round*`, `roundeven*`, `trunc*`, and their `f`/`f16`/`f128` forms), `DW.ref.rust_eh_personality`, and in `tls` `mldsa_*`, `sha3_*` and `aes_xts_*`; on Mach-O, the plain double forms `roundeven`, `fmaximum`, `fminimum`, `fmaximum_num`, `fminimum_num` with their `f` forms and the f16/f128 forms (not `sqrt`, `floor`, `fma`), `atomic_flag_*`, `atomic_signal_fence`, `atomic_thread_fence`, the `__aarch64_*` helpers, and in `tls` `aes_xts_*`, `mldsa_*`, `sha3_*`; on COFF, the raw-dylib import members (Windows API names, `__imp_*`, `__IMPORT_DESCRIPTOR_*`, `*_NULL_THUNK_DATA`), `.weak.__*.default`, and in `tls` `_vfprintf_l`, `_vsscanf_l`. The list is written as AM-8's classes (section 7.3): the reserved names (eml's own and the internal names E1061 refuses, as the complete list of families) and class P by its rule with the names of the current toolchain. Beside it: the link order and what can replace a weak definition (AM-8 item 5), the ELF `--exclude-libs` argument, and that the runtime's own `floor`, `fmod`, `trunc`, `ceil`, `rint` already bind to the archive's definitions; with AM-8, NA-14 also extends `eml_extern::c_symbol` with the internal families and rewrites declarations.md 「Cの名前の規則」 (AM-8 item 4) and diagnostics.md's E1061 row;
  - future/native.md :47, :103, :125, :145;
  - CLAUDE.md: the crate list row `eml_rtlib`;
  - testing.md 「CI」: job `aot`.
- Criteria:
  - D-S2-1's five grep results (runtime.md D-S2-1), including `grep -c 'SUPPORTED\|assert\|cfg' crates/eml_rtlib/src/lib.rs` printing 0.
  - `grep -rn '#\[used\]' crates/eml_runtime/src crates/eml_rtlib/src` prints nothing.
  - In `nix develop .#base`:
    - `cargo rustc --locked -p eml_rtlib --profile rtlib --target-dir target/rtlib` (typed, written in no file) exits 0;
    - `nm -g --defined-only target/rtlib/rtlib/libeml_rtlib.a | grep -c " T main$"` prints 1;
    - `nm -g --defined-only target/rtlib/rtlib/libeml_rtlib.a | grep -cE " [TDRB] eml_abi_[0-9a-f]{16}$"` prints 1;
    - `nm -C --defined-only target/rtlib/rtlib/libeml_rtlib.a | grep -c "Checked\|TestDriver"` prints 0.
  - Locally `cargo test -p eml_runtime --profile rtlib abi::` and `… --features tls abi::` pass; `… --features gui-native abi::` and `… --features tls,gui-native abi::` pass in the default devShell.
  - `nix shell nixpkgs#shellcheck -c nix run nixpkgs#actionlint -- .github/workflows/ci.yml` prints nothing.
- Pitfalls:
  - crate-graph EDGES gains `eml_rtlib: eml_runtime`, and FEATURES gains `[eml_rtlib]`.
  - The closure lines use today's `$TOOL` (no `eml_jit`/`eml_aot` yet).

**NA-15 = object.md U5.**
- Carries: D-S1-11 and A2.
- Docs: native.md 「橋渡しの関数」; architecture.md 「`eml_clink`の内部」.
- Criteria:
  - `grep -rni cranelift crates/eml_clink` prints nothing.
  - The EDGES row `eml_native` drops `eml_clink` if no use remains.
  - Test changes a3 and a4 are applied as amended by AM-9 (moved to the JIT host's bridge table): `cargo test -p eml_native --lib bridges::` passes.
  - No symbol of a JIT machine that loaded a `blocking` C function starts with `eml$bridge$`, and two machines that load the same C signature hold the same `CRow.call.bridge`, which lies outside every symbol range of both (AM-9 item 2; `ffi::the_machines_share_a_bridge_outside_their_code`).
  - The nine kept bridge tests, in `crates/eml_native/tests/bridge.rs` and declared in its `tests/main.rs`, pass: `cargo nextest run -p eml_native --no-tests fail -E 'test(/^bridge::/)'`.
- Pitfalls:
  - The `surface.rs` row `Bridges::get` is removed.
  - The ci.yml asan step `-p eml_clink` keeps the linker tests.

**NA-16 = object.md U6, part 1 (a cut).**
- Carries: D-S1-15 as amended by AM-10 and AM-11: `State`, `Lowering`, `program`, `check`, and `Failure::{Prelude, Entry, Start, Door, CSymbol, CMismatch, Poisoned, Duplicate, Mismatch, Origins, SymbolClash}` (with `Module`, 12 variants). The JIT host still builds `Tables` from `Lowered`.
- Cut reason: the move of the load checks can be reviewed alone; the emitter is the other half. If `program` cannot be finished without the root, merge with NA-17.
- Docs: lir.md R-17 (the check is the runtime's, at the start of a run, in every engine; AM-10) and lir.md 「追記」.
- Criteria:
  - Each of the 11 `Failure` variants above has a test naming it, and `cargo nextest run -p eml_native --no-tests fail -E 'test(/failure/)'` passes (or the files' own filters, which the commit message names).
  - `grep -n "prelude_shape\|compare_c" crates/eml_native/src/jit.rs` shows only the address half of `compare_c`.

**NA-17 = object.md U6, part 2.**
- Carries:
  - D-S1-7 and D-S1-9;
  - D-S1-19 (`&*root.cast::<App>()`);
  - the first use of D-S1-6's arm;
  - G-S1-3;
  - H-1 parts 1-2: the debug walk is `crates/eml_native/src/walk.rs`. `image::emit` returns what it wrote, in `Lowered`, as `(type, row index, field name, expected)`, and the walk compares through `let <Type> { .. } = *row;` patterns.
- Docs: native.md 「`Image`」, 「値と定数」 and 「実行の始めと終わり」.
- Criteria:
  - `grep -n 'struct Tables\|struct Parts\|struct Slot' crates/eml_native/src/jit.rs` prints nothing.
  - The source-scan test passes: `cargo nextest run -p eml_native --no-tests fail -E 'test(=image::one_producer)'`. Every `<T> {` for the row types of G-S1-3 in `crates/eml_native/src` must be a `let` pattern in `image.rs` or `walk.rs`.
  - The walk is called on every debug-build load (the reviewer reads the call site).
- Pitfalls: `entry_of` and `call` keep defining thunks on demand.

**NA-18 = object.md U7.**
- Carries: D-S1-16 and G-S1-2.
- Docs: native.md 「`eml_enter`」 (the flag set).
- Criteria:
  - A unit test of `abi::isa`: `is_pic` is false for both `Imports`, and `use_colocated_libcalls` is true only for `Linked`.
  - `grep -rn "triple()\|binary_format\|cranelift_object" crates/eml_native/src` prints nothing.
  - Under `Absolute` (the JIT) imports stay non-colocated. Fable checks that no relative call can reach a far C function.

**NA-19 = object.md U8.**
- Carries: D-S1-14, D-S1-19, G-S1-7, and the A5 ruling (R4).
- Docs:
  - architecture.md: the crate graph, the per-crate sections `eml_native` and `eml_jit`, and in 「公開の面と`unsafe`」 a pointer to R-18;
  - lir.md 「エンジンの約束」: the paths, and **R-18** (A5's rule; the last rule today is R-17 [V]);
  - testing.md: 「よく使うコマンド」, the ASan/TSan lists, 「テストの置き場所」;
  - CLAUDE.md: the rows `eml_native` and `eml_jit`, `eml_cli` "over `eml_jit::NativeSession`", and the profiling command with `-p eml_jit`.
- Crate setup: `crates/eml_jit/Cargo.toml` has `autotests = false`, `[[test]] name = "integration" path = "tests/main.rs"` and `doctest = false`; `tests/main.rs` declares every moved file.
- `walk.rs` moves to `crates/eml_jit/src/walk.rs` (it holds `unsafe` reads). `image::one_producer` then scans `crates/eml_native/src`, `crates/eml_jit/src` and `crates/eml_aot/src` (the last once it exists).
- The unsafe-file list: `crates/eml_native/src/trust.rs` [V] moves to `eml_jit` and lists `eml_jit`'s files. `eml_native` relies on `#![forbid(unsafe_code)]`, which replaces `#![deny(unsafe_code)]` at `crates/eml_native/src/lib.rs:5` [V].
- Criteria:
  - GP (with `-p eml_jit`) and GX.
  - `grep -c '^#!\[forbid(unsafe_code)\]' crates/eml_native/src/lib.rs` prints 1.
  - `grep -rnw unsafe crates/eml_native/src | grep -vE ':[0-9]+:\s*//'` prints nothing; comments such as `lower/c.rs:291` [V] are allowed.
  - `grep -rn 'cranelift_jit\|cranelift_native' crates/eml_native/src` prints nothing.
  - crate-graph:
    - the EDGES row `eml_jit: eml_cabi eml_extern eml_lir eml_native eml_runtime`;
    - the rows `eml_cli` and `eml_test_support` replace `eml_native` by `eml_jit` where they now use only the host;
    - the FEATURES rows `[eml_cli] run` and `[eml_test_support] run` change likewise;
    - `$TOOL` gains `eml_jit`;
    - the REEXPORTS rows follow their items: `crates/eml_native/src/lib.rs: pub use eml_runtime::image::Options;` moves to `crates/eml_jit/src/lib.rs` if `Options` is now named only by the host API; `crates/eml_native/src/mem.rs: pub use eml_heap::IoDriver;` moves with its users [V: both rows today]. The table is regenerated with `bash nix/crate-graph.sh`, and the commit lists the moved rows.
    - There is no `eml_aot` row or edge yet.
  - ci.yml: `-p eml_native` becomes `-p eml_jit` where the tests moved (the tree check :101, the prof job :169, :201, :207, the two asan steps :493-502 and the tsan step :572-575 that name `eml_native`) [V at M].
  - `grep -rn "eml_native" .github/workflows/ci.yml CLAUDE.md docs/implementation/testing.md`: the commit message lists each remaining hit as being about the code generator.
- Pitfalls: a likely split is (a) the `eml_jit` sources, with a temporary `eml_native` dev-dependency on `eml_jit` recorded in the tables, and (b) the test move. One commit is preferred.

**NA-20 = object.md U9.**
- Carries: D-S1-5, D-S1-17, D-S1-18 (K-A passed on all four targets, so every row stays as written: macOS minos 11.0 through the triple, the single leading `_` of Mach-O, `has_lse` on macOS only), G-S1-4, G-S1-6, G-S1-11, G-S1-12, and H-1 part 3. Needs crates.io.
- Docs:
  - native.md new 「AOTのobject」: symbols, linkage, the target table, `Imports`, the relocation rule, and the cost model of object.md section 2;
  - lir.md 「エンジンの約束」: the list at :1006 gains `eml_aot::object`;
  - status.md: fast mode only; aarch64's 128 MiB range, stated as a limit: K-A's optional veneer probe was not run, so a program whose code exceeds the direct-call range on aarch64 is untested (the 3.3 row "K-A aarch64 veneer probe");
  - architecture.md: `eml_aot`;
  - CLAUDE.md: the crate list.
- Crate setup: `autotests = false`, `tests/main.rs`, `#![forbid(unsafe_code)]`.
- Criteria:
  - `cargo nextest run -p eml_aot --no-tests fail` passes, with tests `symbols`, `relocations`, `image` (inline snapshot) and `clif`.
  - `symbols` asserts:
    - `eml_app` is defined and hidden, and is the only named data symbol;
    - the undefined set is the called entries, `eml_abi_<ID>`, the declared C symbols, and the names of `cranelift_module::default_libcall_names()` the program uses (seam S-5; the snapshot lists them; none are expected today [I: object.md's instruction census]);
    - no `eml_rt_audit_`, no exported symbol, no linker-directive section.
  - `grep -rnw unsafe crates/eml_aot/src | grep -vE ':[0-9]+:\s*//'` prints nothing.
  - The EDGES row `eml_aot: eml_lir eml_native`; `$TOOL` gains `eml_aot`; `image::one_producer` also scans `crates/eml_aot/src`.
  - `Cargo.lock` gains `cranelift-object 0.138.1`, `object 0.40.x` and `crc32fast`, and only their dependencies.
- Pitfalls: `eml_cli` does not depend on `eml_aot` yet; host target only.

**NA-21 = build.md S3-U3.**
- Carries:
  - D-S3-17 and D-S3-18 (checks 1-3, including the twin crate-set check), A3 of S3, G-S3-11;
  - AS10's `--all-features` std run;
  - `nix/crate-patterns.sh` (moves `$TOOL`, `$TLS`, `$GUI`; `nix/crate-graph.sh` sources it);
  - `nix/variants.sh` (the one array of variants; sourced by `third-party-licenses.sh` now, and by `runtime.sh` (NA-23) and `dist-check.sh` (NA-31)).
- Docs: distribution.md 「他者のクレートのライセンス」 (including the twin check's answer); architecture.md 「外部 crate」.
- Criteria:
  - GL.
  - `grep -c rustls licenses/runtime/base.md` prints 0.
  - `grep -c rustls licenses/runtime/tls.md` prints a number > 0.
  - `bash nix/crate-graph.sh --check` exits 0 after sourcing.
  - `grep -rln 'tls+gui' nix flake.nix .github` prints `nix/variants.sh` only.
- Pitfalls: `RUSTC_BOOTSTRAP=1`, the `windows-link` clarify, and the toolchain equality check (build.md D-S3-17).

**NA-22 = build.md S3-U2.**
- Carries:
  - D-S3-3, D-S3-5, D-S3-8 (including `build/stack.rs`, which `crates/eml_cli/build.rs` `include!`s), D-S3-9 (`resolve` only);
  - D-S3-10, calling `eml_clink::link_overrides` on the `--link` pairs and then `eml_clink::library_order` (which applies the overrides and drops duplicates itself, so `library_args` maps its result to arguments only);
  - D-S3-13, D-S3-14, G-S3-1, G-S3-3, G-S3-6;
  - the ELF argv row of D-S3-8 gains `-Wl,--exclude-libs,<file name of the runtime archive>` (the name, not the path; not `ALL`, which would also hide the user's static libraries; AM-8 item 5), and the `plan()` snapshots for Linux show it;
  - D-S3-8's argv as written: K-A found no row a linker refused (the macOS `-Wl,-stack_size,0x4000000` and the Windows `/STACK:8388608` rows were accepted; the Windows console exe had `SizeOfStackReserve` 0x800000 and subsystem 3);
  - the manifest lines in the `plan()` snapshots, from the spikes: Windows (K-C passed, hybrid CRT; A8) `kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib synchronization.lib /defaultlib:libcmt`, then `link /NODEFAULTLIB:libucrt.lib` and `link ucrt.lib`; Linux `gui` (K-D) the normalized list `-l:libQt6Widgets.so.6 -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -l:libstdc++.so.6 -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc`; Linux `base`/`tls` `-lgcc_s -lutil -lrt -lpthread -lm -ldl -lc`; macOS `base` `-liconv`, `tls` with `-framework Security -framework CoreFoundation` first, `gui` (K-E, from `eml_runtime --features gui-native`) `-framework AppKit -framework Foundation -framework CoreFoundation -lobjc -framework Foundation -liconv` (rustc's `-lSystem -lc -lm` are dropped on macOS: the NA-28 block, b10). Whether the macOS and Windows `gui` lines miss a framework or library (AS6) is not settled; NA-26 and NA-27 check it.
- The runtime-dir API (seam S-6):
  - `pub fn runtime_dir(exe: &Path) -> PathBuf`: `EML_RUNTIME_DIR` if set, else `{parent of exe}/../lib/eml/runtime`;
  - `Runtime::open(dir: &Path, variant) -> Result<Runtime, Error>`: the manifest, the archive and the checks;
  - `Runtime::locate(variant)` = `Runtime::open(&runtime_dir(&canonicalize(current_exe()?)), variant)`.

  The rule is still D-S3-13's two branches, written once.
- Docs:
  - new docs/spec/build.md: 「プロファイルと変種」, 「リンクの引数」, 「利用者のライブラリ」 (including the declarer's two promises of D-S3-10), 「実行系のディレクトリ」, 「manifest」. 「利用者のライブラリ」 states AM-8: the reserved names and class P by rule with a pointer to native.md 「実行系のライブラリ」 for the names; eml's statement for class P and the differences from `eml run` (AM-8 items 2 and 3), including that a Windows API name calls the same DLL function; the declarer's promise 1 (declarations and linked libraries: the shared-library case and the strong static definition) and promise 2 in its reduced form (a static library or object on the link line neither defines nor references a reserved name); the `--exclude-libs` argument and its reason; the link order and why it is not changed (AM-8 item 5);
  - docs/README.md: rows in 「読む順」 and 「文書の地図」.
- Criteria:
  - GL (`cranelift-object`, `object` and `crc32fast` enter the tool's notice) and GX.
  - `crates/eml_cli/tests/main.rs` declares `mod build;`.
  - `cargo nextest run -p eml_cli --no-tests fail -E 'test(/^build::/)'` passes, including `build::the_variant_names_are_the_scripts`.
  - `grep -rn 'stack_size\|/STACK' crates/eml_cli/build.rs crates/eml_cli/src` hits `src/build/stack.rs` only.
  - `grep -rn 'unsafe\|eml_prof' crates/eml_cli/src/build` prints nothing, and so does `grep -n 'cfg' crates/eml_cli/src/build/plan.rs crates/eml_cli/src/build/target.rs`.
  - EDGES `eml_cli` gains `eml_aot`, and FEATURES `[eml_cli] run` gains `"dep:eml_aot"`.
- Pitfalls: the arguments `eml` itself is linked with stay byte-identical (`cargo build -p eml_cli -vv 2>&1 | grep -c 'stack_size\|/STACK'` shows the same flag as before, on the host's OS).

**NA-23 = build.md S3-U4.**
- Carries: D-S3-15 (sourcing `nix/variants.sh`), D-S3-12, D-S2-2's command, D-S2-6, D-S2-18, G-S2-6, G-S3-10 and G-S3-13.
- From the spikes (3.3):
  - K-C passed (hybrid CRT), so A8 applies: this unit creates `.cargo/rtlib.toml` with D-S3-12's two lines, `runtime.sh`'s command carries `--config .cargo/rtlib.toml`, and every Windows manifest ends with `link /NODEFAULTLIB:libucrt.lib` and `link ucrt.lib`. K-C's skeleton (`spikes.md` 「K-C」) wrote exactly these lines.
  - The skeleton ran under `shell: bash` on `windows-2025` (AS13 holds), took the `abi` value with `grep -a -o 'eml_abi_[0-9a-f]\{16\}' | sort -u` on the archive (one match), and cargo accepted `--features ""` for `base` (AS12 holds: keep the flag).
  - K-D: every Linux token is in D-S3-15's table, identical for Qt 6.2.4 and 6.4.2, so the table stays as written; the soname link works in a fresh container with run-time packages only.
  - No `link` line is added for AS6 here: no `gui` app was linked on macOS or Windows by the spikes (NA-26, NA-27).
- Docs: distribution.md new 「配布物の配置」; testing.md 「よく使うコマンド」 (`bash nix/runtime.sh [--prof]`; rebuild after runtime changes, build.md H4).
- Criteria, in `nix develop` (the default shell, with Qt):
  - `bash nix/runtime.sh` exits 0.
  - `command ls target/lib/eml/runtime` prints `base gui tls tls+gui`.
  - For each variant `v`:
    - `head -5 target/lib/eml/runtime/$v/manifest | cut -d' ' -f1 | tr '\n' ' '` prints `format target variant abi archive `;
    - `grep -c '^link ' target/lib/eml/runtime/$v/manifest` prints at least 1.
  - `bash nix/runtime.sh --prof` does the same under `target/lib/eml/runtime-prof`.
  - `grep -rnE 'cargo +(rustc|build)[^|;&]*eml_rtlib' nix .github flake.nix` prints one line, in `nix/runtime.sh`.
  - `grep -n 'eml_rtlib' flake.nix .github/workflows/*.yml` prints nothing.
  - `grep -rln 'tls+gui' nix flake.nix .github` prints `nix/variants.sh` only.
  - `test -e .cargo/rtlib.toml` is true (K-C passed).
  - `nix shell nixpkgs#shellcheck -c shellcheck nix/runtime.sh nix/variants.sh` prints nothing.
  - Record, for NA-25's ELF lists: the defined unmangled globals (`nm -g --defined-only`) of each of the four archives. The `gui` and `tls+gui` ones were not taken by the spikes, so this record is their only x86_64 source before NA-25; the class summary goes into the commit message.
- Pitfalls: `--features ""` (AS12) was accepted by cargo in K-C; if a later cargo refuses it, omit the flag for `base`.

**NA-24 = build.md S3-U5: the first run of a built app.**
- Carries: D-S3-1, D-S3-2, D-S3-4, D-S3-7, D-S3-9, D-S3-11, D-S3-19, A2 of S3, G-S3-2 and G-S3-5.
- From the spikes: K-C's `find_msvc_tools::find_tool("x86_64-pc-windows-msvc", "link.exe")` (0.1.17) found `link.exe` with `Tool::env()` giving `LIB`, `PATH` and `INCLUDE`, without a developer prompt, so AS3 holds and D-S3-9 is as written. `Tool::env()` returns an iterator, not a slice (the spike's harness tripped on it). On Unix, `cc` from `PATH` worked on all three runners.
- The tool's exit rule is already D-S3-6's at M (97b43fb9); `build::Error` exits 2 under it and nothing else changes.
- Here `eml_rtlib::main` → `process::start` → `run_app` first executes. The unit's scope includes fixing what the smoke run finds in `process.rs` or `eml_rtlib`; hence the Fable review.
- Docs:
  - build.md 「コマンド」, 「リンカ」, 「誤りと終了コード」 (which cites native.md 「アプリの始まり」) and 「通知のコピー」;
  - architecture.md 「CLI と lib API」;
  - CLAUDE.md: Commands (`eml build`, `nix/runtime.sh`) and a topic row;
  - status.md: D-S3-10's differences (including the differences of AM-8 item 3) and build.md H12.
- Criteria:
  - GL (`find-msvc-tools`) and GX.
  - The layer (a) binary tests in `cli.rs` pass without `cc`.
  - Smoke in `nix develop .#base` on x86_64 Linux: `bash nix/runtime.sh && timeout 120 cargo run -q -p eml_cli -- build -o "$SCRATCH/hello" tests/ui/run/basics/hello.em && timeout 20 "$SCRATCH/hello"` prints the file's expected output and exits 0, and `cmp "$SCRATCH/hello-THIRD-PARTY-LICENSES.md" target/lib/eml/runtime/base/THIRD-PARTY-LICENSES-runtime.md` exits 0. The same holds for `tests/ui/run/ffi/libm_sqrt.em` [V: both files exist].
  - S-17's facts on x86_64 Linux, recorded in the commit message: `nm --defined-only "$SCRATCH/libm_sqrt" | grep -c ' [TtWw] sqrt$'` prints 1 (AM-8: with `--exclude-libs` the definition is local; the letter is not the point, the definition inside the executable is), and for `tests/ui/run/ffi/libm_strlen.em` built the same way the app runs with its expected output. If the first prints 0, AM-8's premise changed: report before committing.
  - `grep -rn 'unsafe\|eml_prof\|\bLinker::' crates/eml_cli/src/build` prints nothing (`\b` leaves `SystemLinker::` out; G-S3-2 forbids `eml_clink::Linker`).
  - FEATURES `[eml_cli] run` gains `"dep:find-msvc-tools"`.
- Pitfalls: step 5 (the linker is found) precedes code generation; the `--linker eml-no-such-linker` test proves it.

**NA-25 = build.md S3-U6, part a (a cut).**
- Carries: D-S3-20(b) `aot::library::*` = L-1..L-6 (runtime.md D-S2-19, the one copy of the table), and D-S3-21 steps 1-4 added to job `aot`. The nextest override for `test(/^aot::/)` is `slow-timeout = { period = "60s", terminate-after = 20 }`.
- Cut reason: three test families, each needing a green four-runner run. The start's cross-target behaviour (part b) must be reviewed apart.
- The four `test` runners' run of S3-U5's tests (build.md section 9) uses `cargo nextest run -p eml_cli --no-tests fail -E 'test(/^build::/) | test(/^cli::build::/)'`: NA-24's binary-level tests are named `cli::build::*`.
- How the tests find the runtime dir (seam S-6): every `aot::` test computes `dir = eml_cli::build::runtime_dir(&canonicalize(env!("CARGO_BIN_EXE_eml")))`, the same rule `eml build` applies to itself, and reads archives through `Runtime::open(&dir, variant)` (manifest → archive path). The twin dir is `dir.with_file_name("runtime-prof")`. Job `aot` runs `bash nix/runtime.sh`, and on unix `--prof`, before nextest. A missing dir fails the test with the command in its message; it does not skip.
- L-1's lists (seam S-7):
  - ELF: K-B's `base` and `tls` lists (x86_64 and aarch64); the x86_64 lists of all four variants from this unit's own local `nix/runtime.sh` run (NA-23's commit message holds only a class summary). The spikes did not collect the Linux `gui` archives' globals, and NA-23 builds on x86_64 only, so this unit collects the aarch64 `gui` and `tls+gui` lists from the first run of job `aot` on `ubuntu-24.04-arm` (an L-1 failure there prints the names outside the list) and writes them in the same commit;
  - Mach-O: K-B (`base`, `tls`) and K-E (`gui`, taken from `eml_runtime --features gui-native` as a staticlib);
  - COFF: K-B (`base`, `tls`; the default and `+crt-static` builds are identical) and K-C (`gui`);
  - `tls+gui` is the union of the `tls` and `gui` lists.

  The sources are the raw files under `/home/arakaki/.cache/eml-tmp/spike-records*/` (`kb-*/lib-{base,tls}-globals.txt`, `kc-windows-2025/*-globals.txt`, `ke-macos-15/gui-native-globals.txt`) when present; otherwise, and for anything still missing (aarch64 Linux `gui`; `tls+gui` on Mach-O and COFF), the first run of job `aot`, where an L-1 failure prints the names outside the constants. The raw files are not committed.

  L-1 follows AM-8 item 6. It reads each archive with the `object` crate, takes the defined global symbols, drops the mangled names (`_Z*`, `_R*`, `?*`), strips one leading `_` on Mach-O, and requires every name to match exactly one of three groups:
  - `RESERVED`: `main`, `rust_eh_personality`, `eml_abi_*`, the entries (`eml_x_*`, `eml_rt_*` without `eml_rt_audit_*`, `eml_fatal`), and in the Linux `gui` variants `eml_gui$cxxbridge1$*`;
  - `PLATFORM[format]`, exact names plus two structural rules:
    - the math names, exactly: ELF 74 (`cbrt`, `cbrtf`, and `ceil copysign fabs fdim floor fma fmax fmaximum fmaximum_num fmin fminimum fminimum_num fmod rint round roundeven sqrt trunc` with their `f`, `f16`, `f128` forms); Mach-O 46 (the `f16`/`f128` forms of the first thirteen, and `roundeven`, `fmaximum`, `fminimum`, `fmaximum_num`, `fminimum_num` in all four forms); COFF 48 (the Mach-O set plus `lgamma_r`, `lgammaf_r`);
    - `__*` (rule);
    - Mach-O: `atomic_flag_clear`, `atomic_flag_clear_explicit`, `atomic_flag_test_and_set`, `atomic_flag_test_and_set_explicit`, `atomic_signal_fence`, `atomic_thread_fence`;
    - COFF: every symbol of an archive member that is a short import object, provided the member's DLL is in the constant `SYSTEM_DLLS` (rule; the 37 DLLs the raw lists' `__IMPORT_DESCRIPTOR_*` names give). An import member is recognised by its member, not by a `__imp_` twin: rustc also emits `__imp_` twins for `anon.*` names;
    - COFF `tls`: `fprintf`, `snprintf`, `sscanf`, `vsnprintf`, `time`, `_vfprintf_l`, `_vsscanf_l`, `gai_strerrorA`, `RtlSecureZeroMemory`;
  - internal: `eml_extern::c_symbol(name)` is `Err(Reserved)` and the name is not in `RESERVED`; on COFF, the `<n>` of `.weak.<n>.default…` must itself be a defined name of the archive.

  Applied (NA-25 review): the internal group is `eml_extern::internal_c_symbol(name)` (the literal rule fails on COFF's `.weak.<n>.default.__real@…`, which `c_symbol` calls `Malformed`, and puts `__rust_*` in two groups); `__rust_*` is eml's own (AM-8 item 1), in `RESERVED` and outside the `__*` rule, and native.md says so; every name of an import member, `__imp_*` included, is class P only when its DLL is in `SYSTEM_DLLS`. L-2 deviates from D-S2-19's wording in this new test (no existing test changes): it matches `Checked` and `TestDriver` as identifiers, by the mangling's length prefix (`7Checked`, `10TestDriver`, no digit before) or, for legacy's unprefixed forms, between start/`.`/`$` and `.`/`$`/end, because the substring rule refused legitimate API names such as windows-rs `IToggleButton::SetIsChecked` in the Windows `gui` archive. NA-26's P-13 uses a plain substring check (safe for a console hello, which links no WinUI code) or this same matcher, never a looser one. The first CI run found the COFF `base` archive importing `RtlGetSystemGlobalData` from `ntdllk.dll` (a DLL Microsoft's documentation does not name; the function is in Ntdll.dll) and six `api-ms-win-core-sysinfo-*` functions, all raw-dylib members of windows-sys's `Win32_System_SystemInformation`; ruled (c): eml_io declares `GlobalMemoryStatusEx` from kernel32 itself and drops that feature, and the members leave the archive.

  Added after NA-27 (CI 48999555670, `aot::link::quiet` on windows-2025): on COFF, L-1 also requires that no archive member's `.drectve` section holds an export directive (a whitespace-separated token starting `/EXPORT:` or `-export:`, case-insensitive); a failure prints the member and the directive. The ordinary test `aot::library::export_directives_are_found_in_any_case` pins the token rule. See the NA-27 block for the cause and the fix.

  A name outside the three groups fails L-1 with the names printed, and is classified by AM-8 item 6; the math names are never matched by a wildcard. A new internal family changes `c_symbol`'s table, its unit test and the two spec sections (native.md 「実行系のライブラリ」, declarations.md 「Cの名前の規則」) in one commit. This unit also adds the CI-test sentence and its link to testing.md 「組んだアプリのテスト」 at the end of native.md 「実行系のライブラリ」.
- K-C's bash skeleton ran under `shell: bash` on `windows-2025`, so the job's steps need no bash by path (AS13 holds).
- Docs: testing.md new 「組んだアプリのテスト」, and 「CI」 (job `aot`).
- Criteria:
  - `crates/eml_cli/tests/main.rs` declares `mod aot;`.
  - No class constant of any format matches `ilogb`, `cos` or `strlen` (the names NA-27's and NA-24's checks rely on), nor `htonl` by name (it is matched only as an import member on COFF).
  - Locally `bash nix/runtime.sh && bash nix/runtime.sh --prof && cargo nextest run -p eml_cli --run-ignored only --no-tests fail -E 'test(/^aot::library::/)'` passes.
  - actionlint on `ci.yml` prints nothing.
  - CI: job `aot` is green on the four runners. The cold duration of the step `bash nix/runtime.sh` per runner goes in the commit message (NA-29's input).

**NA-26 = build.md S3-U6, part b.**
- Carries: `aot::app::*` = P-1..P-13 with runtime.md section 6's thresholds (the one copy of the table). The programs are in `crates/eml_cli/tests/aot/*.em`.
- This is the first run of the start on macOS, Windows and aarch64 Linux. The scope includes fixes in `eml_runtime::process`, `eml_io::process` and `eml_rtlib`; Fable reviews them when they change.
- Criteria:
  - Locally `cargo nextest run -p eml_cli --run-ignored only --no-tests fail -E 'test(/^aot::app::/)'` passes (the Linux rows).
  - CI `aot` is green on four runners.
  - N of P-7/P-8 is one constant.
  - P-12 starts the app the way K-C-1 found: PowerShell `Start-Process -FilePath <exe> -Wait -PassThru`, with no console and no redirection, and reads `.ExitCode` (K-C-1 (b) exited 7 this way).
  - AS6 on Windows: P-12's `gui`-profile program is the first `gui` app linked on Windows. If the link reports an unresolved symbol of a system library that the `gui` manifest's `link` lines miss, the remedy is 3.3's AS6 row: fixed `link` lines for that target in `nix/runtime.sh` (NA-23's file), added in this unit. The commit message records the outcome either way.
- Pitfalls: a P-test is never weakened (stop 4).

**NA-27 = build.md S3-U6, part c.**
- Carries:
  - `aot::link::*`: entries by address on all four targets (K-B showed the linker drops unreferenced wrappers on each, so no target is excluded and no dead-strip roadmap entry is needed); the positive control; dynamic linking; format facts; size; the notice; the C call tests (AM-8):
    - `libm_sqrt` builds and runs like `eml run` on all four targets, and on ELF `sqrt` is a defined symbol of the executable, by any binding, local included (this pins the spec's sentence for a class P math name; if it fails, the docs of NA-14 and NA-22 change with it);
    - a new program `crates/eml_cli/tests/aot/libm_ilogb.em` (the same three `link` items; `extern "C" pure ilogb`; prints `ilogb 8.0` = 3) builds and runs like `eml run` on all four targets, and `ilogb` is imported from a shared library: an undefined dynamic symbol on ELF, an undefined symbol bound to a dylib on Mach-O, a name in the import table on Windows. Control: hello's executable does not import `ilogb`, so the import comes from the program's call;
    - Windows only, a class P import name: a new program `crates/eml_cli/tests/aot/win_htonl.em` (`link on windows "ws2_32"`; `extern "C" pure htonl : Int as int32_t -> Int as int32_t`, written in the syntax `libm_sqrt.em` uses and checked against the type table; prints `htonl 1` = 16777216) builds and runs like `eml run`, and the executable's import table has `htonl` from `WS2_32.dll`. This pins AM-8's sentence that a Windows API name calls the same DLL function in both. The base archive defines `htonl` as an import member (K-B's list);
    - ELF only: for the built `libm_sqrt` app and one `gui` app, no name in the executable's dynamic symbol table that is defined there is a defined global of the runtime archive (this pins `--exclude-libs`, AM-8 item 5);
    - unix only, a user library proper: the test compiles a one-function C file (`crates/eml_cli/tests/aot/user.c`, `int user_answer(void)`) to a shared library in its temporary directory with the same `cc` the link uses, builds a program that declares it under `link "user"` with `--link user=<absolute path>`, and requires the app's output and that the executable needs that path (`DT_NEEDED` or `LC_LOAD_DYLIB`). This is the only test in which `{libraries}`, not `{runtime_args}`, satisfies a symbol: libm is in the manifest's own line on Linux and macOS, and `ucrtbase` is dropped on Windows (D-S3-10). Windows has no such test (it would need `cl.exe`); the commit message says so;
  - `nix/gui-link-check.sh`;
  - D-S3-21 step 5.
- After NA-27 (CI 48999555670): `aot::link::quiet` failed on windows-2025 because link.exe wrote `tls_client.lib` and `tls_client.exp`: aws-lc's bundled jitterentropy declares `jent_*` `__declspec(dllexport)` on `_WIN32` unless `JENT_PRIVATE_COMPILE` is defined, so its objects carry `/EXPORT:aws_lc_0_*_jent_*` in `.drectve` and the exe got an export table, against build.md (no target exports anything; the two-file contract of 「通知のコピー」). `JENT_PRIVATE_COMPILE` cannot be used: it defines `JENT_PRIVATE_STATIC` as `static`, and the jitterentropy sources and `tree_drbg_jitter_entropy.c` call `jent_*` across files. So `.cargo/rtlib.toml` sets `AWS_LC_SYS_NO_JITTER_ENTROPY_{x86_64,aarch64}_pc_windows_msvc = "1"` in `[env]` (a path `nix/runtime.sh`'s env refusal permits; aws-lc-sys names it in `rerun-if-env-changed`, and cargo tracks `[env]` values there, so a cached aws-lc build is redone). aws-lc then seeds from the OS RNG with RDRAND/RNDR as the second source; `eml run` keeps jitter entropy. New: L-1's COFF `.drectve` check (NA-25 block), `aot::link::no_exports` (Windows: no export data directory, no `.lib`/`.exp` beside the exe). `quiet` unchanged. docs: build.md 「利用者のライブラリ」 (the COFF sentence), native.md 「実行系のライブラリ」, stdlib.md 「`Std.Tls`」, testing.md 「組んだアプリのテスト」.
- `nix/gui-link-check.sh` is the first check of a real `gui` app's Qt references without development packages. K-D's probe reached no Qt symbol: its as-needed link proved only that the `-l:` sonames resolve, and its `--no-as-needed` link that the run-time packages satisfy `ldd`. The script links a `tests/ui/run/gui` program, whose object does reference the toolkit, so its link and `ldd` are what K-D could not show. NA-31's `dist-check.sh` repeats the `gui` link in the release container.
- AS6 on macOS (and on Windows if NA-26 did not settle it): the dynamic-linking test links the first `gui` app on macOS. If the link reports an unresolved symbol of a framework or library that the `gui` manifest's `link` lines miss, the remedy is 3.3's AS6 row: fixed `link` lines for that target in `nix/runtime.sh`, added in this unit. The commit message records the outcome either way.
- Docs: testing.md 「組んだアプリのテスト」; benchmarks.md (the loaded sizes).
- Criteria:
  - Locally `cargo nextest run -p eml_cli --run-ignored only --no-tests fail -E 'test(/^aot::link::/)'` passes.
  - CI `aot` is green, including the `ubuntu-24.04` docker step.
  - The size constants are the measured values × 1.25, rounded up to 64 KiB.
- Pitfalls: no `eml_x_Tls`/`eml_x_Gui` name pattern is used (G-S3-9; amendment AM-1).

**NA-28 = build.md S3-U7.**
- Carries: D-S3-20(c) and G-S3-8.
- `CHECKED_ONLY` is filled once from a checked run of the `run-fail` candidates. The commit also writes the list into 5(d) of this file. `aot::run_fail` fails, and never skips, when `fast_mode_reports` disagrees with a file's membership.
- Docs: testing.md 「組んだアプリのテスト」 (the scope rules, per-category times per runner).
- Recorded at NA-28 (CI 48990837950 and the NA-28 review):
  - `aot::run::<category>` exists for each `run/` category that has files in the scope (31; none for `gui`, `tls`, `http`), not for every directory; the scope test checks the list and that each such category has a file that also runs on Windows (`included > windows`).
  - `EML_UI_FILTER` is the one documented exception to G-S3-8: a manual debugging knob that narrows the files by path substring (a test with no match runs nothing and passes); CI never sets it.
  - macOS manifests: `nix/runtime.sh` drops `-lSystem`, `-lc` and `-lm` from rustc's native-static-libs, because the SDK's `libc.tbd` and `libm.tbd` name libSystem and the clang driver always links `-lSystem`. With them, every macOS `eml build` printed `ld: warning: ignoring duplicate libraries: '-lSystem'` (and `'-lm'` for a program with `link on macos "m"`), which layer (c) caught as stderr. `aot::link::quiet` pins an empty `eml build` stderr for hello and a `gui` program on every target. docs: distribution.md 「配布物の配置」, build.md (the `link` key).
  - After NA-28 (review NA-28 r2): `plan()` drops a user `-l` argument (not the name after `-framework`) that equals a manifest `link` argument, and on macOS `-lSystem`, which the driver adds; ld64 warns on any repeated `-l` (`link on macos "iconv"`, `"objc"` under `gui`, `"System"`). New snapshots `build::plan_drops_libraries_the_link_has`; existing ones unchanged. docs: build.md 「利用者のライブラリ」. `aot::link::quiet` also builds `tls_client` (the `tls` manifest). The `EML_UI_FILTER` guard of the layer checks the filter against the names it filters (the files `aot::run*` run), not every UI path.
- Criteria:
  - The ordinary test `build::the_end_to_end_scope_matches_its_table` passes.
  - GT.
  - CI `aot` is green with `aot::run::*` and `aot::run_fail`.
  - `EXCLUDED` equals 5(d)'s list (empty unless amended), and `CHECKED_ONLY` equals 5(d)'s list as this commit writes it.
  - A category over 10 min on a runner is split in this unit.

**NA-29 = runtime.md U9.**
- Carries: D-S2-3, and the re-measurement of the size constants when the profile changes.
- Docs: benchmarks.md (the candidate table and the chosen values).
- Criteria:
  - The table is in benchmarks.md, and `[profile.rtlib]` holds the chosen values.
  - If the values changed, NA-27's size constants are re-measured in this commit and CI `aot` is green.
  - The candidates are measured locally (x86_64 Linux). The 15-minute rule uses NA-25's cold step times, plus one more cold CI run if the values changed (seam S-8).
- Applied (NA-29 review): deviates from D-S2-3's wording "within 2% wall time on every row". The 50 `bench/*.em` rows are compared by valgrind instruction count (`Ir`, whole process, `EML_WORKERS=1`); the script rows by the median of 7 interleaved wall runs. The bench apps run 2-8 ms, and wall time there cannot resolve 2%: `fib` moved +5.8% in wall time at +0.02% in count, and fat/1/2 exceeds 2% in wall time on 16 rows against 1 in count. fat/1/2 is smaller (hello 951,312 < 975,888 bytes) and no slower on any script row, so keeping fat/1/3 hinges on its one count row, `par_map` +5.09%.

**NA-30 = build.md S3-U8a.**
- Carries: D-S3-16, D-S3-13, G-S3-10, and AS11/K-F. K-F passed (`current_exe`'s parent is `$out/bin` both directly and through a symlink, under wrapQtAppsHook's wrapper), so AS11 holds: the wrapper does not set `EML_RUNTIME_DIR`.
- Docs: distribution.md 「配布物の配置」; architecture.md 「リポジトリ」.
- Criteria:
  - `nix build -L` passes, including the install check (build and run hello through the wrapper and through a symlink).
  - `nix build .#eml-prof -o result-prof` passes.
  - `find -L result \( -name 'libQt6*' -o -name 'runtime-prof' \) | wc -l` prints 0.
  - CI `nix-build` is green.
- Applied (NA-30 review): beyond D-S3-21's "gains only D-S3-16's install check", job `nix-build`'s file check also covers `result-prof` and refuses `runtime-prof` (G-S3-10's "no distribution contains `runtime-prof`", checked on both packages). The flake keeps `lib/eml/runtime` out of the fixupPhase strip (`stripDebugList = [ "bin" ]`) and both install checks compare the archives' hashes with what `dist.sh` installed; its `src` drops `target/` and `result*`; dist.sh refuses runtime.sh's four variables and a non-empty PREFIX up front.

**NA-31 = build.md S3-U8b.**
- Carries: D-S3-22; D-S3-23 per K-E; the texts of A5, A7, A8 and A9; G-S3-12. `nix/dist-check.sh` takes the variant directories from `nix/variants.sh`.
- K-E gave outcome R: the copies signed ad hoc with `--options runtime` ran hello and `libm_sqrt` with and without `nix/eml.entitlements`, so an ad-hoc signature does not enforce the hardened runtime. The decision (the hardened runtime plus the two entitlements) stands and is recorded as untested: distribution.md 「macOSの署名と公証」 says it works without entitlements under an ad-hoc signature and is untested under a Developer ID signature, and NA-33 rewrites the roadmap item with D-S3-23's outcome-R text (A9). The release workflow's signing step is as D-S3-22 and D-S3-23 write it.
- K-C passed, so A8's text applies (no fallback): distribution.md 「動かすのに要るもの」 says built Windows apps need no Visual C++ redistributable.
- The `gui` link in `dist-check.sh` (in the fresh Linux container with `gcc libc6-dev libqt6widgets6` only) is, with NA-27's `gui-link-check.sh`, what exercises a real `gui` app's Qt references without development packages (K-D's probe did not).
- Docs: distribution.md new 「リリース」, 「macOSの署名と公証」 and 「動かすのに要るもの」, and 「AOTの出力」 rewritten; testing.md 「CI」.
- Criteria:
  - actionlint on `ci.yml` and `release.yml` prints nothing.
  - A dry run through the PR trigger (the draft PR `plan/native-aot` → `main`, approved by R6) ends with four artifacts `eml-0.1.0-dev.<sha>-<triple>.{tar.xz,zip}`, each having passed `dist-check.sh`.
  - `gh release list` is unchanged.
  - `grep -n 'eml_rtlib\|runtime.sh --prof' flake.nix nix/dist.sh .github/workflows/release.yml` prints nothing.
  - `grep -rln 'tls+gui' nix flake.nix .github` prints `nix/variants.sh` only.
  - Actions are pinned by SHA, and the container by digest.
- Applied (NA-31 review): beyond D-S3-22's PR `paths`, the trigger also names `nix/variants.sh` (sourced by `runtime.sh` and `dist-check.sh`), `licenses/runtime/**` (the notices in the archives) and `rust-toolchain.toml`, since each changes the archives. The signing step gives the certificate secrets only to tag pushes and `workflow_dispatch`; a pull request always signs ad hoc, so the PR dry run never uses secrets, and D-S3-23's revisit ("the first release dry run that has a Developer ID certificate") is a `workflow_dispatch`. An `if: always()` step deletes the temporary keychain and restores the keychain search list; the sign step's trap removes the key files. `security` takes the keychain and P12 passwords only as arguments; the keychain password is random per run. The publish job downloads with `skip-decompress: true` (download-artifact v8 would unzip the Windows `.zip`) and counts regular files.

**NA-32 = build.md S3-U10.**
- Carries: D-S3-24.
- Docs: benchmarks.md 「今の数値」: the new AOT-vs-JIT table.
- Criteria: `bench/aot.sh` runs on Linux under valgrind, and every row with app Ir > 1.02 × the JIT's run part has its cause written under the table.
- Applied (NA-32 review): deviates from D-S3-24's "with the loaded sizes of D-S3-20": the table has no size column and points at 「組んだアプリの大きさ」 (D-S3-20 defines sizes for `hello.em` only). S1's cost model predicted no row above 1.02; three causes were measured and are written in benchmarks.md and native.md 「AOTのobject」: the app's fixed startup (395,873 Ir), +4 Ir per entry call with the unwind cleanup (the static archive's local-dynamic TLS access, `__tls_get_addr`, forces r14/r15 saves; `eml` reads `%fs:` directly), and the baseline-SSE2 object against the JIT's AVX (`mandelbrot` +4.8%).

**NA-33 = Close (+ build.md S3-U9).** See 6.2.

---

## 2. The order

Linear: NA-0, NA-S, NA-9 … NA-33 as numbered, with checkpoints CP-2 after NA-14, CP-3 after NA-20, CP-4 after NA-24 and CP-5 after NA-32. The `native-process` stage, with its CP-1, comes before NA-S.

NA-0 may run while `native-process` is being executed: it works on a throwaway branch and changes nothing on `main` or on either stage branch. NA-S needs both NA-0's record and `native-process` closed.

Reasons where the designs gave partial orders:
- NA-0 comes before NA-S: the plan rewritten at NA-S carries the outcomes.
- object.md U1-U4 (NA-9..NA-12) come next, then runtime.md U7/U8 (NA-13, NA-14). Those need only `App`, `abi::MARK` and the exports.
- object.md U5-U9 (NA-15..NA-20) are contiguous; `eml_aot` comes after the split.
- NA-21 comes before NA-22: NA-22 is the first change to the tool's registry graph.
- NA-23 comes before NA-24: the first app run needs a runtime dir.
- NA-25..NA-28 follow the layer order. NA-29 needs the app tests and the cold times. NA-30 and NA-31 come after NA-29, because the release ships the final profile. NA-32 comes after NA-29.

Shared files:

| file | created by | edited by |
|---|---|---|
| `.cargo/rtlib.toml` | NA-23 (K-C passed) | none (`release.yml`'s PR paths name it, NA-31) |
| `nix/runtime.sh` | NA-23 | NA-26 or NA-27 only if AS6 shows a missing framework or library (fixed `link` lines) |
| `nix/variants.sh` | NA-21 | none (sourced by NA-21's script, NA-23, NA-31) |
| `nix/crate-patterns.sh` | NA-21 | — |
| `nix/crate-graph.sh` tables | exists | NA-14 (`eml_rtlib` rows, closure lines, source check), NA-15 (edge), NA-19 (`eml_jit` row; `eml_cli`/`eml_test_support` rows and features; `$TOOL`; REEXPORTS), NA-20 (`eml_aot` row; `$TOOL`), NA-21 (sourcing), NA-22 (`eml_cli` edge and the `run` feature), NA-24 (the `run` feature) |
| `ci.yml` job `aot` | NA-14 (the `abi::` steps) | NA-25 (runtime dir steps, nextest), NA-27 (docker step); NA-19 edits other jobs; NA-30 edits `nix-build` |
| `.config/nextest.toml` | exists | NA-25, NA-28 (splits) |
| `crates/eml_cli/src/main.rs` | exists | NA-24 |
| `crates/eml_cli/build.rs` | exists | NA-22 (`include!` of `build/stack.rs`) |
| `crates/eml_cli/tests/main.rs` | exists | NA-22 (`mod build`), NA-25 (`mod aot`) |
| `surface.rs` | exists | NA-11, NA-13, NA-15, NA-19 |
| `release.yml` | NA-31 | — |
| `docs/spec/build.md` | NA-22 | NA-24 |
| `crates/eml_cli/tests/aot.rs` | NA-25 | NA-26, NA-27, NA-28 |

Parallel in principle (still run linearly): NA-21 ∥ NA-15..NA-20; NA-22 ∥ NA-23; NA-30 ∥ NA-25..NA-28; NA-32 ∥ NA-30/31.

---

## 3. The spike run NA-0

Done. NA-0 ran on `spike/native-aot` (cut from ca47ddd5; commits fdcce5e6, 0db0a6c6, 2d1f5e94), in CI runs 48835231445, 48837575951 and 48839412151, and K-F locally. The record is `docs/plans/2026-12-11-native-aot/spikes.md`; the branch is deleted. 3.1 and 3.2 are kept as the record of what was asked; 3.3 ends with the rows that apply.

### 3.1 What is built

- **The branch:** throwaway `spike/native-aot`, cut from ca47ddd5 (the K-B patches apply there [V: `git apply --check`]), independent of `native-process`'s progress. It is never merged and is deleted after the record is taken.
- **Sources:**
  - The appendix files `docs/plans/2026-12-11-native-aot/spike/k-a/{Cargo.toml,main.c,src/main.rs}` and `spike/k-b/{entries.patch,profile.patch,eml_rtlib/Cargo.toml,eml_rtlib/src/lib.rs,ref-fatal.c,ref-tls.c}`, committed by `Start native-process`.
  - On the spike branch, `spike/k-a/` is copied as is (its own `[workspace]`; the lock is generated on the runner). `entries.patch` and `profile.patch` are applied to the workspace, and `spike/k-b/eml_rtlib/` is copied to `crates/eml_rtlib/`.
- **K-A extensions** (object.md section 6):
  - the D-S1-18 row per runner instead of `cranelift_native`;
  - `atomic_rmw add`;
  - symbols of 1024 and 4096 bytes;
  - anonymous data objects with relocations of every kind D-S1-7 uses;
  - a Rust checker staticlib providing `main` in place of `main.c` on Windows;
  - D-S3-8's argv with the stack rows;
  - the linker found as D-S3-9 says.
- **K-B-1** (runtime.md section 6): every runner links a trivial second Rust staticlib after the probe library, in the executable that references `eml_fatal`. Record the linker's exit code, the first duplicate-symbol line on failure, and on success whether the executable runs and exits 0.
- **K-C, K-D, K-E, K-F** have no sources yet. NA-0 writes them from build.md section 6's spike table (and runtime.md section 6's K-C-1). They live only on the spike branch and in the scratchpad, and `spikes.md` records what was run.
- **`.github/workflows/spike.yml`:**
  - `on: push: branches: [spike/native-aot]`. ci.yml triggers only on a push to `main`, `pull_request` and `workflow_dispatch` [V: ci.yml:4-8], and a workflow that is not on the default branch cannot be dispatched.
  - `permissions: contents: read`; `defaults.run.shell: bash`.
  - Actions are pinned by SHA (checkout and rust-cache as in ci.yml; `actions/upload-artifact`'s SHA resolved at execution). The toolchain comes from `rust-toolchain.toml`.
  - Jobs upload `records/<spike>-<os>/`:
    - `ka` × `ubuntu-24.04`, `ubuntu-24.04-arm`, `macos-15`, `windows-2025`;
    - `kb` × the same four: the no-feature and `tls` libraries; three executables each, the C refs compiled by `cc` (on Windows `cl` from the Build Tools); `nm` on unix and `/MAP` on Windows; plus K-B-1;
    - `kc` on `windows-2025`: the CRT built twice; `find_tool`; console and gui links; `dumpbin /imports`; K-C-1 (a) and (b); the `runtime.sh` skeleton under bash; the `gui-native` staticlib's globals;
    - `kd` × `ubuntu-24.04`, `ubuntu-24.04-arm`: docker `ubuntu:22.04` Qt 6.2.4 tokens; the runner's Qt 6.4.2 tokens; a link in a fresh container, then `ldd`;
    - `ke` on `macos-15`: `eml` built from ca47ddd5; ad-hoc `codesign --options runtime` with and without the entitlements; hello and `tests/ui/run/ffi/libm_sqrt.em`; the `gui-native` staticlib's tokens and globals.
- **K-F** runs locally (x86_64 Linux, a throwaway flake outside the repository).

### 3.2 Pass criteria

The criteria are object.md section 6 (K-A, K-B), build.md section 6 (K-C..K-F) and runtime.md section 6 (K-C-1, K-B-1). In short:
- **K-A:** exit 0; stdout `dtor ok` and `4618`; no GOT relocation, and no absolute relocation in a code section; macOS minos 11.0.
- **K-B:** for the no-feature library, 0 `aws_lc`, 0 `rustls` and 0 `Checked` symbols, and unreferenced entries absent by address. `TestDriver` is present at ca47ddd5 and is not a K-B criterion (NP-4 removes it).
- **K-B-1:** recorded; it decides nothing.
- **K-C:** exit 0; the hybrid exe imports no `VCRUNTIME140*.dll` and imports the UCRT; `SizeOfStackReserve` 8388608; K-C-1 (a) and (b) exit 7.
- **K-D:** every token is in D-S3-15's table; the link exits 0; `ldd` has no `not found`.
- **K-E:** outcome P.
- **K-F:** the parent is `$out/bin` both ways.

### 3.3 Decision table

Any outcome not in this table means **stop**.

| spike / measured outcome | applies | units changed | stop? |
|---|---|---|---|
| K-A all criteria pass on all four | D-S1-18 as written | — | no |
| K-A fails (link, run or stdout) on one target T | T would leave D-S1-18 | NA-20, NA-22, NA-25..28, NA-31 | **yes** (moves the four-target floor) |
| K-A fails everywhere, or the data relocations are wrong anywhere | A3's fallback (serializer) | NA-16/17 | **yes** |
| K-A anonymous data fails on T while named `Local` data works | D-S1-1's fallback: data takes `Local` symbols `names::symbol(name)` | NA-9, NA-20 (`symbols` test) | no |
| K-A links and runs but has a GOT relocation, or an absolute relocation in code | G-S1-12 and D-S1-16 do not hold | NA-18, NA-20 | **yes** |
| K-A `atomic_rmw add` fails or traps on a target | D-S1-18's ISA row is wrong | NA-20 | **yes** |
| K-A macOS minos ≠ 11.0 | set the version through the triple in `eml_aot::target` | NA-20 | no (record); **yes** if it cannot be set |
| K-A a linker refuses an argv row | correct the row in D-S3-8 | NA-22 | no |
| K-A the 4096-byte symbol fails and 1024 passes | none (the cap is 1024) | — | no |
| K-A the 1024-byte symbol fails | lower the cap to the largest passing power of two ≥ 256 | NA-9 | no; **yes** if < 256 |
| K-A Mach-O `_` mismatch | fix in `eml_aot` | NA-20 | no |
| K-A aarch64 veneer probe fails (optional) | status.md limit | NA-20 | no |
| K-B the no-feature library has `aws_lc`, `rustls` or `Checked` | the variant premise (H-8, D-S2-17) fails | NA-12, NA-14 | **yes** |
| K-B unreferenced wrappers dropped on T | "entries by address" runs on T | NA-27 | no |
| K-B wrappers global but not dropped on T | the address test is excluded on T; roadmap entry (NA-33) | NA-27, NA-33 | no |
| K-B wrappers not global in the archive on T | object.md's `export_entries!()` fallback needs G-S2-1 amended (one macro invocation in `eml_rtlib/src/lib.rs`) | NA-12, NA-14 | **yes** (a plan amendment to the user) |
| K-B-1 any outcome | recorded beside D-S2-5's sentence in native.md 「アプリの始まり」; the wording stays "not supported; the link may fail or silently mix two copies of std" | NA-14 | no |
| K-B, K-C, K-E symbol lists | L-1's Mach-O/COFF patterns | NA-25 | no |
| K-C CRT hybrid passes (no `VCRUNTIME140*`, UCRT imported, runs) | A8: `.cargo/rtlib.toml` and two manifest lines | NA-22, NA-23 | no |
| K-C the hybrid fails to link or run, or still imports `VCRUNTIME140*` | A8's fallback (dynamic CRT) | NA-23, NA-27, NA-31 | no |
| K-C `SizeOfStackReserve` ≠ 8388608 | fix the Windows argv row | NA-22 | no; **yes** if no argument gives it |
| K-C `find_tool` finds no `link.exe` | AS3: CI calls `vcvars`; users pass `--linker` | NA-24, NA-25 | no |
| K-C-1 (a) passes and (b) fails | D-S2-13's fallback (sinks, empty stdin) | NA-13, NA-26 | no |
| K-C-1 (a) fails on the argument | `start` reads `GetCommandLineW` itself | NA-13 | no |
| K-C-1 (a) fails on the redirected stdout | — | — | **yes** |
| K-C the bash skeleton fails | AS13: bash by path | NA-25 | no |
| K-D all tokens are in the table | D-S3-15 as written | — | no |
| K-D 6.2.4 and 6.4.2 differ, or a new token appears | the table becomes the union; a new token is classified now | NA-23 | no |
| K-D the soname link fails, or `ldd` shows `not found` | A4's fallback needs development packages on users' machines | NA-23 | **yes** |
| K-D Qt 6.2.4 does not compile the shim | AS4: the floor moves | NA-31 | **yes** |
| K-D docker unavailable | AS8: `ubuntu-22.04(-arm)` images | NA-27, NA-31 | no |
| K-E outcome P | D-S3-23 as tested | NA-31 | no |
| K-E outcome Q, passes with `allow-jit` | add the entitlement | NA-31 | no |
| K-E outcome Q, still fails | the signed macOS `eml` is build-only | NA-31 | **yes** |
| K-E outcome R (passes without entitlements) | recorded as untested | NA-31, NA-33 | no |
| K-E or K-C `native-static-libs` misses a framework or library (AS6) | fixed `link` lines in `runtime.sh` for that target | NA-26 (Windows), NA-27 (macOS) | no |
| K-F fails | AS11: the wrapper sets `EML_RUNTIME_DIR` | NA-30 | no |

**Applied (NA-S).** Every criterion of 3.2 passed and no **yes** row applies. The rows that apply, and where their consequence is written:
- K-A all criteria pass on all four → D-S1-18 as written, no change (NA-9, NA-20 note it). The optional aarch64 veneer probe was not run → the status.md limit (NA-20).
- K-B unreferenced wrappers dropped on T = all four → "entries by address" runs on all four targets (NA-27); no per-target dead-strip roadmap entry (6.2 step 5).
- K-B-1 → recorded per platform beside D-S2-5's sentence (NA-14).
- K-B, K-C, K-E symbol lists → L-1's patterns (NA-25), plus the native.md symbol list (NA-14).
- K-C CRT hybrid passes → A8: `.cargo/rtlib.toml` and the two manifest lines (NA-22, NA-23); `find_tool` works without a developer prompt (NA-24); K-C-1 (a) and (b) exit 7, so D-S2-13 has no code (NA-13) and P-12 starts the app with `Start-Process -Wait -PassThru` (NA-26); the bash skeleton works (NA-25); `--features ""` is accepted (NA-23).
- K-D all tokens in D-S3-15's table → as written (NA-23); the soname link works in a fresh container.
- K-E outcome R → D-S3-23 recorded as untested (NA-31, NA-33).
- K-F pass → AS11 holds; the wrapper sets nothing (NA-30).

Three outcomes the table does not list (`spikes.md`, last section):
1. The ELF runtime archives define compiler-builtins' unprefixed libm names as globals (`sqrt`, `floor`, `fma`, `fmod`, …); Mach-O only the f16/f128, `fmaximum`, `fminimum` and `roundeven` forms. ELF also has `anon.*.llvm.*`, `mldsa_*`, `sha3_*` and `aes_xts_*`. Written into L-1's lists (NA-25), the native.md symbol list (NA-14) and D-S3-10's promise (1) (NA-22); AM-2 as AM-8 restates it (7.3): the mechanism stays, the classes, eml's statement for class M, and the tests change (NA-10, NA-14, NA-22, NA-24, NA-25, NA-27).
2. K-D's `gui` probe reaches no Qt symbol, so a real `gui` app's Qt references were not exercised; NA-27's `gui-link-check.sh` and NA-31's `dist-check.sh` exercise them.
3. AS6 (a framework or library missing from the macOS or Windows `gui` `native-static-libs`) is not settled: no `gui` app was linked on macOS or Windows. NA-26 (Windows, P-12) and NA-27 (macOS) check it, with the AS6 row's remedy. The Linux `gui` archives' globals were not collected either (NA-23, NA-25).

### 3.4 Record, approval, and the prerequisite running in parallel

- Done (R6 in 0.3): before the first push, the executor asks the user once for:
  - pushing `spike/native-aot` and deleting it afterwards;
  - pushing `plan/native-aot` and dispatching `ci.yml` on it;
  - opening one draft PR `plan/native-aot` → `main` at NA-31.
- `spikes.md` records, per spike and runner:
  - the verdict;
  - the raw lists: unmangled globals per variant and format, `native-static-libs` lines, imports, the map's name and address columns;
  - K-E's outcome and the K-C-1 start method;
  - K-B-1's record;
  - the cold build times;
  - the table rows applied.

  The plan body is amended at NA-S. A **yes** row goes to the user first.
- Then `git push origin --delete spike/native-aot`, and the local branch is deleted (done).
- If `native-process` changed something a spike measured (0.6 item 5): the affected record is re-taken on `spike/native-aot-2` from M before NA-S, and the table is applied to the new record. Otherwise the record stands. It stands: the `no_mangle`/`export_name` list at M equals ca47ddd5's (0.7 item 5).

---

## 4. Execution flow

### 4.1 Per unit

1. The implementer, at the tier of 1.1, works on the stage branch.
2. G0 and the unit's criteria pass.
3. A fresh reviewer, and Fable where 1.1 marks it, reviews the diff.
4. Commit with an English message: the decisions carried, test changes by kind with their reasons, and the numbers asked for.

Japanese text follows CLAUDE.md's rule for Japanese text, with no space between Japanese and Latin text.

Fable reviews every unit that moves or changes:
- symbols and exports: NA-9, NA-10, NA-12, NA-14;
- bridges: NA-15;
- the load checks of D-S1-15: NA-16;
- the image layout: NA-11, NA-17;
- colocation and PIC flags: NA-18, NA-20;
- the start: NA-13; its first run NA-24; the cross-target fixes in NA-26;
- the `unsafe` boundary: NA-19;
- and the final branch review at CP-5.

A verbatim move lowers the implementer's tier, not the reviewer's. A soundness gap is fixed in the stage. If the fix changes an appendix decision, stop.

### 4.2 Checkpoints

**Local full gate:** G0, GP, GT, GX and GL, plus the GM lines named in the table.

**CI:**
- Run `git push origin plan/native-aot && gh workflow run ci.yml --ref plan/native-aot`, then `gh run watch`.
- Green means every job of ci.yml: test ×4, prof ×3, gui-native ×3, nix-build, fmt, verus, licenses, miri, asan, tsan, explore, stress, and `aot` ×4 from NA-14.
- NA-25..NA-28 and NA-31 each need their own CI run, because their tests run only there.

| CP | after | GM lines (testing.md 「よく使うコマンド」) | extra |
|---|---|---|---|
| CP-2 | NA-14 | Miri `eml_runtime --lib -- entries:: …`; ASan `-p eml_runtime`, both lines | CI incl. job `aot`'s `abi::` steps |
| CP-3 | NA-20 | the ASan/TSan lines with `-p eml_jit` in place of `-p eml_native`; ASan `-p eml_clink` | GN |
| CP-4 | NA-24 | — | `cargo run -p eml_cli -- build --profile gui` of a `tests/ui/run/gui` program links (default devShell) |
| CP-5 | NA-32 | all GM lines | GN; Fable final review of `git diff M..HEAD`, with no open finding; NA-31's dry run is on HEAD or is re-run |

A red checkpoint, local or in CI:
- The executor fixes it in a commit `Fix <what> (after NA-n)`. The fix goes through the same implementer, reviewer and, if a listed category, Fable path, and through the gates of the unit it repairs.
- If the fix changes a decision, or a test expectation outside section 5, stop.

Verus: no unit edits `eml_heap` or `eml_steps` [I]. `abi::text()` only reads `eml_heap` constants, and `data_first` and `slot_byte_offset` are `pub const fn` [V]. So `cargo verus verify` is not run. A needed edit is stop 5.

### 4.3 Stop conditions

1. A **yes** row of 3.3, or a spike outcome not in it.
2. A failing gate with no remedy decided in this plan:
   - GN after the `--displaced` analysis;
   - H-5 over 10 % that its remedy does not cure;
   - the 15-minute library-build rule, even with `thin/16/3`.
3. A pass/fail test change not in 5(a), or an expected-value change outside 5(b).
4. A layer (c) file that differs as an app for a legitimate reason (it needs an `EXCLUDED` amendment), or a P- or L-test that could pass only by being weakened.
5. A needed edit to the code of `eml_heap`, `eml_steps`, `std/`, `eml_core_ir` or `eml_lir`.
6. An appendix decision turns out wrong, a Fable finding changes one, or 0.6 finds that `native-process` shipped something a decision depends on in a different form.
7. A missing prerequisite (section 7).

A unit that is only too large is split (the commit limit may grow), and the split is recorded.

---

## 5. Test changes by kind

### (a) Pass/fail changes

| # | unit | file | test | change | reason |
|---|---|---|---|---|---|
| a2 | NA-10 | `crates/eml_native/tests/abi.rs:772` | `an_import_gives_its_address` | deleted; replaced by a test that an import is called directly with the C ABI and that a dtor's address comes from a `d:` data slot | G-S1-10, A4 [V: the test registers `eml_cd$M.H` and uses `func_addr`] |
| a3 | NA-15 | `crates/eml_clink/tests/bridge.rs:119` | `second_finalize_keeps_pointers` | moved with the same assertions to a unit test of the JIT host's bridge table (`crates/eml_native/src/bridges.rs`); its second request uses a signature no other test uses, so the second finalize happens | AM-9 (`Bridges` leaves `eml_clink`; the table is process-wide) |
| a4 | NA-15 | `crates/eml_clink/tests/bridge.rs:153` | `one_bridge_per_signature` | moved to a unit test of the JIT host's bridge table with its assertions plus one more (the second signature's bridge, called with a Rust callee, returns 2.5), so both made bridges are called; the test "two `blocking` functions of one C signature define one `eml$bridge$…`" belongs to NA-20's `eml_aot` CLIF tests | AM-9 |

New tests are not pass/fail changes; they are listed under "New test groups". This includes NA-10's `check-fail` UI file. The fixture rename moves no test between kinds.

### (b) Expected-value changes (scopes)

| # | unit | scope | reason |
|---|---|---|---|
| b4 | NA-9..NA-20 | `surface.rs` rows for moved, deleted and new items; CLIF snapshots and assertions that name `eml_c$`/`eml_cd$` or a dtor `func_addr` (clif.rs's C section, c.rs, `tests/common/c.rs`, the `jit.rs` unit-test string); `f:` linkage where printed; `data_symbols` listings gaining `d:` rows; source-scan file lists, messages and the names of the scans whose file lists change (NA-15 renames three in `eml_native`'s `placement.rs`: `jit_module_is_named_only_in_the_jit_host`, `memory_is_touched_only_in_mem_thunk_and_bridge`, `indirect_calls_are_only_in_apply_thunk_and_bridge`) (`placement.rs` in `eml_native`/`eml_sched`, `trust.rs` in `eml_sched`/`eml_prof`, and `eml_native/src/trust.rs` moving to `eml_jit`); the wording of `the_table_has_only_named_prefixes` | object.md section 6 |
| b5 | NA-21, NA-22, NA-24 | the generated `THIRD-PARTY-LICENSES.md` and the new `licenses/runtime/*.md` | D-S3-17 |
| b6 | NA-10 | the fixture rename (`eml_fixture_*` → `fixture_*`, `eml_test_c_pin*` → `test_c_pin*`, `eml_test_dtor` → `test_dtor`, `eml_no_such_symbol` → `no_such_symbol`) in every expected string or snapshot that prints a renamed symbol: `crates/eml_cli/tests/snapshots/integration__repl__transcripts@ffi__fixtures.repl.snap`, `…@ffi__link_error.repl.snap`, `crates/eml_cli/tests/cli.rs:1808` (`link error: symbol "…" was not found`), the C sections of `crates/eml_native/tests/clif.rs`, and any expectation of `crates/eml_cli/tests/prof.rs` or `prof/report.rs` that prints the C symbol | D-S1-10 reserves the `eml_` prefix |
| b7 | NA-10 | `crates/eml_clink/tests/linker.rs` `each_function_uses_its_own_links` is renamed `every_symbol_is_searched_in_the_links_of_the_whole_program`, and its not-found error now lists the other module's library (`library: None` → `Some(…)`), plus checks that one symbol gives one callee and that the libraries keep their order of first appearance (added at NA-10 review) | A1 removes per-module search, which the old test asserted |
| b8 | NA-10 | `ui::run_counts` snapshot: `check-fail` 232 → 233 (added at NA-10 review) | the new `check-fail` UI file `tests/ui/check-fail/ffi/c_symbol.em` |
| b9 | NA-17 | `crates/eml_native/tests/tasks.rs` `the_door_thunks_are_made_only_for_a_program_with_std_async`, renamed `the_task_door_thunks_are_made_only_for_a_program_with_std_async`: a first load now defines the thunk of its root term's entry, here `eml$thunk$$i` for both programs (the plain program gets `["eml$thunk$$i"]`, the `Std.Async` one gains it first), and its doc comment says so for these two programs; `crates/eml_native/tests/machine.rs` `symbols_cover_adapters_and_helpers` filters `eml$thunk$` names out as its comment already says (expected list unchanged); `crates/eml_native/tests/placement.rs` `entries_are_imported_only_in_abi` counts two `Linkage::Import` in abi.rs and `module_functions_take_names_symbol` admits `declare_data` only with `Linkage::Import` (added at NA-17) | D-S1-7: `program` defines the root term's thunks at load, where `prepare` used to define them at the first run; D-S1-8: `App.abi` relocates to the data import `eml_abi_<ID>`. Accepted by the orchestrator after the NA-17 reviews; the reviews found each change justified by D-S1-7/D-S1-8 |
| b10 | NA-28 | `crates/eml_cli/tests/build.rs` `runtime_args`: the macOS rows lose `-lSystem -lc -lm`, and the two macOS `plan()` link snapshots follow (`… -liconv --extra`) | the fixture is what `nix/runtime.sh` writes; it now drops the names libSystem provides (NA-28 block) |

### (c) Mechanical follow-ups (every expected value byte-identical)

- **NA-10:** the same rename wherever no expected value changes. The whole rename scope is the 32 files that `grep -rlE 'eml_fixture_|eml_test_c_|eml_test_dtor|eml_no_such_symbol' crates tests docs/implementation` lists at M, the same list as at ca47ddd5 [V]:
  - the 13 UI sources `tests/ui/run/ffi/fixture_{bytes,dot,fill,handle,sum12}.em`, `tests/ui/run/async/blocking_fixture_{add,cancelled,fill,gate,many}.em`, `tests/ui/run-fail/async/blocking_fixture_{null_handle,range_panic}.em`, `tests/ui/run-fail/ffi/fixture_null_handle.em`;
  - `crates/eml_cli/tests/ffi/missing_symbol.em` and `crates/eml_cli/tests/repl/ffi/{fixtures,link_error}.repl`;
  - `crates/eml_test_support/src/{fixtures,lib}.rs` and `tests/support.rs`;
  - `crates/eml_native/tests/{c,clif,origins,raise}.rs` and `crates/eml_clink/tests/linker.rs`;
  - `crates/eml_cli/tests/{ui,repl,prof,cli}.rs` and `prof/report.rs`;
  - `docs/implementation/testing.md` (3 lines);
  - and the two snapshots of b6.

  The library name `eml_no_such_library` stays.
- **NA-15:** the nine bridge tests (`an_i32_argument_ignores_the_upper_bits`, `twelve_mixed_arguments`, `negative_i32_result`, `an_f64_result`, `a_void_result_is_zero`, `no_arguments`, `eight_threads`, `an_i32_result_is_extended_by_the_bridge`, `c_signature_has_no_extension` [V]) move to `crates/eml_native/tests/bridge.rs` and are built with `bridge::define`.
- **NA-16:** host tests in which only the error type's path changes.
- **NA-19:** tests move to `crates/eml_jit/tests` (with `common/` and `ir/`); `eml_native::` → `eml_jit::` in `eml_cli`, `eml_test_support` and `eml_runtime`'s dev tests; `crates/eml_native/tests/bridge.rs` moves to `crates/eml_jit/tests/bridge.rs`.
- **NA-20:** `crates/eml_jit/src/jit.rs`'s unit test `imports_decide_colocation_and_where_the_bridge_is` becomes `absolute_imports_are_not_colocated_and_the_bridge_is_an_import`, keeping the `Absolute` half; the `Linked` half moves to `crates/eml_aot/tests/clif.rs` (every `fn` colocated, bridges `Local`, one per signature), since eml_jit no longer lowers with `Linked`. No assertion is lost. `image::one_producer` scans `eml_aot/src` unconditionally.
- **NA-28:** the helpers of `ui.rs` become `pub(super)` (`ui_root`, `Entry`, `classify`, `compile`, `Ran` with its `result`, `execute_in`, `fast_mode_reports`); the `--- written:` formatting moves unchanged into `ui::written_section`, which the end-to-end layer also uses.
- **NA-24:** `SUBCOMMANDS` gains `build` (no test reads it [V: `crates/eml_cli/src/main.rs:118`, :441]).
- **NA-24:** `EXPECTED` of `spawns::every_thread_but_worker_0_is_masked` gains `("eml_cli/src/build/tool.rs", "command.spawn", 1)` (the linker child) and `("eml_cli/src/build/tool.rs", "std::thread::Builder::new.spawn", 1)` (the thread that reads the linker's merged output). Both are new spawn sites of `eml build`, which installs no handler and changes no mask (build.md 「コマンド」).

### (d) Layer (c) lists

- `EXCLUDED`: empty. An entry is added only by amending this list with the file and its reason (stop 4).
- `CHECKED_ONLY`: empty. NA-28's checked run of the 48 `run-fail` candidates (build.md D-S3-20(c)) found none whose error only the checked mode reports (`fast_mode_reports` is true for all 48; `ui::run_fail`'s snapshot `run_fail_checked_only` says `checked only 0` over all 85 files). `aot::run_fail` keeps the list true.

### Bench changes

- NA-32: new `bench/aot.sh`.

### New test groups

| group | where | unit | run by | 1 s rule |
|---|---|---|---|---|
| `names::`, the symbol scan | `eml_native` unit tests; `tests/placement.rs` | NA-9 | ordinary run | pure / file scan |
| `c_symbol`; the reserved-name diagnostic (incl. one `check-fail` UI file); the lib-API refusal; `library_order` | `eml_extern` unit; `eml_hir` tests and UI; JIT host tests; `eml_clink` | NA-10 | ordinary run | yes |
| `abi::the_id_is_the_hash_of_the_text`; `abi::the_text_names_every_shared_item`; the `entry_address` test of `eml_abi_<ID>` | `eml_runtime` unit; `eml_native/tests/abi.rs`; JIT host unit | NA-12 | ordinary run, GP, CI `aot` (rtlib profile ×4 feature sets) | yes |
| `process::run_app` mismatch | `eml_runtime` unit | NA-13 | ordinary run | yes |
| `Failure::*` | `eml_native` tests | NA-16 | ordinary run | yes |
| `image::one_producer` | `eml_native/tests` | NA-17 | ordinary run | file scan |
| `abi::isa` flags | `eml_native` unit | NA-18 | ordinary run | yes |
| `eml_aot`'s `symbols`, `relocations`, `image`, `clif` | `crates/eml_aot/tests` | NA-20 | ordinary run (test ×4) | small programs, no linker |
| `build::` layer (a), incl. `the_variant_names_are_the_scripts` | `crates/eml_cli/tests/build.rs` | NA-22, NA-24, NA-28 | ordinary run | no linker |
| `eml build` usage/error binary tests | `cli.rs` | NA-24 | ordinary run | the linker is never reached |
| `aot::library::*` (L-1 incl. the COFF `.drectve` export check, after NA-27; `export_directives_are_found_in_any_case` in the ordinary run) | `crates/eml_cli/tests/aot.rs` | NA-25 | CI `aot` ×4 (L-6 on unix) | `#[ignore]`; override 60 s × 20 |
| `aot::app::*` | same | NA-26 | CI `aot` (P-5/6/11 unix, P-10 macOS, P-12 Windows) | `#[ignore]` |
| `aot::link::*` | same; `crates/eml_cli/tests/aot/libm_ilogb.em`, `win_htonl.em`, `tls_client.em`, `user.c` and its program `user.em` (NA-27; new tests, no pass/fail change); `no_exports` (Windows, after NA-27) | NA-27 | CI `aot` ×4 | `#[ignore]` |
| `aot::run::<category>`, `aot::run_fail` | same | NA-28 | CI `aot` ×4 | `#[ignore]`; per-file 60 s watchdog |
| `gui-link-check.sh`, `dist-check.sh` | `nix/` | NA-27, NA-31 | CI `aot`; `release.yml` | outside tests |

The layer (c) counts at M by D-S3-20(c)'s rule [V: script, 0.7 item 4]: `run` 649 tests, 117 excluded by category, 8 by `fixtures:`, 524 included (4 of them `windows: skip`); `run-fail` 85 tests, 36 by category, 1 by `fixtures:`, 48 candidates for `CHECKED_ONLY`. The tree has 13 `fixtures:` marks; 4 are in files the category rule already excludes.

---

## 6. Docs and Close

### 6.1 Written per unit

| unit | docs/spec | docs/implementation | docs/future, CLAUDE.md, README |
|---|---|---|---|
| NA-9 | native.md 「記号の名前」 | — | — |
| NA-10 | native.md 「Cの関数の呼び出し」, 「ライブラリと記号」; declarations.md 「`extern "C"`」 (rule, limits), 「`link`」; diagnostics.md | testing.md (fixture lines) | — |
| NA-11 | native.md 「`Image`」 | — | — |
| NA-12 | native.md 「エントリ」, 「記述子の表」, 「ABIの識別子」 | — | — |
| NA-13 | native.md 「アプリの始まり」; object-model.md | architecture.md 「公開の面と`unsafe`」 (`start`, `run_app`) | roadmap.md (memory-limit item) |
| NA-14 | native.md 「アプリの始まり」 (one staticlib, symbols) | architecture.md (`eml_rtlib`, strata, `main`); testing.md 「CI」 (job `aot`) | future/native.md :47, :103, :125, :145; CLAUDE.md |
| NA-15 | native.md 「橋渡しの関数」 | architecture.md 「`eml_clink`の内部」 | — |
| NA-16 | lir.md R-17, 「追記」 | — | — |
| NA-17 | native.md 「`Image`」, 「値と定数」, 「実行の始めと終わり」 | — | — |
| NA-18 | native.md 「`eml_enter`」 | — | — |
| NA-19 | lir.md 「エンジンの約束」 (paths, R-18) | architecture.md; testing.md | CLAUDE.md |
| NA-20 | native.md 「AOTのobject」; lir.md (:1006) | architecture.md `eml_aot`; status.md | CLAUDE.md |
| NA-21 | — | distribution.md 「他者のクレートのライセンス」; architecture.md 「外部 crate」 | — |
| NA-22 | build.md (new, five sections) | — | README 「読む順」, 「文書の地図」 |
| NA-23 | — | distribution.md 「配布物の配置」; testing.md | — |
| NA-24 | build.md 「コマンド」, 「リンカ」, 「誤りと終了コード」, 「通知のコピー」 | architecture.md 「CLI と lib API」; status.md | CLAUDE.md |
| NA-25..28 | — | testing.md 「組んだアプリのテスト」, 「CI」; benchmarks.md sizes (NA-27) | — |
| NA-29 | — | benchmarks.md rtlib table | — |
| NA-30 | — | distribution.md 「配布物の配置」; architecture.md 「リポジトリ」 | — |
| NA-31 | — | distribution.md 「リリース」, 「macOSの署名と公証」, 「動かすのに要るもの」, 「AOTの出力」; testing.md 「CI」 | — |
| NA-32 | — | benchmarks.md 「今の数値」 AOT table | — |

Where each decision is kept in docs:
- D-S1-5 → status.md (NA-20).
- A5's rule → lir.md R-18 (NA-19).
- A8 → native.md 「ABIの識別子」 (NA-12).
- D-S2-20 → native.md 「アプリの始まり」 (NA-13).
- The classification of the new `unsafe` items → architecture.md (NA-13, NA-14).
- The cost models → native.md 「AOTのobject」 (NA-20) and benchmarks.md (NA-32).

### 6.2 Close (NA-33): roadmap 「進め方」 steps 1-9 in order

1. **spec:** no stage name and no 「今は〜、後で〜」 notice is left. The reviewer walks object.md section 10, runtime.md section 10 (the parts this stage carries) and build.md section 10, and finds each rule's spec or implementation sentence.
2. **Measure:**
   - The stage changed `bench/` (`bench/aot.sh`) [I: no code of `eml_heap`, `eml_lir`, `eml_core_ir` or `std/`], so the measurement applies.
   - First run `bench/scripts.sh`. A row out of range goes into a separate commit `Resize bench rows`.
   - Then run `bench/run.sh`, `bench/heap.sh` and `bench/scripts.sh` on the last code commit's tree, and replace the 「今の数値」 tables.
   - Tables measured earlier in this stage (NA-27's sizes, NA-29's rtlib profile, NA-32's AOT-vs-JIT) are kept as they are. They are re-measured only if a later commit changed what they measure.
   - 「所見」 that rest on a rule this stage changed are re-measured or deleted. The `bench/prof.sh` tables (nix and macOS) were not re-measured at `Close native-process` (its Close review noted it). This Close re-measures them on their machines, or, where a machine is not available, marks each such table as not re-measured; no number is written that was not measured.
   - If no environment can measure, only the tables go into a following commit `Measure native-aot`.
3. **status.md:** the AOT range and limits: four targets, fast mode only, no `--target`, Windows import libraries, no second Rust staticlib, the aarch64 range, no debug info, `EML_WORKERS` only, and the declarer's two promises of AM-8.
4. **architecture.md:** re-check the crate graph and the per-crate sections.
5. **roadmap.md:**
   - Delete the `native-aot` item (:36 at M).
   - Move the deferred items to 「その後の項目」 with 「後に回した理由」 and 「見直す条件」:
     - the fast exit without the heap fold (runtime.md section 8);
     - `prof-aot` gains: shipping `lib/eml/runtime-prof`, the sampler start in `process::start`, the twin lookup of `eml build --prof`;
     - checked-mode AOT; x86_64 above SSE2 with a start-up CPU check; LSE on Linux aarch64; static constants instead of `fill_data` (object.md section 8);
     - refusing a declared C symbol that the linked variant defines outside the reserved set (object.md section 8), with AM-8 item 7's revisit condition;
     - 「AOTのデバッグ情報」 (roadmap :542 [V]) gains unwind tables;
     - 「ネイティブのコードの使い回し」 (:503 [V]) gains D-S1-20's linkage list;
     - Windows `link` items without an import library; lazy Qt, and a Linux release with `gui-native` (A7); `eml build --target`; a `--verbose` linker line; Windows code signing of `eml.exe` (build.md sections 3 and 8);
     - the musl item (:411) gets its condition rewritten, and the binary-cache item (:659) is rewritten (A5 of S3);
     - the hardened-runtime JIT item (:512) is rewritten per K-E (A9), with D-S3-23's outcome-R text: decided, the hardened runtime plus the two entitlements; not testable with an ad-hoc signature (K-E: it works without entitlements); revisit at the first release dry run that has a Developer ID certificate;
     - no per-target dead-strip entry: K-B showed the drop on all four targets.

     The memory-limit item was added by NA-13.
   - Rename every 「前提」 that names `native-aot` to the item's name, or drop it now that the stage is closed: `native-inline`'s 「前提: `native-aot`」 [V: :37], 「AOTのデバッグ情報」's [V: :542], `prof-aot`'s 「見直す条件」 [V: :535], the hardened-runtime JIT item's [V: :513-514], and every other hit of `grep -n "native-aot" docs/future/roadmap.md`.
   - Trim future/native.md 「AOT と配布」 to what is not built.
6. **overview.md:** the decision-table rows that changed (AOT, distribution); README 「文書の地図」's contents column.
7. **CLAUDE.md:** only if a rule or pointer changed beyond the per-unit edits (verify the crate list, Commands and the topic rows).
8. **Delete** `docs/plans/2026-12-11-native-aot.md` and the directory `docs/plans/2026-12-11-native-aot/` (including `spike/` and `spikes.md`). This is the last stage of the two planned together. First confirm that every appendix decision lives in `docs/`.
9. **Commit message:**
   - what moved where;
   - test changes by kind with reasons;
   - notable measurement differences;
   - resized rows;
   - machine changes;
   - the dates of deferred decisions (the rulings of 2026-12-11).

---

## 7. Prerequisites and acceptance

### 7.1 Prerequisites

| what | for | how to check | if missing |
|---|---|---|---|
| `native-process` closed and merged (M) | NA-S onward | `git log --oneline main \| grep -c "Close native-process"` prints 1 (holds at M) | NA-0 only |
| Nix devShells default, `.#base`, `.#miri`, `.#cross` | all; GX, GM | `nix develop .#base -c cargo --version` | stop |
| Qt 6 in the default devShell | NA-14 (`abi::` with gui-native), NA-23, CP-4 | `nix develop -c pkg-config --modversion Qt6Widgets` | stop |
| crates.io network | NA-20, NA-25 (`object` dev-dependency), NA-31 (action SHAs) | `curl -sI https://index.crates.io/config.json` → 200 | stop at that unit |
| `gh` with push and `workflow` scope | NA-0, CI, NA-31 | `gh auth status` | stop |
| user approval of outward actions | NA-0 (once) | given (R6) | no push |
| runners `ubuntu-24.04`, `ubuntu-24.04-arm`, `macos-15`, `windows-2025` | NA-0, CI | used by ci.yml [V: :35] | stop |
| docker on the ubuntu runners | K-D, NA-27, NA-31 | K-D | AS8 |
| valgrind | GN, NA-32, Close | `nix develop -c valgrind --version` | stop |
| cargo-about and rust-src in `.#base` | NA-21, GL | `nix develop .#base -c cargo about --version`; `command ls "$(rustc --print sysroot)/lib/rustlib/src/rust/library/vendor"` | stop |
| shellcheck and actionlint through `nix shell` | NA-14, NA-23, NA-25, NA-31 | the testing.md:939 command | stop |
| the spike sources in `docs/plans/2026-12-11-native-aot/spike/` | NA-0 (done) | `command ls` shows the nine files; `git apply --check` of both patches on ca47ddd5 | stop |

### 7.2 Baseline

`git status` is clean on `main` @ M (54b20f8c), and G0 and GP pass there. The executor runs them before NA-9 and stops if either is red. Branch `plan/native-aot` from M.

### 7.3 Amendments carried (approved with the plan)

All amendments listed in 0.3, plus:
- **AM-1:** the roadmap's required test "hello-world has no `eml_x_Tls`/`eml_x_Gui` symbol" is replaced by the address rule. On the targets where K-B showed the drop, every defined `eml_x_*`/`eml_rt_*` of the app sits at the address of an entry the object references. In addition, `aws_lc`, `rustls` and the toolkit's names must be absent by name (P-13, L-4). Evidence: LLVM merges identical entry bodies (5 `eml_x_Tls*` names at one address, object.md section 9), so the by-name test can fail on a correct app.
- **A8 of object.md:** the identifier is derived in `eml_runtime::abi` from `eml_heap`'s constants, the image layout, the entry table and the `eml_extern` tables, not from `eml_heap`'s constants alone. All four components the roadmap names are in it.
- The twin's notice needs no amendment: build.md D-S3-18 check 3 answers the roadmap's question (the profiling configuration adds no third-party crate), and the twin's notice is its default's file.
- **AM-2 (spike outcome 1; Fable ruling on S-17; approved by the user on 2026-12-12):** amends runtime.md D-S2-8 and L-1, object.md D-S1-10 limit (1) and S2-6, build.md D-S3-10 promise (1) and (2), D-S3-20(b) and section 3. Items 1, 2 and 6 are superseded by AM-8; item 3 is restated by AM-8 item 4; item 5's ground is AM-8 item 7.
  1. The runtime library's unmangled globals outside the reserved set are two classes. **Class M (C math library names; AM-7):** the names compiler-builtins defines for C math library functions (ISO C, plus `lgamma_r` and `lgammaf_r` on COFF): on ELF `cbrt ceil copysign fabs fdim floor fma fmax fmaximum fmaximum_num fmin fminimum fminimum_num fmod rint round roundeven sqrt trunc` with their `f`, `f16`, `f128` forms; on Mach-O the f16/f128 forms and `roundeven`, `fmaximum`, `fminimum`, `fmaximum_num`, `fminimum_num` with `f`; on COFF the Mach-O set (weak externals) plus `lgamma_r`, `lgammaf_r` (AM-7). **Class I (internal names):** `__*`, `anon.*`, `DW.ref.*`, `aws_lc_0_*`, `mldsa_*`, `sha3_*`, `aes_xts_*`, `atomic_flag_*`, `atomic_signal_fence`, `atomic_thread_fence`, the Objective-C class statics, the Qt shim, and the COFF import members. The lists are L-1's, per variant and format.
  2. For class M eml states: the library's definition implements the C math library function of that name (the ISO C function, or for `lgamma_r`/`lgammaf_r` the reentrant lgamma of glibc and the BSDs; AM-7) with the C signature. In a built app a declared C symbol of class M calls that definition; under `eml run` it calls the user's library. The results agree except: `errno` is not set, floating-point exception flags may differ, `cbrt` may differ in the last bit, `fmax`/`fmin` may differ on signed zeros and signalling NaNs. The declarer's promise for class M is that the declared name means that function. Class I keeps promise (1) as written.
  3. Promise (2) also covers a user static library or object on the link line that defines a class M name: a strong definition there replaces the runtime's weak one for the runtime too.
  4. The link order object, archive, user libraries is a soundness decision: references of the object and of the runtime to names the archive defines bind inside the archive, so no user library captures them at link time. It is not changed to avoid the rebinding.
  5. build.md section 3's rejected alternative stays rejected with a new ground: class M's rebinding keeps the meaning of the call, class I names are internal names of the toolchain or of bundled code, and a refusal would make a C math call unbuildable on one platform. New revisit condition: a user program declares a class I name, or observes a difference of item 2 that matters to it. `libm_sqrt.em` does not meet it.
  6. L-1 matches class M by exact names, not by a wildcard, so a new math name in a later toolchain fails L-1 and is a decision.
- **AM-3 (NA-9 review; ruled by the orchestrator after the Opus and Fable reviews of NA-9):** D-S1-1's hashed form is `eml$$$<hex32>$<tail>`, so it is disjoint from the plain form and `names::name` refuses it; this corrects D-S1-1's formula to the disjointness its rationale states. (Under the old form `eml$$<hex32>$<tail>`, a hashed symbol could read as the plain symbol of another name, e.g. the names `"1f" + "a"*1101` and `"3a6q" + "x"*1100`.) The hashed form is at most 239 bytes, within the 1024-byte cap.
- **AM-4 (NA-10 review; ruled by the orchestrator after the NA-10 reviews):** A1's per-program namespace is per session in the REPL: a symbol keeps the address it got earlier in the session. Each REPL input's C tables hold only what that input uses, so resolving each input on its own could bind a symbol defined in two places (glibc's `copysign` in libm and libc, or in the process scope and libc) elsewhere in a later input, and `compare_c` would then break the session. The REPL keeps a record of the session's resolved symbols (`eml_clink::SessionSymbols`); `Linker::link_in` looks each symbol up there right after the registered symbols, resolves new symbols over the input's `library_order`, and adds what it resolved only when the input links. This covers symbols found in the process scope too (the first form, an append-only library order, did not; fixed after NA-10). `compare_c`'s refusal stays as the safety net. Written in native.md 「ライブラリと記号」 and repl.md 「C の関数」.
- **AM-5 (NA-12 review; Fable A-1, soundness; ruled by the orchestrator):** the export form of `entries!` is crate-private to `eml_runtime`. The 17 tables are declared with the crate-private macro `table!` (`pub(crate) export const NAME …`), whose wrappers come from the crate-private `export_row!`; the `#[macro_export] entries!` has no export form, so a safe crate cannot define an arbitrary global symbol through it. D-S1-4's `#[macro_export] __export!` is not followed. If the K-B fallback were ever taken, the cross-crate macro is one fixed-content macro with no caller-chosen names.
- **AM-6 (NA-13 reviews; ruled by the orchestrator after the Opus and Fable reviews of NA-13):** amends D-S2-12, D-S2-20 and runtime.md's flush sentence (D-S2-7). (1) `eml_io::process::adopt() -> io::Result<()>`: it sets SIGPIPE to `SIG_IGN`, then fills closed fds 0, 1, 2 in order with `/dev/null`, stopping at the first failure, and reports a failure when the open fails or returns another number (that fd is closed). It never aborts and never continues with a standard number left closed, because the next descriptor the start opens (the doorbell pipe, the poller, the program's files) would take it and `print` would go there. `start` turns the failure into exit 2 with `error: cannot open /dev/null as the standard descriptor {n}: {e}` on stderr (std drops the write when fd 2 is the closed one, so the code is then the only signal); D-S2-20's row 2 gains this case. (2) `start` never drops the caught panic payload outside a catch: it drops it under a second `catch_unwind` and forgets that one's payload. (3) `start` flushes stdout only when the steps return without a panic (the run's threads have ended, so the blocking lock cannot hang); on the 101 path it does not flush, and output still buffered may be lost. (4) D-S2-20's row 101 is only a panic on the first thread outside the run's own catches; a panic in an entry, a worker or a `Park` ends as a runtime error with code 1.
- **AM-7 (NA-14, from the raw K-B/K-C COFF lists; ruled by the orchestrator):** Superseded by AM-8 (its two facts about COFF stay true and are in AM-8's class P). It corrected AM-2 item 1. (1) COFF class M is the Mach-O set (the f16/f128 forms, and `roundeven`, `fmaximum`, `fminimum`, `fmaximum_num`, `fminimum_num` with `f`), defined as weak externals (`.weak.<name>.default`); "on COFF none" was a misreading. (2) COFF also defines `lgamma_r` and `lgammaf_r`; they join class M, which becomes "the names compiler-builtins defines for C math library functions": the ISO C functions plus exactly these two extensions. For them eml states that the definition implements the reentrant lgamma of glibc and the BSDs (`double lgamma_r(double, int *)` and its `float` form), and the declarer promises the declared name means that function. AM-2 item 6 holds: an exact list, a new name is a decision. (3) declarations.md 「Cの名前の規則」 item 1 describes class M as C math library functions (ISO C plus the listed extensions), example `sqrt`, pointing to native.md for the lists (NA-14).
- **AM-8 (NA-14 reviews; Fable ruling, decision delegated by the user 2026-12-12):** supersedes AM-2 items 1, 2 and 6 and all of AM-7; restates item 3; rewrites item 5's ground; item 4 stands. Amends runtime.md D-S2-8 and L-1, object.md D-S1-10 limits (1) and (2), build.md D-S3-8 (the ELF row), D-S3-10 promises (1) and (2) and section 3.
  1. **Classes, by rule.** Every global the runtime library defines under an unmangled name is in exactly one class. Mangled names (`_Z*` C++ and legacy Rust, `_R*` Rust v0, `?*` MSVC C++) are outside the list: they carry their namespace, and a declared mangled name follows its language's one-definition rule.
     - **Reserved:** the names E1061 refuses: eml's own (`main`, `eml_*`, `eml$*`, `rust_eh_*`, `__rust_*`) and the internal names of the toolchain and of the bundled code: `anon.*`, `DW.ref.*`, `.weak.*`, `_aarch64_*`, `*_NULL_THUNK_DATA`, `aws_lc_0_*`, `mldsa_*`, `sha3_keccak*`, `aes_xts_*`, `cxxbridge1$*`, `rust_link_cplusplus`, `qt_version_tag_use`. The set is the same on every target and variant. No user declaration can name them.
     - **Class P, platform names:** names whose meaning the target's C implementation fixes: functions of ISO C, of the target's C library and system libraries (on Windows the Windows API), and the names starting with `__`, which ISO C reserves to the implementation. The library's definition under a class P function name is that function: an implementation with its C signature, or on COFF the import of that function from a Windows system DLL.
  2. **What eml states.** (a) For every class P function name the library defines, the definition implements the platform's function of that name with its C signature. A name that the target's own C library does not have is named in the spec with the library whose function it is: today `lgamma_r` and `lgammaf_r` on COFF, the reentrant lgamma of glibc and the BSDs. (b) The internal names are refused by `eml_extern::c_symbol`; L-1 uses the same function, so the archive cannot define a declarable name outside class P without failing L-1.
  3. **Differences from `eml run`** for a declared class P name: the built app calls the library's definition, `eml run` calls the user's library. The results agree except where C leaves the result to the implementation: `errno` is not set; floating-point exception flags may differ; a function that is not required to be correctly rounded may differ in the last bits (today `cbrt`, `lgamma_r`, `lgammaf_r`); `fmax`/`fmin` may differ on signed zeros and signalling NaNs. A Windows API name calls the same DLL function in both. And a class P name may resolve in a built app where `eml run` reports a missing symbol (the `f16`/`f128` forms, `lgamma_r` on Windows, the header-inline CRT names of the `tls` variant), so whether it resolves can depend on the variant.
  4. **The declarer's two promises** (they extend R-13 and cover both the declarations and the libraries named by `link` and `--link`):
     - *Promise 1, platform names mean the platform's functions.* A declared name that is a platform name is declared with the type of the platform's function; a name starting with `__` is declared only when the platform documents it as a function. A linked library that defines a platform name defines it as that function, because the runtime's own calls can bind to it: a shared library that exports a libc name the runtime imports, and a static library or object whose strong definition of a class P name enters the link (it replaces the library's weak definition for every reference). For ISO C names this is ISO C's own rule for reserved identifiers.
     - *Promise 2.* A static library or object on the link line neither defines nor references a reserved name. (Declarations cannot name one; shared libraries cannot see one, item 5.)
  5. **Link order** (AM-2 item 4, unchanged): object, archive, user libraries. Precisely: a shared library never replaces a definition of the archive, and no archive member is loaded for a name the archive already defines; a strong definition that enters the link for another reason replaces a weak one (promise 1). On ELF the link passes `--exclude-libs` with the runtime archive's file name, so the executable exports no symbol of the archive.
  6. **L-1 keeps eml's statement, by rule.** Every defined unmangled global of every archive must be reserved (eml's own names listed in the test, or internal: `c_symbol` returns `Reserved` and the name is not eml's own) or match the class P constant of its format (exact names plus two structural rules: `__*`; on COFF an import member whose DLL is in a fixed list of system DLLs). A name outside both fails L-1 and is classified by item 1: a platform function the definition implements goes into the class P constant (the spec changes only if the name needs item 2(a)'s second sentence); a new private family is added to `c_symbol`'s table and the spec in one commit, which is a language change and is recorded as such; a plain name that is neither is a defect of the bundled code to fix, or a decision for the user.
  7. **Rejected:** a build-only refusal (it makes `eml build` and `eml run` accept different programs and needs a per-variant table); scanning `link`ed libraries (it needs the linker's own search, readers for every library format, linker scripts and transitive dependencies, and whatever it misses reads as checked); localising the archive's symbols on Mach-O and COFF (no COFF counterpart; not needed, since nothing is exported there). Revisit condition: a user meets promise 2's residue, or observes a difference of item 3 that matters.
  8. **Soundness.** A program with no `extern "C"` declaration reaches none of this. With declarations, a built app reaches undefined behaviour through these bindings only when promise 1 is broken or a static library breaks promise 2. Under promise 1, a class P binding calls the function the declaration describes, by item 2(a), which L-1 pins name by name.
- **AM-9 (NA-15 consultation; Fable ruling, re-examined by a second Fable advisor at the user's request; soundness):** amends object.md D-S1-11 and test rows a3 and a4. D-S1-11's "Both hosts" would put the bridge in the JIT machine's region, which `NativeMachine::drop` frees (`free_memory`), while a `blocking` call that quiescence abandoned still returns into the bridge on its pool thread: a use-after-free reachable from safe `execute`.
  1. **Rule:** code that a thread the run does not join can execute or return into is never placed in a machine's region. Bridges are the only such code (pool jobs are `JobSource::C` and `JobSource::Std`; the latter are Rust).
  2. **JIT host:** bridges live in one process-wide table keyed by `CSignature`, in a JIT module of its own that is never freed and belongs to no machine. The table declares `eml$bridge$<params>$<ret>` and defines it with `eml_native::bridge::define`. `load` takes each `blocking` row's bridge from the table in its checking phase; `CRow.call.bridge` is that address. The machine's module defines no `eml$bridge$..`. From NA-17 the JIT host declares the name as an import that its symbol lookup resolves to the table's address, as it does for the callee; `image::emit` writes the same relocation for both hosts. The host has every bridge in the table before the module is finalized, because cranelift-jit panics on an unresolved import.
  3. **AOT host:** as D-S1-11: `eml$bridge$..` is `Local`, defined once per distinct `CSignature` among the emitted `blocking` rows, in the object.
  4. **API shape:** `bridge::signature(module)` and `bridge::define(module, id, &CSignature) -> Built<()>`, with the name from `names::bridge(&CSignature)`; the caller declares through `Symbols::declare`. D-S1-11's `define(module, &CSignature) -> Built<FuncId>` is not followed, because the placement scan requires every module function to be declared through `Symbols`.
  5. **Unchanged:** `CRow`'s layout and `abi::text()`; `eml_clink` loses Cranelift; `Bridges` in `eml_clink` and `RETIRED` go away; `Linked` carries callee and dtor addresses only; `c_signature` moves to `eml_native` (A2). `KnownC.bridge` and the bridge half of `compare_c` go away: one signature has one bridge per process.
  6. **Tests:** a3 `second_finalize_keeps_pointers` and a4 `one_bridge_per_signature` are not deleted. They move with the same assertions to unit tests of the JIT host's table. a4's replacement ("two `blocking` functions of one C signature define one `eml$bridge$..`") belongs to the unit that first defines bridges in an object module (NA-20's `eml_aot` CLIF tests). The nine kept tests are unchanged (built with `bridge::define` on a module the test makes).
  7. **Later units:** the table is a host file; NA-19 moves it to `eml_jit` with `jit.rs`. NA-16/NA-17's `program` and `image::emit` take the bridge as "defined here" (`Imports::Linked`) or "imported" (`Imports::Absolute`), on the existing switch.

- **AM-10 (NA-16 consultation; orchestrator):** D-S1-15 drops `Failure::Parameters`. R-17 stays the runtime's check at the start of a run (`NativeExec::enter` through `Door.params`), which covers `eml run`, the REPL and a built app (through `run_app`) before any eml code runs. K-8's premise that the check was in `prepare` was wrong. NA-16's criterion lists 9 `Failure` variants (11 after AM-11).

- **AM-11 (NA-16 reviews; orchestrator):** amends object.md D-S1-15. (1) `eml_native`'s lowering has a second entry, `check(program, &State) -> Result<(), Failure>`: every check that depends only on the program and the State, each failure of which leaves module and State unchanged (`Failure::changed_nothing`). `program` runs it first; the JIT host runs it before anything else that could change state (after `Loaded` and `Unusable`, before `Linked::fits`, the address half of `compare_c`, the bridges and the module). (2) Its order: `Poisoned`, `Duplicate`, `Prelude`, `Entry`, `Start`, `Door`, `CSymbol`, `CMismatch` (declarations). (3) `Failure::Duplicate(name)`: a program with two functions of one name (only through the lib API) is refused before anything is declared; `LoadError::Duplicate` says the program defines the name twice. (4) `State` carries a poison mark. `program` sets it before its work and clears it only on success, so a later failure or a panic leaves it set; the host sets it through `State::poison()` on its own failures after `program` (the write phase, thunk definition and finalize), and reads its own "spent" from the mark alone. A poisoned State is refused with `Failure::Poisoned`, which changes nothing (the JIT host reports `LoadError::Unusable`). The contract is in `program`'s doc comment.

- **AM-12 (NA-17 Fable review; orchestrator):** D-S1-7/D-S1-8 assumed a load's program names every door its runs can need. That is false for a session, because code from earlier loads stays reachable through session roots while each input is pruned to its entry. The lowering's `State` keeps the set of doors any load in it has needed (sticky, like `defined`). Each load's `App.doors` writes every door in that set, pointing to the thunks already defined in the module. For the AOT host (one load) nothing changes.
- **AM-13 (NA-20 reviews; orchestrator):** D-S1-18's table governs per-function sections: only the aarch64 Linux row splits them, not every aarch64 target as D-S1-17's `per_function_section(arch == Aarch64)` says. On Mach-O cranelift-object always sets `MH_SUBSECTIONS_VIA_SYMBOLS`, so ld64 places branch islands between atoms without a split. The Linux rows also require `target_env = "gnu"`. D-S1-14's "no test hook" gives way to the `#[doc(hidden)]` `eml_aot::listing`, which goes through `object`'s own path; a test pins that its object's bytes equal `object`'s.
- **AM-14 (NA-24 Fable review A-6; soundness; ruled by two Fable advisors: a first Fable ruling (a separate `source` manifest key over `src/` alone) was re-examined by a second Fable advisor at the user's request, and the second ruling governs; this text is the second's):** amends D-S1-12/13 and runtime.md's manifest. `abi::ID` gains a second half, a digest of the runtime closure's sources, and `REVISION` goes.
  1. `crates/eml_runtime/build.rs` (std only, no build-dependencies) computes the source digest: FNV-1a-64, 16 lowercase hex digits. The inputs are the root `Cargo.toml`, `Cargo.lock`, and every file under the directory of each closure crate, except the top-level directories `tests`, `examples`, `benches` and any entry whose name starts with `.`. Each file contributes its path relative to the workspace root joined with `/`, a NUL, its length as 8 little-endian bytes, and its bytes; files go in bytewise order of that path. The closure is a constant in the script: `eml_heap`, `eml_extern`, `eml_io`, `eml_cabi`, `eml_sched`, `eml_steps`, `eml_runtime`, `eml_tls`, `eml_gui`, `eml_prof`, `eml_rtlib`, always all of them, so the digest does not depend on features, target, profile or `cfg(eml_prof)`. A missing listed path fails the build. The script emits `cargo::rerun-if-changed` for every directory it walks and every file it hashes, and `cargo::rustc-env=EML_RUNTIME_SOURCE=<digest>`.
  2. `abi.rs`: the literal keeps its meaning (the hash of `text()`) and its test. `ID` becomes `concat!(<literal>, "_", env!("EML_RUNTIME_SOURCE"))`, and `SYMBOL` and `MARK`'s `export_name` stay `eml_abi_<ID>`. `REVISION` and the line `eml abi revision` are deleted and the literal is rewritten once. The digest is not part of `text()`. `the_id_is_the_hash_of_the_text` compares the literal half.
  3. Manifest: unchanged in shape. The `abi` value is now 16 hex digits, `_`, 16 hex digits. `Runtime::open`, its messages and `format 1` do not change. `nix/runtime.sh` reads the value with `eml_abi_[0-9a-f]\{16\}_[0-9a-f]\{16\}`.
  4. `nix/crate-graph.sh --check` fails unless the script's list equals the workspace members reachable from `eml_rtlib` by normal and build edges over all features and both builds (ordinary and profiling), and fails if a hashed file of a closure crate names a path under `../tests/`, `../examples/` or `../benches/` in `include!`, `include_str!`, `include_bytes!` or `#[path]`.
  5. Docs in the same commit: native.md 「ABIの識別子」 (the two halves, the digest's inputs, what each half shows and does not show; the `REVISION` sentence and the sentence that the identity does not show the library's code is as new as the compiler's are replaced; features and profile are stated as outside the digest and covered by the per-variant `text()` test), build.md 「manifest」 (the value's form), distribution.md 「配布物の配置」 and testing.md's `nix/runtime.sh` comment (a stale library is now refused), architecture.md's `abi.rs` line and a `build.rs` line.
  6. Test changes: none in expected values. `eml_cli`'s fixtures, `eml_aot`'s snapshots and `eml_jit`'s symbol test all go through `abi::ID` or `abi::SYMBOL` and stay byte-identical. Mechanical only: the `ID` test's left-hand side.
  7. Criteria:
     - `cargo test -p eml_runtime abi::` and `bash nix/crate-graph.sh --check` pass.
     - `cargo test -p eml_cli -p eml_aot -p eml_jit` passes with no snapshot change.
     - After `bash nix/runtime.sh`, NA-24's smoke passes.
     - In a scratch copy, appending a comment line under `crates/eml_sched/src` and rebuilding only `eml` makes `eml build` exit with the mismatch line for `abi`, the two values differing in the second half only.
     - Adding and then deleting a file under `crates/eml_heap/src` changes and restores the digest; touching a file under `crates/eml_sched/tests` does not change it.
     - Two checkouts of one tree at different paths give one digest.
  S-19's accepted gap is covered by the digest. NA-25's `RESERVED` pattern `eml_abi_*` needs no change.
- **AM-14a (AM-14 reviews: Fable A-1..A-5, B-1; Opus A-1..A-6, B-1; ruled by Fable, amended into the AM-14 commit):** keeps the source digest as the second half of `abi::ID`; nothing inside cargo ties a digest to the compiled code, so the claim is narrowed to a stated condition (a changed hashed file is newer than the last cargo run in that target directory, and no hashed file changes while cargo runs; a fresh target directory or checkout meets it) and the residual is written in native.md.
  1. **`crates/eml_runtime/build.rs`, the watched set (Fable B-1, Opus A-1).** Stop emitting `rerun-if-changed` for a crate's top directory. Emit it for:
     - the root `Cargo.toml` and `Cargo.lock`;
     - every hashed file;
     - every walked directory below a crate's top directory (`src/`, `fixtures/`, and their subdirectories).
     A new top-level entry becomes a compile input only when a hashed file names it, and that edit reruns the script. For compile inputs, the one exception is cargo's auto-discovered `build.rs`, closed by item 2. A new top-level entry still enters the digest without rerunning the script; the docs and the `source::` test's failure message name that case and its cure (touch the crate's `Cargo.toml` or `cargo clean -p eml_runtime`) (AM-14a reviews, Opus A-1).
  2. **Closure crates declare their build script (follows from item 1).** `crates/eml_gui/Cargo.toml` and `crates/eml_runtime/Cargo.toml` get `build = "build.rs"`. `nix/crate-graph.sh --check` fails unless, for every crate of `CLOSURE`, `build.rs` exists exactly when its `Cargo.toml` has that line. Adding a build script then always edits a hashed, watched file.
  3. **`build.rs`, the walk (Fable A-5, Opus A-6).** Use `entry.file_type()`, which does not follow symlinks. A directory is walked, a regular file is hashed, anything else (a symlink, a FIFO, a socket) stops the build with the path in the message. The other loud failures stay as they are. `CLAUDE.md` and `gen.sh` stay hashed: "every file" is the rule, and `include_str!("../README.md")` is a common idiom that an exclusion by extension would miss.
  4. **`nix/runtime.sh`, the exact input check (Fable A-2, Opus A-3).** After each variant's build, read cargo's dep-info of the archive (`$build/rtlib/libeml_rtlib.d`; `eml_rtlib.d` on Windows). It lists every local file rustc read and every path a build script declared. Algorithm, which I ran against the worktree's current file on Linux (302 entries, none refused):
     - drop CR, turn `\` into `/`, drop the target up to the first `: `, split on spaces;
     - exactly one entry ends in `/Cargo.lock`; the text before `Cargo.lock` is the root (no `cygpath`, no `$PWD` comparison);
     - every entry must start with the root, and the rest must match `^(Cargo\.toml|Cargo\.lock|crates/(<the 11 names>)(/.*)?)$`;
     - the rest must not match `^crates/[^/]*/(tests|examples|benches)(/|$)`, `(^|/)\.[^/]` or `/\.\./`;
     - otherwise fail with `runtime: <path> is compiled into the library but is outside the source digest`.
     The 11 names are read from `CLOSURE` the way `crate-graph.sh` reads them. A checkout path with a space fails loudly; that is acceptable. macOS and Windows are untested here: the first run of job `aot` in NA-25 is where they are confirmed.
     Keep the existing grep in `crate-graph.sh` unchanged. It is textual, so it also sees files only the compiler's configuration compiles; the dep-info check is exact but covers the library's configurations only.
  5. **A test of the digest (Opus A-5).** One integration test in `crates/eml_runtime/tests/` recomputes the digest from the tree by the rule in native.md 「ABIの識別子」, written from the spec and not copied from `build.rs`, and compares it with the second half of `abi::ID`. Its failure message says that either the tree changed since `eml_runtime` was built or the script and the spec disagree. It reads sources the way `crates/eml_native/tests/abi.rs` does and follows that file's treatment under Miri. Kind: a new test; no existing expected value changes.
  6. **Docs.**
     - native.md 「ABIの識別子」, the sentence 「cargoが`eml_runtime`を組み直さなければ…要約はいつも、コードを組んだときのソースのものである」: replace with the condition and the residual above, and say a fresh target directory restores the guarantee.
     - Same section, the bullet 「文に書けないことは、前半には現れない」 (Opus A-2): thunk signatures, the `tail` convention and the ISA flags are written in `eml_native`, outside the closure. Say that the compiler's side agrees with the compiler's own `eml_runtime` because one cargo build makes both, and that the digest covers the closure's side only.
     - Same section, what is outside the identity (Fable A-3, A-4): the toolchain, `.cargo/rtlib.toml`, `.cargo/prof.toml`, `CARGO_TARGET_<triple>_RUSTFLAGS`, cargo source overrides in a user's config, what `eml_gui/build.rs` takes from the machine, and the profiling twin (one `ID` with the default library). State that none of them is a fact on the generated-code boundary.
     - Same section, the last sentence on `crate-graph.sh`: describe the three checks as what they are (the closure list, the textual include check for the three directories, the `build` key), and name the `runtime.sh` check as the one that compares the library's real inputs with the hashed set. State the rule itself: a closure crate's compile inputs are files the digest reads.
     - distribution.md 「配布物の配置」: the identity refuses a library from other sources; it does not tell the profiling twin from the default library. Add that a shipped `eml` and its runtime directory are built from a fresh checkout or a fresh target directory.
     - testing.md: the `nix/runtime.sh` line gains the input check; add one sentence that after restoring files with older modification times under a kept `target/`, `cargo clean` comes first. architecture.md:132 and testing.md:942 list the new `--check` items (Opus A-4); architecture.md's `build.rs` line follows item 1.
  7. **Plan.** Section 7.3 gains AM-14a with this text. `runtime.md` L-5 and L-6 (Opus B-1): the symbol's form is `eml_abi_<16 hex>_<16 hex>`, equal to the test binary's `abi::SYMBOL`. Carry notes for later units:
     - NA-25: the dep-info check first runs on macOS and Windows in job `aot`; no hashed file may change between `nix/runtime.sh` and nextest.
     - NA-26: rerun `nix/runtime.sh` after each closure edit before `aot::app::` runs.
     - NA-27: the docker step must not copy sources with their old modification times under a kept `target/`; build there in a fresh target directory or only run the app.
     - NA-30, NA-31: release artifacts come from a fresh checkout.
  8. **Criteria.**
     - `cargo test -p eml_runtime abi::` and the new digest test pass; `bash nix/crate-graph.sh --check` passes.
     - `bash nix/runtime.sh` passes on the tree, and NA-24's smoke passes after it.
     - In a scratch copy: `touch crates/eml_sched/tests/<a file>` then `cargo build -v -p eml_runtime` prints `Fresh eml_runtime`.
     - In a scratch copy: an `include_str!` of a file under `../tests/` and one of a file under `../../../std/` in `crates/eml_runtime/src` each make `nix/runtime.sh` stop with the path (remove the `crate-graph.sh` grep from the picture by running `runtime.sh` alone).
     - In a scratch copy: a new `crates/eml_heap/build.rs` without the `Cargo.toml` line fails `crate-graph.sh --check`.
     - A symlink under `crates/eml_heap/src` in a scratch copy stops the build with its path.
     - The digest changes once (the two `build` keys and `build.rs`); the first half does not.
  9. **AM-14a reviews (orchestrator, last round; mechanism and ruling kept).** `check_inputs` refuses a dep-info line without `: `, any path with `//` or `/./` or ending in `/.`, and matches `tests|examples|benches` case-insensitively; it runs two whole-list greps instead of a loop (Fable A-1, A-7a, B-1). native.md qualifies the claims: the first half fixes the boundary's shape only for configurations the `abi::` test ran in; source replacement and arbitrary `CARGO_TARGET_<triple>_RUSTFLAGS` are outside the identity; the dep-info check's residual (undeclared build-script reads, proc-macro reads, compile-time env, compiler-only inputs); the test's reach; the condition on the ABI match at 「アプリの始まり」 and in `run_app`'s SAFETY comment; 「いつも」 only for the mtime half; the new-top-level-entry case and the dot-file rebuild cost (Fable A-2..A-6, Opus A-1, B-1). `source.rs` panics on non-regular files (Opus B-2).
- **AM-15 (NA-26 reviews: Fable A-1..A-3, B-1; Opus A-1..A-5, B-1..B-3; Opus round 2 A-1, A-2, A-4, B-1; orchestrator ruling):** strengthens runtime.md section 6's P table (a P-test is only ever strengthened) and widens G-S3-9's command list.
  1. P-11: the program also reads stdin to its end and requires it empty. Without `adopt`, descriptor 0 would be the doorbell's read end (the runtime's first descriptors after `adopt` are the doorbell pipe and epoll), so the old P-11 passed with `adopt` removed.
  2. P-10b (macOS, new row): a built app runs the recursion inside `run_on_main` at depth 500,000 (about 16 MiB) and succeeds, as `cli.rs` `runs_a_deep_pinned_task` does for `eml run`; P-8..P-10 alone would pass with a main worker limited to 8 MiB.
  3. P-12: the test first asserts that the executable is GUI-subsystem (PE optional header subsystem 2); a console-subsystem exe started by `Start-Process` would get a console and also exit 7.
  4. P-1: the unix 0xFF run also requires exit 1 and `argument 3 is not valid UTF-8`, not only equality with `eml run`.
  5. build.md G-S3-9's check lists `eml`, built apps, `sh` (P-11), `powershell` (P-12, required by the NA-26 block) and `cc` (NA-27's `user.c`).
  6. The tests: each build gets its own temporary directory (pid and a process-wide counter), so `cargo test -- --ignored aot::app::` passes as well as nextest; children are killed on drop; the wait for a child's exit and P-5's and P-6's first line are bounded (60 s) and the reader threads after the exit (5 s), so a hang fails with the output read so far; P-12's timeout kills PowerShell but not the app it started (a grandchild), which testing.md states; a failed build removes its directory; `App::build` takes a path and owns the Windows `/MAP` argument (NA-27 reads `app.map()`), and `symbols` keeps addresses (Windows: the map's Rva+Base column; a table row with a name and no parsable address fails the test).

### 7.4 Completion conditions

- C-1 `eml build` links and runs apps on four targets: CI `aot` is green with layers (b) and (c).
- C-2 Profiles: the `console`/`gui` link rows; the Windows subsystems; `gui` apps need Qt 6 or AppKit dynamically, and hello does not.
- C-3 The runtime library: four variants built by `nix/runtime.sh`; L-1..L-6 green; twins built and checked on three unix runners, shipped nowhere.
- C-4 Symbols: hello has no `aws_lc`, `rustls`, `Checked`, `TestDriver` or `eml_rt_audit_`; entries are checked by address (AM-1); every C symbol passes `c_symbol` in `eml_hir` and in `program`.
- C-5 The ABI check at link time (the mark, over a text that includes the extern tables) and a readable manifest mismatch (layer (a)); the ID test runs in the library's four configurations.
- C-6 A size bound per target; the AOT-vs-JIT table with causes.
- C-7 Notices: the five generated files checked by `licenses`; per-variant crate sets; the std section; twin crate sets equal to their defaults'; the notice copied next to the output.
- C-8 `TestDriver` is absent from every library (L-2).
- C-9 The main worker is on the first thread in apps, with stack parity to `eml run` (P-7..P-10; `build/stack.rs` is the one source).
- C-10 App exit codes follow D-S2-20 (P-2, P-3, P-6).
- C-11 Soundness: `forbid(unsafe_code)` in `eml_native` and `eml_aot`; R-18; the classification in architecture.md; the surface entries; one producer of the image; the Fable final review closed.
- C-12 Distribution: `nix build` and `nix build .#eml-prof` with install checks; a release dry run with four archives passing `dist-check.sh`; nothing published.
- C-13 GN passes against M; GT passes; no ordinary test needs `cc`.
- C-14 Docs per section 6; the plan and the appendix deleted at Close.

### 7.5 Overall verification after NA-32

- the local full gate (G0, GP, GT, GX, GL, all GM, GN, `nix build`, `nix build .#eml-prof`);
- CI green on every job, including `aot` ×4;
- NA-31's dry run on HEAD;
- the Fable final review.

### 7.6 Manual checks for the user

1. The dry-run artifacts, on each OS:
   - unpack them (on macOS, `xattr -d com.apple.quarantine`);
   - `bin/eml build` hello and a `Std.Gui` program;
   - open the GUI app: AppKit; Qt with the run-time package only; WinUI with the Windows App SDK runtime.
2. On Windows, double-click a `gui`-profile app: no console window appears, and it runs.
3. Read one runtime notice and the tool's notice.
4. On macOS, `eml run` and `eml repl` with the signed dry-run `eml`.
5. When to cut a real release (a `v*` tag, then publishing the draft by hand) is outside the plan.

---

## 8. Risks and open points

| K | item | settled by | default |
|---|---|---|---|
| K-1 | crates.io is reachable at NA-20 | prerequisite | stop at NA-20 |
| K-2 | the object contract links on aarch64 Linux, macOS and Windows | K-A: settled, passes on all four | 3.3 |
| K-3 | 1024-byte symbols link everywhere | K-A: settled, 1024 and 4096 pass | 3.3 |
| K-4 | wrappers are global and dropped on Mach-O and COFF | K-B: settled, on all four | 3.3 |
| K-5 | `MARK` stays in the archive | NA-14 `nm`; L-5 | `process::start` roots it |
| K-6 | the Mach-O `_` prefix | K-A: settled, one leading `_`, no mismatch | fix in `eml_aot` |
| K-7 | aarch64 veneers [I] | K-A (optional): not run | status.md limit (NA-20) |
| K-8 | where R-17 is checked today (`prepare`) [I] | NA-16: settled, it is the runtime's check at the start of a run (`NativeExec::enter`), not `prepare` | AM-10: it stays there |
| K-9 | console-less std, `args_os`, `Start-Process` | K-C-1: settled, (a) and (b) exit 7 | 3.3 |
| K-10 | `+crt-static` reaches aws-lc-sys | K-C: settled, the hybrid `tls` probe imports no `VCRUNTIME140*` | A8's fallback |
| K-11 | `native-static-libs` is complete on macOS and Windows [I] | K-C, K-E recorded the lines; no `gui` app was linked, so NA-26 (Windows) and NA-27 (macOS) settle it | fixed `link` lines |
| K-12 | `--features ""` is featureless | K-C's skeleton: accepted; NA-23 | omit it for `base` |
| K-13 | `find_tool` works without a developer prompt | K-C: settled, it does | `vcvars`; `--linker` |
| K-14 | the Qt 6.2.4 shim, sonames, docker | K-D: settled, all pass | 3.3 |
| K-15 | the ad-hoc hardened runtime | K-E: outcome R, not enforced; D-S3-23 untested | 3.3 |
| K-16 | `current_exe` through the wrapper and symlinks | K-F: settled, passes | `EML_RUNTIME_DIR` in the wrapper |
| K-17 | bash tools on the Windows runner | K-C: settled, `shell: bash` works | bash by path |
| K-18 | `attest-build-provenance` is allowed [I] | the first real release | drop the step |
| K-19 | the std crate set [I] | AS10's `--all-features` script check (NA-21) | generate the section from the `--all-features` run |
| K-20 | the JIT's process-wide Ir grows > 0.5 % [I] | GN at CP-3 | `--displaced`; else stop 2 |
| K-21 | the `eml_cli` release build time grows > 10 % (H-5) [I] | NA-12 | H-5's remedy |
| K-22 | the first run of the start finds defects | NA-24 (host), NA-26 (other targets) | fix there, with Fable |
| K-23 | layer (c) takes > 90 min on a runner | NA-28 | split; raise the job timeout after confirming it is timing |
| K-24 | another test pins `Tables`, `Bridges` or `Import::Dtor` | NA-10, NA-15, NA-17 | stop 3 |
| K-25 | `cargo test --profile rtlib` (fat LTO) of `eml_runtime` is slow on the CI runners [I] | NA-14's CI run | accept; job `aot` has 90 min; record the time |
| K-26 | `native-process` shipped a name or signature NA-13 assumes in a different form | NA-S (0.6 item 3): settled, the names match; details in NA-13 | rewrite NA-13's text to the shipped name; stop 6 if a capability differs |

---

## 9. Seams

| # | seam | resolution | ground |
|---|---|---|---|
| S-1 | roadmap edits spread over runtime.md U7, U8 and build.md S3-U9 | the memory-limit item in NA-13; all others in NA-33 | the stage item is deleted at Close |
| S-2 | two implementations of "order of first appearance" (`Linker` and `library_args`) | `eml_clink::library_order` (NA-10), called by `build::library_args` (NA-22) | one rule, one function; `eml_cli` already depends on `eml_clink` [V: EDGES] |
| S-3 | `start` and `run_app` are `unsafe fn` against R4's rule | `unsafe fn` by their own preconditions (they run in the app's process, not the compiler's); classified in architecture.md (NA-13) | R4 (0.3) covers only functions that make stored code executable in the compiler's process |
| S-4 | job `aot` must run the ID test from the unit that adds `[profile.rtlib]`, before any app test exists | NA-14 creates the job with the four `abi::` steps; NA-25 adds the runtime-dir and nextest steps | object.md D-S1-12 |
| S-5 | the `symbols` test against Cranelift libcalls | the allowed undefined set includes the libcall names the program uses; the snapshot lists them | D-S1-2 lists them as imports |
| S-6 | the runtime dir for in-process tests | `runtime_dir(exe)` and `Runtime::open(dir, variant)`; `locate` is their composition; tests pass `CARGO_BIN_EXE_eml` | the same rule as `eml build`, no test hook |
| S-7 | the sources of L-1's lists | ELF: K-B (`base`, `tls`), NA-23's `nm` record (x86_64 `gui`, `tls+gui`) and NA-25's first arm64 run; Mach-O: K-B and K-E; COFF: K-B and K-C; `tls+gui` = union; the extra classes NA-25 lists | K-B builds only `base` and `tls`; the spikes did not collect the Linux `gui` globals |
| S-8 | per-target cold timings for four candidates | local candidates; CI timing for the chosen values | no measurement-only workflow |
| S-9 | `data_first(n)` against its two parameters | sample both `array` values | [V] signature |
| S-10 | `.cargo/rtlib.toml` ownership | NA-23 only (K-C passed, so it is created) | build.md D-S3-12 |
| S-11 | README rows for build.md | NA-22 | docs describe the current state |
| S-12 | object.md and build.md move the bridge tests to `eml_jit`, which does not exist at NA-15 | NA-15 → `eml_native/tests`, NA-19 → `eml_jit/tests` | the order |
| S-13 | `ci.yml`, testing.md and CLAUDE.md name `eml_native` for tests that move | NA-19 re-points them | otherwise CI runs nothing there |
| S-14 | which units regenerate `THIRD-PARTY-LICENSES.md` | NA-21, NA-22, NA-24 (GL) | CI `licenses` |
| S-15 | `bench/run-gate.sh` is named by no design | GN at CP-3 and CP-5, base M | benchmarks.md:184 [V] |
| S-16 | object.md U2 counts 33 files in the rename scope; the grep gives 32 at ca47ddd5 and at M | the grep's output is the scope | [V: grep] |
| S-17 | The ELF runtime archives define compiler-builtins' unprefixed libm names (`sqrt`, `floor`, `fma`, `fmod`, `cbrt`, …) as globals (spikes, outcome 1). D-S3-10's promise (1) lists only `aws_lc_0_*`, `__*` and the Objective-C classes, and build.md section 3 rejects detecting such clashes partly because "the colliding names are version-prefixed or compiler-internal and cannot be declared by accident", with the revisit condition "when a user program hits case (1)". `tests/ui/run/ffi/libm_sqrt.em` (`extern "C" pure sqrt`, `link on linux "libm.so.6"`) is such a program: in a built Linux app its `sqrt` binds to the archive's definition, not libm's. NA-24's smoke run, NA-27's `libm` test and layer (c) use it | Ruled (Fable, NA-S review): AM-2. No detection, no localizing, no reorder. The names form class M and class I; docs state eml's guarantee for class M and the declarer's promise; NA-24 and NA-27 show a call leaving the executable with a function outside both classes. The classes are AM-8's: the reserved names (eml's own and the internal names E1061 refuses) and class P (platform names) | spikes.md 「Unmangled defined globals per variant and format」; build.md D-S3-10 and section 3 |
| S-18 | D-S1-12 selects the `const` lines of `abi::text()` by what `eml_native` imports from `eml_runtime::{image, enter}`, but after NA-11 `eml_native` reaches the C class codes (`C_PARAM_*`, `C_RET_*`) only through the encoders `c_param_class`/`c_ret_class`, so the scan would not require them (NA-11 Fable B-1) | Ruled by the orchestrator (NA-12): `text()` carries a `const` line for every public SCREAMING_CASE constant of `crates/eml_runtime/src/image.rs`, in addition to D-S1-12's import rule; the scan test `abi::the_text_names_every_shared_item` checks both sources (NA-12) | the codes are written by the compiler's `eml_runtime` and read by the library's (`blocking::submit`); a renumbering must change the ID |
| S-19 | D-S1-12 asks for the extern lines "written from exhaustive destructuring" and lists `FATAL_*` among today's `const` lines | `RuntimeEntry` is an enum with accessor methods and no row struct, so its `extern entry` lines are read through `name()`, `params()`, `ret()`; a new accessor does not stop `abi.rs` from compiling (accepted; a new per-entry fact must be added to the line by hand, and G-S1-9's review covers it). `text()` has no `FATAL_*` line: `eml_native` names none, so the mechanical rule does not select them; the scan requires one when it does. The runtime builds no tuple, so there is no `TUPLE` tag line; `tls::SETUP_KIND` is an alias of an `IO_*` tag chosen by feature and gets no line (NA-12 review) | the plan's line format is met; the scan is the rule |
