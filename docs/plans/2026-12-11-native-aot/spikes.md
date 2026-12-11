# Spike run NA-0 of stage native-aot: the record

- The branch is `spike/native-aot`, cut from ca47ddd5. It is throwaway, has not been merged, and has not been deleted yet. Commits on it:
  - fdcce5e6: sources and workflow;
  - 0db0a6c6: harness fixes (linkdrv on Windows, the apt retry, the Gui reference in K-D);
  - 2d1f5e94: the K-D `--no-as-needed` link.

- Workflow `.github/workflows/spike.yml`:
  - trigger: push to `spike/native-aot`;
  - `permissions: contents: read`, `shell: bash`;
  - checkout and rust-cache pinned to ci.yml's SHAs, upload-artifact pinned to v7.0.2 `cf430e030ddbb5b0abf93d22962f4752f3646cd9`;
  - toolchain from `rust-toolchain.toml` (1.100.1), plus `llvm-tools` for `llvm-nm`;
  - rust-cache runs with `cache-targets: false`, so every build below compiled from an empty target directory.
- Runs:

  | run | what it ran | result |
  |---|---|---|
  | 48835231445 | every job | the Unix ka, kb and ke records and the K-D tokens are taken from it |
  | 48837575951 | after the harness fixes: ka, kb and kc on windows-2025, and kd ×2 | the Windows records |
  | 48839412151 | kd ×2 only, with the K-D extension | the K-D link records |

- Full raw files:
  - `/home/arakaki/.cache/eml-tmp/spike-records/` (run 48835231445, plus `kf-local/` and `globals-grouped-run1.txt`);
  - `/home/arakaki/.cache/eml-tmp/spike-records-run2/` (run 48837575951);
  - `/home/arakaki/.cache/eml-tmp/spike-records-run3/` (run 48839412151).

  Every spike directory holds a `summary.txt` and `times.txt`, and every step has its log.

## Harness notes (what was run beyond, or instead of, the literal spike text)

- **The K-A checker.** `spike/checker` is a Rust staticlib that defines `main`, `eml_x_add`, `c_two` and `eml_abi_0123456789abcdef`. It is linked as D-S3-8's `{archive}`, and its `native-static-libs` tokens are `{runtime_args}`. It runs on all four runners.
  - On the three Unix runners, the original C checker (`main.c`, adapted to the new layout) is also linked as `ar`-archive `libcmain.a`. It passes as well.
  - The object layout was extended:
    - Every data object except the root is anonymous (`anon`), or else `Local`-named (`local`), as D-S1-1's fallback says.
    - A table of 6 relocations, held in anonymous read-only data, covers every kind D-S1-7 uses: data + addend, import function, writable data, `Hidden` function, `Local` function, import data.
    - The root `eml_app` (`Hidden`) holds 4 relocations.
    - `f2` performs `atomic_rmw add` on the anonymous slot. The checker verifies the slot went from 5 to 6.
  - ISA flags follow D-S1-16 plus `unwind_info=false`. Triples and flags are D-S1-18's rows: `has_lse` on macOS, per-function sections on aarch64 Linux.
  - Variants run: symbol length 1024 and 4096 × `anon`/`local`. The optional aarch64 veneer probe was not run.
- **`spike/linkdrv`.** It builds D-S3-8's argv for the host and finds the linker as D-S3-9 says: `cc` from `PATH` on Unix; `find_msvc_tools::find_tool("x86_64-pc-windows-msvc","link.exe")` 0.1.17 with `Tool::env()` on Windows. It also runs `cl.exe` and `link.exe /dump` through `find_tool`.
- **The K-B keep-alive.** The reference objects `ref-fatal.c`, `ref-tls.c` and `ref-second.c` hold their references in a data array, `keep[]`. Nothing references that array, so `--gc-sections` / `-dead_strip` / `/OPT:REF` drop it, and the referenced entries with it. A local first try on x86_64 Linux showed `eml_fatal` missing from the executable.
  - The K-B links therefore pass one extra link argument that roots `keep`: `-Wl,-u,keep` (Linux), `-Wl,-u,_keep` (macOS), `/INCLUDE:keep` (Windows). In an `eml build` app, `main` → `eml_app` roots the object, so this stands in for that root.
  - The K-B-1 link has the same argument.
  - K-C's `probe-tls-*` links do not have it.
