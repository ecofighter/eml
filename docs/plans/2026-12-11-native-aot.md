# Stage native-aot: `eml build` on three OSes, the runtime as a linkable artifact, and releases

- Created: 2026-12-11.
- Base: main @ ca47ddd5. Every `file:line` in this plan and its appendix describes that state. Tags: [V] verified read-only at ca47ddd5 (how stated), [I] inferred.
- Prerequisite: stage `native-process` (`docs/plans/2026-12-11-native-process.md`), closed and merged into `main`. Call its merge commit M.
- Status: executable pending the spike run NA-0, whose outcomes are recorded in `docs/plans/2026-12-11-native-aot/spikes.md` and may select a listed fallback (3.3). Open points have defaults (sections 8, 9).
- `Start native-aot` (NA-S) re-checks this file against the tree that `native-process` leaves at M (0.6) and rewrites it into a plan executable on M, as roadmap 「進め方」 requires of a later stage planned together (「後の段は、その段の最初のコミットで、自分の計画を実行できる計画に書き直す」).
- Stage branch: `plan/native-aot`, from M. One unit is one commit, and every unit is reviewed (section 4).
- Unit numbers: NA-1..NA-8 are not used. That work is `native-process`'s NP-1..NP-8. The other numbers are kept, so that the cross-references of this file and the reviews stay valid.
- Appendix: `docs/plans/2026-12-11-native-aot/`, shared with `native-process`, which committed it in its first commit:
  - `object.md`: design S1, the object/runtime contract and the code generator's crates;
  - `runtime.md`: design S2, the runtime library, the app's start, drivers and crate moves;
  - `build.md`: design S3, `eml build`, the link, the distribution, notices, tests of built apps, releases and the signed JIT;
  - `spike/`: the sources of spikes K-A and K-B;
  - `spikes.md`: the record, written by NA-0 and committed in NA-S.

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

Done by `native-process` and used here: `Doorbell`, the interrupt handling and `physical_memory` in `eml_io`; `eml_io::Clock` as the driver factory; `eml_runtime::process` (`Process`, limits, workers, `exit_code`); `eml_gui::claim_first_thread`; `eml run` on the first thread; the tool's exit-code rule.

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
| The link | `build::plan` returns the linker's argv as data. The stack arguments are in `build/stack.rs`, which `crates/eml_cli/build.rs` `include!`s. The linker is resolved before code generation. The Windows CRT is hybrid if K-C passes | D-S3-8..12 |
| Distribution | `lib/eml/runtime/<variant>/{archive, manifest, notice}` next to `bin/eml`. `nix/runtime.sh` is the only place that builds the library, and `nix/variants.sh` the only place a script names a variant. `nix/dist.sh` is the one recipe for the Nix package and the release archives | D-S3-13..16 |
| Notices | One notice per variant (eml's license, the variant's crates, the standard library, and system libraries for gui), generated and compared in CI, and copied next to the output. A twin's crate set is checked equal to its default's | D-S3-17..19 |
| Tests | Library-level symbol tests L-1..L-6 (runtime.md D-S2-19); app tests P-1..P-13 (runtime.md section 6); link tests; and the end-to-end layer over `tests/ui`, by rule, with the static lists `CHECKED_ONLY` and `EXCLUDED`. `EXCLUDED` grows only by plan amendment | D-S3-20 |
| CI and releases | Job `aot` on four runners. `release.yml`: four platforms; Linux is built on Ubuntu 22.04 and link-checked without development packages; a tag push drafts a release with checksums; other triggers are dry runs | D-S3-21, 22 |
| Signed JIT | Decided by spike K-E; the roadmap item is rewritten with the outcome and its revisit condition | D-S3-23 |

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
- **GL** (notices): `nix develop .#base -c nix/third-party-licenses.sh --check` (CI job `licenses` [V: ci.yml:377-389]).
- **GT** (the 1 s rule): `cargo nextest run --profile timing -j 1`.
- **GM** (Miri and the sanitizers): the lines of testing.md 「よく使うコマンド」 named per checkpoint (4.2).
- **GN** (the native-code gate): `bench/run-gate.sh M` exits 0 [V: benchmarks.md:184 makes it the gate of a stage that changes native code or the run path].
- Every test filter in a criterion carries `--no-tests fail`.

