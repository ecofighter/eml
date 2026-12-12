# Design S2: the runtime as a linkable artifact, the app's start, and the runtime-side moves

Tags: [V] = verified by me (how is stated here or in section 9), [V-S1] / [V-S3] = measured by S1 / S3 in their deliverables, [I] = inferred, not run.
Experiments were run during planning in a scratch clone (x86_64 Linux, rustc 1.100.1; macOS and Windows were not available).

Appendix of docs/plans/2026-12-11-native-process.md and docs/plans/2026-12-11-native-aot.md. Base: main @ ca47ddd5. The three design files of this directory name each other by their design ids: S1 = `object.md`, S2 = `runtime.md`, S3 = `build.md`; "S1's U4", "S2's U8", "S3-U6" are the design units, which the plans map to their units NP-n (native-process: S2's U1-U6 and S3-U1) and NA-n (native-aot: the rest) (the plans' order and unit boundaries win over the unit lists here). User rulings R1-R5 and the spike outcomes are recorded in the plans. Experiments cited as run "in scratch" were run during planning on x86_64 Linux outside the repository; their sources, where needed again, are under `spike/` in this directory.
Spike names are S1's and S3's: K-A, K-B (S1), K-C to K-F (S3). This design has no spike of its own.

Units U1 to U6 of this design (the moves into `eml_io`, `Clock` as the driver factory, `eml_runtime::process`, the first-thread record, `eml run` on the first thread) depend on no spike, on no unit of S1 or S3 and on none of U7 to U9; they can be a stage of their own, closed before the rest, or the first units of one stage. Nothing in this text changes between the two.

## 1. Conclusion

### The artifact crate

**D-S2-1 `eml_rtlib` is a symbol-only crate.** `crates/eml_rtlib/Cargo.toml`:

```toml
[package]
name = "eml_rtlib"
version.workspace = true
edition.workspace = true
license.workspace = true
autotests = false

[lib]
crate-type = ["staticlib"]
doctest = false
test = false

[features]
tls = ["eml_runtime/tls"]
gui = ["eml_runtime/gui-native"]

[dependencies]
eml_runtime.workspace = true
```

`src/lib.rs` holds exactly:

```rust
unsafe extern "C" { static eml_app: eml_runtime::image::App; }

#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: core::ffi::c_int, argv: *const *const core::ffi::c_char) -> core::ffi::c_int {
    // SAFETY: the link contract of docs/spec/native.md 「アプリの始まり」: the object is `eml build`'s, for this
    // library's ABI (the linker resolved `eml_abi_<ID>`); the C runtime calls `main` once, on the first thread,
    // with its `argc` and `argv`
    unsafe { eml_runtime::process::start(&eml_app, argc, argv) }
}
```