- **The probe's `abi::MARK`.** It is `crates/eml_runtime/src/abi.rs` with `#[unsafe(export_name = "eml_abi_0123456789abcdef")] pub static MARK: u8`, using a fixed probe ID.
- **K-B-1's `second` call.** `ref-second.c` calls `second()` from a constructor (`.CRT$XCU` on MSVC).
- **The K-C skeleton.** `spike/runtime-skeleton.sh` loops over `VARIANTS=("base:" "tls:tls")`. It runs the D-S2-2 command with `--config .cargo/rtlib.toml` (`+crt-static`) and `--features "$f"`, and writes the manifests. Its archives are the hybrid probe libraries the K-C links use.
- **The K-D extension** (run 48839412151). In the fresh container, besides K-B's `main`-only link, two more links of the gui probe library were made:
  - one with an object referencing `eml_fatal` and `eml_x_GuiCreateRaw`;
  - one more with `-Wl,--no-as-needed` before the normalized list.

  The reason: the probe library's `main` and the `GuiCreateRaw` entry reach no Qt symbol. The executable has 0 undefined symbols from Qt, so under `--as-needed` no Qt `DT_NEEDED` appears. The `--no-as-needed` link is what puts the sonames into `DT_NEEDED`, so that `ldd` in the run-time-only container is exercised.
- **Harness failures that were fixed** (they are not outcomes):
  1. `linkdrv` did not compile on Windows: `Tool::env()` returns an iterator, not a slice. So every Windows link in run 48835231445 was exit 127 (no linker driver).
  2. In run 48835231445 the arm64 fresh `ubuntu:22.04` container could not resolve `ports.ubuntu.com` (transient DNS), so its `apt-get` installed nothing. A retry loop was added.

## Verdicts

| spike | ubuntu-24.04 | ubuntu-24.04-arm | macos-15 | windows-2025 |
|---|---|---|---|---|
| K-A | pass | pass | pass | pass |
| K-B (no-feature criteria) | pass | pass | pass | pass |
| K-B-1 (recorded only) | link fails (exit 1) | link fails (exit 1) | link 0 with a warning, runs, exit 0 | link fails (LNK1169) |
| K-C | — | — | — | pass |
| K-D | pass | pass | — | — |
| K-E | — | — | **outcome R** | — |
| K-F (local x86_64 Linux) | pass | | | |

### K-A (object.md section 6; plan 3.2: exit 0, stdout `dtor ok` and `4618`, no GOT, no absolute relocation in code, macOS minos 11.0)

For every runner and every variant (1020 → 1024-byte symbol, 4092 → 4096-byte symbol, × `anon`/`local`):
- emit 0, link 0, run exit 0;
- stdout `dtor ok\n4618\n`;
- the slot was 6 after the run, so `atomic_rmw add` worked: with `has_lse` on macOS, as an LL/SC loop on aarch64 Linux, and on x86_64;
- `got=0`, `abs_in_code=0`, no `.refptr`/`__imp_` symbol.

The 4096-byte symbol passes on all four. A linker refused no argv row: the macOS `-Wl,-stack_size,0x4000000` and the Windows `/STACK:8388608` rows were both accepted. Mach-O symbols carry the single leading `_` (`_eml_app`, `_puts`), so the Mach-O `_` is no mismatch.

Relocations of the `1020-anon` object, per section (`k_a inspect`, raw type):

| runner | code section: kind (raw) × n | data section: kind × n |
|---|---|---|
| ubuntu-24.04 | `.text`: PLT32 (elf 4) × 5, PC32 (elf 2) × 2 | `.data.rel.ro`: R_X86_64_64 (elf 1) × 11 |
| ubuntu-24.04-arm | `.text.subsection`: CALL26 (elf 283) × 5, ADR_PREL_PG_HI21 (elf 275) × 2, ADD_ABS_LO12_NC (elf 277) × 2 | `.data.rel.ro`: ABS64 (elf 257) × 11 |
| macos-15 | `__text`: BRANCH26 (macho 2) × 5, PAGE21 (macho 3) × 2, PAGEOFF12 (macho 4) × 2 | `__const`: UNSIGNED (macho 0) × 11 |
| windows-2025 | `.text`: REL32 (coff 4) × 7 | `.rdata`: ADDR64 (coff 1) × 11 |