No unit is exempt from G0. NA-0 is not a commit of the stage branch.

### 0.6 What `Start native-aot` re-checks against M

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

---

## 1. Unit list

### 1.1 Overview

| ID | carries | purpose (one line) | depends on | impl | review |
|---|---|---|---|---|---|
| NA-0 | object.md K-A, K-B (with K-B-1); build.md K-C..K-F (with runtime.md K-C-1) | run the spikes; record the outcomes | the user's push approval | Opus | Opus |
| NA-S | — | `Start native-aot`: the refresh of 0.6, the outcomes of NA-0, `spikes.md` | NA-0; `native-process` closed | executor | user approval |
| NA-9 | object.md U1 | `names::symbol`/`name`, cap, clash; `f:` `Hidden`; anonymous module data | NA-S | Opus | Opus + Fable |
| NA-10 | object.md U2 | C imports by C symbol; `d:` slots; `eml_extern::c_symbol` in `eml_hir` and the lowering; fixture rename; flat `Linker` (A1, A4); `eml_clink::library_order` | NA-9 | Opus | Opus + Fable |
| NA-11 | object.md U3 | the types `App`, `Doors`, `DoorRow`, `CRow` repr, `DATUM_C` index; the JIT fills `Doors` | NA-10 | Opus | Opus + Fable |
| NA-12 | object.md U4 | `entries!` export, `__export!`, `eml_runtime::abi` (full text), `entry_address` answers `eml_abi_<ID>` | NA-11 | Opus | Opus + Fable |
| NA-13 | runtime.md U7 | `eml_io::process::adopt`, `process::run_app`, `process::start` | NA-12 | Opus | Opus + Fable |
| NA-14 | runtime.md U8 | crate `eml_rtlib`, `[profile.rtlib]`, crate-graph rows; CI job `aot` with the `abi::` steps | NA-13 | Opus | Opus + Fable |
| — | CP-2 | checkpoint | NA-14 | | |
| NA-15 | object.md U5 | `bridge::define` in `eml_native`; `eml_clink` loses Cranelift (A2) | NA-14 | Opus | Opus + Fable |
| NA-16 | object.md U6, part 1 | `State`, `Lowering`, `program`; the checks of D-S1-15 (R-17, `CSymbol`) move | NA-15 | Opus | Opus + Fable |
| NA-17 | object.md U6, part 2 | `image::emit`; root thunks and doors in `program`; the JIT reads `App`; `Tables` deleted; `walk.rs`; `image::one_producer` | NA-16 | Opus | Opus + Fable |
| NA-18 | object.md U7 | `Imports`, `abi::isa(cpu, imports)` (colocation and PIC flags) | NA-17 | Opus | Opus + Fable |
| NA-19 | object.md U8 | crate `eml_jit`; `forbid(unsafe_code)` in `eml_native`; tests move; R-18 | NA-18 | Opus | Opus + Fable |
| NA-20 | object.md U9 | crate `eml_aot` and its tests | NA-19, network | Opus | Opus + Fable |
| — | CP-3 | checkpoint (+ GN) | NA-20 | | |
| NA-21 | build.md S3-U3 | notices: std part, runtime notices, twin check; `nix/crate-patterns.sh`, `nix/variants.sh` | NA-14 | Opus | Opus |
| NA-22 | build.md S3-U2 | `build/{target,plan,runtime,stack}.rs`; layer (a) unit tests | NA-20, NA-21 | Opus | Opus |
| NA-23 | build.md S3-U4 | `nix/runtime.sh` (and `--prof`); `.cargo/rtlib.toml` iff K-C passed | NA-14, NA-21 | Opus | Opus |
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
  - If K-A showed anonymous data failing on a format, data takes `Local` symbols `names::symbol(name)` (3.3).