No logic, no other dependency, no `cfg`, no compile-time assertion: the workspace builds on targets native code does not support (`crates/eml_runtime/src/arch/unsupported.rs` [V]), and `eml_rtlib` is a member, so it must compile there too. On such a target `process::start` refuses at run time (D-S2-7, step 0); no library is ever installed for one, because `eml build` refuses the target first (S1's `eml_aot::TRIPLE`). Everything else is in `eml_runtime::process` (D-S2-7).

Exact grep results for this file, for S1's G-S1-4/G-S1-5 and for `nix/crate-graph.sh`:
- `grep -c 'extern "C"' crates/eml_rtlib/src/lib.rs` prints 2: the `unsafe extern "C" { .. }` block, which declares one static and nothing else, and `pub unsafe extern "C" fn main`.
- `grep -c 'static ' crates/eml_rtlib/src/lib.rs` prints 1 (`eml_app`).
- `grep -rn 'no_mangle\|export_name' crates/eml_rtlib/src` prints one line, the `#[unsafe(no_mangle)]` of `main`.
- `grep -c 'SUPPORTED\|assert\|cfg' crates/eml_rtlib/src/lib.rs` prints 0.
- Over the runtime closure plus `eml_rtlib`, `grep -rln 'no_mangle\|export_name' crates/eml_{rtlib,runtime,sched,io,heap,steps,prof,cabi,extern,tls,gui}/src` lists exactly: `eml_rtlib/src/lib.rs` (`main`), `eml_runtime/src/entries.rs` (S1's macro), `eml_runtime/src/abi.rs` (`MARK`), `eml_prof/src/sys.rs` (the SIGPROF handler), `eml_heap/src/trust.rs` (a string in a lint list, not an attribute [V]). S1's G-S1-5 check reads this list.

**D-S2-2 Profile and build configuration.** Root `Cargo.toml`:

```toml
[profile.rtlib]
inherits = "release"
lto = "fat"
codegen-units = 1
opt-level = 3
panic = "unwind"
```

`.cargo/rtlib.toml` is S3's file: its text and its creating unit are in build.md D-S3-12, and it exists only if K-C passes. No unit of this design creates or edits it. If K-C fails the file does not exist and `--config .cargo/rtlib.toml` is absent from the command below; that is decided when the plan is final, and the script does not test for the file at run time.

No `target-cpu` and no other target feature is set: the library is built for rustc's baseline of each triple, which is at or below S1's D-S1-18 row (S1's S2-3). `MACOSX_DEPLOYMENT_TARGET=11.0` is set by the script that runs the build.

LTO (fat or thin) is not negotiable: without it the archive holds 17 `Checked` symbols; with it 0 [V].

The cargo command for one variant, the only form in which a library that is installed, linked or tested is built, and written in exactly one file, `nix/runtime.sh`:

```
cargo rustc --locked -p eml_rtlib --profile rtlib --config .cargo/rtlib.toml --target-dir target/rtlib \
    [--features tls | --features gui | --features tls,gui] -- --print native-static-libs
```

`base` has no features; `--features ""` is the same build [I: cargo accepts an empty list], so the script may pass `--features "$f"` for every row. Output: `target/rtlib/rtlib/libeml_rtlib.a` (Windows: `eml_rtlib.lib`), and on stderr one line `note: native-static-libs: ...`, replayed by cargo on a fresh build [V-S3]. The library is always built natively on a machine of its target; no cross build is designed.

The twin's command is the same with `--config .cargo/prof.toml` added and `--target-dir target/rtlib-prof` instead (D-S2-18).

`cargo build` and `cargo clippy` over the workspace also compile `eml_rtlib` (it is a member) in their own profiles; that output is never installed or linked and is outside this rule.

**D-S2-3 How `codegen-units` and `opt-level` are chosen.** Build time is not the criterion. Procedure (unit U9), run once `eml build` links apps:
- Candidates: `fat/1/3`, `fat/1/2`, `fat/1/s`, `thin/16/3` (set with `CARGO_PROFILE_RTLIB_LTO`, `_CODEGEN_UNITS`, `_OPT_LEVEL` in the environment of `nix/runtime.sh <scratch dir>`, after `rm -rf target/rtlib` for each).
- For each: build the libraries, build the four `bench/scripts` programs and the `bench/run.sh` programs as apps against `base`, measure wall time by the method of docs/implementation/benchmarks.md, and record the stripped size of the hello-world app and the cold time of `nix/runtime.sh` plus `nix/runtime.sh --prof` on the CI runner of each target.
- Criterion: keep `fat/1/3` unless another candidate is within 2% wall time on every row and gives a smaller hello-world app; then take the smallest such candidate. If `nix/runtime.sh` (four variants) takes more than 15 minutes cold on any CI runner with the chosen values, take `thin/16/3` instead and record the wall-time cost.
- Record the table and the chosen values in docs/implementation/benchmarks.md.

Measured so far (base, x86_64 Linux, 24 threads, every Fast entry kept as a root through the table) [V]:

| lto / cgu / opt | archive bytes | text bytes | relink after touching `eml_runtime` |
|---|---|---|---|
| fat / 1 / 3 | 12,285,364 | 1,385,038 | 10.8 s |
| fat / 16 / 3 | 12,359,166 | 1,408,945 | 8.7 s |
| thin / 16 / 3 | 15,329,398 | 1,740,950 | 4.1 s |
| fat / 1 / s | 11,908,268 | 1,159,410 | 9.5 s |
| fat / 1 / 2 | 12,189,052 | 1,343,949 | not timed |
| off / 16 / 3 | 29,288,374 | 2,209,625 | not timed |

**D-S2-4 Variants: the decided four.**

| variant (S3's name) | cargo features | contains |
|---|---|---|
| `base` | none | runtime, entry stubs, every exported row; Tls and Gui rows with bodies that reach no TLS or toolkit code |
| `tls` | `tls` | + `eml_tls`, rustls, aws-lc, the `Std.Tls` arms |
| `gui` | `gui` | + `eml_gui` with the native toolkit backend, the GUI `Park`, the Qt shim object (Linux) |
| `tls+gui` | `tls,gui` | both |

The archive's file name is cargo's (`libeml_rtlib.a`, `eml_rtlib.lib`) in every variant; S3's layout distinguishes variants by directory. Selection is the roadmap's rule (profile for `gui`, `Std.Tls` in the module graph for `tls`), implemented by S3's D-S3-5.

Measured cold build times on this machine [V]: none 20 s, `tls` 35 s, `gui` 19 s, `tls,gui` 17 s after `tls`. Native-library lines on x86_64 Linux [V]: `-lgcc_s -lutil -lrt -lpthread -lm -ldl -lc`; with `gui`, `-lQt6Widgets -lQt6Gui -lQt6Core -lGLX -lOpenGL -lstdc++` before them.

**D-S2-5 "Exactly one Rust static library" stays.** With rustc 1.100.1 a staticlib exports `rust_eh_personality` unmangled and carries a full copy of std [V: `nm`]. The `-Zstaticlib-*` flags are unstable and `hide` has no effect on Windows; they are not used. A `link` item that names another Rust `staticlib` is not supported: the link may fail with a duplicate-symbol message, or succeed and silently mix two copies of std (the linker extracts the second archive's members only for symbols still undefined [I]). This is documented in those words (docs/spec/native.md 「アプリの始まり」, S3's build.md, status.md), not detected: `eml build` does not open user archives. What each linker does is recorded by K-B (requirement K-B-1 in section 6); the docs keep the "not supported" wording whatever the record shows, and the record goes beside it as what was observed. A Rust `cdylib` is fine. The names the library defines unmangled are reserved against user C symbols by S1's D-S1-10.

**D-S2-6 What the library build must do (requirements on S3's `nix/runtime.sh`; this design defines no script).**
1. Build each of the four variants with D-S2-2's command, unchanged, with `MACOSX_DEPLOYMENT_TARGET=11.0` in the environment on macOS.
2. Take the archive from `target/rtlib/rtlib/` and the native libraries from the `native-static-libs` line; fail if there is not exactly one such line.
3. Library search paths, sonames, frameworks' search paths and CRT lines are facts of the link, not of the archive; they are S3's manifest lines (D-S3-14, D-S3-15, A4).
4. `--prof`: D-S2-18.

The script does no symbol check; that is D-S2-19's test.

Strata and `nix/crate-graph.sh` (unit U8). `eml_rtlib` is an artifact crate. Table edits: edge `eml_rtlib: eml_runtime`; FEATURES rows `eml_rtlib: tls = eml_runtime/tls`, `gui = eml_runtime/gui-native`; new edge `eml_runtime -> eml_io` (D-S2-7, added in U4). U8 adds no pattern list: it adds these lines after the `eml_runtime` closure lines, using the script's existing `$TOOL`, `$TLS`, `$GUI` variables (lines 203-205 today [V]):

```
expect_tree 0 "$TOOL" "the base library holds a compiler, an engine or a tool" -p eml_rtlib -e normal
expect_tree 0 "$TOOL" "the tls library holds a compiler, an engine or a tool" -p eml_rtlib -e normal --features eml_rtlib/tls
expect_tree 0 "$TOOL" "the gui library holds a compiler, an engine or a tool" -p eml_rtlib -e normal --features eml_rtlib/gui
expect_tree 0 "$TOOL" "the tls+gui library holds a compiler, an engine or a tool" -p eml_rtlib -e normal --features eml_rtlib/tls,eml_rtlib/gui
expect_tree 0 "$TLS" "the base library holds a Tls crate" -p eml_rtlib -e normal
expect_tree 0 "$GUI" "the base library holds a Gui crate" -p eml_rtlib -e normal
expect_tree 0 "$GUI" "the tls library holds a Gui crate" -p eml_rtlib -e normal --features eml_rtlib/tls
expect_tree_some '^eml_tls v' "the tls library lacks eml_tls" -p eml_rtlib -e normal --features eml_rtlib/tls
expect_tree 0 "$TLS" "the gui library holds a Tls crate" -p eml_rtlib -e normal --features eml_rtlib/gui
expect_tree_some '^eml_gui v' "the gui library lacks eml_gui" -p eml_rtlib -e normal --features eml_rtlib/gui
expect_tree 0 '^eml_io feature "tls"' "a library enables eml_io/tls" -p eml_rtlib -e features --features eml_rtlib/tls,eml_rtlib/gui -i eml_io
```

and one source check: `grep -c 'extern "C"' crates/eml_rtlib/src/lib.rs` is 2 and `grep -c 'no_mangle\|export_name' crates/eml_rtlib/src/lib.rs` is 1, else fail. S1's U8 adds `eml_jit` and `eml_aot` to `$TOOL` (S1's edit; the lines above then cover them). S3-U3 later moves the three variable definitions into `nix/crate-patterns.sh` and sources it; the lines above do not change. `eml_rtlib` has no tests. Its `main` collides with nothing: the crate is only ever linked as an archive.

### The app's start

**D-S2-7 `eml_runtime::process` is the process-level layer shared by `eml run`, `eml repl` and an app.** New module `crates/eml_runtime/src/process.rs`; `eml_runtime` gains the dependency `eml_io`.

```rust
pub const MAX_WORKERS: usize = 1024;
pub fn parse_workers(text: &str) -> Result<usize, String>;      // moved from eml_cli main.rs, same messages
pub fn workers_from_env() -> Result<usize, String>;             // EML_WORKERS, else available_parallelism().min(MAX_WORKERS), else 1
pub fn default_limits() -> Limits;                              // max_bytes = eml_io::physical_memory() / 5 * 4, else usize::MAX

pub struct Process { control: Arc<Control>, doorbell: Option<Arc<Doorbell>> }
impl Process {
    /// Control::new(limits), the doorbell, eml_io::interrupt::install. Once per process (install asserts).
    pub fn install(limits: Limits, mode: eml_io::interrupt::Mode) -> Process;
    pub fn control(&self) -> &Arc<Control>;
    /// RunConfig::new(Clock::real()).with_control(..) and, when the doorbell exists, .with_doorbell(..)
    pub fn config(&self) -> RunConfig;
    /// The GUI Park whose interrupt closure calls control.interrupt() and rings the doorbell.
    #[cfg(feature = "gui")]
    pub fn gui_park(&self, backend: Backend) -> ParkFactory;
}

/// Prints `runtime error: {e}` to stderr for Err. Ok: exit & 255, or 0. Err: 130 interrupted, 143 terminated, else 1.
pub fn exit_code(result: &Result<Finished, RuntimeError>) -> u8;

/// Runs the app's image once in the fast mode on the separate seat.
/// # Safety: `run::run`'s contract for `Loads::one(&app.image)` and `app.doors`; at most one call per `App` at a time.
pub unsafe fn run_app(app: &App, config: &RunConfig, host: HostRef) -> Result<Finished, RuntimeError>;

/// The whole start of a built app; never unwinds. Returns the process's exit code (0..=255).
/// # Safety: `run_app`'s; called once per process, on its first thread, before any other use of the runtime;
/// on unix `argv` points to `argc` NUL-terminated strings that live for the call.
pub unsafe fn start(app: &App, argc: c_int, argv: *const *const c_char) -> c_int;
```

These two are `unsafe fn` by their own preconditions. Ruling R4 of the plan is about functions that make stored code executable in the compiler's process; these run in the app's process and are not changed by it.

`start` is one `catch_unwind` around the steps below; on a caught panic (the default hook has printed it) the result is 101. After the steps or the catch it calls `std::io::stdout().flush()` and ignores the error, because Rust's own at-exit flush of std's line buffer does not run under a C `main`.

0. If `!eml_runtime::SUPPORTED`: print `error: native code is not supported on this machine` and return 2 (the text and code of `eml run` [V: `crates/eml_cli/src/main.rs:213-215`]). Unreachable in a library `nix/runtime.sh` installed; it exists so that the crate needs no compile-time assertion.
1. Under `cfg(feature = "gui-native")`: `eml_gui::claim_first_thread()` (D-S2-13).
2. `eml_io::process::adopt()` (D-S2-12).
3. Arguments: on unix, `argv[1..argc]` as `OsString`s (`CStr::from_ptr`, bytes as they are); on Windows, `std::env::args_os().skip(1)` (std reads `GetCommandLineW` whoever wrote `main`; `argc`/`argv` are ignored there because they are in the ANSI code page).
4. `workers_from_env()`; on `Err(m)` print `error: {m}` and return 2 (same text and code as `eml run`).
5. `Process::install(Limits { workers, ..default_limits() }, Mode::Run)`.
6. `config = process.config()`; under `cfg(feature = "gui-native")` add `.with_main_park(process.gui_park(Backend::Native))`.
7. `host = eml_io::script_host(PathBuf::new(), args)`.
8. `i32::from(exit_code(&run_app(app, &config, host)))`.

`run_app`, exactly (S1's D-S1-8, S2-1): if `!std::ptr::eq(app.abi, &eml_runtime::abi::MARK)` return the internal error `the app does not match its runtime` before reading any other field; `let mut argv = vec![0u64; app.doors.argv as usize]`; `let entrances = app.doors.entrances(argv.as_mut_ptr(), None)`; `let loads = unsafe { Loads::one(&app.image) }`; `run::run::<Fast>(&loads, &entrances, &config.clone().with_seat(Seat::Separate), host, Options::default(), None)`.

`eml_cli` uses the same pieces: `eml run` becomes `Process::install(Limits { workers, ..default_limits() }, Mode::Run)`, `process.config().with_debug_heap(..).with_load_only(..)`, `process.gui_park(backend)`, the JIT host's `execute(..)`, `exit_code(..)`, all on the process's first thread (D-S2-10); `eml repl` uses `Process::install(repl_limits(), Mode::Repl)`. `eml_cli`'s `default_limits`, `workers_from_env`, `parse_workers`, `gui_park`, `on_a_started_thread`, the exit-code `match` and the `interrupt` module are deleted; `repl_limits` stays in `eml_cli` and reads `eml_io::physical_memory()`.

Names: the JIT host's function is `eml_native::execute` until S1's U8 and `eml_jit::execute` after it. This document says "the JIT host's `execute`"; a grep that names the host's source directory means `crates/eml_native/src` before S1's U8 and `crates/eml_jit/src` after.

What the three existing functions become:
- `eml_runtime::run::run`: unchanged. It is the one run driver; the JIT host and `run_app` both call it.
- The JIT host's `execute`: as S1's D-S1-15 leaves it.
- `eml_cli::on_the_run_thread`: stays in `eml_cli`, used by `eml repl` and the `Repl` tests only.

**D-S2-8 `main` lives in the library** (text in D-S2-1). The object defines no `main` and no start code and is the same for both profiles (S1: D-S1-8). The library's defined unmangled global symbols are: `main`, S1's exported entries (`eml_x_*`, `eml_rt_*` without `eml_rt_audit_*`, `eml_fatal`), `eml_abi_<ID>`, `rust_eh_personality`, compiler-builtins (`__*`), LTO's `anon.*`, what the feature's C, C++ and Objective-C code brings (`aws_lc_0_*`, the Qt shim, the AppKit classes), and in the profiling configuration `eml_prof_on_sigprof`.

**D-S2-9 The object contract is S1's D-S1-8.** `eml_app: eml_runtime::image::App { abi, image, doors }`; the start reads nothing else by name. `App`, `Doors`, `DoorRow` and `eml_runtime::abi` are written by S1's units U3/U4; `run_app` depends on them.

**D-S2-10 Threads and stacks: which thread carries what. The same under `eml run` and in an app.**

| thread | runs | stack (`eml run` and app alike) |
|---|---|---|
| `eml-worker-0` | `main`, unpinned tasks, `par` children, `compute` jobs | 1 GiB reservation |
| `eml-worker-k`, k = 1..N-1 | unpinned tasks, `par` children, `compute` jobs | 1 GiB reservation |
| the process's first thread = the main worker | pinned tasks only (`start_on_main`, `run_on_main`, `Std.Gui.run`, tasks they start, and their `par` children when run on the forking thread); takes no job from any list | Linux: `RLIMIT_STACK` (8 MiB by default); macOS: 64 MiB; Windows: 8 MiB |

- `eml run` runs its main worker on the process's first thread on every OS and for every `--gui` value (ruling R1). The thread `eml-run` and `on_a_started_thread` are deleted. `eml` is linked with `-Wl,-stack_size,0x4000000` on macOS and `/STACK:8388608` on Windows [V: `crates/eml_cli/build.rs` lines 17, 20].
- Requirement on S3 (firm): the macOS row of the app's link table carries `-Wl,-stack_size,0x4000000` and the Windows row `/STACK:8388608`, the two values of `crates/eml_cli/build.rs`. Linux has no link-time control.
- Deep recursion is carried by workers 0..N-1. A self-hosted compiler's `main` and everything it forks runs there, on 1 GiB.
- The main worker's usable depth is its stack minus the 4 MiB the runtime keeps below `real`: about 4 MiB on Linux and Windows, 60 MiB on macOS. Exceeding it in eml code is the task's `ResourceLimit` IO failure, as on any worker (docs/spec/native.md 「タスクの上限」; the main worker measures its thread on its first term, 「メインのworker」). A first thread with 4 MiB or less gives the existing error `the calling thread's stack is too small for main-thread tasks`.
- The rule for programs, written in docs/spec/stdlib.md 「メインのworker」: a pinned task that needs depth hands the work to a worker with `start_off_main`, `spawn_off_main` or `compute`.
- The open point "worker 0のスタック" is settled as the thread form: `Seat::Separate`, no re-execution of `main`, the first thread is never worker 0. The 1 GiB reservation is not configurable in this stage.

**D-S2-11 Run-time configuration surface: the environment variable `EML_WORKERS`, nothing else.** The app's whole argument list belongs to the program. `EML_WORKERS` has the meaning, parser and errors of `eml run`. No counterpart of `--debug-heap`, `--stats`, `--load-only`, `--gui` (a gui-profile app always uses `Backend::Native`; `EML_GUI` is not read) or `--prof`. Limits are `default_limits()`: 80% of the machine's physical memory per process, as `eml run`; it is a ceiling, not a reservation. A settable memory limit and a container-aware default are deferred for `eml run` and apps together; U7 adds the roadmap entry (text in section 8).

**D-S2-12 Process-global state under a C `main`.** New `eml_io::process::adopt()` (safe; unix only, a no-op on Windows) does the two things Rust's runtime start does that eml relies on:
- opens `/dev/null` on any of fds 0, 1, 2 that is closed;
- sets SIGPIPE to `SIG_IGN` (it is `SIG_DFL` under a C `main` [V]; docs/spec/object-model.md requires it ignored).

What Rust's runtime start does and an app goes without, each stated in the spec section:

| Rust runtime start | In an app |
|---|---|
| names the first thread `main` | unnamed: a Rust panic message on it reads `thread '<unnamed>'` [V]; `thread::current()` works [V] |
| installs the guard-page handler (`sigaltstack`, SIGSEGV/SIGBUS) | not installed: a native stack overflow outside eml's limits ends the process with the OS's fault and no message. eml code cannot reach it (limits at `hard`, 2 MiB above the base); runtime Rust frames under an entry run inside that 2 MiB margin, as under `eml run` |
| flushes std's stdout buffer at exit | `start` flushes it (D-S2-7) |
| records `argc`/`argv` | `start` receives them (D-S2-7) |

Signal handlers and masks are those of `eml run`: `Process::install` installs the handlers before any thread exists and unmasks the two signals on the first thread; `sequence::run` masks the first thread after starting worker 0. One difference goes into the spec: threads that library initializers start before `main` are outside eml's masks (the JIT masks around `dlopen`; an app cannot), so a signal delivered to such a thread does not interrupt a blocking read on worker 0 with `EINTR`; the stop is then seen at the next safepoint or wake.

**D-S2-13 Windows.**
- First thread: `eml_gui` gains `pub fn claim_first_thread()`. On Windows it stores `GetCurrentThreadId()` in a `OnceLock<u32>` (a second call keeps the first value); elsewhere it does nothing. `winui::create` replaces the thread-name test with "the record exists and equals `GetCurrentThreadId()`", else the same `NotAvailable("cannot open the GUI: the GUI opens only on the main thread")`. Callers, both under `cfg(feature = "gui-native")` and both as the first statement on the first thread: `process::start` and `eml_cli`'s `fn main`. A caller that claims from another thread gets a window on that thread; WinUI allows it, so the function is safe. AppKit and Qt keep asking the OS.
- Console-less stdio in the gui profile: no code. `StdHost` writes through `std::io::stdout()`/`stderr()` and reads `std::io::stdin()`; std treats an invalid standard handle as "write succeeds, read returns 0" [I]. Decided by K-C before the plan is final (requirement K-C-1 in section 6); the lasting guard is test P-12. Fallback if K-C shows otherwise: `process::start` builds the host with sinks and an empty stdin when `GetStdHandle` returns null.
- CRT: S3's D-S3-12, through S3's `.cargo/rtlib.toml`. `/SUBSYSTEM`, `/ENTRY:mainCRTStartup` and `/STACK` are S3's flags.

**D-S2-20 The app's exit codes (the one table; S3's G-S3-4 and build.md cite it).** G-S3-4's rule is about the `eml` tool; a built app follows this table, which is `eml run`'s for the same run result plus the two rows that exist only at an app's start.

| code | when | stderr |
|---|---|---|
| 0 | `main` returned and no `exit` was called | nothing from the runtime |
| `n & 255` | the program called `exit n` | nothing from the runtime |
| 1 | the run ended with a runtime error, including internal errors such as `the app does not match its runtime` and a worker thread that cannot start | `runtime error: {e}` |
| 2 | the start was refused before the run: `EML_WORKERS` is not a worker count; or the target is unsupported (step 0 of `start`) | `error: EML_WORKERS: {message}`; `error: native code is not supported on this machine` |
| 130 | the run was interrupted (SIGINT; Ctrl-C on Windows) | as `eml run` |
| 143 | the run was terminated (SIGTERM; close and shutdown on Windows) | as `eml run` |
| 101 | a Rust panic in the runtime (a defect of eml) | the panic message |

Rows 0 to 1, 130 and 143 are produced by `process::exit_code`, the same function `eml run` uses, so they cannot differ between run and built. Death by an OS fault (D-S2-12's table) has no code of this table. A profile-write failure and every other tool failure of `eml run` are `eml_cli`'s (S3's D-S3-6); they are not run results and do not pass through `exit_code`, so they are not a second mapping.

### The driver factory

**D-S2-14 The clock is the driver factory, it is opaque, and it lives in `eml_io`.** `eml_sched::driver::Clock` (the enum) and `RunClock`'s `Real`/`Virtual` arms are replaced by:

```rust
// eml_io/src/clock.rs
/// The time base of one run or session, and the maker of its drivers. Sealed: only eml_io implements it.
pub trait Timebase: sealed::Sealed + Send + Sync + std::fmt::Debug {
    fn is_virtual(&self) -> bool;   // the kind of the drivers this base makes; the one source of a run's kind
    fn now(&self) -> Duration;
    fn driver(&self, seed: Option<u64>) -> io::Result<Made>;
}
pub struct Made { pub driver: Box<dyn IoDriver>, #[cfg(unix)] pub poll: Option<RawFd> }

/// Which drivers a run makes. The fields are private; only the two constructors make one.
#[derive(Clone, Copy, Debug)]
pub struct Clock { virtual_time: bool, start: fn() -> Arc<dyn Timebase> }
impl Clock {
    pub fn real() -> Clock;         // the only code that names RealDriver
    pub fn virtual_time() -> Clock; // the only code that names TestDriver
    pub fn is_virtual(self) -> bool; // equals self.start().is_virtual(); a unit test of eml_io pins it for both
    pub fn start(self) -> Arc<dyn Timebase>;
}
```

- `eml_sched`: `RunClock` becomes `enum RunClock { Made(Arc<dyn Timebase>), Injected }` with `kind()`, `driver()`, `now()` as today. `kind()` stores nothing: for `Made(base)` it is `DriverKind::Virtual` when `base.is_virtual()`, else `DriverKind::Real`; for `Injected` it is what it is today. `RunClock::start(clock: Clock)` is `RunClock::Made(clock.start())`. The arm's field is public, as every variant field is, and that is harmless: the only values of type `Arc<dyn Timebase>` are those `Clock::start` returned, and each reports its own kind, so safe code cannot label a test driver as real. `Clock` keeps its private flag only to answer `is_virtual` before a time base is started. `DriverKind` stays. Every `match` on `Clock::Real | Virtual` in non-test code (`eml_runtime/src/run.rs:155`, `session.rs:178`) becomes `clock.is_virtual()`.
- Why the public surface is unforgeable: `Timebase` is sealed, so only `eml_io`'s two private types implement it; a `Timebase` object can only come from `Clock::start`, a `Clock` only from the two constructors, so every driver that reaches a run through `RunClock::Made` was made by `eml_io` and is of the kind its base reports. `Made`'s public fields let safe code build a `Made` value, but nothing accepts one. `RunClock::Injected` carries no driver; the driver itself still enters only through the two `unsafe fn`s of R-3.
- `RunConfig` loses `Default`. The constructor is `RunConfig::new(clock: Clock)`; `with_clock` stays.
- Who passes what: `eml run`, `eml repl` and the app pass `Clock::real()` (through `Process::config`); tests and `eml_test_support` pass `Clock::virtual_time()`; `NativeMachine::with_driver` is unchanged.
- Rule that makes the test driver absent from an app: no non-test code of `eml_sched`, `eml_runtime` or `eml_rtlib` calls `Clock::virtual_time`. Then nothing reachable from the library's roots references `TestDriver`, and LTO drops it. Measured: with the one dynamic reference in `RunClock::driver` removed, the library and the linked executable have 0 `TestDriver` symbols (18 before) and the stripped executable shrinks by 33 KB [V].
- The edge `eml_sched -> eml_io` stays: `eml_sched` needs `eml_io` for threads with reservations and masks, and now for `Clock`, `Timebase` and `Doorbell`.

### Moves

**D-S2-15 Into `eml_io`.**
- `eml_sched/src/doorbell.rs` moves to `eml_io/src/doorbell.rs` (`eml_io::Doorbell`), with its tests. `eml_sched` names `eml_io::Doorbell`; no re-export.
- `eml_cli/src/interrupt/{mod,unix,windows}.rs` move to `eml_io/src/interrupt/` unchanged in behaviour: `pub mod interrupt { pub enum Mode { Run, Repl }; pub const INTERRUPT_EXIT_CODE: u8 = 130; pub const TERMINATE_EXIT_CODE: u8 = 143; pub fn doorbell() -> Option<Arc<Doorbell>>; pub fn install(control: Arc<Control>, doorbell: Option<Arc<Doorbell>>, mode: Mode); }`. The unit tests move with it.
- `physical_memory()` moves to `pub fn eml_io::physical_memory() -> Option<usize>`.
- `eml_io`'s `windows-sys` features gain `Win32_System_Console` and `Win32_System_SystemInformation`; `eml_cli` drops the `libc` and `windows-sys` uses these moves empty.
- The `unsafe` allowance sentence on `eml_cli`'s `physical_memory` and the matching prose in architecture.md are rewritten for the new places.

### Features, checked mode, the profiling twin

**D-S2-16 Features as seen from the library.** `tls` gates in `eml_runtime` what it gates today. `eml_rtlib`'s `gui` is `eml_runtime/gui-native`. In `process.rs`, `Process::gui_park` is under `cfg(feature = "gui")` (it takes any backend; `eml run --gui stub` uses it), and the two lines of `start` that claim the thread and install the native `Park` are under `cfg(feature = "gui-native")`. `eml_io/tls` (the test driver's terminators) is never enabled by the library.

**D-S2-17 Checked mode is not in the library, and `eml_runtime` declares no checked-mode feature.** Entries are generic over the mode and are compiled only where instantiated; the library instantiates `Fast` alone (S1's D-S1-4 exports `Fast` wrappers; D-S1-5 makes an app fast mode only). A feature would therefore remove nothing from the build, on any machine. Guard: test L-2 of D-S2-19 [V here; V-S1 with the real export macro]. The roadmap sentence about the feature is replaced by this guard; if the guard ever fails, the cause is a new non-generic use of `Checked` in the runtime closure and is fixed there.

**D-S2-18 The profiling twin: built and checked in CI, not installed, not looked up (ruling R2).**
- Build (requirement on S3's script): `bash nix/runtime.sh --prof [DIR]` builds all four variants with D-S2-2's command plus `--config .cargo/prof.toml`, with `--target-dir target/rtlib-prof`; the archives are `target/rtlib-prof/rtlib/libeml_rtlib.a`; it installs the same three files per variant into DIR, default `target/lib/eml/runtime-prof`. All four, not one, so that the script has one loop and no variant argument. `--prof` on Windows fails with `error: the profiling build is unix-only`: the profiling build exists on the three unix targets only [V: `ci.yml` job `prof`].
- Who calls it: the CI job `aot` on its three unix runners, as the step `bash nix/runtime.sh --prof` after `bash nix/runtime.sh`. Nothing else: `nix/dist.sh`, `flake.nix` and `release.yml` do not call it, and no distribution holds a `lib/eml/runtime-prof` directory in this stage. No workflow file contains a cargo command for `eml_rtlib`.
- What checks it: test L-6 of D-S2-19, which reads the directory `runtime-prof` beside the runtime dir.
- `eml build` in a profiling-build `eml`: the same code as in any `eml`. No `cfg(eml_prof)` appears under `crates/eml_cli/src/build`; there is no twin lookup; it locates `lib/eml/runtime` by S3's `Runtime::locate` and links the default library, and the app it builds is not profiled. This is sound because the twin and the default library have the same `abi::ID` (S1's S2-4) and so has the profiling `eml`. Consequences for S3: a distribution of the profiling `eml` (the Nix package `eml-prof`) installs `lib/eml/runtime` with the default libraries, by the same `nix/runtime.sh PREFIX/lib/eml/runtime` line as `eml`; in a checkout `target/prof/release/eml build` needs `EML_RUNTIME_DIR=target/lib/eml/runtime` (rule (2) finds nothing under `target/prof`), and S3's D-S3-13 sentence about `target/prof/lib/…` is deleted. The profiling-build test command of CLAUDE.md runs no `aot::` test (they are `#[ignore]`d), so it needs no library.
- `prof-aot` adds the sampler start to `process::start`, makes `eml build --prof` look up `runtime-prof`, and ships the tree.

**D-S2-19 The library-level symbol check: one home, tests `aot::library::*` in S3's layer (b)** (`crates/eml_cli/tests/aot.rs`, written in S3-U6, `#[ignore]`d like every `aot::` test, read with the `object` crate from the archives the manifests name in the runtime dir). It covers S1's S2-6. A symbol is "unmangled" when its name, after removing the one leading `_` of Mach-O, starts with none of `_ZN`, `_R`, `?`. The required tests:

| test | over | requires |
|---|---|---|
| L-1 | each of the four archives | the set of defined, unmangled global symbols is within D-S2-8's list for that variant, written in the test as a list of patterns per variant and object format. The ELF lists come from the first run of the test on the two Linux runners; Mach-O from K-B's record (`base`, `tls`) and K-E's (`gui`); COFF from K-B's (`base`, `tls`) and K-C's (`gui`); a name outside a list is a decision (S1's D-S1-10 reserves against the list) |
| L-2 | each of the four | no defined symbol, mangled or not, contains `Checked` or `TestDriver` (as an identifier: see the plan's NA-25 "Applied" line) |
| L-3 | each of the four | `main` is defined exactly once |
| L-4 | `base`, `gui` / `base`, `tls` | no defined symbol contains `aws_lc` or `rustls` / `eml_gui` |
| L-5 | the four together | each defines exactly one `eml_abi_<16 hex>_<16 hex>` (AM-14, AM-14a); the four names are equal and equal `eml_runtime::abi::SYMBOL` of the test binary; the set of defined `eml_x_*`, `eml_rt_*`, `eml_fatal` names is the set of non-audit rows of `eml_runtime::entries::<Fast>()` (S1's D-S1-4) |
| L-6 | unix only; each of the four archives in `runtime-prof` beside the runtime dir | L-1 with the one extra name `eml_prof_on_sigprof`, which is defined; L-2 to L-4; the same `eml_abi_<16 hex>_<16 hex>` name as L-5. And no default archive defines a symbol containing `eml_prof_on` |

A missing `runtime-prof` directory on unix fails L-6 with the command `bash nix/runtime.sh --prof` in the message.

## 2. Rationale

- **`main` in the library, logic in `eml_runtime`.** The start needs Rust; a generated `main` would only add a call ABI. A `main` inside the archive links with no object at all [V]. `eml_rtlib` holds symbols only, so no logic is compiled only through a linked app.
- **The separate seat is already the app's shape.** `sequence::run` on `Seat::Separate` creates worker 0 on its own reserved stack, runs the main worker's loop and `Park` on the calling thread, joins, and `settle` folds the heaps and yields the exit code [V: read]. docs/future/native.md line 125 lists the same steps.
- **Four variants.** With S1's exports every `eml_x_Tls*` wrapper is a root of the library, so the `tls` library keeps the Rust TLS code and its archive member references aws-lc; the final link extracts those members, and their own GC roots stay: 17 `aws_lc` symbols and aws-lc's constructor in an app that references no entry, on x86_64 ELF [V-S1]. Absence by construction is the only form that holds on all three formats; the no-feature library has 0 `aws_lc` and 0 `rustls` symbols in every probe [V-S1].
- **`gui` axis.** It changes the link line and brings C++ and Objective-C objects; the profile is the author's choice.
- **Stacks.** Only workers can have a reserved stack on every OS: the main worker must be the process's first thread whenever a native GUI may open (AppKit and Qt ask the OS), and Linux fixes the first thread's stack at `exec`. `eml run` on the first thread everywhere is the one arrangement in which each of the three thread kinds has the same stack run and built on every OS; the profile then cannot change a program's depth either. Pinned tasks exist for thread-bound resources, and the library already offers `start_off_main` and `compute` to leave the main worker.
- **`TestDriver` is in every app today** (18 symbols after `--gc-sections` [V]) because `RunClock::driver` chooses at run time; only a value the artifact passes removes it [V].
- **The clock must be opaque**: R-3 lets a driver the engine did not make in only through `unsafe fn`.
- **`RunConfig::default()` picking the virtual clock cannot survive**: it would make `eml_sched` call the test constructor.
- **Explicit `argc`/`argv` on unix.** std's own capture is a glibc `.init_array` hook; it worked under `--gc-sections` [V], but passing what the C runtime hands over depends on no linker or libc behaviour.
- **First thread on Windows by record.** WinUI has no first-thread requirement; the rule is eml's, and the only party that knows the first thread on Windows is the process entry.
- **The symbol check as tests, not in the script.** The `object` crate reads ELF, Mach-O and COFF archives the same way; the script would need `nm` on two systems and `dumpbin` on the third, and the Windows runner's shell has neither on `PATH` by default [I]. The tests already depend on the installed runtime dir.
- **All four twins.** Building one would give `nix/runtime.sh` a variant argument that `prof-aot` deletes again; the cost is four more library builds on three runners, counted in U9's record.
- **Exit code 1 for `the app does not match its runtime`.** It arrives as a `RuntimeError` through the one mapping; a separate code would need a second path for an error the linker already prevents (the object's reference to `eml_abi_<ID>` does not resolve against another library).
- **Self-hosting.** Deep recursion on 1 GiB workers; the 80% ceiling for big heaps; `EML_WORKERS` inherited by spawned tools; SIGPIPE ignored and fds 0 to 2 open for pipelines to linkers; a compiler that does not import `Std.Tls` links `base` and carries no TLS code.

Cost model. Start: `adopt` (at most 4 syscalls), one `Control`, two `sigaction`s, one pipe, N thread starts with 1 GiB reservations (address space only), `fill_data` (linear in the load-time constants). No compilation. Fast path: generated code calls entries directly (S1's cost model); the library's LTO optimizes across `eml_runtime`, `eml_sched`, `eml_heap` and std, never across the boundary to generated code. Given up: inlining entries into generated code; a fast exit that skips the heap fold (kept so finalizers and end checks behave as under `eml run`; linear in the heap at exit); a configurable worker stack; a big stack for pinned tasks (about 1 GiB under `eml run` on Linux and Windows today, about 4 MiB after this stage). Trade against native speed: none relative to the JIT; relative to a fully LTO'd native program, every runtime call is a real call.

## 3. Alternatives considered and rejected

- Two variants with TLS decided by the final link (an earlier proposal, A-S2-1): aws-lc's constructor stays in every app [V-S1]; withdrawn.
- A `tls` library that drops aws-lc's roots by linker flags or by patching the archive: per-format, unverifiable here; rejected.
- `main` generated in the object: adds an ABI and start code to the object; rejected (S1 concurs).
- A second build script and a `.libs` sidecar: duplicates S3's `nix/runtime.sh` and manifest; dropped.
- The twin built by a cargo command in `ci.yml`: a second place that spells the library build, against G-S3-10; replaced by `nix/runtime.sh --prof`.
- The twin in `target/prof`: `.cargo/rtlib.toml`'s flags and the `rtlib` profile would share a target directory with the profiling workspace build; S3's `target/rtlib-prof` taken.
- The symbol check inside `nix/runtime.sh`: rationale above; rejected.
- A twin lookup in the profiling `eml` (`runtime-prof` when `cfg(eml_prof)`): nothing in this stage can start the sampler in an app, so the twin would behave as the default library; rejected until `prof-aot`.
- The main worker on a spawned 1 GiB thread in console apps: gui apps cannot do it, so depth would depend on the profile; rejected.
- Raising the first thread's stack to 1 GiB by link flags: impossible on Linux; rejected. (macOS gets 64 MiB only to equal `eml`.)
- Windows first thread by Toolhelp enumeration: non-atomic, can fail under restricted tokens; rejected for the record.
- `std::env::args_os()` on unix: rests on libc and linker behaviour; rejected.
- Keep `Clock` as an enum with two constructors in `eml_sched`: `eml_sched` keeps naming the test driver; rejected.
- The kind as a field of `RunClock::Made` beside the time base: variant fields are public, so safe code could pair a test time base with the real label, and the flag would be stored twice; the kind is the time base's own answer instead.
- `const _: () = assert!(eml_runtime::SUPPORTED)` in `eml_rtlib`, or `cfg` on the crate's contents: the first breaks workspace builds on unsupported targets; the second gives the symbol-only crate a target list to keep in step with `arch/`. A run-time refusal in `start` needs neither.
- A public `Timebase` trait or `fn` fields on `RunConfig`: safe code could supply a driver; rejected.
- Interrupt handling in `eml_sched` or `eml_runtime`: `eml_sched` may hold no `extern "C"` function; `eml_io` already owns the masks of the same signals; rejected.
- `-Zstaticlib-hide-internal-symbols`: unstable, no effect on Windows; rejected.
- `EML_MAX_BYTES` now: `eml run` has no such setting either; one design for both later (section 8); rejected for this stage.
- An in-process test of `run_app`'s success path over a JIT-made `App`: the JIT host does not hand out its `App`, and a function added for the test would be a test-only hook; the success path is first run by S3's app tests (section 7, test health).

## 4. Amendments to decided policy

Status: A-S2-2 and A-S2-4 are accepted by rulings R2 and R1; the others are approved with the plan. None has a fallback that a spike can still force: K-B, K-C and K-E decide details inside D-S2-13, D-S2-19 and S3's CRT choice, not these amendments.

**A-S2-1** Withdrawn. The decided four variants and the decided selection rule stand.

**A-S2-2 (accepted) The profiling twin is built and checked in CI but not shipped until `prof-aot`.** Replaces: 「配布は両方を同梱する」. Evidence: nothing in this stage links a twin; a twin built now lacks the sampler start `prof-aot` must add to `process::start`; the configuration builds and exports `eml_prof_on_sigprof` [V].

**A-S2-3 The C symbol `eml_run_pending` does not enter in this stage.** Replaces: docs/future/native.md line 47's last two sentences and the name in docs/spec/native.md's list of unprefixed symbols. Evidence: `main` and the GUI `Park` are Rust; no C caller exists. The unprefixed symbols are `eml_enter` (Rust-only), `eml_fatal`, `main`.

**A-S2-4 (accepted) `eml run` runs on the first thread on every OS.** Replaces: decision 9's 「`eml run`のメインのworkerは…`Options.stack`を予約したスレッド`eml-run`で動く」, docs/spec/native.md 「メインのworker」's paragraph on `eml-run`, and `on_a_started_thread`. Evidence: D-S2-10's table. Cost: pinned tasks under `eml run` on Linux and Windows get about 4 MiB of depth instead of about 1 GiB; docs/spec/stdlib.md's worked figure for `par` in pinned tasks is rewritten with the new sizes.

**A-S2-5 `Clock` becomes the opaque driver factory in `eml_io`; `RunConfig` loses `Default`.** Replaces: docs/spec/io.md 「時計とdriver」 and docs/spec/scheduler.md's description of `RunConfig`/`Clock`. This is the roadmap's "driver factory" made concrete.

**A-S2-6 `Doorbell` moves to `eml_io`; `default_limits` and the worker-count parsing move to `eml_runtime::process`; new edge `eml_runtime -> eml_io`.** Extends the roadmap's move. Evidence: the handler must ring the doorbell from the crate it lives in.

**A-S2-7 The WinUI backend's first-thread test reads a record made at the process entry.** Replaces: architecture.md 「WinUIだけは、Rustのruntimeが`main`と名づけたスレッドかどうかで決める」. Evidence: a thread not started through Rust's runtime has no name [V on Linux].

**A-S2-8 The checked-mode feature sentence is replaced by a symbol guard.** Replaces: roadmap 「ビルドの時間が問題になったら、`eml_runtime`が検査モードのfeatureを宣言し…」. Evidence: D-S2-17.

**A-S2-9 The macOS link row of an app carries `-Wl,-stack_size,0x4000000`** (addition to docs/future/native.md 「AOT と配布」; S3's table). Follows from A-S2-4 (ruling R1). Evidence: D-S2-10.

## 5. Assumptions made

| Assumption | Impact if false |
|---|---|
| std treats a missing console as discard/EOF on Windows [I] | K-C-1 decides; fallback of D-S2-13 |
| `std::env::args_os()` returns the wide command line on Windows under a C `main` [I: std's documented source is `GetCommandLineW`] | K-C-1 shows it; `start` then calls `GetCommandLineW`/`CommandLineToArgvW` itself |
| `+crt-static` reaches aws-lc-sys's C build on Windows (S3's AS2) [I] | S3's fallback: no `.cargo/rtlib.toml` |
| `#[link]` and `cargo:rustc-link-lib` of dependencies appear in `native-static-libs` on macOS and Windows [I; V on Linux incl. Qt] | S3 adds the missing names as manifest lines per target (its AS6) |
| The Qt shim's static library is bundled into the staticlib [V indirectly: the gui library links with the dynamic Qt names only] | none |
| S1's `export_name` wrappers stay global and are dropped when unreferenced on Mach-O and COFF [I; V-S1 on ELF] | K-B decides; rule in section 6 |
| `cargo rustc --features ""` is the featureless build [I] | the script omits the flag for `base` |
| A GUI-subsystem process started by PowerShell's `Start-Process` has no standard handles [I] | K-C-1 finds the way to start one without; P-12 uses that way |

## 6. Implications for implementation

### Requirements on other designs

S1: none beyond its own D-S1-4, D-S1-8, D-S1-12/13. Its S2-1..S2-6 are met by D-S2-7 (`run_app`), D-S2-8/D-S2-19 (symbols), D-S2-2 (baseline, deployment target), D-S2-18 and L-6 (twin's ID), D-S2-4 (variants). Two wording corrections for its criteria: G-S1-4's check reads "the `extern "C"` block of `eml_rtlib` declares one static"; G-S1-5's grep reads `no_mangle\|export_name` and expects D-S2-1's list.

On K-B (S1 leaves the decision to this design): if on a target the linker does not drop unreferenced wrappers of the `base` library, nothing here changes; the property "no TLS or toolkit code in a `base` app" holds by construction (L-4), the cost is size, S3's address-subset assertion is limited to the targets where K-B showed the drop, and the roadmap gets an entry for that target's dead-strip. If on a target the wrappers are not global in the archive, the link fails and S1's fallback applies.

K-B-1 (addition to spike K-B, every runner): build a second Rust `staticlib` whose one exported function `#[unsafe(no_mangle)] extern "C" fn second() -> usize` allocates a `String` and returns its length, and link it after the probe library in the executable that references `eml_fatal`, with a C object calling `second`. Record per runner: the linker's exit code; on failure the first duplicate-symbol line; on success whether the executable runs and exits 0. The record decides nothing in the design (D-S2-5 says "not supported" either way); it is written beside that sentence in native.md as the observed behaviour.

S3 (build.md):
- S3-1 `nix/runtime.sh`: D-S2-6 and D-S2-18, including the Windows refusal of `--prof` and target directory `target/rtlib-prof`. It is the only file that holds D-S2-2's command.
- S3-2 `.cargo/rtlib.toml`: created by S3-U4 only, existing only if K-C passes.
- S3-3 Link rows: macOS `-Wl,-stack_size,0x4000000`; Windows `/STACK:8388608`.
- S3-4 `nix/dist.sh`, `flake.nix`, `release.yml`: no `runtime.sh --prof` call and no `runtime-prof` directory; the profiling `eml`'s package installs `lib/eml/runtime` with the default libraries; D-S3-13's `target/prof/lib/…` sentence is deleted (D-S2-18).
- S3-5 CI job `aot`: the step `bash nix/runtime.sh --prof` on the three unix runners.
- S3-6 Tests L-1 to L-6 (D-S2-19) in `aot.rs`, in S3-U6.
- S3-7 Tests P-1 to P-13 below in `aot.rs`, in S3-U6. S3 owns the test code, the programs and where they live.
- S3-8 Exit codes of an app: cite D-S2-20; G-S3-4 applies to `eml`.
- S3-9 Order: S3-U1 (the exit rule in `main.rs`) comes after this design's U4 and U6. After them `cannot start the run's thread` exists only on the REPL's path, and S3-U1 edits tool failures only, not `exit_code`.
- S3-10 `nix/crate-patterns.sh` (S3-U3): moves `$TOOL`, `$TLS`, `$GUI` out of `nix/crate-graph.sh` and sources them there; U8's lines stay as written.
- S3-11 The manifest's `archive` value is cargo's file name.
- K-C-1 (addition to spike K-C, windows-2025): the probe library's `main` writes one line to stdout and flushes, writes one line to stderr, reads stdin to its end, prints its arguments from `std::env::args_os()`, and returns 7 when every call returned `Ok`, else 1. Run the gui-row executable (a) with stdout redirected to a file and a non-ASCII argument: the file holds the line and the argument, exit 7; (b) with no console and no redirection (`Start-Process -Wait -PassThru`): exit 7. Decides D-S2-13's console-less rule and the `args_os` assumption before the plan is final.

Required app-level tests (S3-7). "The same as `eml run`" means stdout, stderr and exit code of the app equal those of `CARGO_BIN_EXE_eml run` on the same file with the same arguments, stdin and environment.

| test | program and setup | requires |
|---|---|---|
| P-1 | prints its arguments; arguments `a`, the empty string, `é`, and on Linux one that is the single byte 0xFF | the same as `eml run`; on Windows with `é日本` instead of the byte; on unix the 0xFF run also exits 1 with `argument 3 is not valid UTF-8` (AM-15) |
| P-2 | hello-world with `EML_WORKERS=x`; again with `EML_WORKERS=0` | stderr ``error: EML_WORKERS: `x` is not a number of workers`` for the first, the same as `eml run` for both; empty stdout; exit 2 |
| P-3 | `exit 300`; a program that fails with a runtime error; hello-world | exit 44; `runtime error: ` line and exit 1; exit 0 |
| P-4 | prints `abc` with no newline, then fails with a runtime error; stdout is a pipe | stdout is exactly `abc`; exit 1 |
| P-5 (unix) | prints 100,000 lines; the reader closes the pipe after the first line | the app is not ended by a signal (`ExitStatus::signal()` is `None`); its exit code is the same as `eml run`'s in the same setup |
| P-6 (unix) | prints `ready`, then sleeps 30 s on the real clock; the test sends SIGINT after reading `ready`; again with SIGTERM | exit 130 and 143, each within 5 s |
| P-7 | `main` recurses, not in tail position, to a depth N whose frames need more than 64 MiB and less than 512 MiB of stack | succeeds with its output, on every target |
| P-8 | the same recursion to N inside `run_on_main` | ends with the `ResourceLimit` failure; the same as `eml run`, on every target |
| P-9 | a recursion inside `run_on_main` whose frames need about 1 MiB | succeeds, on every target |
| P-10 (macOS) | any built app | `LC_MAIN`'s `stacksize` is 0x4000000 (S3 already checks `SizeOfStackReserve` 8388608 on Windows) |
| P-10b (macOS) | the recursion of P-7 inside `run_on_main` at depth 500,000 (about 16 MiB at 32 B a frame: well over 8 MiB, under the main worker's about 60 MiB), as `cli.rs` `runs_a_deep_pinned_task` does for `eml run` (AM-15) | succeeds with its output |
| P-11 (unix) | reads stdin to its end and requires it empty (else `exit 3`), then writes a fixed line to a file named by its argument and prints another line; started by `sh -c '"$0" "$1" <&- >&- 2>&-'` (AM-15) | exit 0; the file holds exactly the fixed line |
| P-12 (Windows) | `gui`-profile program that prints, reads stdin to its end and calls `exit 7`; started with no console and no redirection, the way K-C-1 found | the executable's PE subsystem is 2 (GUI), checked before the start (AM-15); exit 7 |
| P-13 | hello-world (`console`) | no symbol containing `aws_lc`, `rustls`, `Checked`, `TestDriver`, `eml_rt_audit_` (S3's own symbol test; the `eml_x_` rule is S3's, by address) |

N for P-7 and P-8 is one constant in the test, chosen so that P-8 fails on macOS too (its first thread has 64 MiB).

### Units

One commit each, in order. "Suite" = `cargo test --workspace -q`, `cargo clippy --all-targets -- -D warnings`, `bash nix/crate-graph.sh --check`.

| # | Unit | Depends | Spec/doc written in the commit |
|---|---|---|---|
| U1 | Move `Doorbell` to `eml_io` | – | architecture.md per-crate sections; scheduler.md 「シグナルと監視のスレッド」 |
| U2 | Move `interrupt` and `physical_memory` to `eml_io` | U1 | scheduler.md 「上限と割り込み」; architecture.md 「公開の面と`unsafe`」 |
| U3 | `eml_io::Clock`/`Timebase`; `RunClock` reshaped; `RunConfig::new`; all call sites | – | io.md 「時計とdriver」; scheduler.md 「runの手順」; lir.md R-3 |
| U4 | `eml_runtime::process`: `Process`, limits, workers, `exit_code`; `eml_cli` uses them; edge `eml_runtime -> eml_io` | U2, U3 | architecture.md 「crate の依存関係」, 「CLI と lib API」; scheduler.md 「上限と割り込み」 |
| U5 | `eml_gui::claim_first_thread`; WinUI check; `eml_cli`'s `main` claims | – | architecture.md 「`eml_gui`の内部」 |
| U6 | `eml run` on the first thread; delete `on_a_started_thread` | U4 | native.md 「メインのworker」; stdlib.md 「メインのworker」 and the `par` figure; future/native.md decision 9; architecture.md 「CLI と lib API」 |
| U7 | `eml_io::process::adopt`; `process::run_app` and `process::start`; the mismatch test | U4, U5, S1's U3 and U4 (`App`, `abi::MARK`), K-C (the console-less rule) | native.md new section 「アプリの始まり」 (start order, arguments, `EML_WORKERS`, D-S2-20's table, D-S2-12's table, signals and loader threads, D-S2-10's table); object-model.md SIGPIPE sentence; roadmap entry of section 8 |
| U8 | Crate `eml_rtlib`, `[profile.rtlib]`, crate-graph tables, closure lines and source check | U7, S1's U4 (the export macro), K-B | architecture.md (`eml_rtlib`, strata); native.md 「アプリの始まり」 (the one-staticlib rule, the symbol list); future/native.md lines 47, 103, 125, 145; roadmap line 36 (A-S2-2, A-S2-3, A-S2-8) |
| U9 | Measure and fix `[profile.rtlib]` (D-S2-3) | S3-U6 | benchmarks.md |

Order against S1 (a recommendation; the plan's order wins): U1 to U6 depend on nothing of S1 or S3, on no spike and on none of U7 to U9, and go first, before S1's U1, in this stage or as a stage of their own. Then the mass edit of U3 (322 `RunConfig::default()` sites in 69 files; 112 lines in 33 files that name `Clock::Real` or `Clock::Virtual`, not counting `RunClock::`) is done once on today's tree, S1's new tests are written with `RunConfig::new`, and S1's U8 moves already-edited files. U7 goes anywhere after S1's U4; it does not need S1's U6, because its only in-process test builds its `App` by hand. U8 follows U7. U9 is the only unit after S3's.

Candidate completion criteria:
- U1/U2: suite; `grep -rn "sigaction\|SetConsoleCtrlHandler\|_SC_PHYS_PAGES\|GlobalMemoryStatusEx" crates --include=*.rs -l` lists files of `eml_io` and `eml_prof` only; `command ls crates/eml_cli/src/interrupt` fails.
- U3: suite; `grep -rn "TestDriver\|RealDriver" crates/eml_sched/src crates/eml_runtime/src` prints nothing; G-S2-3's three code checks hold; `grep -rn "RunConfig::default\|virtual_time()" crates/eml_sched/src crates/eml_runtime/src crates/eml_cli/src crates/eml_native/src | grep -v "cfg(test)\|/tests\|mod tests"` is reviewed to hold test code only (the implementer lists the hits in the commit message).
- U4: suite and the profiling-build test command of CLAUDE.md; `grep -rn "fn default_limits\|fn workers_from_env\|fn gui_park" crates/eml_cli/src` prints nothing.
- U5: suite; `grep -rn 'Some("main")' crates/eml_gui/src` prints nothing.
- U6: suite; `grep -rn "on_a_started_thread\|eml-run" crates` prints nothing; `grep -rn "on_the_run_thread" crates/eml_cli/src/main.rs` shows the REPL arm only; `bench/prof.sh` prints its `deep_main` row, by the rule below.
  - `bench/prof/deep_main.em` under U6 (decided here, so the unit does not stop). The program recurses `depth 100000` inside `run_on_main`, `rounds 3000` times [V]; at about 32 bytes a frame that is about 3.2 MB [I], against a first thread that has about 4 MiB usable on Linux less what is already on it. If the row ends with `ResourceLimit` on any of the three unix targets with the profiling `eml`, halve `depth` and double `rounds` (50000 and 6000, then 25000 and 12000), keeping depth x rounds = 3 x 10^8 so the row's run time is unchanged, and take the first pair that runs on all three. 25000 frames (about 0.8 MB) still grow the stack past its registered low edge, which is what the row tests. This is a listed bench change of U6: the two numbers in `deep_main.em`, and the row is re-measured at Close with the other tables. If 25000 also fails, the cause is not depth and the unit stops.
- U7: suite; a unit test in `eml_runtime` passes `run_app` an `App` whose `abi` is the address of a local byte, with an empty `Image` and empty `Doors`, and gets `the app does not match its runtime`; `grep -n "env::var" crates/eml_runtime/src/process.rs` shows `EML_WORKERS` only; `start` and `run_app` have entries in `crates/eml_cli/tests/surface.rs`.
- U8: suite; D-S2-1's five grep results; in `nix develop .#base`, the one-off command `cargo rustc --locked -p eml_rtlib --profile rtlib --target-dir target/rtlib` (typed by the implementer, written in no file) exits 0, `nm -g --defined-only target/rtlib/rtlib/libeml_rtlib.a | grep -c " T main$"` prints 1, and `nm -C --defined-only <same> | grep -c "Checked\|TestDriver"` prints 0; `grep -rn '#\[used\]' crates/eml_runtime/src crates/eml_rtlib/src` prints nothing.
- U9: the table of D-S2-3 is in benchmarks.md with the chosen values; `[profile.rtlib]` holds them.

Test changes by kind:
- Pass/fail changes: none.
- Expected-value changes (scope): U6: CLI tests that run the `eml` binary on Linux or Windows and whose output depends on the depth pinned tasks reach; none found by name; the implementer of U6 lists any that fail.
- Mechanical follow-ups (kind 3; the public signature changes, every expected value stays byte-identical): `RunConfig::default()` -> `RunConfig::new(Clock::virtual_time())` at 322 sites in 69 files and `Clock::Real`/`Clock::Virtual` -> the constructors on 112 lines in 33 files, not counting `RunClock::` [V: grep]; tests that build `RunClock::Virtual(arc)` by hand (`eml_sched/tests/root.rs:632`, `eml_runtime/src/session.rs:527`) keep the `RunClock::Made(base)` they started and compare with `Arc::ptr_eq` on its `base`; the interrupt and doorbell unit tests move crate with identical assertions; `eml_gui/src/winui/mod.rs:732` drops its thread-name assertion and keeps the `NotAvailable` expectation.

## 7. Hard problems and health

- **The unsafe boundary of the start.** `main` reads a foreign static and runs its code. Holder of the precondition: `eml build`, which writes the object from an `eml_lir::Trusted` program (S1's D-S1-19) for this library's ABI (the linker resolved `eml_abi_<ID>`; `run_app` re-checks by address). `start` and `run_app` are `unsafe fn`; `main` is `unsafe extern "C"` and the only caller of `start`. A hand-written object defining `eml_app` is outside the promise; the spec section says so.
- **`argv` on unix.** `start` reads `argc` C strings on the C runtime's guarantee; this is in `start`'s `# Safety` and discharged in `main`'s comment.
- **Safe code must not inject drivers.** Sealed `Timebase` that reports its own kind, private `Clock` fields, `RunClock::Made` holding nothing but the time base (D-S2-14).
- **Process-global installs.** `Process::install` asserts once per process. `adopt` and `claim_first_thread` are idempotent and touch only dispositions, fds and one `OnceLock`; a wrong claim changes where a window opens, not memory safety.
- **Panics.** `panic = "unwind"` is required by the `shim` entries; `start` catches, so nothing unwinds into `main`. A panic while panicking aborts, as in any Rust program.
- **Exit with live threads.** Returning from `main` runs `exit` while abandoned pool threads may still run, as under `eml run`.
- **Dead TLS fixture path.** `Roots::of(DriverKind::Virtual)` keeps `eml_tls::Trust::fixtures` in the `tls` libraries although an app's clock is never virtual. It embeds no certificate [V: read]; left, because moving the choice into the clock would give `eml_io` a non-test TLS dependency.
- **Stale or mixed libraries.** One archive per variant directory, named by cargo; staleness is S3's H4 and S1's link-time check.
- **Maintainability.** The variant list exists in S3's script and in `nix/crate-graph.sh`'s closure lines; L-1 to L-6 fail at the library, before any app test, when a dynamic reference to the test driver, the checked mode, or TLS code in `base` appears.
- **Test health.** In process: the moved unit tests, `parse_workers`, `exit_code`, the mismatch test. `start`, `adopt`'s effect and `run_app`'s success path run only in a built app (P-1 to P-12), because they install process-global state and need an object `eml build` wrote; `run_app`'s success path is four statements over `run::run`, which the whole suite runs through the JIT host. So between U8 and S3-U6 the start is compiled but not executed; a defect there surfaces in S3-U6 and is fixed in `eml_runtime::process`. No test-only hook.

## 8. Unresolved items

| Item | Default if work proceeds |
|---|---|
| Memory limit of an app (`EML_MAX_BYTES`, cgroup-aware default) | deferred; U7 adds to docs/future/roadmap.md 「ネイティブ化」: "実行のメモリの上限を設定する手段 (`eml run`と組んだアプリの両方。環境変数か、コンテナの上限を読む既定)。後に回した理由: 今の上限はどちらも物理メモリの80%で、設定の面を1つの設計で決めたい。見直す条件: コンテナの中でセルフホストのビルドが上限より先にOSに止められたとき" (translated and checked by the implementer per CLAUDE.md) |
| Fast exit without the heap fold | keep the fold; revisit with a measurement from the self-hosted compiler |
| A configurable worker stack | not offered (decision 9 leaves it to the user) |
| Final values of `[profile.rtlib]` | `fat/1/3` until U9 |
| The per-format pattern lists of L-1 on Mach-O and COFF | from K-B's, K-C's and K-E's records (D-S2-19); until then only the x86_64 ELF list is known [V] |

## 9. Additional checks

Run in scratch (x86_64 Linux, inside `nix develop .#base`, or the default shell for Qt):
- Read: `eml_sched/src/driver.rs`, `eml_cli/src/main.rs`, `eml_cli/src/lib.rs`, `eml_cli/src/interrupt/mod.rs`, `eml_native/src/jit.rs` (`enter`, `execute`), `eml_runtime/src/run.rs`, `image.rs`, `loads.rs`, `tls.rs`, `gui.rs`, `eml_gui/src/winui/mod.rs`, `eml_sched/src/doorbell.rs`, scheduler.md 「メインのworker」「runの手順」「上限と割り込み」, lir.md R-3, future/native.md, architecture.md line 557.
- Probe 1 (staticlib keeping every `entries::<Fast>()` address and `run::run::<Fast>` alive): the table of D-S2-3; 0 `Checked` symbols with LTO, 17 without; 18 `TestDriver`; `rust_eh_personality` global.
- A `main` inside the staticlib, linked by `cc -Wl,--gc-sections libeml_rtlib.a <libs>` with no object: runs; `args_os()` returns the arguments; the thread's name is `None`; SIGPIPE was `SIG_DFL`; a 1 GiB thread starts; after a caught panic the process exits 101, the message reads `thread '<unnamed>'`.
- Variants: the four feature sets build with `--print native-static-libs`; times and lines in D-S2-4.
- Probe 2 (only root `main`, reaching `run::run::<Fast>` and `script_host`): 988,144 bytes stripped against every variant. This shows what LTO removes when nothing is exported; it says nothing about a library with exported entries, which S1 measured.
- The profiling configuration builds; the archive defines `eml_prof_on_sigprof`.
- `-Wl,--strip-debug` takes the probe from 3.4 MB to 1.2 MB; the profile's `strip` setting does not.

Further reading and one experiment:
- Read: object.md; build.md; docs/spec/native.md 「メインのworker」 (lines 517-521), docs/spec/stdlib.md lines 1000-1001 and 1295-1313, `crates/eml_cli/build.rs` values.
- Experiment: `RunClock::driver`'s `Virtual` arm replaced by `unreachable!` and the `TestDriver` import removed; probe 2 rebuilt and linked: 0 `TestDriver` symbols in the archive and in the executable, 955,376 bytes stripped (988,144 before).

Read only (nothing built):
- `crates/eml_runtime/src/arch/mod.rs:12-17`, `arch/unsupported.rs:7`, `crates/eml_cli/src/main.rs:213-215`: unsupported targets compile and refuse at run time with exit 2.
- `bench/prof/deep_main.em`: `depth 100000`, `rounds 3000`, inside `run_on_main`.
- `nix/crate-graph.sh` lines 185-244: `expect_tree`, `expect_tree_some`, the variables `TOOL`, `TLS`, `GUI`, and the existing `eml_runtime` closure lines that U8's lines mirror.
- `grep -rn 'export_name\|no_mangle' crates --include=*.rs`: today two hits, `eml_prof/src/sys.rs:240` (the handler) and a string in `eml_heap/src/trust.rs:561`.
- `.github/workflows/ci.yml` job `prof`: the profiling build runs on the three unix targets only (comment at line 136).
- `crates/eml_cli/build.rs` lines 17 and 20: `/STACK:8388608`, `-Wl,-stack_size,0x4000000`.
- `grep -rn "entries::<" crates/eml_runtime/src`: outside `lib.rs`'s definition, every hit is in `#[cfg(test)]` code or a doc comment.
- Not run: anything on aarch64 Linux, macOS or Windows; the repository's test suite; the `Clock` redesign itself; `cargo rustc --features ""`.

## 10. Conformance criteria

- **G-S2-1** `eml_rtlib` MUST contain only the declaration of `eml_app` and a `main` whose body is the one call to `process::start`, MUST depend only on `eml_runtime`, and MUST compile on every target the workspace compiles on (no compile-time assertion, no `cfg`).
  - Why: logic there is compiled and tested only through a linked app; a workspace member that fails to compile on an unsupported target breaks `cargo build`, clippy and the tests there.
  - Applies to: `crates/eml_rtlib`; not to `eml_runtime::process`.
  - How to check: design: no decision places behaviour in `eml_rtlib`. Code: `cargo tree -p eml_rtlib --depth 1` shows one workspace dependency; `src/lib.rs` is the text of D-S2-1; D-S2-1's five grep results.

- **G-S2-2** Nothing reachable from the library's roots (`main`, hence `process::start`, and S1's exported wrappers) MUST name `TestDriver`, `Clock::virtual_time`, the `Checked` mode, an entry table (`entries::<M>()`) or `abi::text()`; and nothing in `eml_runtime` or `eml_rtlib` may be `#[used]`.
  - Why: what an app links must follow from what its object references and from the clock the artifact passes. A reachable entry table would root every entry in every app; a reachable test constructor would link the test driver.
  - Applies to: code on the run path of `eml_runtime`, `eml_sched`, `eml_io`, and `eml_rtlib`. Not to `eml_runtime::abi::text()` and `eml_runtime::entries()` themselves, which are public functions for the code generator and are off the run path; not to `eml_native`, the hosts, `eml_cli`, or tests.
  - How to check: design: a run-time choice between a real and a test implementation is a value the artifact passes; no decision makes the start or an entry call `entries()` or `abi::text()`. Code: (1) `grep -rn "entries::<\|abi::text\|virtual_time()" crates/eml_runtime/src crates/eml_sched/src crates/eml_rtlib/src` shows, outside `#[cfg(test)]` code and doc comments, only the body of `abi::text()` in `abi.rs`; (2) L-2 (no `Checked`, no `TestDriver` in any library); (3) S3's hello-world test (every defined `eml_x_*`/`eml_rt_*` symbol of the app is an entry its object references, by address), which fails if a table is reachable; (4) `grep -rn '#\[used\]' crates/eml_runtime/src crates/eml_rtlib/src` prints nothing.

- **G-S2-3** A driver not made by `eml_io` MUST reach a run only through an `unsafe fn`; `Clock` and `Timebase` MUST stay unforgeable outside `eml_io`; a run's kind MUST be read from its time base and stored nowhere else in `eml_sched`.
  - Why: R-3; a driver's reports guard lent memory.
  - Applies to: `eml_io::Clock`, `RunClock`, `RunConfig`, any future driver source.
  - How to check: design: no safe public constructor or field takes a `Box<dyn IoDriver>` or a maker of one, and no type outside `eml_io` carries a real/virtual flag of its own. Code, three checks: (1) `grep -n "impl.* Timebase for\|impl sealed::Sealed for" -r crates --include=*.rs` shows hits in `crates/eml_io/src/clock.rs` only, `mod sealed` there is not `pub`, and `grep -n "pub " crates/eml_io/src/clock.rs` shows no field of `Clock`; (2) `grep -rn "Box<dyn IoDriver>" crates/eml_io/src crates/eml_sched/src crates/eml_runtime/src` shows, outside test code, only `Made`'s field, the two `Timebase::driver` bodies and the signatures and bodies of the `unsafe fn`s of R-3; (3) `RunClock::Made` has the one field `Arc<dyn Timebase>`, `grep -rn "virtual_time: bool\|is_virtual: bool" crates/eml_sched/src crates/eml_runtime/src` prints nothing, and `eml_io`'s unit test `clock::tests::a_clock_and_its_base_agree_on_the_kind` passes.

- **G-S2-4** `eml run`, `eml repl` and a built app MUST take their process-level behaviour (limits, `EML_WORKERS`, handlers, config, the exit code of a run result) from `eml_runtime::process`, and their run from `eml_runtime::run::run`.
  - Why: one run driver; a program behaves the same run and built.
  - Applies to: `eml_cli`'s bin and `process::start`. Not to the REPL's `on_the_run_thread`, the JIT host's load, or `eml_cli`'s exit codes for tool failures that are not run results (usage, link errors, a profile that cannot be written; S3's D-S3-6).
  - How to check: design: no second mapping from a `Result<Finished, RuntimeError>` to a code, and no second worker-count rule. Code: U4's grep; `grep -rn "INTERRUPT_EXIT_CODE\|TERMINATE_EXIT_CODE" crates --include=*.rs` shows `eml_io/src/interrupt` and `eml_runtime/src/process.rs` only.

- **G-S2-5** A built app MUST read no configuration but `EML_WORKERS` (and what `prof-aot` or the deferred memory-limit item add by their own plans), and MUST pass every command-line argument to the program unchanged.
  - Why: the argument list is the program's.
  - Applies to: `process::start`; not to `eml run`'s flags.
  - How to check: design: a new variable amends D-S2-11. Code: `grep -n "env::var" crates/eml_runtime/src/process.rs` shows `EML_WORKERS` only; P-1.

- **G-S2-6** A runtime library that is installed, linked into an app or read by a test MUST be built by D-S2-2's command (the twin: D-S2-18's), and that command MUST be written in exactly one file, `nix/runtime.sh`. Exactly one Rust staticlib MUST enter an app's link.
  - Why: one profile and one configuration for every consumer; two copies of std collide.
  - Applies to: `nix/`, `.github/workflows/`, `flake.nix`, `eml build`'s link (S3). Not to workspace-wide `cargo build`/`clippy`, whose output of `eml_rtlib` nothing installs, and not to `cargo tree`/`cargo about` over `-p eml_rtlib`, which build nothing.
  - How to check: design: every consumer of a library names `nix/runtime.sh` or a runtime dir it filled. Code: `grep -rnE 'cargo +(rustc|build)[^|;&]*eml_rtlib' nix .github flake.nix` prints one line, in `nix/runtime.sh`; S3's G-S3-10 grep (`grep -n 'eml_rtlib' flake.nix .github/workflows/*.yml` is empty) holds with it.

- **G-S2-7** The `gui` and `tls` axes MUST be chosen by which library is linked, never by a run-time switch or by the object; the object MUST be identical for both profiles; a library without a feature MUST contain no code of that feature's third-party crates.
  - Why: the profile names a link shape; absence of TLS and toolkit code is by construction.
  - Applies to: S1's object, S3's selection, `process::start`'s `cfg`s, the four feature sets.
  - How to check: design: no profile input to code generation; no "dead-strip removes it" argument for a feature's code. Code: L-4; `nix/crate-graph.sh --check`'s `eml_rtlib` lines.

- **G-S2-8** OS-level `unsafe` for process state (signal handlers, masks, the doorbell, the memory query, `adopt`) MUST live in `eml_io`; `eml_sched` MUST keep no `extern "C"` function.
  - Why: one audited place for signal-context code; the existing `crate-graph.sh` rule.
  - Applies to: runtime crates; not to `eml_prof`'s SIGPROF handler, `eml_runtime`'s entry stubs, or the `argv` read in `process::start`.
  - How to check: design: moves name `eml_io`. Code: U1/U2's grep; `bash nix/crate-graph.sh --check`.

- **G-S2-9** A GUI backend MUST decide "first thread" from the OS where the OS can answer (AppKit, Qt) and otherwise from `eml_gui::claim_first_thread`'s record, never from a thread's name; only a process entry (`eml_cli`'s `main`, `process::start`) may claim.
  - Why: an app's `main` is not Rust's; the entry is the only party that knows.
  - Applies to: `eml_gui` backends and their callers.
  - How to check: design: no other caller of `claim_first_thread`. Code: `grep -rn "claim_first_thread" crates --include=*.rs` shows the definition and the two callers.

- **G-S2-10** No Rust panic may unwind out of `process::start`; the app exits 101 after one. An app's exit code MUST be a row of D-S2-20.
  - Why: unwinding across `extern "C"` aborts without the run's exit path; a harness reads the code.
  - Applies to: `process::start`; S3's documents and tests of an app's behaviour.
  - How to check: design: a document that states an app's exit code cites D-S2-20's section of docs/spec/native.md. Code: every step of `start` is inside its one `catch_unwind`; P-2, P-3, P-6.

- **G-S2-11** Each kind of thread (workers, main worker) MUST have the same stack size under `eml run` and in a built app on a given OS, and the main worker MUST be the process's first thread in both.
  - Why: a program's reachable depth must not depend on how it was started or on the profile.
  - Applies to: `eml_cli`'s run path, `process::start`, S3's link rows; not to `eml repl` (merged seat) or test harnesses.
  - How to check: design: any stack-related link flag is the same for `eml` and for apps. Code: `grep -n "stack_size\|STACK" crates/eml_cli/build.rs` shows `0x4000000` and `8388608`, and S3's `plan()` snapshots show the same two values in the macOS and Windows rows; P-7 to P-10; U6's grep.