ADD_ABS_LO12_NC and PAGEOFF12 are the low halves of `adrp`-relative pairs, not absolute addresses.

Mach-O:
- the object's `LC_BUILD_VERSION` is platform 1 (macOS), minos 11.0, sdk n/a;
- the executable's is minos 11.0, sdk 15.5, ld 1167.5;
- the executable's `LC_MAIN` stacksize is 67108864 (0x4000000).

Windows (`/dump /headers` of the console app): size of stack reserve 0x800000 (8388608), subsystem 3 (Windows CUI).

### K-B (object.md section 6; plan 3.2: no-feature library has 0 `aws_lc`, 0 `rustls`, 0 `Checked`; unreferenced entries absent by address)

The library archives were built with `cargo rustc --locked -p eml_rtlib --profile rtlib [--features tls] -- --print native-static-libs` and read with `llvm-nm -g --defined-only`, after removing one leading `_` on Mach-O.

| runner | base: aws_lc / rustls / Checked / eml_abi_ | base entries (eml_x_ / eml_rt_ / eml_fatal) | tls: aws_lc / rustls / Checked |
|---|---|---|---|
| ubuntu-24.04 | 0 / 0 / 0 / 1 | 340 / 46 / 1 | 3892 / 0 / 0 |
| ubuntu-24.04-arm | 0 / 0 / 0 / 1 | 340 / 46 / 1 | 3872 / 0 / 0 |
| macos-15 | 0 / 0 / 0 / 1 | 340 / 46 / 1 | 3871 / 0 / 0 |
| windows-2025 | 0 / 0 / 0 / 1 | 340 / 46 / 1 | 3796 / 0 / 0 |

`TestDriver` is 0 in every archive by unmangled name. It appears as a mangled name in the executables: 18 on Unix, 77 on Windows. That is expected at ca47ddd5 and is not a criterion.

Executables: every link exits 0 and every executable runs with exit 0. "Entry symbols" counts the defined `eml_x_*`/`eml_rt_*`/`eml_fatal`; "unreferenced addr" counts those at an address no referenced entry has. The "by address" check passes on every row.

| runner | executable | aws_lc | rustls | entry symbols | unreferenced addr |
|---|---|---|---|---|---|
| all four | base-none | 0 | 0 | 0 | 0 |
| all four | base-fatal | 0 | 0 | 1 (`eml_fatal`) | 0 |
| all four | base-tls | 0 | 0 | 6 | 0 |
| ubuntu-24.04 | tls-none / tls-fatal / tls-tls | 16 / 16 / 16 | 5 / 5 / 65 | 0 / 1 / 2 | 0 |
| ubuntu-24.04-arm | tls-none / tls-fatal / tls-tls | 13 / 13 / 13 | 11 / 11 / 72 | 0 / 1 / 2 | 0 |
| macos-15 | tls-none / tls-fatal / tls-tls | 175 / 175 / 176 | 7 / 7 / 66 | 0 / 1 / 2 | 0 |
| windows-2025 (map, publics and statics) | tls-none / tls-fatal / tls-tls | 1600 / 1600 / 1601 | 10 / 10 / 102 | 0 / 1 / 2 | 0 |

- In every base-tls executable, the 6 entry symbols are `eml_fatal` plus `eml_x_TlsErrorMessage`, `eml_x_TlsPullTls`, `eml_x_TlsPushEof`, `eml_x_TlsSendCloseNotify` and `eml_x_TlsTakeLine`. The five `eml_x_Tls*` names share one address, the identical stub bodies merged, as D-S1-4 predicts. Example on macOS: `eml_fatal` 0x100048678, all five 0x100049b40.
- So unreferenced wrappers are dropped on all four targets, and the wrappers are global in every archive: every referencing link resolved.
- `eml_abi_` in executables: 1 on the Unix runners, 0 on Windows, where `/OPT:REF` drops the unreferenced `MARK`. An app's object references it, so this does not matter.
- Sizes of base-fatal: macOS 1,179,968 bytes; Linux 3,614,496 / 3,567,408 bytes.

### K-B-1 (runtime.md section 6; recorded beside D-S2-5, decides nothing)

The executable that references `eml_fatal` (base probe library) was linked with `libsecond.a` / `second.lib` after it. `second()` allocates a `String`.