**NA-10 = object.md U2.**
- Carries: D-S1-2, D-S1-10 (the C symbol rule in two layers, and the two stated limits), A1, A4, G-S1-10, H-2 and H-7.
- One ordering function (seam S-2): `pub fn eml_clink::library_order(…) -> Vec<CLink>`. It gives the order of first appearance over the program's `CFunction`/`CHandleType` links, keeps host-OS items and drops duplicates. `Linker` uses it now, and `build::library_args` uses it in NA-22.
- Until NA-16 introduces `program`, the lowering's existing failure type carries the C symbol check. It becomes `Failure::CSymbol` there.
- Docs:
  - native.md 「Cの関数の呼び出し」 and 「ライブラリと記号」;
  - declarations.md 「`extern "C"`」 (the rule, and limits (1) and (2) of D-S1-10) and 「`link`」;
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
  - `grep -rln 'no_mangle\|export_name' crates/eml_{runtime,sched,io,heap,steps,prof,cabi,extern,tls,gui}/src | sort` prints exactly `crates/eml_heap/src/trust.rs`, `crates/eml_prof/src/sys.rs`, `crates/eml_runtime/src/abi.rs` and `crates/eml_runtime/src/entries.rs` [V: the first two today].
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
  - Test changes a3 and a4 are applied.
  - The nine kept bridge tests, in `crates/eml_native/tests/bridge.rs` and declared in its `tests/main.rs`, pass: `cargo nextest run -p eml_native --no-tests fail -E 'test(/^bridge::/)'`.
- Pitfalls:
  - The `surface.rs` row `Bridges::get` is removed.
  - The ci.yml asan step `-p eml_clink` keeps the linker tests.

