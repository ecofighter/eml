# S3: `eml build` as a command, the link, the distribution, notices, tests of built apps, releases, signed JIT

Tags: [V] verified by me (how: section 9), [D] a fact gathered during planning from the repository or from upstream documentation and not re-run by this design, [S1] settled by object.md, [S2] settled by runtime.md, [R] the user's rulings (recorded in the plan), [I] inferred.
Paths are relative to the repository root. "runtime dir" = the directory holding one directory per variant. Units of this design are S3-U1..; S1's and S2's units are written "S1's U4", "S2's U8". Spikes: K-A, K-B (S1), K-C..K-F (this design), all in the one throwaway `spike/native-aot` run before any unit.

Appendix of docs/plans/2026-12-11-native-process.md and docs/plans/2026-12-11-native-aot.md. Base: main @ ca47ddd5. The three design files of this directory name each other by their design ids: S1 = `object.md`, S2 = `runtime.md`, S3 = `build.md`; "S1's U4", "S2's U8", "S3-U6" are the design units, which the plans map to their units NP-n (native-process: S2's U1-U6 and S3-U1) and NA-n (native-aot: the rest) (the plans' order and unit boundaries win over the unit lists here). User rulings R1-R5 and the spike outcomes are recorded in the plans. Experiments cited as run "in scratch" were run during planning on x86_64 Linux outside the repository; their sources, where needed again, are under `spike/` in this directory.

Settled by rulings and applied throughout: four variants; profiling twins are built and checked in CI and are in no distribution until `prof-aot`; releases are units of this stage; `eml run` runs on the first thread on every OS.

## 1. Conclusion

### The command

**D-S3-1 Interface.**
```
eml build [--profile console|gui] [-o|--output PATH] [--link KEY=VALUE]... [--linker PROGRAM] [--link-arg ARG]... <FILE>
```
- `--profile`: default `console`.
- `-o`: default `<cwd>/<stem of FILE>` plus `.exe` on Windows. If the output path equals FILE: ``error: the output `{path}` would overwrite the source file (pass -o)``, exit 2.
- `--link KEY=VALUE`: the parser (`parse_link`) and meaning of `eml run`; a KEY matching no `link` item is `link error: --link names no library "{key}"`.
- `--linker PROGRAM`: use PROGRAM instead of the discovered linker (D-S3-9); it must speak the host's flavour (`cc` driver on Unix, `link.exe` syntax on Windows).
- `--link-arg ARG`: appended verbatim, last, to the linker's arguments (repeatable, order kept); the only way to add raw linker options.
- No `--target` (D-S3-3), no script arguments, no `--debug-heap`/`--workers`/`--gui`/`--prof` (an app is fast mode only [S1 D-S1-5]; it reads `EML_WORKERS` and nothing else [S2 D-S2-11]).
- `build` joins `SUBCOMMANDS` in `crates/eml_cli/src/main.rs` (6 names). No interrupt handler. The output is not stripped and there is no strip flag.

**D-S3-2 Place in `eml_cli`.** No new feature: under `run`, which gains `dep:eml_aot` [S1 D-S1-14] and, on Windows, `dep:find-msvc-tools`. New module `crates/eml_cli/src/build/`, public as `eml_cli::build`, without `unsafe` and without `cfg(eml_prof)` [S2 D-S2-18]:

| file | contents |
|---|---|
| `build/mod.rs` | `Profile`, `Variant`, `variant()`, `Error`, `Options`, `build()` |
| `build/target.rs` | `Target`, `Target::HOST` = `Target::of(eml_aot::TRIPLE)`; no `cfg` (the one `cfg` table is S1's [S1 S3-3]) |
| `build/runtime.rs` | `Runtime`, `Runtime::locate`, `Manifest`, `Manifest::parse` |
| `build/plan.rs` | `Request`, `LinkPlan`, `plan()`, `library_args()`; pure, no I/O, no `cfg` |
| `build/stack.rs` | the two first-thread stack link arguments (D-S3-8); also `include!`d by `crates/eml_cli/build.rs` |
| `build/tool.rs` | `SystemLinker::find`, `SystemLinker::run`; the only `cfg(windows)` (the `find-msvc-tools` call) |

```rust
pub struct Options { pub profile: Profile, pub output: PathBuf, pub links: Vec<(String, String)>,
                     pub linker: Option<PathBuf>, pub link_args: Vec<String> }
pub fn build(session: &Session, program: &eml_lir::Trusted, link_keys: &BTreeSet<String>,
             options: &Options) -> Result<(), Error>;
```
`Session` gets no new method (`module_names()` and `Compiled::link_keys` exist [V]). `main.rs` renders diagnostics as `run` does (errors -> exit 1), then calls `build`. `Error: Display` is the full stderr line; every `Error` exits 2. Names avoid `eml_aot::BuildError` and `eml_clink::Linker`; `eml build` never calls `eml_clink::Linker::link` [S1 S3-5].

**D-S3-3 Target.** `enum Target { X86_64Linux, Aarch64Linux, Aarch64Macos, X86_64Windows }`, `triple()`, `Target::of(Option<&str>) -> Option<Target>`, `HOST`. `eml build` builds for `HOST`; `None` (or `eml_aot::BuildError::Unsupported`) -> `error: eml build is not supported on this machine`, exit 2. `plan()` takes a `Target` value, so all four argument lists are computed and snapshot-tested on every host.

**D-S3-4 Order of work in `build()`.**
1. (`main.rs`) load, compile; error diagnostics -> exit 1.
2. `--link` keys against `link_keys`.
3. `variant(profile, session.module_names())`.
4. `Runtime::locate(variant)`: directory, manifest, checks (D-S3-13, D-S3-14).
5. `SystemLinker::find` (D-S3-9; it resolves the program to a file on every OS, so "no linker" is reported here).
6. `eml_aot::object(program)`; write it into the temporary directory (D-S3-11). `Shape`/`Module` errors -> ``error: cannot build the object: {e}``.
7. `plan()`, run the linker, copy the notice (D-S3-19), remove the temporary directory.

**D-S3-5 Variant selection: one function.**
```rust
pub enum Profile { Console, Gui }
pub struct Variant { pub tls: bool, pub gui: bool }      // name(): "base" | "tls" | "gui" | "tls+gui"
pub fn variant<'a>(profile: Profile, modules: impl IntoIterator<Item = &'a str>) -> Result<Variant, Error>;
```
`gui = profile == Gui`; `tls = modules contains "Std.Tls"` (the list holds exactly the modules an import chain reaches [V]); `Std.Gui` with `Console` -> ``error: `Std.Gui` needs the gui profile (eml build --profile gui)``. `Variant::name()` is the directory name in the runtime dir and the only place a variant name is spelled in Rust.

**D-S3-6 Exit codes of the `eml` tool: one rule (Amendment A1).** A built app's exit codes are not this rule; they are the table of [S2 D-S2-20] (docs/spec/native.md 「アプリの始まり」), which build.md cites.
- 0: success. 1: the program has error diagnostics, or its run ended in a runtime error (the code `eml_runtime::process::exit_code` returns). 130/143: interrupted/terminated run. `n & 255`: the program's `exit n`.
- 2: anything else that stops eml: usage, environment variables, unreadable input, unsupported machine, link errors (run and build), every `build::Error`, a tool's own I/O failure (`eml prof` cannot read or write; `cannot start the run's thread`, which after S2's U6 exists on the REPL's path only).
- Precedence in `eml run --prof`: the run's own non-zero code wins; `cannot write the profile` is always printed and turns the code into 2 only when the run's code is 0 (today it turns 0 into 1 [V: main.rs 329-335]). This is not a second mapping of a run result: the write failure is not a `RuntimeError` and does not pass through `exit_code` [S2 G-S2-4].
- A Rust panic of `eml` itself (101) is a defect and outside the rule.
- S3-U1 edits tool failures in `main.rs` only, never `exit_code`, and comes after S2's U4 and U6 [S2 S3-9]. It depends on no spike, on no unit of S1 and on no later unit of this design (the `build::Error` half of the rule arrives with S3-U5), so it can close in an earlier stage together with S2's U1-U6 without any change to this text.

**D-S3-7 Messages of `eml build`** (stderr, exit 2; exact text):
- ``error: `Std.Gui` needs the gui profile (eml build --profile gui)``
- `error: eml build is not supported on this machine`
- ``error: no `{variant}` runtime library at `{dir}` (EML_RUNTIME_DIR names the directory)``
- ``error: the runtime library at `{dir}` does not match this eml: {key} is `{found}`, expected `{expected}` `` (`format`, `target`, `variant`, `abi`)
- ``error: the runtime library manifest `{path}` is malformed at line {n}``
- ``error: cannot build the object: {e}``; ``error: cannot write `{path}`: {os error}``
- ``link error: --link names no library "{key}"``
- ``link error: no linker found: `{name}` is not on PATH (pass --linker)`` (Unix, and Windows with `--linker`); Windows without `--linker`: ``link error: no linker found: install the Visual Studio Build Tools with the C++ workload, or pass --linker``
- ``link error: the linker `{program}` failed (exit code {n})`` (or `(killed)`), after the linker's own output: the child's stderr is inherited, its stdout goes to eml's stderr. When the linker's output contained `eml_abi_`, one more line: `note: the runtime library and this eml disagree on the ABI (rebuild the runtime library)` [S1 S3-2].

### The link

**D-S3-8 The link description is data.** `plan(&Request) -> LinkPlan { args: Vec<OsString> }`:
```rust
pub struct Request<'a> { pub target: Target, pub profile: Profile, pub object: &'a Path, pub output: &'a Path,
                         pub archive: &'a Path, pub runtime_args: &'a [String],   // manifest `link` lines
                         pub libraries: &'a [String],                             // D-S3-10
                         pub link_args: &'a [String] }
```
| target | argv after the program |
|---|---|
| Linux (both) | `-o {output} {object} {archive} -pie -Wl,--gc-sections -Wl,-z,relro,-z,now -Wl,-z,noexecstack -Wl,--as-needed {libraries} {runtime_args} {link_args}` |
| macOS aarch64 | `-arch arm64 -mmacosx-version-min=11.0 -o {output} {object} {archive} -Wl,-dead_strip -Wl,-stack_size,0x4000000 {libraries} {runtime_args} {link_args}` |
| Windows x86_64 | `/NOLOGO /OUT:{output} {object} {archive} /OPT:REF,NOICF /STACK:8388608 /SUBSYSTEM:CONSOLE {libraries} {runtime_args} {link_args}`; profile `gui`: `/SUBSYSTEM:WINDOWS /ENTRY:mainCRTStartup` instead of `/SUBSYSTEM:CONSOLE` |

- The object stands before the archive, dead-strip is on, nothing exports symbols (no `-rdynamic`, `--export-dynamic`, `-exported_symbol`, `/EXPORT`) [S1 S3-1].
- `-pie` with S1's `is_pic=false` object is correct: its code relocations are PC-relative [S1 D-S1-16].
- The profile changes the argv on Windows only. `--as-needed` precedes every library (after them it does nothing [V]).
- **First-thread stack** [S2 D-S2-10, S3-3, G-S2-11; R]: macOS `-Wl,-stack_size,0x4000000` (64 MiB) and Windows `/STACK:8388608` (8 MiB), the two arguments `eml` itself is linked with; Linux has no link-time stack size. One source: `crates/eml_cli/src/build/stack.rs` holds exactly `pub const MACOS: &str = "-Wl,-stack_size,0x4000000";` and `pub const WINDOWS: &str = "/STACK:8388608";` (two items and `//` comments; no inner attribute, no `//!`, no `use`). `crates/eml_cli/build.rs` does `include!("src/build/stack.rs");` and prints `cargo:rustc-link-arg-bin=eml={WINDOWS}` / `{MACOS}` in place of today's two literals (lines 17 and 20 [V]; the arguments `eml` gets stay byte-identical); `plan.rs` uses `super::stack::{MACOS, WINDOWS}`. S3-U2 makes this move. No test compares the two uses, because there is one text. Observed values are pinned in layer (b): `LC_MAIN.stacksize == 0x4000000` (P-10) and `SizeOfStackReserve == 8388608`. The app's `main` runs on worker 0's 1 GiB thread; the first thread is the main worker and runs pinned tasks only [S2 D-S2-10].
- No ICF on any target (ELF and Mach-O linkers do none by default; `/OPT:REF` alone would turn it on), no `-s`, no `/DEBUG`, no `-nodefaultlibs`, no bare `/NODEFAULTLIB`.
- macOS deployment target is the constant 11.0 = the library's [S2 D-S2-2] and the object's minos [S1 D-S1-18].
- Everything that depends on how the library was built comes from the manifest, never from `plan.rs`. Exactly one Rust staticlib enters the link: the manifest's `archive` [S2 G-S2-6].

**D-S3-9 Finding the linker.** `SystemLinker::find(target, override: Option<&Path>) -> Result<SystemLinker, Error>`, `SystemLinker { program: PathBuf (a file that exists), env: Vec<(OsString, OsString)> }`.
- `resolve(name)`: a name with a path separator must be an existing file; a bare name is searched in the directories of `PATH` in order, first existing regular file (Unix: with an execute bit; Windows: the name, then the name + `.exe`). The result is what is spawned; there is no second lookup at spawn.
- Unix: `resolve(override or "cc")`.
- Windows: with `--linker`: `resolve(override)`. Without: `find_msvc_tools::find_tool("x86_64-pc-windows-msvc", "link.exe")` -> `Tool::path()`; else `resolve("lld-link")`; else the Build Tools error. In every Windows case `env` = `Tool::env()` of that same `find_tool` call when it returns `Some` (it carries `LIB`, `PATH`, `INCLUDE`), so `--linker lld-link` sees the CRT and SDK libraries; when it returns `None` the environment is unchanged. [V: signatures `find_tool(arch_or_target: &str, tool: &str) -> Option<Tool>`, `Tool::path()`, `Tool::env()` in find-msvc-tools 0.1.17.]
- Dependency: `find-msvc-tools = "=0.1.17"`, `[target.'cfg(windows)'.dependencies]`, optional, in feature `run` (already in `Cargo.lock` under `cc` [V]; rustc's own crate [D]).
- eml bundles no linker.

**D-S3-10 User libraries.** `library_args(target, links: &[CLink], overrides) -> Vec<String>`: the `links` of every `CFunction` and `CHandleType`, host-OS items, order of first appearance over the whole program (the order S1's A1 gives `eml run`), duplicates dropped.

| written (after `--link` override) | Linux | macOS | Windows |
|---|---|---|---|
| name without `/`, `\`, `.` | `-l{name}` | `-l{name}` | `{name}.lib` |
| contains `/` or `\` | the path | the path | the path, `/` -> `\` |
| other name containing `.` | `-l:{name}` | `lib{X}.dylib` -> `-l{X}`; anything else: the name (a path relative to the cwd) | `{X}.dll` (any case) -> `{X}.lib`; anything else: the name |
| `framework "N"` | (none) | `-framework`, `N` | (none) |

- Windows, after mapping: an argument equal to `ucrtbase.lib` (any case) is dropped. `ucrtbase.dll` is the process scope of `eml run` (docs/spec/native.md 「ライブラリと記号」 step 3); in a built app that scope is the UCRT import library the link already has.
- Guard: after mapping, a user-derived argument that starts with `-` or `@` (Unix: path and file-name rows only) or with `/`, `-`, `@` (Windows, after the slash replacement) gets `./` resp. `.\` in front. `-o` and its value are two argv elements.
- Differences from `eml run`, written in docs/spec/build.md and status.md: the linker's search path (`LIBRARY_PATH`, `LIB`, the driver's defaults) replaces the loader's; on Windows a library needs an import library; on macOS a dotted name that is not `lib*.dylib` must be a path; a library named but unused still has to exist at link time; a `link` item naming another Rust `staticlib` is not supported: the link may fail or silently mix two copies of std [S2 D-S2-5].
- Two cases are the declarer's promise, stated in docs/spec/build.md 「利用者のライブラリ」 with a pointer from docs/spec/declarations.md 「`extern "C"`」; `eml build` detects neither. (1) A declared C symbol whose name the linked runtime library defines as a global that is not reserved (`aws_lc_0_*` in the `tls` variants, compiler-builtins `__*`, the Objective-C class symbols of the `gui` variants on macOS: the names test L-1 lists) binds to the library's definition in a built app, because the archive stands before the user's libraries, and to the user's library under `eml run`. (2) A user shared library that exports a name the runtime imports from the C library interposes on the runtime in a built app and not under `eml run`. The declarer promises that neither changes the meaning of a call. Names the runtime reserves are object.md D-S1-10's diagnostic and are not part of this rule.

**D-S3-11 Temporary files.** One private directory `{temp_dir()}/eml-build-{pid}-{nanos}` (`create_dir`, mode 0700 on Unix; `AlreadyExists` -> retry with a counter) holding `app.o` / `app.obj`; a guard removes it on every path.

**D-S3-12 Windows CRT: hybrid (Amendment A8; gated by spike K-C).** The library is built with `-C target-feature=+crt-static` on Windows and the manifest of every Windows variant ends with `link /NODEFAULTLIB:libucrt.lib` and `link ucrt.lib`: the VC runtime is linked statically, the UCRT stays `ucrtbase.dll`. Built apps need no Visual C++ redistributable; the C runtime they share with the DLLs they call is the OS's. The `eml` binary keeps the default CRT. eml ships no Microsoft code in either case: the archive holds only `/DEFAULTLIB` directives; the CRT objects come from the user's Build Tools at link time [I].
The flag lives in `.cargo/rtlib.toml`, which S3-U4 alone creates and only if K-C passes [S2 D-S2-2, S3-2]:
```toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
```
K-C decides before the plan is final. If it fails, the fallback is the documented default (dynamic CRT), and exactly these places differ: `.cargo/rtlib.toml` does not exist and `--config .cargo/rtlib.toml` is not in `nix/runtime.sh`'s command (decided in the plan; the script does not test for the file at run time); `runtime.sh` writes no extra `link` lines; the import assertion of D-S3-20(b) expects `VCRUNTIME140.dll`; distribution.md 「動かすのに要るもの」 keeps "Visual C++ redistributable" for built apps. Notices, layout, `dist-check.sh` and every other test are the same.

### The distribution

**D-S3-13 Layout** (identical under the Nix `$out`, the root of a release archive, and a cargo target directory):
```
bin/eml[.exe]
lib/eml/runtime/<variant>/manifest                           <variant> = base | tls | gui | tls+gui
lib/eml/runtime/<variant>/THIRD-PARTY-LICENSES-runtime.md
lib/eml/runtime/<variant>/libeml_rtlib.a | eml_rtlib.lib     (cargo's file name [S2 S3-11]; the manifest names it)
share/doc/eml/LICENSE.txt  THIRD-PARTY-LICENSES.md  GPL-3.0.txt  LGPL-3.0.txt
```
No distribution holds `lib/eml/runtime-prof` in this stage [R; S2 D-S2-18]; that directory exists only in a checkout (`target/lib/eml/runtime-prof`, written by `nix/runtime.sh --prof` for test L-6).

`Runtime::locate(variant)`: (1) `EML_RUNTIME_DIR` if set; (2) else `{parent of canonicalize(current_exe())}/../lib/eml/runtime`. Nothing else; the same code in a profiling-build `eml` (no twin lookup). The variant directory, its `manifest` and the archive the manifest names must exist.
In a checkout `nix/runtime.sh` installs into `target/lib/eml/runtime`, which is rule (2) for `target/debug/eml` and `target/release/eml`, so `cargo run -p eml_cli -- build` and the tests need no variable. `target/prof/release/eml build` needs `EML_RUNTIME_DIR=target/lib/eml/runtime` (testing.md says so).

**D-S3-14 Manifest** (`manifest`: UTF-8, LF; every line is `key SP value`; no comments, no blank lines). Exactly these five lines in this order, each once, then zero or more `link` lines:
```
format 1
target x86_64-unknown-linux-gnu
variant tls+gui
abi 0123456789abcdef                 (16 lowercase hex digits = eml_runtime::abi::ID of the library [S1 D-S1-12])
archive libeml_rtlib.a               (a path relative to the manifest's directory)
link <one argv element>              (order is the link order)
```
A manifest therefore has five lines plus its `link` lines; the format allows zero `link` lines, and on the four targets every variant has at least one (the C library). Any other shape is "malformed at line n". `eml build` requires `format` = `1`, `target` = host triple, `variant` = selected name, `abi` = its own `eml_runtime::abi::ID`. The `abi` comparison gives the readable error; S1's undefined mark symbol stays the authority [S1 D-S1-13]. `runtime.sh` reads the value from the built archive (the single match of `eml_abi_[0-9a-f]{16}`, `grep -a -o … | sort -u`), not from the source [S1 S3-2].

**D-S3-15 `nix/runtime.sh [--prof] [DIR]`: the one script that builds libraries into a runtime dir**, and the only file that holds S2's library command [S2 D-S2-2, D-S2-6, G-S2-6]. bash (on the Windows runner: `shell: bash`); DIR default `target/lib/eml/runtime`, with `--prof` `target/lib/eml/runtime-prof`.
- Environment set by the script: `MACOSX_DEPLOYMENT_TARGET=11.0`.
- Variant table: `nix/variants.sh`, a file that is only sourced and holds one array, `VARIANTS=("base:" "tls:tls" "gui:gui" "tls+gui:tls,gui")` (`name:features`). It is the only place a script spells a variant name: `nix/runtime.sh`, `nix/third-party-licenses.sh` and `nix/dist-check.sh` source it and loop over it (as `nix/crate-graph.sh` sources `nix/crate-patterns.sh`). S3-U3 creates it. The ordinary test `build::the_variant_names_are_the_scripts` reads the file with `include_str!` and requires the names before each `:` to be the four values of `Variant::name()`: the one comparison between the Rust and the shell spelling.
- For each row, S2's command unchanged:
  `cargo rustc --locked -p eml_rtlib --profile rtlib --config .cargo/rtlib.toml --target-dir target/rtlib --features "$f" -- --print native-static-libs`
  (`--features ""` for `base` [S2: I; if cargo refuses it in S3-U4, the script omits the flag for the empty row]). `--prof`: plus `--config .cargo/prof.toml`, and `--target-dir target/rtlib-prof` instead [S2 D-S2-18]. `--prof` on Windows: the script prints `error: the profiling build is unix-only` and exits 2.
- The native libraries are the tokens of the single `note: native-static-libs:` line of that command's output; cargo replays the line on a fresh build [V], so nothing is deleted to force it. Zero or several such lines: the script fails.
- It then writes `<DIR>/<name>/`: the archive (copied from `target/rtlib[-prof]/rtlib/`), `manifest` (`abi` from the archive), and the notice (a copy of `licenses/runtime/<name>.md`, D-S3-17; the same file with `--prof`).
- The script does no symbol check; that is tests L-1..L-6 (D-S3-20(b)).
- `link` lines, macOS and Windows: rustc's tokens verbatim, one per line (frameworks arrive as `-framework`, `Name` [D]); then, on Windows, D-S3-12's two lines.
- `link` lines, Linux: every token must be in this table, else the script fails and a person classifies the new token:

| rustc token | manifest |
|---|---|
| `-lgcc_s -lutil -lrt -lpthread -lm -ldl -lc` | kept |
| `-lQt6Widgets`, `-lQt6Gui`, `-lQt6Core` | `-l:libQt6Widgets.so.6`, `-l:libQt6Gui.so.6`, `-l:libQt6Core.so.6` |
| `-lstdc++` | `-l:libstdc++.so.6` |
| `-lGLX`, `-lOpenGL`, `-lGL`, `-lEGL` | dropped |

  The table is fixed from three Qt builds before S3-U4 is written: nixpkgs 6.12 ([V]: `-lQt6Widgets -lQt6Gui -lQt6Core -lGLX -lOpenGL -lstdc++ -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc`), Ubuntu 22.04's 6.2.4 and Ubuntu 24.04's 6.4.2 (spike K-D).
- **Who supplies search paths, rpaths and frameworks** [S2 D-S2-6 item 3]. The manifest carries none, on purpose: a `-L` or rpath of the build machine means nothing on the user's. Qt and libstdc++ are named by soname (`-l:`), which the `cc` driver finds in its default library directories (every distribution's Qt run-time package installs there) or in `LIBRARY_PATH`; the dropped GL names are Qt's own dependencies, which `ld` resolves through Qt's `DT_NEEDED` by soname. No Qt development package, no pkg-config, no C++ compiler on the user's machine. In a Nix shell the `cc` wrapper adds the `-L` and the RUNPATH for the shell's `qt6.qtbase`. eml writes no rpath; the app finds Qt through the loader's default path. macOS frameworks need no path (the SDK the `cc` driver uses). Windows names no GUI library (WinUI is bound at run time; system DLLs are `raw-dylib` [D]). This is checked without development packages in CI (D-S3-21) and in every release dry run (D-S3-22).

**D-S3-16 `nix/dist.sh [--features F] [--prof] PREFIX`: the one recipe of a distribution.** `export MACOSX_DEPLOYMENT_TARGET=11.0`; `cargo build --release --locked -p eml_cli [--features F]` (`--prof`: the profiling `eml`, `--config .cargo/prof.toml --target-dir target/prof`); install `bin/eml`; `nix/runtime.sh PREFIX/lib/eml/runtime` (the default libraries, also with `--prof` [S2 S3-4]); install the four `share/doc/eml` files. It never calls `runtime.sh --prof`. Callers: `flake.nix` and `release.yml`, nothing else.
- `flake.nix` `eml`: `buildPhase`/`installPhase` call `nix/dist.sh --features gui-native $out` (cargo's vendoring from `cargoSetupHook` stays; `CARGO_NET_OFFLINE=true`); `version` from `Cargo.toml` `workspace.package.version` (today `"0.0.0"` against 0.1.0 [D]); `doInstallCheck`: `$out/bin/eml build` (through the wrapper) of a hello-world with the stdenv `cc`, run it, and the same through a symlink to `$out/bin/eml` in `$TMPDIR`. `eml-prof` = `dist.sh --prof --features gui-native $out` plus its existing check; its `eml build` links the default library and the app is not profiled.
- A Nix-built `eml` links with the `cc` on `PATH`; on NixOS the user runs `eml build` in a shell with `cc` (and `qt6.qtbase` for the gui profile).

### Notices

**D-S3-17 Files and generation.** Committed, generated by `nix/third-party-licenses.sh`, never hand-edited: `THIRD-PARTY-LICENSES.md` (the tool) and `licenses/runtime/{base,tls,gui,tls+gui}.md`. Each runtime file covers its variant over the four targets together, as the tool's file does [D]: it lists the registry crates of `eml_rtlib` with that variant's features on any of the four targets.

| part | tool file | runtime file | source |
|---|---|---|---|
| 0 eml itself (Amendment A3) | no | "the eml runtime and standard library, MIT" + `LICENSE.txt` | fixed text in the script |
| 1 crates | `eml_cli`, default features + `gui-native` | `eml_rtlib`, `--no-default-features --features <variant's>` | cargo-about, `about.toml`, `about.hbs` / `about-runtime.hbs` |
| 2 Rust standard library | yes | yes | cargo-about on rust-src (below) |
| 3 system libraries | yes | gui variants only, then the full `licenses/GPL-3.0.txt` and `licenses/LGPL-3.0.txt` | `licenses/system-libraries.md` (hand-written; today's text of `about.hbs`) |

Part 2:
```
RUSTC_BOOTSTRAP=1 CARGO_SOURCE_CRATES_IO_REPLACE_WITH=vendored-sources \
CARGO_SOURCE_VENDORED_SOURCES_DIRECTORY=$L/vendor \
cargo-about generate --frozen --fail -c about-std.toml -m $L/std/Cargo.toml --features backtrace,panic-unwind about-std.hbs
```
`L=$(rustc --print sysroot)/lib/rustlib/src/rust/library`; offline in the Nix shell (rust-src there has `vendor` and `Cargo.lock` [V]). `about-std.toml`: `accepted` and `targets` of `about.toml`, `ignore-build-dependencies`, `ignore-dev-dependencies`, no `private.ignore` (it drops `compiler_builtins`), one `clarify` for the in-tree `windows-link 0.0.0` (no `license` field: `MIT OR Apache-2.0`, file `Cargo.toml` + checksum) [V: exit 0, 21 crates]. `about-std.hbs` begins with a hand-written preamble: the toolchain version (the script fails unless it equals `rust-toolchain.toml`'s channel), "MIT OR Apache-2.0", and the in-tree exceptions of `COPYRIGHT-library.html` [D]. No rust-src: the script fails.

**D-S3-18 Checks** (`nix/third-party-licenses.sh --check`, CI job `licenses`):
1. each of the five files equals its regenerated text;
2. `base.md` matches no TLS and no GUI crate pattern, `tls.md` no GUI pattern, `gui.md` no TLS pattern. The patterns are `$TLS` and `$GUI` of `nix/crate-patterns.sh`: S3-U3 moves the definitions of `$TOOL`, `$TLS`, `$GUI` out of `nix/crate-graph.sh` (lines 203-205 today [S2 V]) into that file and makes `crate-graph.sh` source it; S2's `eml_rtlib` closure lines there do not change [S2 S3-10].
3. twins: for each row of `nix/variants.sh`, the registry-crate set of `cargo tree --locked -p eml_rtlib --features "$f" -e normal --prefix none` is the same with and without `--config .cargo/prof.toml`. So a twin's notice is its default's file (the one `runtime.sh --prof` copies), and it is checked like the others, as the roadmap requires; the roadmap's question whether the profiling configuration adds third-party crates is answered by this check: it adds none (today, on `eml_runtime` with the four feature sets: 16, 29, 25 and 38 registry crates, identical with and without the configuration [V]). If the sets ever differ the script fails naming the crates, and the answer is a notice file `licenses/runtime/<variant>.prof.md` generated and copied for the twin. No amendment of the roadmap is needed for the twin's notice.

**D-S3-19 The notice next to the output (Amendment A2).** After a successful link, `eml build` copies `<runtime dir>/<variant>/THIRD-PARTY-LICENSES-runtime.md` to `{parent of output}/{output file name, minus one final ".exe" (any case) on a Windows target}-THIRD-PARTY-LICENSES.md`, overwriting. Other dots stay (`app.v2` -> `app.v2-THIRD-PARTY-LICENSES.md`). If the copy fails, `eml build` removes the executable it just linked, prints `cannot write`, exits 2: a build succeeds with both files or leaves neither new one.

### Tests of the built app

**D-S3-20 Three layers.**

(a) Ordinary run (within 1 s; no linker, no runtime library): `crates/eml_cli/tests/build.rs`, module `build`:
- `plan()`: 4 targets x 2 profiles, fixed manifest, two user libraries (inline snapshots); `build::the_variant_names_are_the_scripts` (D-S3-15);
- `library_args()`: every table cell, the `ucrtbase` rule, the guard; `Manifest::parse`: one good, one per malformed shape; `variant()`: four results, the error, `Std.Tls` through `Std.Http`; `resolve()`: bare name found/not found, path form;
- `build::the_end_to_end_scope_matches_its_table`: computes layer (c)'s scope from the tree of `tests/ui` alone (the rules, `EXCLUDED`, `CHECKED_ONLY`; it runs no program) and compares it with the table in `aot.rs`; on a mismatch it prints the table to paste;
- through the binary (`cli.rs`): usage (2); `Std.Gui` under `console` (2, exact stderr); diagnostics win (1); `EML_RUNTIME_DIR` at an empty directory (2); a manifest of another target, another `abi` (2); unknown `--link` key (2); output-overwrites-source (2); `--linker eml-no-such-linker` with a well-formed fake runtime dir (2, the "not on PATH" line; proves step 5 precedes codegen).

(b) `aot::` tests: `crates/eml_cli/tests/aot.rs`, written in S3-U6, each `#[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]`. A missing runtime dir, twin dir (unix) or linker is a failure with the command in its message. Files are read with the `object` crate (dev-dependency). **Symbol names** are compared after removing the one leading `_` of Mach-O, in every test below. Windows executables have no symbol table: their symbols come from a map written by `--link-arg /MAP:{temp}/app.map`, reading only the name and address columns of the map's symbol tables ("Publics by Value" and "Static symbols"), never the header, section or `Lib:Object` text.

`aot::library::*` — the library-level symbol tests L-1..L-6 of [S2 D-S2-19], over the archives the manifests name (they cover S1's S2-6):

The requirement table is runtime.md D-S2-19 (one copy, there). What this design adds: the tests are named `aot::library::l1`..`l6`; L-1's pattern lists are constants in the test, per variant and object format, taken from: ELF, the archives S3-U4's first run builds (all four variants); Mach-O, K-B's record (`base`, `tls`) and K-E's (`gui`); COFF, K-B's record (`base`, `tls`) and K-C's (`gui`); on both, the `tls+gui` list is the union of the `tls` and `gui` lists.

`aot::app::*` — the app's behaviour, P-1..P-13 of [S2 section 6], with S2's thresholds. "The same as `eml run`" = stdout, stderr and exit code equal those of `CARGO_BIN_EXE_eml run` on the same file with the same arguments, stdin and environment. The programs live in `crates/eml_cli/tests/aot/*.em`.

The requirement table, with N of P-7/P-8, is runtime.md section 6 "Required app-level tests" (one copy, there). What this design adds: the tests are named `aot::app::p1`..`p13`.

`aot::link::*` — this design's own:
- **entries by address** (hello-world, `console`): let A = the addresses, in the executable, of the symbols whose names the app's object leaves undefined (`eml_aot::object` through the lib API gives the names). Every defined symbol whose name starts with `eml_x_` or `eml_rt_` MUST have an address in A. No name-based rule on `eml_x_Tls*`/`eml_x_Gui*`: LLVM merges identical entry bodies into one address with several names [S1 S3-6], so such a name may legitimately sit on a referenced entry's address; absence of TLS and toolkit *code* is P-13 and L-4. The test applies to the targets on which K-B showed the linker drops unreferenced wrappers; a target where it did not is listed in the plan with a roadmap entry for that target's dead-strip [S2 section 6 on K-B].
- positive control: a program importing `Std.Tls` contains a symbol with `rustls`; its notice differs from hello's.
- dynamic linking: hello needs no library whose name contains `Qt6`, `stdc++`, `AppKit`; a `gui`-profile program needs `libQt6Widgets.so.6`, `libQt6Gui.so.6`, `libQt6Core.so.6` (ELF) or `AppKit.framework` (Mach-O). Windows: subsystem 3 / 2; `SizeOfStackReserve` 8388608; imports name `ucrtbase.dll` or `api-ms-win-crt-*` and no `VCRUNTIME140*.dll` (D-S3-12's fallback: `VCRUNTIME140.dll` present).
- format facts: Linux `ET_DYN`, non-executable `PT_GNU_STACK`; macOS `LC_BUILD_VERSION` minos 11.0.
- size: loaded size of hello (`console`) = sum of the file sizes of the image's segments without `__LINKEDIT`/`__PAGEZERO` (PE: sum of section raw sizes). Limit per target = the value measured when the test is written x 1.25, rounded up to 64 KiB, a constant in the test; measured values in benchmarks.md; S2's U9 may change `[profile.rtlib]` and then re-measures the constants in its commit. Relative: hello (`base`) is smaller than the `Std.Tls` program.
- the notice: byte-equal to the runtime dir's file, under D-S3-19's name.
- a `libm` call works on all four targets (`tests/ui/run/ffi/libm_sqrt.em`).

(c) End to end: tests `aot::run::<category>` (one per directory of `tests/ui/run`) and `aot::run_fail`, written in S3-U7. Each included file is built, run with its `.args`/`.stdin`/`.env` sidecars, `EML_WORKERS=1`, cwd = a private copy of the test's root, `eml` first on `PATH`; stdout, stderr and exit code are compared with the file's existing UI snapshot (helpers of `ui.rs` become `pub(super)`; no new expected files). Scope:
- by rule (computable from the tree, no judgement): excluded are the categories `gui` (scripted stub backend), `tls`, `http` (test-driver hosts) and `async` without `-- clock: real`; files marked `-- fixtures:` (symbols registered by the harness), `signal:`, `stack:`, `max-bytes:`, `gui:`; on Windows the files marked `-- windows: skip`.
- `run-fail`, statically: a constant `CHECKED_ONLY: &[&str]` in `aot.rs` lists the `run-fail` files, among those the tree rules leave, whose error only the checked mode reports (a leak, an internal error, a heap error: `fast_mode_reports` of `ui.rs` is false for them [V: ui.rs 696]); an app is fast mode only, so they are out of scope. Every other `run-fail` file the tree rules leave is included. `fast_mode_reports` is a predicate on a run's result, so it is never used to decide the scope at run time; the list is. S3-U7 fills the list once from a checked run of the candidates, and the plan records it as the rule's extension. The list is kept true by `aot::run_fail` itself: for every candidate it also runs the checked mode through `ui.rs`'s helper and fails when `fast_mode_reports` disagrees with the file's membership in `CHECKED_ONLY` (a failure, never a skip). A new `run-fail` file is included by default; if it belongs to the list, `aot::run_fail` fails in CI until it is added.
- by decision: a constant `EXCLUDED: &[(&str /*path*/, &str /*reason*/)]` in `aot.rs`. It starts empty. There is no in-file skip mark. An entry is a test decision: it is added only by an amendment of the stage's plan that lists the file and its reason.
- Today's numbers by the rule [V: script, section 9]: `run` 649 tests, 117 excluded by category, 5 by `fixtures:`, 527 included; `run-fail` 85 tests, 36 by category, 1 by `fixtures:`, 48 candidates, of which `CHECKED_ONLY` takes those S3-U7 finds. The per-category table lives in `aot.rs` and is checked by the ordinary test of layer (a).
- Procedure for S3-U7: run the whole included set once on the four runners; a failing file is a defect to fix (in S1's, S2's or this design's code) unless its behaviour as an app legitimately differs, in which case the unit stops and the plan is amended with the file and reason before the unit is committed.
- Budget: files of one category run in parallel inside the test (`threads-required = "num-cpus"`, as `ui::run::*`); per file a 60 s watchdog (build + run; failing it is a test failure, not a skip); `.config/nextest.toml` for `test(/^aot::/)`: `slow-timeout = { period = "60s", terminate-after = 20 }`. S3-U7 records the wall time per category and runner in testing.md; a category over 10 min on any runner is split by file-name halves into two tests in the same unit. Job timeout 90 min.

**D-S3-21 CI.** New job `aot` in `ci.yml`: matrix `ubuntu-24.04`, `ubuntu-24.04-arm`, `macos-15`, `windows-2025`; 90 min; pinned toolchain, rust-cache (own key), nextest; steps (`shell: bash`):
1. Linux: `sudo apt-get install -y qt6-base-dev`;
2. `bash nix/runtime.sh`;
3. `if: runner.os != 'Windows'`: `bash nix/runtime.sh --prof` [S2 S3-5];
4. `cargo nextest run -p eml_cli --run-ignored only -E 'test(/^aot::/)' --failure-output immediate-final`;
5. `ubuntu-24.04` only, "gui link without development packages": `docker run --rm -v "$PWD":/w -w /w ubuntu:24.04 bash nix/gui-link-check.sh` — the script installs `gcc libc6-dev libqt6widgets6` only, runs `target/debug/eml build --profile gui` on a `tests/ui/run/gui` program and requires exit 0 and no `not found` in `ldd` of the output.
No workflow file names `eml_rtlib` or holds a cargo command for it. The job `nix-build` gains only D-S3-16's install check. CI then runs three groups of `#[ignore]` tests (explorer, stress, aot).

### Releases

**D-S3-22 Workflow `.github/workflows/release.yml`** (units S3-U8a, S3-U8b of this stage [R3]; publishing a real release is not part of executing the plan).
- `on`: `push: tags: ['v*']`; `workflow_dispatch`; `pull_request: paths: [.github/workflows/release.yml, nix/dist.sh, nix/runtime.sh, nix/dist-check.sh, nix/eml.entitlements, .cargo/rtlib.toml]`.
- top-level `permissions: contents: read`; `concurrency` per ref.
- version: on a tag push, the tag without `v`, which must equal `workspace.package.version` (else the job fails); otherwise `{version}-dev.{short sha}`.
- job `build` (matrix, `fail-fast: false`, 90 min):

| target | runner | how | `eml` features |
|---|---|---|---|
| x86_64-unknown-linux-gnu | ubuntu-24.04 | two `docker run` steps on `ubuntu:22.04@sha256:<digest>` (below) | default (no `gui-native`, A7) |
| aarch64-unknown-linux-gnu | ubuntu-24.04-arm | the same | default |
| aarch64-apple-darwin | macos-15 | rustup, pinned toolchain | `gui-native` |
| x86_64-pc-windows-msvc | windows-2025 | rustup, pinned toolchain | `gui-native` |

  1. build: `bash nix/dist.sh [--features gui-native] eml-{version}-{triple}`. Linux: inside the first container, after `apt-get install -y build-essential curl git pkg-config qt6-base-dev xz-utils` and rustup (floor: glibc 2.35, Qt 6.2.4 headers, libstdc++ 12).
  2. macOS: sign (D-S3-23).
  3. check: `bash nix/dist-check.sh eml-{version}-{triple}`. Linux: inside a second, fresh container with `gcc libc6-dev libqt6widgets6` only. The script, with `EML_RUNTIME_DIR` unset: compares the file list with D-S3-13's tree, the variant directories from `nix/variants.sh` (no `runtime-prof`, no `libQt6*`, no `*.dll`, no linker); `bin/eml --version`; `bin/eml run` a hello-world and `tests/ui/run/ffi/libm_sqrt.em`; `bin/eml build` the hello-world, run it, compare output; `bin/eml build --profile gui` a `Std.Gui` program and require exit 0 (link only; not run).
  4. archive: `eml-{version}-{triple}.tar.xz` (Linux, macOS), `eml-{version}-{triple}.zip` (Windows); one root directory `eml-{version}-{triple}/`.
  5. `actions/upload-artifact`, artifact name = the archive's file name.
- job `publish`: `needs: build`; `if: github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v')`; `permissions: { contents: write, id-token: write, attestations: write }`; no checkout. Steps: download the four artifacts; `sha256sum eml-* > SHA256SUMS`; `actions/attest-build-provenance` over the four archives; `gh release create "$GITHUB_REF_NAME" --repo "$GITHUB_REPOSITORY" --draft --verify-tag --title … eml-* SHA256SUMS`. The release is a draft; a person publishes it. A `workflow_dispatch` on a tag ref is a dry run like any other.
- Dry run = `workflow_dispatch` or the PR trigger: job `build` only; the result is four workflow artifacts.
- Actions pinned by commit SHA, the container by digest, runner images by name [D: as `ci.yml`]. `actionlint` covers both files.

**D-S3-23 macOS signing and the signed JIT.** Decision: a distributed `eml` for macOS is signed with the hardened runtime and the entitlements file `nix/eml.entitlements`:
```
com.apple.security.cs.allow-unsigned-executable-memory = true    (cranelift-jit maps code without MAP_JIT)
com.apple.security.cs.disable-library-validation = true           (`link` items open libraries of other signers)
```
and keeps `eml run`, the REPL and the C bridges. One signing step, the identity its only parameter: `codesign --force --options runtime --entitlements nix/eml.entitlements -s "$IDENTITY" bin/eml`, `$IDENTITY` = `-` (ad hoc) when the repository has no certificate; with the secrets `MACOS_CERTIFICATE_P12`, `MACOS_CERTIFICATE_PASSWORD`, `MACOS_SIGNING_IDENTITY`, `MACOS_NOTARY_KEY`, `MACOS_NOTARY_KEY_ID`, `MACOS_NOTARY_ISSUER`: add `--timestamp`, then `xcrun notarytool submit --wait` on a zip of the binary. `dist-check.sh` runs after signing.
What is proven and when:
- Spike K-E signs today's `eml` ad hoc with and without the entitlements and runs hello-world and `libm_sqrt`. Outcome P (with: pass; without: fail): the hardened runtime is enforced for ad-hoc signatures and the two entitlements suffice; the decision stands as tested, and every dry run re-tests it. Outcome Q (with: fail): add `com.apple.security.cs.allow-jit` and rerun; if still failing, the decision becomes "the signed `eml` is build-only on macOS: `eml run` and `eml repl` exit 2 with `error: this eml is signed and cannot run native code in its own process; use eml build`", and the roadmap item below stays open with condition "cranelift-jit gets a `MAP_JIT` memory provider". Outcome R (without: also passes): ad hoc does not enforce; the decision is recorded as untested.
- In every outcome the roadmap's deferred item 「macOSのhardened runtimeの下のJIT」 is rewritten, not deleted (A9): "decided: hardened runtime + the two entitlements; tested with an ad-hoc signature (or: not testable without a certificate, outcome R); revisit: at the first release dry run that has a Developer ID certificate — it must pass `dist-check.sh` after notarization; if it fails, apply outcome Q's branch".
- Unsigned-by-Developer-ID archives need `xattr -d com.apple.quarantine` after a browser download (distribution.md). The runtime libraries are not signed; a built app carries the linker's ad-hoc signature, and signing it for distribution stays the author's task.

**D-S3-24 Measurement at the stage's Close.** `bench/aot.sh` (new; Linux, valgrind, the helpers of `bench/measure.sh`) builds each program of `bench/run.sh`'s list with `eml build` and records the instruction count of the app next to the JIT's run part (`eml run` minus `eml run --load-only`) in a new table of benchmarks.md 「今の数値」, with the loaded sizes of D-S3-20. Run after S2's U9 has fixed `[profile.rtlib]`. Not a CI gate. Close criterion: the table exists, and every row where the app executes more than 1.02x the JIT's run part has its cause written under it (S1's cost model predicts none).

## 2. Rationale

- **Module under `run`.** The link driver needs `Session`, `Trusted` and `eml_aot`; nobody builds `eml_cli` with AOT but without the JIT. `plan.rs` and `runtime.rs` depend on `eml_extern::CLink` only and can move if a crate is ever wanted.
- **Exit rule.** 2 already covers machine facts (`native code is not supported`, unreadable entry, `--prof` refusal) [V]; the outliers are `eml run`'s link error and `eml prof`'s unreadable file (1, while `eml check`'s unreadable file is 2). The program's own code wins over a tool failure so that the one bit a harness reads is never overwritten.
- **Data, not cfgs.** One table over a `Target` value, snapshot-tested on every host; the self-hosted compiler ports one function, one table and a line-oriented manifest.
- **One file for the two stack arguments.** The first thread's stack must be the same for `eml` and for an app [S2 G-S2-11]; both link descriptions (cargo's build script for `eml`, `plan()` for apps) take the argument from the same two constants, so there is nothing to compare.
- **Manifest with normalized Linux lines.** The library list is a fact of the library build; passed verbatim it would need `libGLX.so`, `libQt6Widgets.so` and `libstdc++.so` development symlinks on the user's machine, which docs/future/native.md excludes. Sonames need only run-time packages; the strict table turns a new Qt dependency into a script failure instead of a user's link failure.
- **Exe-relative lookup with one override.** It needs no configuration in the Nix store, in an unpacked archive and in a target directory. A compile-time path would break relocatable archives; a packager who separates `bin` and `lib` wraps `eml` with `EML_RUNTIME_DIR`.
- **Hybrid CRT.** Of the CRT's DLLs only `vcruntime140.dll` is not part of Windows 10+; linking that part statically removes the redistributable prerequisite for every built app, and keeping the UCRT dynamic keeps the C runtime the app shares with C DLLs the same one `eml run` uses. The sharing itself is Microsoft's documented model [D] and is not tested here (no C DLL fixture); what is tested is the import table and a libm call.
- **`ucrtbase` dropped, `.dll` -> `.lib`, `lib*.dylib` -> `-l`.** They are the link-time images of the loader's rules, and they let the repository's existing FFI programs build on all four targets [V].
- **Tests ignored, own job.** A build links (0.16 s for a C `main` against a 23 MB staticlib here [V]; unknown on Windows), so it cannot promise 1 s; the ordinary run must pass without `cc` [D].
- **Library and app tests in one file, one unit.** They read the same runtime dir and need the same linker; S2 owns what they require, this design owns the code, so no unit of S2 depends on `eml build` [S2 S3-6, S3-7].
- **Entries by address, features by library.** Names are unreliable under LLVM's merging of identical bodies; addresses are not. Absence of a feature's code is a property of the library chosen (L-4, P-13), never of dead-stripping [S2 G-S2-7].
- **End-to-end scope by rule plus a plan-owned list.** UI tests run on the virtual clock and test driver unless marked [V]; apps have the real driver only [S2]. Everything else is expected to behave as under `eml run`; a difference is either a defect or a decision the user sees in the plan.
- **Std notice from rust-src.** Same tool, same policy, exact (21 crates against 141 entries of `COPYRIGHT-library.html` [D]), offline, tied to the pinned toolchain.
- **Releases inside the stage.** Windows has no Nix package: the archive is the only form in which `eml build` reaches a Windows user, and the only exercise of the layout outside a checkout on macOS and Windows.
- **Self-hosting.** The compiler in eml needs a link description it can compute, a linker found and spawned without a shell, the runtime found relative to itself, exit codes that separate program from machine, and compiler + runtime shipped together. Deep recursion runs on worker 0's 1 GiB thread in the app as in `eml run` [S2]; P-7 pins it.

## 3. Alternatives considered and rejected

- A crate `eml_link`; a feature `build`: no user.
- `--target` now: needs cross linkers, sysroots, foreign runtime dirs and Cranelift backends S1 does not compile in [S1 D-S1-17].
- A compile-time runtime path: breaks relocatable archives.
- `build.rs` or artifact dependencies building the library: cargo inside cargo, or unstable.
- TOML/JSON manifest; a one-line `.libs` sidecar: a parser dependency, or shell-style splitting of a pasted line.
- Verbatim library list on Linux; pkg-config; a Qt-version probe: need development packages, or guard a case no glibc >= 2.35 distribution has.
- Fully static CRT: an app-private C heap apart from the DLLs it calls. (Fully dynamic CRT is D-S3-12's fallback.)
- Generating import libraries from DLL exports for Windows `link` items: deferred (section 8).
- `/OPT:REF,ICF`, `--icf`, stripping by default: fewer name-keyed symbols for no stated need.
- Bundling `rust-lld`/`lld-link`: a second toolchain; SDK and CRT libraries would still be missing on Windows.
- `nm`/`dumpbin`/`otool` in tests or in `runtime.sh`; a test-only `--emit-map` flag: three tools and formats; a back door.
- Name patterns `eml_x_Tls`/`eml_x_Gui` in the hello-world test: false failures under identical-body merging.
- An in-file `-- build: skip` mark: it would let failures be absorbed file by file outside the plan.
- Running the end-to-end layer on one target only: no ordinary test links, so each target needs it [S1 S3-7].
- A twin lookup or `runtime-prof` in a distribution: nothing in this stage links a twin [R; S2 D-S2-18].
- Writing the archive's unmangled globals into the manifest and refusing a declared C symbol found there: listing an archive's symbols needs `nm` on two systems and `dumpbin` on the third (or an archive reader inside `eml build`); the colliding names are version-prefixed or compiler-internal and cannot be declared by accident; and the list could not see the second case of D-S3-10 (interposition on a libc name) at all. Both cases are the declarer's promise. Revisit when a user program hits case (1).
- A test that reads `build.rs`'s text for the stack arguments; a variant list spelled in each script: one constants file and one sourced table instead.
- Deciding the `run-fail` scope by evaluating `fast_mode_reports` in the end-to-end test: a run-time skip; a static list verified by the test instead.
- Std notice from `COPYRIGHT-library.html` or a hand-kept list; one notice per variant and target (16 files).
- JIT with `MAP_JIT`: cranelift-jit does not do it; a custom memory provider for one platform where an entitlement suffices.
- A job container for the Linux release build: the second, clean container of the check needs `docker run`, which is simplest from the runner itself.

## 4. Amendments to decided policy

Status [R]: A6 is accepted; A1-A5, A7, A8, A9 go into the plan as proposed.

- **A1 Exit codes of the tool** (docs/spec/native.md 「`--link`」「`--load-only`」, architecture.md 「CLI と lib API」, docs/spec/profile.md 「コマンド」「道具の表示」). Link failure, `eml prof` I/O failure and the REPL's thread-start failure exit 2; D-S3-6's precedence. Evidence: section 2. Fallback: nothing existing changes; only `build::Error` exits 2.
- **A2 Notice name** (native.md, distribution.md: `THIRD-PARTY-LICENSES-runtime.md` next to the output). `{output name}-THIRD-PARTY-LICENSES.md`. Evidence: two apps of different variants in one directory overwrite each other's notice. Fallback: the fixed name; status.md says "one app per output directory".
- **A3 Notice part 0** (roadmap: three parts). eml's own MIT text is added: the app contains eml's runtime and compiled `std/`, and cargo-about lists registry crates only [D]. Fallback: distribution.md tells the author to ship `LICENSE.txt`.
- **A4 Linux link inputs** (native.md: "`-lstdc++`, versioned-soname Qt (pkg-config first)"; "`eml build` refuses a host whose Qt is older"). Sonames from the manifest, no pkg-config, no probe; an older or missing Qt is the linker's failure (exit 2). Evidence: D-S3-15; gated by K-D. Fallback: `pkg-config --libs-only-L Qt6Widgets` when present, and `-lstdc++`.
- **A5 Roadmap deferred items** "publishing a binary cache or release tarballs (eml is distributed by `nix build` only)" and the musl item's condition "when a Linux tarball is distributed". New text: release archives without Qt come from `release.yml`; the binary cache stays deferred; the musl condition becomes "when a user needs a Linux binary that does not depend on glibc". No fallback.
- **A6 (accepted) Releases are units of this stage.** The roadmap item gains "CI builds a release archive per platform (distribution.md)".
- **A7 The Linux release `eml` has no `gui-native`** (new policy; distribution.md 「動かすのに要るもの」). Evidence: with it `eml` loads Qt at start-up for every program [V]. Revisit when `eml` loads Qt lazily. Fallback: ship it with `gui-native`; Qt 6 becomes a prerequisite of the tool.
- **A8 Windows CRT: hybrid** (native.md 「AOT と配布」: "the CRT is dynamic by default; a static CRT is decided in `native-aot`"; distribution.md lists the redistributable). Replaces the documented default by D-S3-12. Condition: K-C passes. Fallback (K-C fails): the dynamic CRT, with the four differences D-S3-12 lists.
- **A9 The signed-JIT item is rewritten, not closed** (roadmap 「ネイティブ化」). D-S3-23's text. Fallback: leave the item as it is and ship the macOS archive with the linker's plain ad-hoc signature (no hardened runtime).
- Other designs' amendments this design implements: S2's A-S2-2 (no twins shipped: D-S3-13, D-S3-16, D-S3-22), A-S2-9 (the macOS stack row: D-S3-8), S1's A1 (one program-wide library order: D-S3-10).

## 5. Assumptions made

| # | Assumption | Decided by | If false |
|---|---|---|---|
| AS1 | Windows std needs SDK import libraries, so the Build Tools are required whichever linker runs [D, 2024 sample] | K-C records the 1.100.1 line | only the error text's advice changes |
| AS2 | A `+crt-static` staticlib with aws-lc built `/MT` links and runs with the two hybrid lines [I] | K-C | A8's fallback |
| AS3 | `find_tool` finds `link.exe` on windows-2025 without a developer prompt [I] | K-C | the runner step calls `vcvars`; users pass `--linker` |
| AS4 | `eml_gui`'s Qt shim compiles against Qt 6.2.4 [I] | K-D | the floor moves to the oldest Qt that compiles (24.04: 6.4.2) and the container with it; that changes the roadmap's floor and goes to the user |
| AS5 | `-l:libQt6*.so.6` / `-l:libstdc++.so.6` link with `gcc libc6-dev libqt6widgets6` alone on Ubuntu 22.04 and 24.04, both arches [I] | K-D | A4's fallback |
| AS6 | rustc prints every framework and system library of the gui library on macOS and Windows [I; S2 section 5] | K-C, K-E record the `gui` lines | the missing names become fixed `link` lines in `runtime.sh` for that target |
| AS7 | Ad-hoc `--options runtime` enforces the hardened runtime, and the two entitlements suffice [I] | K-E | D-S3-23 outcomes Q, R |
| AS8 | `docker run ubuntu:22.04` works on both Linux runners (multi-arch image) [I] | K-D | `ubuntu-22.04`/`-arm` runner images while they exist |
| AS9 | The repository may use `actions/attest-build-provenance` [I] | not checked by the plan (no release is cut); seen when one is | drop the step; `SHA256SUMS` remains |
| AS10 | Of the `sysroot` crate's features (`backtrace`, `backtrace-trace-only`, `compiler-builtins-c`, `compiler-builtins-mem`, `debug_refcell`, `llvm-libunwind`, `system-llvm-libunwind`, `optimize_for_size`, `panic-unwind`, `profiler`, `windows_raw_dylib` in 1.100.1 [V]) only `backtrace` and `panic-unwind` bring registry crates into the shipped std [I] | S3-U3: the script runs D-S3-17's part-2 command a second time with `-m $L/sysroot/Cargo.toml --all-features` and fails if that lists a crate the generated section lacks | the section is generated from the `--all-features` run (a superset; over-listing is harmless). If the second run cannot be made to work offline, it is dropped and the toolchain-version check of `about-std.hbs` is the only guard |
| AS11 | `.eml-wrapped` and `nix profile` symlinks satisfy rule (2) [I] | K-F and the install check | the flake's wrapper sets `EML_RUNTIME_DIR` |
| AS12 | `cargo rustc --features ""` is the featureless build [S2: I] | S3-U4's first run | the script omits the flag for `base` |
| AS13 | `bash`, `grep -a` and `cargo` work in the Windows runner's `shell: bash` for `nix/runtime.sh` [I] | K-C runs the script's skeleton | the Windows step calls the same script through `C:\msys64` or Git's bash by path |

## 6. Implications for implementation

### Requirements on other designs
One, wording only: runtime.md G-S2-11's code check should read "`crates/eml_cli/src/build/stack.rs` holds `0x4000000` and `8388608`, and `build.rs` and `plan.rs` name its constants" (D-S3-8). Otherwise none open. object.md's requirements S3-1..S3-7 and runtime.md's S3-1..S3-11 and K-C-1 are taken up here: S3-1 (D-S3-15), S3-2 (D-S3-12), S3-3 (D-S3-8), S3-4 (D-S3-13, D-S3-16, D-S3-22), S3-5 (D-S3-21), S3-6 and S3-7 (D-S3-20(b)), S3-8 (D-S3-6, G-S3-4), S3-9 (unit table), S3-10 (D-S3-18), S3-11 (D-S3-13).

### Spikes (one run: branch `spike/native-aot`, push-triggered workflow, one job per runner; before any unit; the branch is deleted after)

| spike | owner, runner | steps | pass | gates (units) | fallback if it fails |
|---|---|---|---|---|---|
| K-A | S1; four runners | S1's object contract, linked with D-S3-8's argv (incl. the macOS `-stack_size` row) through D-S3-9's linker | S1's | S1's U1 onward; S3-U2 (argv rows) | S1's; an argv row that the platform linker refuses is corrected in D-S3-8 before S3-U2 |
| K-B | S1; four runners | S1's exports and dead-strip with the no-feature and `tls` libraries; records the defined unmangled globals per format | S1's | S2's U8; L-1's Mach-O/COFF lists and the scope of "entries by address" (S3-U6) | S2's rule: the address test is limited to targets where the drop was shown, roadmap entry for the others |
| K-C | S3; windows-2025 | K-B's probe library with `tls`, built twice (default; `+crt-static`); print both `native-static-libs` lines and the one of `eml_runtime --features gui-native` as a staticlib with its defined unmangled globals; a small Rust program calls `find_tool("x86_64-pc-windows-msvc","link.exe")` and links K-A's object with D-S3-8's Windows argv (+ the two hybrid lines for the second library), console and gui rows; run both; print imports (`dumpbin /imports`, spike only) and the map; run `nix/runtime.sh`'s skeleton under `shell: bash`. **K-C-1** [S2]: the probe's `main` writes a line to stdout and flushes, a line to stderr, reads stdin to its end, prints `std::env::args_os()`, returns 7 if every call was `Ok`, else 1; the gui-row exe is run (a) with stdout redirected and a non-ASCII argument, (b) with no console and no redirection (`Start-Process -Wait -PassThru`) | exit 0; hybrid exe imports no `VCRUNTIME140*.dll` and imports the UCRT; `SizeOfStackReserve` 8388608; K-C-1: (a) file holds the line and the argument, exit 7; (b) exit 7 | S3-U2 (Windows manifest lines in snapshots), S3-U4 (`.cargo/rtlib.toml` exists or not), S3-U5 (linker discovery), S3-U6 (P-12's way to start, L-1 COFF list); S2's U7 (console-less rule) | CRT: A8's fallback (dynamic). `find_tool`: AS3. K-C-1: S2's D-S2-13 fallback (sinks and empty stdin; `GetCommandLineW`) |
| K-D | S3; ubuntu-24.04, ubuntu-24.04-arm | in `docker run ubuntu:22.04` with the build packages: `cargo rustc -p eml_runtime --features gui-native --crate-type staticlib -- --print native-static-libs` (Qt 6.2.4's tokens) and K-B's `main`-only link; the same token print on the runner's own Qt 6.4.2; then in a fresh `ubuntu:22.04` with `gcc libc6-dev libqt6widgets6`: link the library with D-S3-8's Linux argv and the normalized list, `ldd` it | builds; every token is in D-S3-15's table (or the table is extended now); link exit 0; `ldd` has no `not found` | S3-U2 (Linux manifest in snapshots), S3-U4 (token table), S3-U6 (`gui-link-check.sh`), S3-U8b (the containers) | soname link: A4's fallback. Qt 6.2.4 does not compile: AS4 (to the user). Docker: AS8 |
| K-E | S3; macos-15 | build `eml` from `main`; `codesign` ad hoc with `--options runtime`, with and without `nix/eml.entitlements`; run hello-world and `tests/ui/run/ffi/libm_sqrt.em` with each; print the `native-static-libs` line and the defined unmangled globals of `eml_runtime --features gui-native` as a staticlib | outcome P of D-S3-23 | S3-U4 (macOS `link` lines, AS6), S3-U6 (L-1 Mach-O `gui` list), S3-U8b (signing step), S3-U9 (A9's text) | outcomes Q, R of D-S3-23; A9's fallback |
| K-F | S3; local x86_64 Linux (no push) | a throwaway `flake.nix` whose build phase runs `cargo build --release -p eml_cli` and `cargo rustc -p eml_runtime --crate-type staticlib` with two target dirs, installs `bin` + `lib/eml/runtime/x`, and whose install check prints `current_exe()`'s canonical parent via a 5-line probe binary through the Qt wrapper and a symlink | sandbox build passes; the parent is `$out/bin` both ways | S3-U8a | AS11: the flake's wrapper sets `EML_RUNTIME_DIR` |

Done in the design rounds: cargo-about on rust-src offline; replay of the note; the nixpkgs Qt token list; `--gc-sections` with a C `main`; the find-msvc-tools signatures; the end-to-end counts.

### Units (one commit each; order; dependencies)
| # | Unit | Depends on | Docs written |
|---|---|---|---|
| S3-U1 | Exit rule for tool failures in `main.rs` and its tests | S2's U4 and U6; A1. No spike, no unit of S1, no later unit of this design | spec/native.md 「`--link`」「`--load-only`」, spec/profile.md 「コマンド」「道具の表示」, architecture.md 「CLI と lib API」 |
| S3-U2 | `build/{target,plan,runtime,stack}.rs` (`crates/eml_cli/build.rs` `include!`s `stack.rs`), `Profile`, `Variant`, `variant()`, `resolve()`; layer (a) except the binary tests | S1's `eml_aot::TRIPLE`; K-A, K-C, K-D | new docs/spec/build.md 「プロファイルと変種」「リンクの引数」「利用者のライブラリ」「実行系のディレクトリ」「manifest」 |
| S3-U3 | Notices: `about-std.toml`, `about-std.hbs`, `about-runtime.hbs`, `licenses/system-libraries.md`, `nix/crate-patterns.sh` (and `nix/crate-graph.sh` sourcing it), `nix/variants.sh`, the script with the twin check (D-S3-18 item 3), five generated files | S2's U8 (`eml_rtlib`, its closure lines) | distribution.md 「他者のクレートのライセンス」, architecture.md 「外部 crate」 |
| S3-U4 | `nix/runtime.sh` (default and `--prof`); `.cargo/rtlib.toml` (only if K-C passed) | S2's U8, S3-U3, K-C, K-D, K-E | distribution.md new 「配布物の配置」; testing.md 「よく使うコマンド」 |
| S3-U5 | `build/tool.rs`, `build()`, the `Build` subcommand, `find-msvc-tools`, `nix/crate-graph.sh` tables, regenerated `THIRD-PARTY-LICENSES.md`; the binary tests of layer (a) | S3-U2, S1's `eml_aot::object` | build.md 「コマンド」「リンカ」「誤りと終了コード」 (cites native.md 「アプリの始まり」 for the app's codes) 「通知のコピー」; architecture.md 「CLI と lib API」; CLAUDE.md Commands and topic table; status.md limits |
| S3-U6 | `aot.rs` layer (b): `aot::library::*` (L-1..L-6), `aot::app::*` (P-1..P-13), `aot::link::*`; the programs under `crates/eml_cli/tests/aot/`; CI job `aot` incl. the twin step and `nix/gui-link-check.sh`; nextest override | S3-U4, S3-U5, S2's U8; K-B, K-C, K-E records | testing.md new 「組んだアプリのテスト」, 「CI」; benchmarks.md sizes |
| S3-U7 | `aot.rs` layer (c), the scope table with `EXCLUDED` and `CHECKED_ONLY` and its ordinary test, per-category times | S3-U6 | testing.md 「組んだアプリのテスト」 |
| S3-U8a | `nix/dist.sh`, `flake.nix` (`eml`, `eml-prof`, version, install check), `nix-build` job | S3-U4, S3-U5, K-F | distribution.md 「配布物の配置」, architecture.md 「リポジトリ」 |
| S3-U8b | `nix/dist-check.sh`, `nix/eml.entitlements`, `.github/workflows/release.yml` | S3-U8a, K-D, K-E | distribution.md new 「リリース」, 「macOSの署名と公証」, 「動かすのに要るもの」; testing.md 「CI」 |
| S3-U9 | Roadmap and future docs: A5, A6, A9; `prof-aot`'s item gains "ships `lib/eml/runtime-prof` and adds the twin lookup of `eml build --prof`"; new deferred items (Windows DLL without import library; lazy Qt in `eml`; musl condition); native.md 「AOT と配布」 trimmed to what is not built | S3-U8b | roadmap.md, future/native.md |
| S3-U10 | `bench/aot.sh` and the benchmarks.md table (at Close) | S3-U6, S2's U9 | benchmarks.md 「今の数値」 |

Order across designs: S2's U1-U6 first, then S3-U1; S2's U9 (profile measurement) is the only unit of S2 after S3-U6; a defect in `eml_runtime::process` first seen by P-1..P-12 is fixed there within S3-U6's work [S2 section 7].

### Candidate completion criteria
- S3-U1: `eml run crates/eml_cli/tests/ffi/missing_library.em` exits 2 with the unchanged stderr; `eml prof report /nonexistent` exits 2; `git diff` of the unit does not touch `crates/eml_runtime/src/process.rs`.
- S3-U2, S3-U5: `cargo nextest run -p eml_cli -E 'test(/^build::/)'` passes on the four `test` runners; `cargo nextest run --profile timing -j 1` passes; `grep -rn 'unsafe\|eml_prof' crates/eml_cli/src/build` and `grep -n 'cfg' crates/eml_cli/src/build/plan.rs crates/eml_cli/src/build/target.rs` print nothing; `grep -rn 'stack_size\|/STACK' crates/eml_cli/build.rs crates/eml_cli/src` hits `src/build/stack.rs` only; `bash nix/crate-graph.sh --check` exits 0.
- S3-U3: `nix develop .#base -c nix/third-party-licenses.sh --check` exits 0; `grep -c rustls licenses/runtime/base.md` is 0 and `licenses/runtime/tls.md` is > 0; `bash nix/crate-graph.sh --check` exits 0. From S3-U4 on (and again after S3-U8b): `grep -rln 'tls+gui' nix flake.nix .github` prints `nix/variants.sh` only.
- S3-U4: `bash nix/runtime.sh` exits 0; `command ls target/lib/eml/runtime` prints `base gui tls tls+gui`; for each `manifest`, `head -5 | cut -d' ' -f1 | tr '\n' ' '` prints `format target variant abi archive ` and `grep -c '^link ' ` prints at least 1 (the format's minimum is the five lines; the four targets all have `link` lines, D-S3-14); on unix `bash nix/runtime.sh --prof` likewise under `target/lib/eml/runtime-prof`; `grep -rnE 'cargo +(rustc|build)[^|;&]*eml_rtlib' nix .github flake.nix` prints one line, in `nix/runtime.sh` [S2 G-S2-6].
- S3-U6/U7: CI job `aot` green on four runners; locally in the Nix shell `bash nix/runtime.sh && bash nix/runtime.sh --prof && cargo nextest run -p eml_cli --run-ignored only -E 'test(/^aot::/)'` passes; the test list shows `aot::library::l1`..`l6` and `aot::app::p1`..`p13` (names may carry a description suffix); `EXCLUDED` and `CHECKED_ONLY` equal the plan's lists.
- S3-U8a: `nix build -L` passes with its install check; `find -L result -name 'libQt6*' -o -name 'runtime-prof' | wc -l` is 0.
- S3-U8b: a dry run (`gh workflow run release.yml --ref <branch>` once the file is on the default branch; before that, the PR trigger) ends with four artifacts `eml-0.1.0-dev.<sha>-<triple>.{tar.xz,zip}`, each having passed `dist-check.sh`; `gh release list` is unchanged; `actionlint` on `ci.yml` and `release.yml` prints nothing; `grep -n 'eml_rtlib\|runtime.sh --prof' flake.nix nix/dist.sh .github/workflows/release.yml` prints nothing.

### Test changes by kind
- Pass/fail changes: none. (Layer (c) adds no UI file and moves none; exclusions from it are test decisions listed in the plan: by rule now, `CHECKED_ONLY`'s files as S3-U7 records them, `EXCLUDED` by name only through a plan amendment.)
- Expected-value changes (scope): (1) every assertion of exit code 1 for a `link error` in `crates/eml_cli/tests/cli.rs` (`a_missing_library_is_a_link_error`, `a_missing_symbol_is_a_link_error`, `an_unknown_link_key_is_a_link_error`, the `written` half of the override test [V: 1738-1808]) becomes 2; (2) every assertion of exit code 1 for an unreadable or unwritable profile in the `prof` tests becomes 2. Reason: A1. No stderr text changes.
- Mechanical follow-ups: `ui.rs` helpers visible to `aot.rs`; `SUBCOMMANDS` length; `.config/nextest.toml`.
- Generated files: `THIRD-PARTY-LICENSES.md` changes shape (parts, std section, `find-msvc-tools`, S1's crates).

## 7. Hard problems and health

- **H1 `unsafe`.** None added. The rule of docs/spec/lir.md 「エンジンの約束」 (ruling R4) makes a function that turns stored code executable in the compiler's process an `unsafe fn`; `eml build` has no such function: it runs no generated code in its own process, and built apps run as child processes. G-S3-2.
- **H2 User strings reaching the linker.** D-S3-10's guard; no shell; one unit test per guard case. `--link-arg` and `--linker` are the user's explicit will.
- **H3 Trust in the runtime dir.** Its `link` lines reach the linker verbatim; it is part of the installation, and `EML_RUNTIME_DIR` is the user's own environment (the class of `PATH` for `cc`). Stated in build.md.
- **H4 Stale runtime dir in a checkout.** ABI change: the manifest's `abi` line (read from the archive) gives the readable error, S1's mark the hard one. Same ABI, older code: undetectable [S1 D-S1-13]; CI always runs `runtime.sh` first; testing.md tells developers to.
- **H5 Untested platforms.** Everything Windows- and macOS-specific that a unit would encode is decided by K-A..K-E before the plan is final; each spike names the units it gates and its fallback.
- **H6 Flakiness and time.** Size is bounded with 25% room; symbol tests are relations on addresses or on a library's contents; P-6 allows 5 s; layer (c) has a per-file watchdog, a measured per-category time and a split rule; no assertion reads the linker's text.
- **H7 Windows without a symbol table.** Only the name and address columns of the map's symbol tables are read, and the map lives in the test's temporary directory, so member names and paths cannot match a pattern.
- **H8 One recipe.** `runtime.sh` (CI `aot`, developers, `dist.sh`) and `dist.sh` (Nix, release) are the only builders, and both set the deployment target; the release's PR trigger and the `nix-build` job exercise them without a release.
- **H9 Notice completeness.** cargo-about's dependency graph defines the lists (D-S3-17, D-S3-18). There is no cross-check against the built archive: under fat LTO with one codegen unit its member names carry no crate names. What can drift is the standard library's part: AS10.
- **H10 Scope drift of layer (c).** The scope table is checked in the ordinary run from the tree alone; `CHECKED_ONLY` is verified against the checked mode by `aot::run_fail` in CI; `EXCLUDED` can only grow through the plan.
- **H11 Cost model.** The link adds nothing to the fast path: generated code calls entries directly inside one image [S1]; PIE adds no indirection for image-internal references on x86_64 and aarch64; only the Rust runtime's libc and Qt calls use the GOT, bound at start (`-z now`). Given up: inlining across the object/runtime boundary (`native-inline`), ICF, default stripping, static libc/Qt. Measured at Close (D-S3-24), not asserted in CI.
- **H12 A second Rust staticlib in a `link` item** [S2 D-S2-5] is not supported and not detected by `eml build`: the link may fail or silently mix two copies of std. build.md and status.md say so. The two name-collision cases of D-S3-10 are likewise not detected.
- **H13 The start is first executed in S3-U6.** Between S2's U8 and S3-U6 `process::start` is compiled but not run [S2 section 7]; S3-U6's budget includes fixing what P-1..P-12 find.

## 8. Unresolved items

| item | default if work proceeds |
|---|---|
| Windows `link` items naming a library that ships without an import library | not supported; status.md; roadmap deferred item "generate an import library from a DLL's export table", revisit when a user must link such a DLL |
| L-1's pattern lists on Mach-O and COFF | Mach-O: K-B (`base`, `tls`) and K-E (`gui`); COFF: K-B (`base`, `tls`) and K-C (`gui`); `tls+gui` is the union; ELF: S3-U4's first run. Only the ELF list is known now [S2 V] |
| Size limits, per-category times, the `CHECKED_ONLY` list, N of P-7/P-8 | measured in S3-U6/U7 by the stated formulas |
| Printing the linker command on failure | no; add `--verbose` when a user needs it |
| Windows code signing of `eml.exe` | unsigned; distribution.md says so |

## 9. Additional checks

Experiments were run during planning in a scratch clone and a staticlib probe outside the repository.
- Library build: `note: native-static-libs:` is replayed on a fresh `cargo rustc`, and the `=FILE` form works on 1.100.1; in `nix develop .#base --offline`, `eml_runtime --features tls,gui-native` as a staticlib prints the Linux token list of D-S3-15.
- Link: a C `main` + probe staticlib links in 0.16 s, 4,428,976 bytes with `--gc-sections` against 5,360,560 without; `--as-needed` after the libraries removes nothing.
- Notices: rust-src in the Nix shell has `library/Cargo.lock` and `vendor`; D-S3-17's command needs `RUSTC_BOOTSTRAP=1` and the `windows-link` clarify, then exits 0 with 21 crates (20 with `private.ignore`); the feature list of `library/sysroot/Cargo.toml` (AS10); `cargo tree --locked --offline -p eml_runtime -e normal --prefix none --features F` with and without `--config .cargo/prof.toml`, for F = none, `tls`, `gui-native`, `tls,gui-native`: 16, 29, 25, 38 registry crates, the same sets both ways (host target x86_64 Linux).
- Linker discovery: `find-msvc-tools 0.1.17` is in `Cargo.lock`; its source (`find_tools.rs` 100-165, `tool.rs`): `find_tool(arch_or_target, tool) -> Option<Tool>` accepts a full `*-msvc` triple; `Tool::path()`, `Tool::env()`.
- Repository reading: the `link` items of the `.em` files; `main.rs`, `prof/mod.rs`, `cli.rs` 1725-1812, `ui.rs` (clock handling; `fast_mode_reports` at 696 is a predicate on a `RuntimeError`), `load.rs`, `crates/eml_cli/build.rs` (the two stack literals at lines 17 and 20).
- Counts over `tests/ui` by a script: `run` 649 tests in 33 categories (gui 5, http 10, tls 8, async 103 of which 9 carry `clock:`), `run-fail` 85 (async 25 of which 1 `clock:`, gui 1, http 3, tls 8); marks: `fixtures:` 13 (5 in `run/ffi`, 1 in `run-fail/ffi`, 7 in async), `stack:` 7 and `signal:` 9 and `max-bytes:` 1 (all inside async), `windows: skip` 4.
- `crate-graph.sh` lines 203-205 are runtime.md's verification, not this design's.
- Not run (no machine): Windows, macOS, Ubuntu containers, `nix build` with `dist.sh`, `cargo rustc --features ""`, the `--all-features` run of AS10: spikes K-C..K-F, S3-U3 and S3-U4.

## 10. Conformance criteria

- **G-S3-1** Every OS- or target-dependent linker argument MUST come from `eml_cli::build::plan` or from the manifest's `link` lines; `plan.rs` MUST NOT contain `cfg`; the stack arguments of the macOS and Windows rows and the ones `crates/eml_cli/build.rs` gives `eml` MUST be the same two constants of `build/stack.rs`.
  - Why: one table to review, test on any host, and port; the first thread's stack is the same run and built.
  - Applies to: `eml build`'s link. Not: how `nix/runtime.sh` calls cargo.
  - How to check: design: argument lists are rows of D-S3-8 or manifest lines. Code: `grep -n 'cfg' crates/eml_cli/src/build/plan.rs` is empty; `grep -rn '"-Wl\|"/OPT' crates/eml_cli/src` hits `build/plan.rs` and `build/stack.rs` only (the stack constants live in `stack.rs`, D-S3-8); `grep -rn 'stack_size\|/STACK' crates/eml_cli/build.rs crates/eml_cli/src` hits `src/build/stack.rs` only; P-10.
- **G-S3-2** `crates/eml_cli/src/build/` MUST NOT contain `unsafe` or `cfg(eml_prof)`, MUST NOT call `eml_clink::Linker::link`, and MUST NOT load or run the code it builds.
  - Why: the build path holds no memory-safety obligation and is the same in every build of `eml`.
  - Applies to: the module. Not: `eml_aot`.
  - How to check: `grep -rn 'unsafe\|eml_prof\|Linker::' crates/eml_cli/src/build` is empty.
- **G-S3-3** The variant an app links and the notice it gets MUST be decided only by `eml_cli::build::variant`; variant names MUST be spelled in Rust non-test code only in `Variant::name`, and in scripts, `flake.nix` and workflows only in `nix/variants.sh`.
  - Why: the selection rule is stated once.
  - Applies to: `crates/*/src`, `nix/`, `flake.nix`, `.github/`. Not: tests; the file names under `licenses/runtime/`; cargo feature lists such as `eml_rtlib/tls,eml_rtlib/gui`, which name features.
  - How to check: `grep -rn '"tls+gui"' crates/*/src` hits `build/mod.rs` only; `grep -rln 'tls+gui' nix flake.nix .github` prints `nix/variants.sh` only; `build::the_variant_names_are_the_scripts`.
- **G-S3-4** For the `eml` tool, exit code 1 MUST mean error diagnostics or a runtime error of the program; every other failure of any `eml` command MUST exit 2 (130/143 for signals), and a tool failure MUST NOT replace a non-zero code of the program. A document that states a built app's exit code MUST cite docs/spec/native.md 「アプリの始まり」 (S2's D-S2-20) instead of this rule.
  - Why: one bit that separates "fix the program" from "fix the invocation or machine"; one table for apps.
  - Applies to: every subcommand of `eml`. Not: a built app; the code a program passes to `exit`; a panic of `eml` (101).
  - How to check: design: each new tool error names its code. Code: every `ExitCode::from(1)` in `main.rs` is reached only from `has_errors`; run results go through `process::exit_code` only.
- **G-S3-5** `eml build` MUST find the runtime library only through `EML_RUNTIME_DIR` or `<exe dir>/../lib/eml/runtime`, and every distribution form MUST place it there.
  - Why: one rule for users, Nix, archives, development and tests.
  - Applies to: `Runtime::locate`, `nix/runtime.sh`, `nix/dist.sh`, `flake.nix`, `release.yml`.
  - How to check: `Runtime::locate` has two branches; `dist-check.sh` and the Nix install check run with `EML_RUNTIME_DIR` unset.
- **G-S3-6** A user-derived string MUST NOT be able to become a linker option or response file; the linker MUST be a resolved file spawned without a shell.
  - Why: a program's source must not choose linker behaviour.
  - Applies to: `library_args`, `plan`, `SystemLinker`. Not: `--link-arg`, `--linker`.
  - How to check: unit tests with names starting `-`, `@`, `/`; no `sh -c`/`cmd /C` in `build/`.
- **G-S3-7** No test of the ordinary run MUST need a linker, a C compiler or the runtime library; a test that needs them MUST be `#[ignore]`d under `aot::`, MUST fail when they are missing, and MUST run in CI on all four targets (L-6, P-5, P-6, P-11 on the three unix targets; P-10 on macOS; P-12 on Windows).
  - Why: the 1 s rule, machines without `cc`, no silent skip.
  - Applies to: all crates' tests.
  - How to check: `cargo nextest run` passes with no `cc` on `PATH`; the `aot` job's matrix has four entries.
- **G-S3-8** A UI file MUST be left out of the end-to-end layer only by a rule of D-S3-20(c) (the tree rules and the static list `CHECKED_ONLY`) or by an entry of `EXCLUDED` that the stage's plan lists with its reason; there MUST NOT be an in-file mark or a run-time condition that skips a file.
  - Why: a failure is a defect or a visible decision, never absorbed.
  - Applies to: `aot.rs`. Not: the existing UI marks, which the rules read.
  - How to check: design: every excluded file is derivable from the rules or named in the plan. Code: `build::the_end_to_end_scope_matches_its_table` computes the whole scope without running a program; `aot::run_fail` fails, and skips nothing, when `CHECKED_ONLY` is wrong; `EXCLUDED` and `CHECKED_ONLY` diffed against the plan.
- **G-S3-9** Tests MUST inspect built binaries and archives with the `object` crate or with files the linker writes through `--link-arg`, comparing names after removing Mach-O's leading `_`; a test about which entries an app keeps MUST compare addresses, not names; `eml build` MUST NOT gain a flag that exists only for tests.
  - Why: the same checks on every runner; identical bodies share an address; no back doors.
  - Applies to: `aot.rs`. Not: spikes, other jobs' existing steps.
  - How to check: `grep -n 'Command::new' crates/eml_cli/tests/aot.rs` shows `eml`, built apps, `sh` (P-11), `powershell` (P-12) and `cc` (NA-27's `user.c`) only (AM-15); no pattern `eml_x_Tls`/`eml_x_Gui` in `aot.rs`.
- **G-S3-10** A runtime library MUST reach a runtime dir only through `nix/runtime.sh`, and a distribution MUST be assembled only by `nix/dist.sh`; `flake.nix`, `ci.yml` and `release.yml` MUST NOT name `eml_rtlib`; no distribution MUST contain `runtime-prof` until `prof-aot`.
  - Why: the tested library is the shipped one; a twin nothing can use is not shipped.
  - Applies to: the three files and `dist.sh`. Not: environment setup, signing, archiving; `cargo tree`/`cargo about` over `-p eml_rtlib` in `nix/third-party-licenses.sh` and `nix/crate-graph.sh`, which build nothing.
  - How to check: `grep -n 'eml_rtlib' flake.nix .github/workflows/*.yml` is empty; S2's G-S2-6 grep prints one line; `dist-check.sh`'s file list.
- **G-S3-11** Every notice MUST be generated by `nix/third-party-licenses.sh`, committed and compared in CI; a runtime notice MUST list exactly the registry crates of its variant's graph over the four targets (plus the standard library's), and `eml build` MUST copy the selected variant's notice from the runtime dir, never generate or embed one.
  - Why: what ships is what was reviewed; a `base` app carries no TLS or GUI license and lacks none of its own.
  - Applies to: the five files, `runtime.sh`, `eml build`. Not: scoping by target (one file covers four).
  - How to check: the `licenses` job; the `aot::link` notice test.
- **G-S3-12** A release archive MUST NOT contain Qt, a Microsoft file or a linker; the workflow MUST create a release only on a pushed `v*` tag, as a draft.
  - Why: licensing obligations; no accidental release.
  - Applies to: `release.yml`, `dist.sh`.
  - How to check: `dist-check.sh`'s file list; `publish`'s `if` names `github.event_name == 'push'`.
- **G-S3-13** A design that changes how the runtime library is built (CRT, native libraries, deployment target, archive name, variant set) MUST express it in `nix/runtime.sh` (and the config file it passes) and the manifest it writes, not in `plan.rs` or `variant()`'s callers.
  - Why: the library and the facts about it ship together.
  - Applies to: S2's profile and features, later variants.
  - How to check: design: the change names a manifest line or a table row. Code: `plan.rs` names no library.