| runner | linker exit | first duplicate-symbol line | runs? |
|---|---|---|---|
| ubuntu-24.04 | 1 | `.../library/std/src/sys/personality/gcc.rs:337: multiple definition of 'rust_eh_personality'; librt-base.a(eml_rtlib-….rcgu.o):…: first defined here` | — |
| ubuntu-24.04-arm | 1 | the same (`multiple definition of 'rust_eh_personality'`) | — |
| macos-15 | 0 | `ld: warning: duplicate symbol '_rust_eh_personality' in: …/librt-base.a[2](eml_rtlib-….rcgu.o) …/libsecond.a[4](std-….rcgu.o)` (a warning) | yes, exit 0 |
| windows-2025 | 1169 (LNK1169) | `second.lib(std-….rcgu.o) : error LNK2005: rust_eh_personality already defined in rt-base.lib(eml_rtlib-….rcgu.o)` | — |

### K-C (build.md and runtime.md section 6; windows-2025; plan 3.2: exit 0, hybrid imports no `VCRUNTIME140*.dll` and imports the UCRT, `SizeOfStackReserve` 8388608, K-C-1 (a) and (b) exit 7)

- **`find_tool`:** `Some("C:\Program Files\Microsoft Visual Studio\18\Enterprise\VC\Tools\MSVC\14.52.37025\bin\HostX64\x64\link.exe")`, with env keys `LIB`, `PATH`, `INCLUDE`, without a developer prompt. AS3 holds.
- **The skeleton** ran under `shell: bash`: exit 0, 170 s. AS13 holds.
  - It wrote both manifests. The `abi` value came from `grep -a -o 'eml_abi_[0-9a-f]\{16\}' | sort -u` on the archive, exactly one match.
  - `cargo rustc --features ""` was accepted for the `base` row.
  - Manifest `link` lines for both `base` and `tls`, the hybrid build: `kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib synchronization.lib /defaultlib:libcmt /NODEFAULTLIB:libucrt.lib ucrt.lib`.
- **The `native-static-libs` lines:**

  | library | line |
  |---|---|
  | probe `tls`, default CRT | `kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib synchronization.lib /defaultlib:msvcrt` |
  | probe `tls`, `+crt-static` | the same with `/defaultlib:libcmt` |
  | `eml_runtime --features gui-native` staticlib | `kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib synchronization.lib /defaultlib:msvcrt` |

  The gui-native line names no GUI library, consistent with D-S3-15: WinUI is bound at run time and system DLLs are raw-dylib.
- **Links**, all through `find_tool`'s `link.exe` with D-S3-8's Windows argv, plus `/MAP`:

  | executable | link | run | VCRUNTIME140*.dll imports | UCRT (`api-ms-win-crt-*`) DLLs | stack reserve |
  |---|---|---|---|---|---|
  | K-A object + checker, default CRT, console | 0 | 0, `dtor ok`/`4618` | 1 | 6 | 0x800000 |
  | K-A object + checker, default CRT, gui | 0 | 0, `dtor ok`/`4618` | 1 | 6 | 0x800000 |
  | K-A object + checker, `+crt-static` + hybrid lines, console | 0 | 0, `dtor ok`/`4618` | **0** | 6 | 0x800000 |
  | K-A object + checker, `+crt-static` + hybrid lines, gui | 0 | 0, `dtor ok`/`4618` | **0** | 6 | 0x800000 |
  | `ref-fatal.obj` + probe `tls` hybrid (manifest lines) | 0 | 0 | **0** | 9 | 0x800000 |
  | `ref-fatal.obj` + probe `tls` default CRT | 0 | 0 | 1 | 9 | 0x800000 |

  Imports of the hybrid probe executable:
  - `api-ms-win-core-synch-l1-2-0.dll`, `ws2_32.dll`, `kernel32.dll`, `bcryptprimitives.dll`, `ntdll.dll`, `KERNEL32.dll`;
  - `api-ms-win-crt-{math,string,runtime,convert,environment,stdio,heap,utility,locale}-l1-1-0.dll`.

  By address, both probe maps pass for `eml_fatal`, with 0 `Checked`.