**NA-16 = object.md U6, part 1 (a cut).**
- Carries: D-S1-15: `State`, `Lowering`, `program`, and `Failure::{Prelude, Entry, Start, Door, Parameters, CSymbol, Mismatch, Origins, SymbolClash, CMismatch}`. The JIT host still builds `Tables` from `Lowered`.
- Cut reason: the move of the R-17 checks can be reviewed alone; the emitter is the other half. If `program` cannot be finished without the root, merge with NA-17.
- Docs: lir.md R-17 (adds "or, for a built app, when the object is written") and lir.md 「追記」.
- Criteria:
  - Each `Failure` variant above has a test naming it, and `cargo nextest run -p eml_native --no-tests fail -E 'test(/failure/)'` passes (or the files' own filters, which the commit message names).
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
- The unsafe-file list: `crates/eml_native/src/trust.rs` [V] moves to `eml_jit` and lists `eml_jit`'s files. `eml_native` relies on `#![forbid(unsafe_code)]`, which replaces `#![deny(unsafe_code)]` at lib.rs:5 [V].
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
  - ci.yml: `-p eml_native` becomes `-p eml_jit` where the tests moved (the tree check :101, the prof job :169, :201, :207, and the asan and tsan steps that name `eml_native`) [V at ca47ddd5; NA-S re-checks the lines].
  - `grep -rn "eml_native" .github/workflows/ci.yml CLAUDE.md docs/implementation/testing.md`: the commit message lists each remaining hit as being about the code generator.
- Pitfalls: a likely split is (a) the `eml_jit` sources, with a temporary `eml_native` dev-dependency on `eml_jit` recorded in the tables, and (b) the test move. One commit is preferred.

**NA-20 = object.md U9.**
- Carries: D-S1-5, D-S1-17, D-S1-18 (the rows K-A kept), G-S1-4, G-S1-6, G-S1-11, G-S1-12, and H-1 part 3. Needs crates.io.
- Docs:
  - native.md new 「AOTのobject」: symbols, linkage, the target table, `Imports`, the relocation rule, and the cost model of object.md section 2;
  - lir.md 「エンジンの約束」: the list at :1006 gains `eml_aot::object`;
  - status.md: fast mode only; aarch64's 128 MiB range;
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
  - D-S3-10, calling `eml_clink::library_order`;
  - D-S3-13, D-S3-14, G-S3-1, G-S3-3, G-S3-6;
  - K-A's argv corrections; the K-C and K-D manifest lines in snapshots.
- The runtime-dir API (seam S-6):
  - `pub fn runtime_dir(exe: &Path) -> PathBuf`: `EML_RUNTIME_DIR` if set, else `{parent of exe}/../lib/eml/runtime`;
  - `Runtime::open(dir: &Path, variant) -> Result<Runtime, Error>`: the manifest, the archive and the checks;
  - `Runtime::locate(variant)` = `Runtime::open(&runtime_dir(&canonicalize(current_exe()?)), variant)`.

  The rule is still D-S3-13's two branches, written once.
- Docs:
  - new docs/spec/build.md: 「プロファイルと変種」, 「リンクの引数」, 「利用者のライブラリ」 (including the declarer's two promises of D-S3-10), 「実行系のディレクトリ」, 「manifest」;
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
- Carries: D-S3-15 (sourcing `nix/variants.sh`), D-S3-12 (the file only if K-C passed), D-S2-2's command, D-S2-6, D-S2-18, G-S2-6, G-S3-10 and G-S3-13.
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
  - `test -e .cargo/rtlib.toml` is true iff `spikes.md` says K-C passed.
  - `nix shell nixpkgs#shellcheck -c shellcheck nix/runtime.sh nix/variants.sh` prints nothing.
  - Record, for NA-25's ELF lists: the defined unmangled globals (`nm -g --defined-only`) of each of the four archives.
- Pitfalls: `--features ""` (AS12): if cargo refuses it, omit the flag for `base`.

**NA-24 = build.md S3-U5: the first run of a built app.**
- Carries: D-S3-1, D-S3-2, D-S3-4, D-S3-7, D-S3-9, D-S3-11, D-S3-19, A2 of S3, G-S3-2 and G-S3-5.
- Here `eml_rtlib::main` → `process::start` → `run_app` first executes. The unit's scope includes fixing what the smoke run finds in `process.rs` or `eml_rtlib`; hence the Fable review.
- Docs:
  - build.md 「コマンド」, 「リンカ」, 「誤りと終了コード」 (which cites native.md 「アプリの始まり」) and 「通知のコピー」;
  - architecture.md 「CLI と lib API」;
  - CLAUDE.md: Commands (`eml build`, `nix/runtime.sh`) and a topic row;
  - status.md: D-S3-10's differences and build.md H12.
- Criteria:
  - GL (`find-msvc-tools`) and GX.
  - The layer (a) binary tests in `cli.rs` pass without `cc`.
  - Smoke in `nix develop .#base` on x86_64 Linux: `bash nix/runtime.sh && timeout 120 cargo run -q -p eml_cli -- build -o "$SCRATCH/hello" tests/ui/run/basics/hello.em && timeout 20 "$SCRATCH/hello"` prints the file's expected output and exits 0, and `cmp "$SCRATCH/hello-THIRD-PARTY-LICENSES.md" target/lib/eml/runtime/base/THIRD-PARTY-LICENSES-runtime.md` exits 0. The same holds for `tests/ui/run/ffi/libm_sqrt.em` [V: both files exist].
  - `grep -rn 'unsafe\|eml_prof\|Linker::' crates/eml_cli/src/build` prints nothing.
  - FEATURES `[eml_cli] run` gains `"dep:find-msvc-tools"`.
- Pitfalls: step 5 (the linker is found) precedes code generation; the `--linker eml-no-such-linker` test proves it.

**NA-25 = build.md S3-U6, part a (a cut).**
- Carries: D-S3-20(b) `aot::library::*` = L-1..L-6 (runtime.md D-S2-19, the one copy of the table), and D-S3-21 steps 1-4 added to job `aot`. The nextest override for `test(/^aot::/)` is `slow-timeout = { period = "60s", terminate-after = 20 }`.
- Cut reason: three test families, each needing a green four-runner run. The start's cross-target behaviour (part b) must be reviewed apart.
- How the tests find the runtime dir (seam S-6): every `aot::` test computes `dir = eml_cli::build::runtime_dir(&canonicalize(env!("CARGO_BIN_EXE_eml")))`, the same rule `eml build` applies to itself, and reads archives through `Runtime::open(&dir, variant)` (manifest → archive path). The twin dir is `dir.with_file_name("runtime-prof")`. Job `aot` runs `bash nix/runtime.sh`, and on unix `--prof`, before nextest. A missing dir fails the test with the command in its message; it does not skip.
- L-1's lists (seam S-7):
  - ELF: NA-23's record (all four variants);
  - Mach-O: K-B (`base`, `tls`) and K-E (`gui`);
  - COFF: K-B (`base`, `tls`) and K-C (`gui`);
  - `tls+gui` is the union of the `tls` and `gui` lists.
- Docs: testing.md new 「組んだアプリのテスト」, and 「CI」 (job `aot`).
- Criteria:
  - `crates/eml_cli/tests/main.rs` declares `mod aot;`.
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
  - P-12 starts the app the way K-C-1 found.
- Pitfalls: a P-test is never weakened (stop 4).

**NA-27 = build.md S3-U6, part c.**
- Carries:
  - `aot::link::*`: entries by address on the targets where K-B showed the drop; the positive control; dynamic linking; format facts; size; the notice; `libm_sqrt`;
  - `nix/gui-link-check.sh`;
  - D-S3-21 step 5.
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

**NA-30 = build.md S3-U8a.**
- Carries: D-S3-16, D-S3-13, G-S3-10, and AS11/K-F.
- Docs: distribution.md 「配布物の配置」; architecture.md 「リポジトリ」.
- Criteria:
  - `nix build -L` passes, including the install check (build and run hello through the wrapper and through a symlink).
  - `nix build .#eml-prof -o result-prof` passes.
  - `find -L result \( -name 'libQt6*' -o -name 'runtime-prof' \) | wc -l` prints 0.
  - CI `nix-build` is green.

**NA-31 = build.md S3-U8b.**
- Carries: D-S3-22; D-S3-23 per K-E; the texts of A5, A7, A8 (or its fallback) and A9; G-S3-12. `nix/dist-check.sh` takes the variant directories from `nix/variants.sh`.
- Docs: distribution.md new 「リリース」, 「macOSの署名と公証」 and 「動かすのに要るもの」, and 「AOTの出力」 rewritten; testing.md 「CI」.
- Criteria:
  - actionlint on `ci.yml` and `release.yml` prints nothing.
  - A dry run through the PR trigger (the draft PR `plan/native-aot` → `main`, approved in NA-0) ends with four artifacts `eml-0.1.0-dev.<sha>-<triple>.{tar.xz,zip}`, each having passed `dist-check.sh`.
  - `gh release list` is unchanged.
  - `grep -n 'eml_rtlib\|runtime.sh --prof' flake.nix nix/dist.sh .github/workflows/release.yml` prints nothing.
  - `grep -rln 'tls+gui' nix flake.nix .github` prints `nix/variants.sh` only.
  - Actions are pinned by SHA, and the container by digest.

**NA-32 = build.md S3-U10.**
- Carries: D-S3-24.
- Docs: benchmarks.md 「今の数値」: the new AOT-vs-JIT table.
- Criteria: `bench/aot.sh` runs on Linux under valgrind, and every row with app Ir > 1.02 × the JIT's run part has its cause written under the table.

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
| `.cargo/rtlib.toml` | NA-23, only if K-C passed | none (`release.yml`'s PR paths name it, NA-31) |
| `nix/runtime.sh` | NA-23 | none planned |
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
| K-E or K-C `native-static-libs` misses a framework or library (AS6) | fixed `link` lines in `runtime.sh` for that target | NA-23 | no |
| K-F fails | AS11: the wrapper sets `EML_RUNTIME_DIR` | NA-30 | no |

### 3.4 Record, approval, and the prerequisite running in parallel

- Before the first push, the executor asks the user once for:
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
- Then `git push origin --delete spike/native-aot`, and the local branch is deleted.
- If `native-process` changed something a spike measured (0.6 item 5): the affected record is re-taken on `spike/native-aot-2` from M before NA-S, and the table is applied to the new record. Otherwise the record stands.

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
- the R-17 checks: NA-16;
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
| a3 | NA-15 | `crates/eml_clink/tests/bridge.rs:119` | `second_finalize_keeps_pointers` | deleted | A2 (`Bridges` is gone) |
| a4 | NA-15 | `crates/eml_clink/tests/bridge.rs:153` | `one_bridge_per_signature` | deleted; replaced by "two `blocking` functions of one C signature define one `eml$bridge$…`" | A2 |

New tests are not pass/fail changes; they are listed under "New test groups". This includes NA-10's `check-fail` UI file. The fixture rename moves no test between kinds.

### (b) Expected-value changes (scopes)

| # | unit | scope | reason |
|---|---|---|---|
| b4 | NA-9..NA-20 | `surface.rs` rows for moved, deleted and new items; CLIF snapshots and assertions that name `eml_c$`/`eml_cd$` or a dtor `func_addr` (clif.rs's C section, c.rs, `tests/common/c.rs`, the `jit.rs` unit-test string); `f:` linkage where printed; `data_symbols` listings gaining `d:` rows; source-scan file lists and messages (`placement.rs` in `eml_native`/`eml_sched`, `trust.rs` in `eml_sched`/`eml_prof`, and `eml_native/src/trust.rs` moving to `eml_jit`); the wording of `the_table_has_only_named_prefixes` | object.md section 6 |
| b5 | NA-21, NA-22, NA-24 | the generated `THIRD-PARTY-LICENSES.md` and the new `licenses/runtime/*.md` | D-S3-17 |
| b6 | NA-10 | the fixture rename (`eml_fixture_*` → `fixture_*`, `eml_test_c_pin*` → `test_c_pin*`, `eml_test_dtor` → `test_dtor`, `eml_no_such_symbol` → `no_such_symbol`) in every expected string or snapshot that prints a renamed symbol: `crates/eml_cli/tests/snapshots/integration__repl__transcripts@ffi__fixtures.repl.snap`, `…@ffi__link_error.repl.snap`, `crates/eml_cli/tests/cli.rs:1808` (`link error: symbol "…" was not found`), the C sections of `crates/eml_native/tests/clif.rs`, and any expectation of `crates/eml_cli/tests/prof.rs` or `prof/report.rs` that prints the C symbol | D-S1-10 reserves the `eml_` prefix |

### (c) Mechanical follow-ups (every expected value byte-identical)

- **NA-10:** the same rename wherever no expected value changes. The whole rename scope is the 32 files that `grep -rlE 'eml_fixture_|eml_test_c_|eml_test_dtor|eml_no_such_symbol' crates tests docs/implementation` lists at ca47ddd5 [V]:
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
- **NA-28:** the helpers of `ui.rs` become `pub(super)`.
- **NA-24:** `SUBCOMMANDS` gains `build` (no test reads it [V: main.rs:118, :517]).

### (d) Layer (c) lists

- `EXCLUDED`: empty. An entry is added only by amending this list with the file and its reason (stop 4).
- `CHECKED_ONLY`: written here by NA-28's commit, from the checked run of the `run-fail` candidates (build.md D-S3-20(c)).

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
| `aot::library::*` | `crates/eml_cli/tests/aot.rs` | NA-25 | CI `aot` ×4 (L-6 on unix) | `#[ignore]`; override 60 s × 20 |
| `aot::app::*` | same | NA-26 | CI `aot` (P-5/6/11 unix, P-10 macOS, P-12 Windows) | `#[ignore]` |
| `aot::link::*` | same | NA-27 | CI `aot` ×4 | `#[ignore]` |
| `aot::run::<category>`, `aot::run_fail` | same | NA-28 | CI `aot` ×4 | `#[ignore]`; per-file 60 s watchdog |
| `gui-link-check.sh`, `dist-check.sh` | `nix/` | NA-27, NA-31 | CI `aot`; `release.yml` | outside tests |

The layer (c) counts are build.md D-S3-20(c)'s script result [I; partly V: 13 `fixtures:` marks, 4 `windows: skip`].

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
   - 「所見」 that rest on a rule this stage changed are re-measured or deleted. The `bench/prof.sh` tables were re-measured at `Close native-process` and are not re-run here.
   - If no environment can measure, only the tables go into a following commit `Measure native-aot`.
3. **status.md:** the AOT range and limits: four targets, fast mode only, no `--target`, Windows import libraries, no second Rust staticlib, the aarch64 range, no debug info, `EML_WORKERS` only, and D-S1-10's two declarer limits.
4. **architecture.md:** re-check the crate graph and the per-crate sections.
5. **roadmap.md:**
   - Delete the `native-aot` item.
   - Move the deferred items to 「その後の項目」 with 「後に回した理由」 and 「見直す条件」:
     - the fast exit without the heap fold (runtime.md section 8);
     - `prof-aot` gains: shipping `lib/eml/runtime-prof`, the sampler start in `process::start`, the twin lookup of `eml build --prof`;
     - checked-mode AOT; x86_64 above SSE2 with a start-up CPU check; LSE on Linux aarch64; static constants instead of `fill_data` (object.md section 8);
     - refusing a declared C symbol that the linked variant defines outside the reserved set (object.md section 8);
     - 「AOTのデバッグ情報」 (roadmap :542 at ca47ddd5 [V]) gains unwind tables;
     - 「ネイティブのコードの使い回し」 (:503 [V]) gains D-S1-20's linkage list;
     - Windows `link` items without an import library; lazy Qt, and a Linux release with `gui-native` (A7); `eml build --target`; a `--verbose` linker line; Windows code signing of `eml.exe` (build.md sections 3 and 8);
     - the musl item (:411) gets its condition rewritten, and the binary-cache item (:662) is rewritten (A5 of S3);
     - the hardened-runtime JIT item (:512) is rewritten per K-E (A9);
     - per-target dead-strip entries where K-B did not show the drop.

     The memory-limit item was added by NA-13.
   - Rename every 「前提」 that names `native-aot` to the item's name, or drop it now that the stage is closed: `native-inline`'s 「前提: `native-aot`」 [V: :37 at ca47ddd5], 「AOTのデバッグ情報」's [V: :542], `prof-aot`'s 「見直す条件」 [V: :535], the hardened-runtime JIT item's [V: :513-514], and every other hit of `grep -n "native-aot" docs/future/roadmap.md`.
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
| `native-process` closed and merged (M) | NA-S onward | `git log --oneline main \| grep -c "Close native-process"` prints 1 | NA-0 only |
| Nix devShells default, `.#base`, `.#miri`, `.#cross` | all; GX, GM | `nix develop .#base -c cargo --version` | stop |
| Qt 6 in the default devShell | NA-14 (`abi::` with gui-native), NA-23, CP-4 | `nix develop -c pkg-config --modversion Qt6Widgets` | stop |
| crates.io network | NA-20, NA-25 (`object` dev-dependency), NA-31 (action SHAs) | `curl -sI https://index.crates.io/config.json` → 200 | stop at that unit |
| `gh` with push and `workflow` scope | NA-0, CI, NA-31 | `gh auth status` | stop |
| user approval of outward actions | NA-0 (once) | — | no push |
| runners `ubuntu-24.04`, `ubuntu-24.04-arm`, `macos-15`, `windows-2025` | NA-0, CI | used by ci.yml [V: :35] | stop |
| docker on the ubuntu runners | K-D, NA-27, NA-31 | K-D | AS8 |
| valgrind | GN, NA-32, Close | `nix develop -c valgrind --version` | stop |
| cargo-about and rust-src in `.#base` | NA-21, GL | `nix develop .#base -c cargo about --version`; `command ls "$(rustc --print sysroot)/lib/rustlib/src/rust/library/vendor"` | stop |
| shellcheck and actionlint through `nix shell` | NA-14, NA-23, NA-25, NA-31 | the testing.md:939 command | stop |
| the spike sources in `docs/plans/2026-12-11-native-aot/spike/` | NA-0 | `command ls` shows the nine files; `git apply --check` of both patches on ca47ddd5 | stop |

### 7.2 Baseline

`git status` is clean on `main` @ M, and G0 and GP pass there. The executor runs them before NA-9 and stops if either is red. Branch `plan/native-aot` from M.

### 7.3 Amendments carried (approved with the plan)

All amendments listed in 0.3, plus:
- **AM-1:** the roadmap's required test "hello-world has no `eml_x_Tls`/`eml_x_Gui` symbol" is replaced by the address rule. On the targets where K-B showed the drop, every defined `eml_x_*`/`eml_rt_*` of the app sits at the address of an entry the object references. In addition, `aws_lc`, `rustls` and the toolkit's names must be absent by name (P-13, L-4). Evidence: LLVM merges identical entry bodies (5 `eml_x_Tls*` names at one address, object.md section 9), so the by-name test can fail on a correct app.
- **A8 of object.md:** the identifier is derived in `eml_runtime::abi` from `eml_heap`'s constants, the image layout, the entry table and the `eml_extern` tables, not from `eml_heap`'s constants alone. All four components the roadmap names are in it.
- The twin's notice needs no amendment: build.md D-S3-18 check 3 answers the roadmap's question (the profiling configuration adds no third-party crate), and the twin's notice is its default's file.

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
| K-2 | the object contract links on aarch64 Linux, macOS and Windows [I] | K-A | 3.3 |
| K-3 | 1024-byte symbols link everywhere [I] | K-A | 3.3 |
| K-4 | wrappers are global and dropped on Mach-O and COFF [I] | K-B | 3.3 |
| K-5 | `MARK` stays in the archive | NA-14 `nm`; L-5 | `process::start` roots it |
| K-6 | the Mach-O `_` prefix [I] | K-A | fix in `eml_aot` |
| K-7 | aarch64 veneers [I] | K-A (optional) | status.md limit |
| K-8 | where R-17 is checked today (`prepare`) [I] | NA-16 | move it from wherever it is |
| K-9 | console-less std, `args_os`, `Start-Process` [I] | K-C-1 | 3.3 |
| K-10 | `+crt-static` reaches aws-lc-sys [I] | K-C | A8's fallback |
| K-11 | `native-static-libs` is complete on macOS and Windows [I] | K-C, K-E | fixed `link` lines |
| K-12 | `--features ""` is featureless [I] | NA-23 | omit it for `base` |
| K-13 | `find_tool` works without a developer prompt [I] | K-C | `vcvars`; `--linker` |
| K-14 | the Qt 6.2.4 shim, sonames, docker [I] | K-D | 3.3 |
| K-15 | the ad-hoc hardened runtime [I] | K-E | 3.3 |
| K-16 | `current_exe` through the wrapper and symlinks [I] | K-F | `EML_RUNTIME_DIR` in the wrapper |
| K-17 | bash tools on the Windows runner [I] | K-C | bash by path |
| K-18 | `attest-build-provenance` is allowed [I] | the first real release | drop the step |
| K-19 | the std crate set [I] | AS10's `--all-features` script check (NA-21) | generate the section from the `--all-features` run |
| K-20 | the JIT's process-wide Ir grows > 0.5 % [I] | GN at CP-3 | `--displaced`; else stop 2 |
| K-21 | the `eml_cli` release build time grows > 10 % (H-5) [I] | NA-12 | H-5's remedy |
| K-22 | the first run of the start finds defects | NA-24 (host), NA-26 (other targets) | fix there, with Fable |
| K-23 | layer (c) takes > 90 min on a runner | NA-28 | split; raise the job timeout after confirming it is timing |
| K-24 | another test pins `Tables`, `Bridges` or `Import::Dtor` | NA-10, NA-15, NA-17 | stop 3 |
| K-25 | `cargo test --profile rtlib` (fat LTO) of `eml_runtime` is slow on the CI runners [I] | NA-14's CI run | accept; job `aot` has 90 min; record the time |
| K-26 | `native-process` shipped a name or signature NA-13 assumes in a different form | NA-S (0.6 item 3) | rewrite NA-13's text to the shipped name; stop 6 if a capability differs |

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
| S-7 | the sources of L-1's lists | ELF: NA-23's `nm` record; Mach-O: K-B and K-E; COFF: K-B and K-C; `tls+gui` = union | K-B builds only `base` and `tls` |
| S-8 | per-target cold timings for four candidates | local candidates; CI timing for the chosen values | no measurement-only workflow |
| S-9 | `data_first(n)` against its two parameters | sample both `array` values | [V] signature |
| S-10 | `.cargo/rtlib.toml` ownership | NA-23 only, iff K-C passed | build.md D-S3-12 |
| S-11 | README rows for build.md | NA-22 | docs describe the current state |
| S-12 | object.md and build.md move the bridge tests to `eml_jit`, which does not exist at NA-15 | NA-15 → `eml_native/tests`, NA-19 → `eml_jit/tests` | the order |
| S-13 | `ci.yml`, testing.md and CLAUDE.md name `eml_native` for tests that move | NA-19 re-points them | otherwise CI runs nothing there |
| S-14 | which units regenerate `THIRD-PARTY-LICENSES.md` | NA-21, NA-22, NA-24 (GL) | CI `licenses` |
| S-15 | `bench/run-gate.sh` is named by no design | GN at CP-3 and CP-5, base M | benchmarks.md:184 [V] |
| S-16 | object.md U2 counts 33 files in the rename scope; the grep gives 32 at ca47ddd5 | the grep's output is the scope | [V: grep] |