- **K-C-1** (the checker's `kc1` mode, in the gui-row executables of both CRTs):
  - (a) `Start-Process -ArgumentList kc1,é日本 -RedirectStandardOutput file -NoNewWindow -Wait -PassThru`: exit 7. The file holds `kc1 stdout line` and `kc1 args: D:\a\eml\eml\work\kc\ka-crt-gui.exe | kc1 | é日本`, with é日本 UTF-8-encoded (`303 251 346 227 245 346 234 254`).
  - (b) `Start-Process -Wait -PassThru` with no redirection: exit 7.
  - Also run through Git's bash with pipes: exit 7.
  - **Start method for P-12:** `Start-Process -FilePath <exe> -Wait -PassThru` and read `.ExitCode`. D-S2-13's "no code" rule stands; `args_os` gives the non-ASCII argument intact.

### K-D (build.md section 6; ubuntu-24.04 and ubuntu-24.04-arm; plan 3.2: every token in D-S3-15's table, link exit 0, `ldd` has no `not found`)

- Docker worked on both runners; AS8 holds.
- Qt versions:
  - `ubuntu:22.04`: `qt6-base-dev` 6.2.4+dfsg-2ubuntu1.1. The Qt shim compiled: `eml_runtime --features gui-native` built with exit 0. AS4 holds.
  - Runner: 6.4.2+dfsg-21.1build5.
- Tokens are identical on both runners, for both Qt versions, for `eml_runtime --features gui-native` and for `eml_rtlib --features gui`: `-lQt6Widgets -lQt6Gui -lQt6Core -lGLX -lOpenGL -lstdc++ -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc`.
  - This equals the nixpkgs 6.12 list in D-S3-15.
  - Every token is in the table: `normalize.py` exits 0 with no `NEW`.
  - Normalized list: `-l:libQt6Widgets.so.6 -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -l:libstdc++.so.6 -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc`; `-lGLX` and `-lOpenGL` are dropped.
- K-B's `main`-only link in the build container, with rustc's raw tokens: exit 0 on both runners.
- In a fresh `ubuntu:22.04` with only `gcc libc6-dev libqt6widgets6`, `cc` via linkdrv, D-S3-8's Linux argv and the normalized list (run 48839412151):

  | link | x86_64 | arm64 |
  |---|---|---|
  | `main` only | exit 0; `ldd` 0 not found; runs 0; NEEDED `libgcc_s.so.1 libm.so.6 libc.so.6 [ld-linux]` | the same |
  | + object referencing `eml_fatal`, `eml_x_GuiCreateRaw` | exit 0; 0 not found; runs 0; the same NEEDED (no Qt symbol is referenced) | the same |
  | the same with `-Wl,--no-as-needed` | exit 0; **0 not found**; runs 0; NEEDED `libQt6Widgets.so.6 libQt6Gui.so.6 libQt6Core.so.6 libstdc++.so.6 libgcc_s.so.1 libm.so.6 libc.so.6 [ld-linux]` | the same |

  `ldd` of the `--no-as-needed` executable resolves all of Qt's own dependencies from the run-time packages, including `libGLX.so.0`, `libOpenGL.so.0` and `libEGL.so.1`. The soname link works without development packages.

### K-E (build.md section 6, D-S3-23; macos-15): outcome **R**

- `eml` was built from ca47ddd5: `cargo build --release --locked -p eml_cli`, 204 s.
- Signatures:

  | copy | signature flags |
  |---|---|
  | plain | `0x20002(adhoc,linker-signed)` |
  | `with` (`nix/eml.entitlements`) | `0x10002(adhoc,runtime)` |
  | `without` | `0x10002(adhoc,runtime)` |
  | `jit` (+ allow-jit) | `0x10002(adhoc,runtime)` |

- Results of `eml run`:

  | copy | hello | libm_sqrt |
  |---|---|---|
  | plain | exit 0 `Hello, world!` | exit 0 `3` |
  | with | exit 0 | exit 0 |
  | **without** | **exit 0** | **exit 0** |
  | jit | exit 0 | exit 0 |

  With the hardened-runtime flag and no entitlements, the JIT and the `link`ed libm still work. An ad-hoc signature does not enforce the hardened runtime here, so D-S3-23 is untested.
- `eml_runtime --features gui-native` staticlib on macOS:
  - `native-static-libs`: `-framework AppKit -framework Foundation -framework CoreFoundation -lobjc -framework Foundation -liconv -lSystem -lc -lm`;
  - 744 unmangled globals: 386 entries + 357 non-entry + `eml_abi_` (see below).
  - Whether a framework is missing (AS6) was not tested by a link. No gui app was linked on macOS, because the spike text does not ask for one.

### K-F (local x86_64 Linux; build.md section 6; pass: the parent is `$out/bin` both ways)

- A throwaway flake at `/home/arakaki/.cache/eml-tmp/kf/`: `eml.packages.x86_64-linux.eml.overrideAttrs` of `git+file:///home/arakaki/Projects/eml?rev=ca47ddd5`.
- It builds `cargo build --release --locked -p eml_cli --features gui-native --target-dir target/a` and `cargo rustc --release --locked -p eml_runtime --crate-type staticlib --target-dir target/b` in the sandbox, and installs `bin/eml`, `bin/probe` and `lib/eml/runtime/x/libeml_runtime.a`.
- wrapQtAppsHook wrapped `probe` (`.probe-wrapped`) and `eml`.
- Install check:
  - `KF direct=/nix/store/ik5i3j7n…-eml-kf-0.0.0/bin`;
  - through a symlink in `$TMPDIR`: `KF symlink=/nix/store/ik5i3j7n…-eml-kf-0.0.0/bin`.
- Result: pass. Wall time 77 s; the cargo builds took 58.6 s and 11.6 s. The log and sources are in `spike-records/kf-local/`. AS11 holds.

## Raw lists

### `native-static-libs` lines (D-S3-15 `link` lines; AS6)

| library | ubuntu-24.04 / -arm | macos-15 | windows-2025 |
|---|---|---|---|
| probe `base` | `-lgcc_s -lutil -lrt -lpthread -lm -ldl -lc` | `-liconv -lSystem -lc -lm` | `kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib synchronization.lib /defaultlib:msvcrt` (`+crt-static`: `/defaultlib:libcmt`) |
| probe `tls` | the same as base | `-framework Security -framework CoreFoundation -liconv -lSystem -lc -lm` | the same as base |
| `eml_runtime` gui-native | `-lQt6Widgets -lQt6Gui -lQt6Core -lGLX -lOpenGL -lstdc++ -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc` (Qt 6.2.4 and 6.4.2) | `-framework AppKit -framework Foundation -framework CoreFoundation -lobjc -framework Foundation -liconv -lSystem -lc -lm` | the same as base (no GUI library) |
| checker / `second` (plain std staticlib) | as base | `-lSystem -lc -lm` | as base |

### Unmangled defined globals per variant and format (for L-1)

Names exclude `_ZN`/`_R`/`?`-mangled ones, with one Mach-O `_` removed. Every archive defines exactly the 340 `eml_x_*`, 46 `eml_rt_*` and `eml_fatal` entry names, `eml_abi_0123456789abcdef` and `main`; the `eml_runtime` staticlib has no `main`. Beyond those, it has these classes:

| archive (format) | non-entry unmangled globals | classes |
|---|---|---|
| base, ELF x86_64 | 281 | compiler-builtins `__*` 186; LLVM-made `anon.<hash>.<n>.llvm.<n>` ~89; **libm names without prefix**: `cbrt cbrtf ceil ceilf ceilf128 ceilf16 copysign* fabs* fdim* floor* fma* fmax* fmaximum* fmin* fminimum* fmod* rint* round* roundeven* sqrt sqrtf sqrtf128 sqrtf16 trunc*`; `rust_eh_personality`, `DW.ref.rust_eh_personality` |
| tls, ELF x86_64 | 4193 | the base classes + `aws_lc_0_47_0_*` 3892 + `mldsa_*` (19 names, e.g. `mldsa_ntt`, `mldsa_pointwise_x86`), `sha3_keccak4_f1600` |
| base, ELF aarch64 | 384 | `__*` 293 (incl. `__aarch64_cas*`/`__aarch64_ldadd*` outline atomics); `anon.*.llvm.*`; the same libm names; `rust_eh_personality`, `DW.ref.rust_eh_personality` |
| tls, ELF aarch64 | 4276 | + `aws_lc_0_47_0_*` 3872, `aes_xts_*`, `mldsa_*` |
| base, Mach-O | 346 | `__*` 191 (`__aarch64_cpu_features`, `__aarch64_have_lse_atomics`, builtins); `_aarch64_cas*`/`_aarch64_*` 100 (that is `__aarch64_*` after the one stripped `_`); `atomic_flag_*`, `atomic_signal_fence`, `atomic_thread_fence`; f16/f128 libm names and `fmaximum*`/`fminimum*`/`roundeven*` (not `sqrt`/`floor`/`fma`); `rust_eh_personality` |
| tls, Mach-O | 4237 | + `aws_lc_0_47_0_*` 3871, `aes_xts_decrypt`, `aes_xts_encrypt`, `mldsa_*` (arm forms), `sha3_keccak_f1600_alt2` |
| gui-native `eml_runtime`, Mach-O | 357 | base's classes + `__CLASS_eml_gui::appkit::{AppDelegate,FlippedView,Target,WindowWatcher}0.1.0`, `__DROP_FLAG_OFFSET_…`, `__IVAR_OFFSET_…`-style objc2 class statics |
| base, COFF (default and `+crt-static` identical) | 3199 | raw-dylib import members: identifiers such as `AcceptEx`, `AccessCheck…` 1249, `__imp_*` 1201, `__IMPORT_DESCRIPTOR_<dll>`, `<dll>_NULL_THUNK_DATA`; `.weak.__*.default` 203; builtins `__*`; `rust_eh_personality` |
| tls, COFF | 8029 | + `aws_lc_0_47_0_*` 3794, more import members, `_vfprintf_l`, `_vsscanf_l` |
| gui-native `eml_runtime`, COFF | 3254 | base's classes + WinRT import members (`api-ms-win-core-winrt-error-l1-1-0`, …) |

Not taken: the Linux `gui`/`tls+gui` archive's globals. The K-D containers did not run `llvm-nm`, and the archives were not uploaded.

Full lists:
- `kb-<os>/lib-{base,tls}-globals.txt`;
- `kc-windows-2025/{lib-{base,tls}-crt-static,gui-native}-globals.txt` (run 2);
- `ke-macos-15/gui-native-globals.txt`;
- a class summary in `spike-records/globals-grouped-run1.txt`.

### Imports

See K-C above. The full `/dump /imports` files are `kc-windows-2025/imports-*.txt` (run 2).

### Map name and address columns

The `/MAP` "Publics by Value" name and Rva+Base columns of every Windows executable were parsed by `syms.py map`:
- per-executable results: `kb-windows-2025/syms-kb-*.txt` and `kc-windows-2025/syms-probe-tls-*.txt` (run 2);
- the raw maps: `*.map` beside them.

The entry rows are the K-B table above. Example, base-tls: `eml_fatal` 14006f700; `eml_x_Tls{ErrorMessage,PullTls,PushEof,SendCloseNotify,TakeLine}` all at 140070d90.

## Cold build times

Every target directory was empty. The registry was empty in run 48835231445 and cached in the reruns. Seconds:

| build | ubuntu-24.04 | ubuntu-24.04-arm | macos-15 | windows-2025 |
|---|---|---|---|---|
| `eml_rtlib` base, `--profile rtlib` (fat LTO), whole dependency tree | 33 | 33 | 37 | 59 (run 1) / 50 (run 2) |
| `eml_rtlib` tls, `--profile rtlib`, after base | 55 | 54 | 45 | 115 / 88 |
| `eml_rtlib` base+tls hybrid via the skeleton | — | — | — | 160 / 170 |
| `eml_rtlib` tls, default CRT, after the skeleton | — | — | — | 113 / 126 |
| `eml_runtime` gui-native staticlib, `rtlib` | 41 / 30 (Qt 6.2.4 container) | 36 / 23 (container) | 53 | 63 / 66 |
| `eml_rtlib` gui, `rtlib`, after the line above (container) | 22 / 17 | 19 / 12 | — | — |
| `eml_runtime` gui-native, dev profile (runner Qt 6.4.2) | 37 / 34 | 27 / 17 | — | — |
| K-A generator (cranelift, release) | 73 | 69 | 112 | 253 / 223 |
| `eml` release (ca47ddd5, ke) | — | — | 204 | — |
| K-F sandbox `eml` release + runtime staticlib (local) | 58.6 + 11.6 | | | |

## Plan 3.3 rows applied

| row | applies? | stop? |
|---|---|---|
| K-A all criteria pass on all four | **yes**: D-S1-18 as written | no |
| K-A fails on one target / everywhere / data relocations wrong | no | — |
| K-A anonymous data fails while `Local` works | no (both pass everywhere) | — |
| K-A GOT relocation or absolute relocation in code | no | — |
| K-A `atomic_rmw add` fails or traps | no | — |
| K-A macOS minos ≠ 11.0 | no (11.0) | — |
| K-A a linker refuses an argv row | no | — |
| K-A 4096 fails / 1024 fails | no | — |
| K-A Mach-O `_` mismatch | no | — |
| K-A aarch64 veneer probe (optional) | not run | — |
| K-B no-feature library has `aws_lc`, `rustls` or `Checked` | no | — |
| K-B unreferenced wrappers dropped on T | **yes, T = all four**: "entries by address" runs on all four (NA-27) | no |
| K-B wrappers global but not dropped / not global | no | — |
| K-B-1 any outcome | **yes**: recorded beside D-S2-5's sentence (NA-14) | no |
| K-B, K-C, K-E symbol lists | **yes**: L-1's Mach-O/COFF patterns (NA-25) | no |
| K-C CRT hybrid passes | **yes**: A8, `.cargo/rtlib.toml` and two manifest lines (NA-22, NA-23) | no |
| K-C hybrid fails | no | — |
| K-C `SizeOfStackReserve` ≠ 8388608 | no | — |
| K-C `find_tool` finds no `link.exe` | no | — |
| K-C-1 (a) passes and (b) fails / (a) fails | no (both exit 7) | — |
| K-C the bash skeleton fails | no | — |
| K-D all tokens are in the table | **yes**: D-S3-15 as written | no |
| K-D 6.2.4 and 6.4.2 differ / new token | no | — |
| K-D soname link fails or `ldd` not found | no | — |
| K-D Qt 6.2.4 does not compile the shim | no | — |
| K-D docker unavailable | no | — |
| K-E outcome P / Q | no | — |
| K-E outcome R (passes without entitlements) | **yes**: recorded as untested (NA-31, NA-33) | no |
| K-E or K-C `native-static-libs` misses a framework or library (AS6) | not shown: no gui app was linked on macOS or Windows, so nothing can be named missing | — |
| K-F fails | no | — |

## Applies

- K-A all pass on four → D-S1-18 as written. Not a stop row.
- K-B unreferenced wrappers dropped, on all four targets → "entries by address" runs on all four (NA-27). Not a stop row.
- K-B-1 recorded → beside D-S2-5 in native.md (NA-14). Not a stop row.
- K-B/K-C/K-E symbol lists → L-1's Mach-O/COFF patterns (NA-25). Not a stop row.
- K-C CRT hybrid passes → A8: `.cargo/rtlib.toml` and the two manifest lines (NA-22, NA-23). Not a stop row.
- K-D all tokens in the table → D-S3-15 as written. Not a stop row.
- K-E outcome R → recorded as untested (NA-31, NA-33). Not a stop row.
- K-F pass → no row applies.

No **yes** (stop) row applies.

Outcomes the table does not list. None changes a decision, but the orchestrator should look at them:
1. On ELF, the runtime archives define **unprefixed libm names as globals**: `sqrt`, `floor`, `fma`, `fmod` and others from compiler-builtins. On Mach-O they define only the f16/f128/`fmaximum`/`fminimum`/`roundeven` forms.
   - D-S3-10's promise (1) names `aws_lc_0_*`, "compiler-builtins `__*`" and the Objective-C class symbols. A user `extern "C" sqrt` with `link "libm.so.6"` in a built Linux app binds to the archive's `sqrt`, because the archive comes before the user's libraries.
   - The wording of D-S3-10 (1) and L-1's list should include these names. ELF also has `anon.*.llvm.*` and `mldsa_*`/`sha3_*`/`aes_xts_*` globals.
   - This is an L-1 list and wording matter under the "symbol lists" row. It is not a stop.
2. The K-D gui probe reaches no Qt symbol. So the as-needed link proves only that the `-l:` sonames resolve; the `--no-as-needed` link proves the run-time packages satisfy `ldd`. A real gui app's Qt references were not exercised. They come with NA-31's `gui-link-check.sh`.
3. K-B-1 differs by platform: GNU ld and link.exe refuse the link, while ld64 warns and links.
