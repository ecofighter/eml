# S1: the object/runtime contract and the code generator's crates

Tags: [V] verified (how), [I] inferred. Paths are relative to the repository root. "registry" = ~/.cargo/registry/src/*/ ; "exp-d" = the sources of cranelift-object 0.138.1 and object 0.40.0 as published on crates.io. "K-local" = the experiment of section 9 run during planning on x86_64 Linux (sources: `spike/k-a`, `spike/k-b` in this directory).

Appendix of docs/plans/2026-12-11-native-process.md and docs/plans/2026-12-11-native-aot.md. Base: main @ ca47ddd5. The three design files of this directory name each other by their design ids: S1 = `object.md`, S2 = `runtime.md`, S3 = `build.md`; "S1's U4", "S2's U8", "S3-U6" are the design units, which the plans map to their units NP-n (native-process: S2's U1-U6 and S3-U1) and NA-n (native-aot: the rest) (the plans' order and unit boundaries win over the unit lists here). User rulings R1-R5 and the spike outcomes are recorded in the plans. Experiments cited as run "in scratch" were run during planning on x86_64 Linux outside the repository; their sources, where needed again, are under `spike/` in this directory.

## 1. Conclusion

### Symbols

**D-S1-1 Names and symbols are two notations; `names::symbol` is the only map.**
The *name* of everything the module defines stays what `lower/names.rs` builds today (`f:<LIR name>`, `c<k>:<LIR name>`, `eml$raise`, `eml$apply$<n>`, `eml$pap$<r>`, `eml$thunk$<p>$<r>`, `eml$thunk$job`, `v:`, `a:mut`, `s:`, `i:`, `x:`, `e:`, `m:`, `w:`, `k:`, `c:`), plus the new `d:<C symbol>` (D-S1-10) and `eml$bridge$..` (D-S1-11). Names are what CLIF text, `Symbol.name`, origin tables and profile files carry.
Only functions have symbols. Module data has none in either host: every data object except the AOT root is declared with `declare_anonymous_data`, and the lowering's state maps its name to its `DataId` (same name, same object, as `declare_data` by name gave before). Reason: `s:` names are whole string literals, and as `Local` symbols their escapes would go into every unstripped app's symbol table and into the hashed form for nothing, since no linker binds a `Local` name. `NativeMachine::data_symbols` keeps listing names, from the state. If K-A shows a format on which anonymous data fails, data falls back to `Local` symbols `names::symbol(name)` with no other change.
The *symbol* handed to `Module::declare_function`:

```
enc(b)       = b                                        if b is in [A-Za-z0-9_.]
             = "$" ++ two lowercase hex digits of b     otherwise
plain(name)  = "eml$" ++ concat(enc(b) for each byte b of the UTF-8 name)
symbol(name) = plain(name)                               if plain(name).len() <= 1024
             = "eml$$$" ++ hex32(fnv1a128(name bytes)) ++ "$" ++ cut(plain(name)[4..], 200)   otherwise   (AM-3)
```

`cut(s, 200)` is the longest prefix of at most 200 bytes that does not split a `$xx` escape. FNV-1a-128: offset basis `0x6c62272e07bb014262b821756295c58d`, prime `0x0000000001000000000000000000013b`. The two forms cannot collide (after `eml$` a plain symbol never continues with `$$`).
- `names::name(symbol) -> Option<String>` inverts the plain form (refuses a missing `eml$`, a non-hex or uppercase escape, an escaped byte of the plain set, non-UTF-8, and the hashed form).
- Injectivity: plain is one-to-one by construction. For the hashed form `State` (D-S1-15) keeps `symbol -> name`; declaring a second name with the same symbol is `Failure::SymbolClash { symbol, first, second }`, checked at the `declare_function` call in every build. A clash is a failed load or build, never a wrong binding.
- Example: `f:map@[Int, String]` -> `eml$f$3amap$40$5bInt$2c$20String$5d`. Both hosts use the same symbols. Every `declare_function` of a module-defined function goes through `names::symbol`; nothing else builds a symbol string.

**D-S1-2 Imports are not mangled.** They are exactly: runtime entries (`Entry.symbol`: `eml_x_*`, `eml_rt_*` except `eml_rt_audit_*` in AOT, `eml_fatal`), the ABI mark `eml_abi_<id>` (D-S1-13), user C symbols as written (D-S1-10), and Cranelift libcall names. Module-defined symbols start with `eml$`, runtime symbols with `eml_`; a user C symbol may start with neither, and `program` refuses a `Trusted` whose C symbol does (D-S1-10), so the three sets are disjoint for every program a host lowers, not only for programs that came from source.

**D-S1-3 Linkage per family** (set in the lowering, same in both hosts):

| family | linkage |
|---|---|
| LIR functions `f:` | `Hidden` (the roadmap's "public symbol": a link-level name, never exported from the image) |
| closure entries `c<k>:`, helpers `eml$raise`, `eml$apply$`, `eml$pap$`, `eml$thunk$`, `eml$bridge$` | `Local` |
| data `v: a: s: i: x: e: m: w: c:` (slots: writable, zero-init, 8-aligned), `k:` (read-only bytes), `d:` (read-only, one relocated pointer); image tables and blobs (D-S1-7) | anonymous (`declare_anonymous_data`); no symbol |
| the root | chosen by the host: JIT anonymous; AOT `eml_app`, `Hidden`, read-only |
| entries, `eml_abi_<id>`, C symbols | `Import` |

No `Export` or `Preemptible` anywhere: an app exports nothing. Linkage is not part of what this stage fixes for reuse (D-S1-20).

### Runtime entries

**D-S1-4 The 17 tables chained by `eml_runtime::entries::<M>()` export the `Fast` instance of every row whose class is not `Audit`.** The table header of those 17 tables gets the marker `export` (`pub export const NAME = "prefix";`); test tables (`eml_t_*`, `SAMPLE`) are not marked. For each row of a marked table `entries!` additionally expands

```rust
#[doc(hidden)] #[macro_export]
macro_rules! __export {
    (Audit $prefix:literal $name:ident ($($p:ident : $t:tt),*) ($($r:tt)?)) => {};
    ($class:ident $prefix:literal $name:ident ($($p:ident : $t:tt),*) ($($r:tt)?)) => {
        const _: () = {
            #[unsafe(export_name = concat!($prefix, stringify!($name)))]
            unsafe extern "C" fn fast(ctx: *mut $crate::__rt::Ctx<$crate::__rt::Fast> $(, $p: $crate::__ty!($t))*)
                $(-> $crate::__ty!($r))? { unsafe { $name::<$crate::__rt::Fast>(ctx $(, $p)*) } }
        };
    };
}
```

called as `$crate::__export! { $class $prefix $name ($($p: $t),*) ($($r)?) }` [V: K-local, this text compiles against the 17 tables; the LTO'd staticlib defines 340 `eml_x_*`, 46 `eml_rt_*` and `eml_fatal` as global functions, 0 `eml_rt_audit_*`, 0 symbols containing `Checked`]. The symbol string is the `concat!` the `Entry.symbol` row uses, so the row is the single source of the generic function, the table row and the exported name. No `#[used]`. `eml_enter` is not exported (only Rust calls it). `eml_run_pending` gets no symbol (S2 A-S2-3).
What a test may assert about entry symbols (the owner's rule; every pattern is applied after removing the one leading `_` that Mach-O adds to each symbol [I, K-A confirms]):
- In a library archive, by name: the set of defined `eml_x_*`, `eml_rt_*`, `eml_fatal` names equals the non-audit rows of `entries::<Fast>()`; exactly one `eml_abi_<16 hex>`.
- In an object, by name: the undefined set (U9's `symbols` test).
- In a linked app, by name: presence only (an entry the object references is defined), and absence of names that are never entry symbols: `eml_rt_audit_`, `Checked`, `aws_lc`, `rustls`, the toolkit's names.
- In a linked app, absence of an entry is assertable only by address: every defined `eml_x_*`/`eml_rt_*` symbol has the address of an entry the object references. A name pattern such as `eml_x_Tls` or `eml_x_Gui` must not be used for absence: LLVM merges identical bodies into aliases (5 `eml_x_Tls*` names at one address [V: K-local]), and the stub bodies of a `base` library's Tls and Gui rows are identical to each other and may be merged with an entry a program references. "No TLS or toolkit code in a `base` app" is checked by `aws_lc`/`rustls`/toolkit names, and holds by construction (four variants).

**D-S1-5 An AOT app is fast mode only.** `eml_aot` always lowers with `checked: false`; the lowering then emits no `eml_rt_audit_*` call and leaves `Image.entries` empty [V: audit calls only under `imports.checked`, lower/audit.rs]. `eml build` has no checked flag. Consequence to record in docs/implementation/status.md: a fault that only the `Linked` path produces has no checked reproduction; the checked run of the same program under `eml run --debug-heap` is the tool.

**D-S1-6 The JIT keeps the table.** `entry_address::<M>` stays as is. It additionally answers the name `eml_abi_<id>` with `&abi::MARK`. This arm lands in U4, the unit that creates `MARK`, with a unit test of the lookup; its first use is U6, when `image::emit` first writes the `App.abi` relocation in the JIT host.

### The image

**D-S1-7 The root and every table are static data with relocations, emitted by the lowering through `Module` in both hosts.** `eml_native::image::emit` (new) writes what `jit.rs` `Tables::new`/`slot` build today as `DataDescription`s: pointers become `write_function_addr` / `write_data_addr`, tables and the name/text blob are anonymous read-only data, slots stay zero-init objects found by name in the state. `program` (D-S1-15) returns the root as an undeclared `DataDescription`; the host declares and defines it (JIT: anonymous; AOT: `eml_app`). The JIT host deletes `Tables`, `Parts`, `Slot` and reads `&App` from `get_finalized_data(root)`. There is no start-up routine in the object and no second producer.
The root thunks move with it: `program` defines the thunks of the load's `main`, `root_result`, `start`, `resume`, `resume_io`, `job` and writes their `DoorRow`s; `NativeMachine::prepare` stops defining them and reads the doors of the load. `entry_of` / `call` (a door for an arbitrary function by name) keep defining thunks on demand in the JIT host.

**D-S1-8 `eml_runtime::image` (every field static-data-expressible):**

```rust
#[repr(C)] pub struct App   { pub abi: *const u8, pub image: Image, pub doors: Doors }   // the root; `unsafe impl Sync`
#[repr(C)] pub struct Doors { pub main: DoorRow, pub root_result: DoorRow, pub start: DoorRow, pub resume: DoorRow,
                              pub resume_io: DoorRow, pub job: DoorRow, pub result_rc: u32, pub argv: u32 }
#[repr(C)] pub struct DoorRow { pub thunk: Option<Thunk>, pub code: *const u8, pub params: u32 }   // thunk None = absent
impl Doors { pub fn entrances(&self, argv: *mut u64, shown: Option<usize>) -> Entrances }           // safe; `main` absent is a panic
```

- `impl DoorRow { pub const ABSENT: DoorRow }` (`thunk: None`, null `code`, 0 `params`).
- `App.abi` is a relocation to the import `eml_abi_<id>`. `Doors.argv` is the number of words the root term's `argv` needs (what `prepare` returns as `slots` today, never 0). `Entrances` and `Door` stay as they are; `Doors::entrances` is their only constructor outside tests.
- Who builds what before U6: in U3 the JIT host fills a `Doors` from the thunks it defines today and calls `Doors::entrances`, and builds `CRow`s of the new form; it constructs no `App`, so no interim value of `abi` exists. `App` is defined in U3 as a type only (used by runtime.md U7's hand-built test); its first producer is `image::emit` in U6.
- `Image` itself gains no field. `CRow` becomes `#[repr(C)] { name: Str, params: Slice<u8>, ret: u8, call: CCall, dtor: Option<Dtor> }`; `params`/`ret` are class codes (`Int, Float, UnboxedArray, MutUnboxedArray, Text, Handle, NoArg` / `Void, Int, Float, Handle`), all `rows/blocking.rs` and `c.rs` read today [V: they read `name`, `params`, `ret` only]. `eml_cabi::CCall` gets `#[repr(C)]`.
- `Image.c` holds the rows of the `blocking` C functions whose `c:` slot this image defines; `DATUM_C`'s `bits` is the index into this image's `c`; `fill_data` writes `&image.c[bits]`. No address in `bits`.
- `FnRow`, `SiteRow`, `DatumRow`, `MaskRow`, `PapRow`, `CodeRow`, `Str`, `Slice` keep their layout.

What S2's start reads, exactly: `unsafe extern "C" { static eml_app: eml_runtime::image::App; }`; `Loads::one(&eml_app.image)`; `eml_app.doors.entrances(argv.as_mut_ptr(), None)` with `argv = vec![0u64; eml_app.doors.argv as usize]`; and it returns the internal error `the app does not match its runtime` unless `std::ptr::eq(eml_app.abi, &eml_runtime::abi::MARK)` (a free second check; the link-time check is the authority). Nothing else of the object is read by name.
A test can build an `App` by hand with these types alone (the mismatch test of runtime.md U7): every field of `App`, `Image`, `Doors`, `DoorRow` is `pub`; an empty image is `Image { functions: Slice::new(&[]), files: Slice::new(&[]), data: Slice::new(&[]), paps: Slice::new(&[]), entries: Slice::new(&[]), c: Slice::new(&[]), panic_effect: NO_EFFECT, io_effect: NO_EFFECT }` [V: `Slice::new` and the `pub` fields exist today, image.rs:52-58, 206-220]; doors are six `DoorRow::ABSENT`, `result_rc: 0`, `argv: 1`; `abi` is any pointer other than `&abi::MARK`. `run_app` returns before it reads the doors, so the absent `main` is never entered. Such a literal is allowed in `eml_runtime`'s tests only (G-S1-3). S2's U7 therefore needs U3 and U4 of this design, not U6.

**D-S1-9 Constants: start-up `freeze`, not static objects.** Load-time values stay slots that `fill_data` fills once before the first entry from `DatumRow`s. `k:` bytes stay read-only module data. Origin tables are not in the object (`origins: false`); `FnRow.sites`/`files` are.

### C functions

**D-S1-10 Generated code imports the C symbol itself.** `Import::C(f)` declares `f.symbol`; `names::c_function`/`c_dtor` and the names `eml_c$`/`eml_cd$` are deleted. A C symbol is declared in the module once (lowering-side map symbol -> `FuncId`); each call site imports it into its function with that declaration's `c_signature`:

```rust
let signature = func.import_signature(sig);
let name = func.declare_imported_user_function(UserExternalName { namespace: 0, index: id.as_u32() });
func.import_function(ExtFuncData { name: ExternalName::user(name), signature, colocated, patchable: false })
```

This is the body of `Module::declare_func_in_func` with another `SigRef` [V: registry cranelift-module-0.138.1 module.rs:921-935; K-local: one symbol called with two signatures links and runs].
- **A dtor's address is data.** For each handle type with a dtor the lowering defines the data object named `d:<dtor symbol>`: anonymous like all data, read-only, 8 bytes, one `write_function_addr` to the imported dtor. Handle creation loads it (`symbol_value` + `load`). Generated code never applies `func_addr` or `symbol_value` to an import, in either host. `Import::Dtor` is deleted.
- **The C symbol rule is one function, enforced in two layers.** `eml_extern::c_symbol(text: &str) -> Result<(), CSymbolError>`: `Malformed` for an empty string, a byte outside `[A-Za-z0-9_$.]`, or a leading digit; `Reserved` for exactly `main`, or a prefix `eml_`, `eml$`, `rust_eh_`, `__rust_`. It applies to a function's `symbol` and a handle type's `drop` name.
  - `eml_hir` (the user's error): a new diagnostic code, the next free one in the stage's `codes` module, at the string: ``the C name `{s}` is reserved for the eml runtime`` / `` `{s}` is not a C symbol name``; the name is then treated as not written, as the empty name is today (lower/mod.rs:385).
  - `eml_native::program` (holds for every `Trusted`, also one built through the lib API): before anything is declared, every `CFunction.symbol` and `CHandleType.dtor` is checked; `Failure::CSymbol { symbol, error }`. The JIT host maps it to `LoadError::CSymbol(symbol)`, an internal error (`a C symbol is reserved or malformed`); `eml_aot` to `BuildError::Shape`.
  - Why the whole `eml_` prefix and not the library's list: one rule the user can remember, and a new entry family, sampler symbol or shim name of the runtime needs no edit and no new collision. Its cost is a rename of the repository's own C test symbols (`eml_fixture_*`, `eml_test_c_pin*`, `eml_test_dtor`, `eml_no_such_symbol`), listed under "Test changes by kind". The character rule makes run and build mean the same: `dlsym` and a linker disagree about `foo@VER` and about a NUL byte.
  - Stated limits, written into declarations.md 「`extern "C"`」 and build.md (the declarer's promise, not detected): (1) the runtime library also defines unmangled names outside the reserved set (`aws_lc_0_*` in `tls` variants, the Qt shim and AppKit classes in `gui` variants, compiler-builtins `__*`); a declared C symbol with such a name binds to the library's definition in a built app and to the user's library under `eml run`. (2) A linked shared library that exports a libc name the runtime imports interposes on the runtime in a built app, not under `eml run`.
- C symbols are one flat namespace per program (amendment A1): `eml_clink::Linker` resolves every symbol against the union of the program's `link` items in order of first appearance (the order S3's `library_args` uses), then the process scope.
- The object carries no library information. The link line's library arguments are build.md's `library_args` (D-S3-10), over the one ordering function `eml_clink::library_order` that `Linker` also uses.

**D-S1-11 Bridges are generated code of the program's module.** `eml_native::bridge::define<M: Module>(module, &CSignature) -> Built<FuncId>` (safe) defines `eml$bridge$<params>$<ret>` (letters `w` I32, `i` I64, `f` F64, `v` void), `Local`, once per distinct `CSignature` among the `blocking` functions whose rows the image emits; `CRow.call = { bridge: reloc to it, callee: reloc to the C symbol }`. Both hosts. `eml_clink::Bridges`, its JIT module, `RETIRED`, and `Linked`'s bridge pointers go away; `Linked` carries callee and dtor addresses only. `c_signature` moves with the bridge into `eml_native` (amendment A2).

### ABI identity

**D-S1-12 `eml_runtime::abi`** (new module; `eml_runtime` already depends on `eml_extern`, `eml_cabi` and `eml_heap` [V: crates/eml_runtime/Cargo.toml], all in the runtime closure, so no edge is added):
- `pub fn text() -> String`, lines in this fixed order:
  1. `eml <CARGO_PKG_VERSION>` (the workspace version) and `eml abi revision <REVISION>` (`const REVISION: u32`, hand-bumped, starts at 1)
  2. `heap <name>=<value>` for every `eml_heap` item `eml_native/src/mem.rs` imports, and `slot_byte_offset(data_first(n))` sampled at n = 0, 1, 255, 256
  3. `ctx <name>=<value>` for `CTX_YIELD_TARGET`, `CTX_YIELD_ABORT`, `CTX_FAULT`, `CTX_STOP`, `CTX_STACK_LIMIT`, `CTX_JMP`
  4. `layout <Type>.<field>=<offset>` and `layout <Type>=<size>` for every `#[repr(C)]` type of `image.rs` (including `App`, `Doors`, `DoorRow`), for `eml_cabi::CCall`, and for any other type `eml_native/src/image.rs` names in `offset_of!` or `size_of`; `size_of::<MaskItem>()`; and `const <NAME>=<value>` for every `SCREAMING_CASE` item that any file under `crates/eml_native/src` imports from `eml_runtime::image` or `eml_runtime::enter` (today `DATUM_*`, `ENTRY_AT`, `CAUSE_*`, `RAISE_*`, `FATAL_*`, `NO_FILE`, `NO_EFFECT`, `CODE_OF_TAG`, the C class codes)
  5. `entry <symbol> <params as i/f> <result i/f/-> <class name>` for `entries::<Fast>()`, sorted by symbol
  6. The extern word ABI, one line per row of the `eml_extern` tables in table order, each written from an exhaustive destructuring pattern of the row type (a new field is a compile error in `abi.rs`), values in `{:?}` form:
     - `extern fn <name> params=.. ret=.. param_marks=.. ret_mark=.. purity=.. faults=.. writes=.. borrowed=.. with_args=.. held=..` for each `Extern::ALL` row (`FunctionRow`);
     - `extern type <name> linearity=.. params=.. kind_follows_params=.. repr=.. address=..` (every field of `Address`, rows by name) for each `ExternType::ALL` row (`TypeRow`, `Address`);
     - `extern effect <name> multiplicity=..` for each `ExternEffect::ALL` row;
     - `extern entry <name> params=.. ret=..` for each `RuntimeEntry::ALL`.
- With 6 the text covers the four components the roadmap names: object layout (2), `Ctx` offsets (3), entry symbols (5), the extern word ABI (6). A change of who releases a word (`borrowed`, `held`), of a Repr or of a mark changes the ID.
- The selection is mechanical: the test `abi::the_text_names_every_shared_item` (in `crates/eml_native/tests`, a source scan) collects (a) the identifiers `eml_native/src/mem.rs` imports from `eml_heap`, (b) the `SCREAMING_CASE` identifiers `eml_native/src/**` imports from `eml_runtime::{image, enter}`, (c) every type name `eml_native/src/image.rs` passes to `offset_of!` or `size_of`, and fails for one that has no line in `text()` (for (c): no `layout <Type>=` line). The extern tables need no scan: `text()` iterates `ALL`.
- `abi_id!()` expands to a 16-hex-digit literal; `pub const ID: &str = abi_id!();`. It must equal FNV-1a-64 (offset `0xcbf29ce484222325`, prime `0x100000001b3`) of `text()`; the unit test `abi::tests::the_id_is_the_hash_of_the_text` fails with the value to paste otherwise.
- Where that test must run. Not a `const` assertion: `text()` formats about a thousand lines, and `entries::<M>()` is not a `const fn`, so a const evaluator would be a second implementation of the text. Instead the test runs in every configuration `eml_runtime` is built in: the ordinary suite (dev profile, default features); the profiling build (the command of CLAUDE.md, which includes `-p eml_runtime`); and, in CI job `aot` on each of the four runners, from the unit that adds `[profile.rtlib]` (runtime.md U8), the library's own configurations:
  - `cargo test -p eml_runtime --profile rtlib abi::`
  - `cargo test -p eml_runtime --profile rtlib --features tls abi::`
  - `cargo test -p eml_runtime --profile rtlib --features gui-native abi::`
  - `cargo test -p eml_runtime --profile rtlib --features tls,gui-native abi::`
- `#[unsafe(export_name = concat!("eml_abi_", abi_id!()))] pub static MARK: u8 = 0;`

**D-S1-13 The check is an undefined symbol, and it proves one thing.** `App.abi` relocates to the import `eml_abi_<eml_runtime::abi::ID>` of the `eml_runtime` compiled into the compiler; the library defines `eml_abi_<its ID>`. What it proves: *the compiler's `eml_runtime` and the library's `eml_runtime` have the same `text()`*. The lowering's side needs no second identifier: `eml_native` is compiled in the same cargo build as the compiler's `eml_runtime`, so the only pair built apart is the two copies of `eml_runtime`. What it does not prove, to be said in the spec section: what cannot be dumped, namely the thunk signatures, the `tail` convention, the flags of `abi::isa`, and a change of what an entry's body does that leaves its extern row and its `entry` line unchanged (all covered by `REVISION`, G-S1-9); and that the library's code is as new as the compiler's (build.md H4). Entry names are checked one by one by the same mechanism (each called entry is an undefined symbol).
The target row (D-S1-18) is not in the text: a library for another target cannot link, and a library built for a higher CPU baseline than the object is not an ABI mismatch (the app then needs the higher of the two).

### Crates

**D-S1-14 Three crates.**

| crate | contents | depends on | `unsafe` |
|---|---|---|---|
| `eml_native` (the code generator; keeps the name) | `lower/`, `abi.rs` (minus `jit_builder`), `thunk.rs`, `mem.rs`, `origins.rs`, new `image.rs`, `bridge.rs`, `state.rs` | eml_lir, eml_extern, eml_cabi, eml_heap (only `mem.rs`), eml_runtime (entry table, `image`, `abi`, `Kind`), cranelift-codegen/-frontend/-module | `#![forbid(unsafe_code)]` |
| `eml_jit` (new; JIT host) | `jit.rs`, `session.rs` (`NativeMachine`, `NativeSession`, `execute`, `execute_with`, `Loaded`, `LoadError`, `Symbol`, `SUPPORTED`) | eml_native, eml_runtime, eml_lir, eml_cabi, eml_extern, cranelift-jit, cranelift-native, cranelift-module, cranelift-codegen | as today |
| `eml_aot` (new; AOT host) | `lib.rs` (`object`), `target.rs` | eml_native, eml_lir, cranelift-object, cranelift-module, cranelift-codegen; dev: object | `#![forbid(unsafe_code)]` |

`eml_clink`: `Linker`, `candidates`, `LinkError`; depends on eml_cabi, eml_extern, libloading; no Cranelift (under A2). `nix/crate-graph.sh` edges: `eml_jit: eml_cabi eml_extern eml_lir eml_native eml_runtime`, `eml_aot: eml_lir eml_native`, `eml_native` loses `eml_clink`, `eml_cli` gains `eml_jit eml_aot`. All three are in the "compilers and engines" stratum.
Tests: `eml_native` gets no dev-dependency on a host. Of `crates/eml_native/tests`, the files that drive a `NativeMachine`/`NativeSession` (all of today's files except the source scans) move to `crates/eml_jit/tests` with `common/` and `ir/`; `placement.rs` and the scan part of `api.rs` split by the crate they scan; `eml_native/tests` keeps scans, the new `abi` scan and the `image::one_producer` scan (G-S1-3). Unit tests in `eml_native/src` keep what needs no `Module` (`names`, bridge letters, `abi::isa` flags). CLIF tests of `Imports::Absolute` stay with the JIT tests; CLIF tests of `Imports::Linked` live in `crates/eml_aot/tests` and call `eml_native::program` on an `ObjectModule` with `keep_clif: true` (public API, no test hook).

**D-S1-15 What the hosts share: one entry, one state type.**

```rust
// eml_native
pub struct State { .. }            // Default; what persists across appends, by name only: defined names, name -> `DataId`, symbol -> name,
                                   // CLIF hashes, applies/adapters, effect numbers, signature words, known C declarations
pub struct Lowering { pub checked: bool, pub origins: bool, pub keep_clif: bool, pub imports: Imports }
pub fn program<M: Module>(module: &mut M, program: &Trusted, state: &mut State, lowering: Lowering)
    -> Result<Lowered, Failure>
// Lowered: ids/sizes/CLIF/origins of what was newly defined, and `root: DataDescription` (the undeclared `App`)
```

Which checks of `NativeMachine::append` go where [V: jit.rs:561-634, 1610-1632]:

| check | today | after |
|---|---|---|
| `prelude_shape` (`Prelude`), entry and start return one word (`Entry`, `Start`), door fit (`Door`), R-17 (entry/start parameters; today in `prepare` [I]); the C symbol rule (new) | host | `program`, as `Failure::{Prelude, Entry, Start, Door, Parameters}`, and the C symbol rule of D-S1-10 as `Failure::CSymbol`; pure functions of the program; run before anything is declared |
| same name, different code (`Mismatch`); origin check (`Origins`); `SymbolClash` | lowering | `program`, against `State`; with `State::default()` the first can only fire inside one program and the second never fires when `origins: false` |
| C declaration changed between loads (the declaration half of `compare_c`) | host | `program`, against `State`'s known C declarations, `Failure::CMismatch`; inert with `State::default()` |
| `spent` (`Unusable`), `Loaded`, `linked.fits` (`LinkMismatch`), the address half of `compare_c` (bridge, callee, dtor addresses), `RegionFull`, `Module`, `Heap` | host | stay in `eml_jit` |

Superseded by AM-10 (plan 7.3): `Failure::Parameters` and the R-17 rows of the table above, and the lir.md sentence below; R-17 stays the runtime's check at the start of a run. AM-11 (plan 7.3) adds `check` as a second entry run first, the order of the checks, `Failure::{Duplicate, Poisoned}` and the State's poison mark.

The JIT host keeps one `State` per machine; the AOT host passes `State::default()` and drops it. For AOT, R-17's "before the program's code runs" is met at build time; the spec sentence in lir.md R-17 gains "or, for a built app, when the object is written".

**D-S1-16 The host description is one enum, and no host gets PIC code.**

```rust
// eml_native::abi
pub enum Imports { Absolute, Linked }
pub fn isa(cpu: isa::Builder, imports: Imports) -> CodegenResult<OwnedTargetIsa>   // the only place flags are built
```

| | `Absolute` (JIT) | `Linked` (AOT) |
|---|---|---|
| who binds imports | the host, to process addresses at load | a linker, into the same image |
| flag `use_colocated_libcalls` | false | true |
| `FuncRef` of an import (always a callee of `call`) | not colocated: `movabs`/literal + indirect call | `colocated = true`: `call rel32` / `bl` |

Shared by both: `is_pic=false`, `opt_level=speed`, `enable_verifier` = debug assertions, `preserve_frame_pointers=true`, `enable_probestack=true`, `probestack_strategy=inline`. Every reference from code to a module-defined function or data object is colocated in both hosts (as today).
Why `is_pic=false` for an object that is linked as PIE: with the flag false and a colocated name, Cranelift emits PC-relative code (`lea rip+sym` with `R_X86_64_PC32` / `IMAGE_REL_AMD64_REL32`; `adrp+add` on aarch64), which is position-independent; with the flag true it turns every `symbol_value` and `func_addr` into a GOT load whatever the colocation, and COFF has no GOT (the object crate invents `.refptr.<sym>` stubs) [V: registry cranelift-codegen-0.138.1 isa/x64/inst/emit.rs:1416-1461; K-local: same program emitted both ways, relocation lists compared for ELF and COFF; the `is_pic=false` object links with `-pie` and runs]. Calls are `X86CallPCRel4` in both settings, which cranelift-object writes as `R_X86_64_PLT32` [V: K-local `readelf -r`].
Resulting rule (G-S1-12): in a `Linked` object every relocation in a code section is PC-relative or a branch; absolute relocations exist only in data sections; there is no GOT relocation. The lowering reads nothing else about the host: not the triple, not the format, not the crate it runs under. The CPU (`isa::Builder`) is the host's: `cranelift_native::builder()` in `eml_jit`, `eml_aot::target::cpu()` in `eml_aot`.

**D-S1-17 `eml_aot` API.**

```rust
pub const TRIPLE: Option<&'static str>;          // cfg: the rustc triple of D-S1-18's row, None elsewhere (the one cfg table)
pub struct Object { pub bytes: Vec<u8> }
pub enum BuildError { Unsupported, Shape(eml_native::Failure), Module(String) }
pub fn object(program: &Trusted) -> Result<Object, BuildError>
```

`object` = `target::cpu()` -> `abi::isa(cpu, Imports::Linked)` -> `ObjectBuilder::new(isa, "eml", default_libcall_names())` with `per_function_section(arch == Aarch64)`, `unwind_info` left false -> `eml_native::program(.., &mut State::default(), Lowering { checked: false, origins: false, keep_clif: false, imports: Linked })` -> declare `eml_app` (`Hidden`, read-only), define it -> `finish().emit()`. It builds for the compiler's own target only: the other backends are not compiled into Cranelift (`isa::lookup` answers `SupportDisabled` [V: K-local]). The ELF object carries `.note.GNU-stack` [V: K-local `readelf -S`]; the Mach-O build version comes from the triple's OS version [V: exp-d cranelift-object backend.rs:177-228, 261-266].

### Target

**D-S1-18 AOT builds for the compiler's own target, from a fixed table; nothing is detected.**

| compiler `cfg` | `TRIPLE` | triple given to `isa::lookup` | ISA enables | object |
|---|---|---|---|---|
| linux, x86_64 | `x86_64-unknown-linux-gnu` | same | none (Cranelift's baseline: SSE2) | ELF |
| linux, aarch64 | `aarch64-unknown-linux-gnu` | same | none (`Std.Atomic.add` is an LL/SC loop) | ELF, per-function sections |
| macos, aarch64 | `aarch64-apple-darwin` | `aarch64-apple-macosx11.0.0` (parses [V: K-local]) | `has_lse` | Mach-O, minos 11.0 |
| windows, x86_64, msvc | `x86_64-pc-windows-msvc` | same | none | COFF |

No `sign_return_address`, no `use_bti`, no `has_pauth`, no unwind tables on any target. The JIT keeps `cranelift_native` detection.

### Trust and reuse

**D-S1-19 Classification.** `eml_aot::object`, `eml_native::program`, `image::emit`, `bridge::define`, `thunk::define_*`, `abi::isa`, `Doors::entrances`: safe; `eml_native` and `eml_aot` contain no `unsafe` (`forbid`), so the whole path from `Trusted` to object bytes is safe code. `object` takes `&Trusted`: the P1 promise is made once, at `Trusted::new`, for both hosts. `NativeMachine::load`/`run`, `execute`, `execute_with` stay safe (rule 2 of architecture.md 「公開の面と`unsafe`」: `Trusted`, `Loaded`, `Linked`), as A5 rules. No function of this stage is `unsafe fn` under A5's rule; the existing `unsafe fn`s (`Trusted::new`, `Trusted::unverified`, `lower_trusted`, `Session::load_with_std`, `NativeSession::extend`, `run_shown`, `NativeMachine::with_driver`, `call`, `Linker::with_symbols`) keep their own promises. New `unsafe` sites: the exported wrappers and `MARK` (precondition: no other definition of the name can be linked in; the names are in the reserved `eml_` space, which `program` refuses for every `Trusted`, D-S1-10), and the JIT host's `&*root.cast::<App>()` (precondition: `image::emit` wrote the layout of `eml_runtime::image`, held by H-1).

**D-S1-20 Reuse key: what is fixed now and what is not.**
Fixed now: (a) every symbol a function's code references is a pure function of a name (D-S1-1) or an import's own name; no index into a program-wide table appears in code [V: every reference the lowering emits is built by a function of `crates/eml_native/src/lower/names.rs` from a LIR name, an arity, a signature or a content]; (b) the key, when built, is `(abi::ID, the target row of D-S1-18 with its flags, the function's name, a hash of its flattened LIR and of the shapes and layouts it names)`.
Not fixed, on purpose: linkage. This stage writes one object per build and keeps none, so no stored artifact depends on it. The reuse stage has to: give the once-per-program data (`v: a: s: i: x: e: m: w: k: c: d:`) symbols (`names::symbol`, `Hidden`) and make `c<k>:` `Hidden`; give the per-object helpers (`eml$apply$`, `eml$pap$`, `eml$thunk$`, `eml$bridge$`, `eml$raise`) one definition per link (a helper object written from the union of the names the cached objects import). Neither changes a name, the runtime library or `abi::ID`. This stage adds no key code and no cache.

## 2. Rationale

- **One map (D-S1-1).** Today's names contain `: @ [ ] < > , # $` and spaces, and an instance name grows with its type arguments (a self-hosted compiler will have long ones); the escape can triple a name's length. Data names (`s:` holds a string literal's whole content) get no symbol at all. GNU ld takes a 100,000-byte symbol [V: K-local]; link.exe and ld64 are unmeasured, and MSVC's own tools cap decorated names at 4096 [I]. A cap of 1024 with a hashed tail makes the design independent of that measurement, and the exact check in `State` turns a hash collision into a failed build instead of a wrong binding.
- **Same symbols in both hosts.** Escaping only in AOT needs the lowering to know its host.
- **Exports in `eml_runtime`, by the macro (D-S1-4).** Generic functions cannot be exported; the wrapper is the smallest thing that can. Unreferenced wrappers are dropped at the final link: each is its own `.text.<symbol>` section [V: K-local `readelf -S` of the archive], and an executable linked with `--gc-sections` that references none has 0 `eml_x_`/`eml_rt_` symbols [V: K-local]. Audit rows are skipped because fast-mode code never calls them and the roadmap's symbol test forbids them in an app.
- **`App` instead of doors inside `Image` (D-S1-8).** `Loads` holds images across REPL inputs while doors belong to one run; `App` keeps `Image` what `Loads` holds and puts the ABI mark and the doors next to it. One symbol, one type, both hosts.
- **Image as module data (D-S1-7).** No `iconst` or data initializer holds a process address today; the process-specific part is exactly `Tables::new` [V: jit.rs:200-347]. cranelift-jit applies `Abs8` data relocations [V: registry cranelift-jit-0.138.1 backend.rs:597-621]; cranelift-object writes them as `R_X86_64_64` / `IMAGE_REL_AMD64_ADDR64` in `.data.rel.ro` / `.rdata`, to a module function, to an imported function, to an imported data symbol, and to an anonymous blob with an addend, and the linked PIE reads all four correctly [V: K-local]. An AOT-only serializer would duplicate about 300 lines the runtime trusts and be exercised only by process-spawning tests.
- **Dtor through a slot (D-S1-10).** With `is_pic=false` a `func_addr` of an import would be an absolute or PC-relative text relocation against a symbol that may live in a shared library; a pointer in data is the one form every linker binds (`R_X86_64_64` to `puts` links and compares equal to `puts` in C [V: K-local]). Cost: one load at handle creation, in both hosts.
- **C symbol as the import.** Any AOT design must put the user's symbol string in the object; a separate `eml_c$<name>` needs a forwarder or per-format alias tricks. The system linker's namespace is flat; making `eml run` flat too is the only way run and build mean the same.
- **ID as a literal checked by a test.** A link-time failure needs the ID inside a symbol name; `export_name` needs a literal (`concat!` works [V: K-local]). No entry table row is `cfg`-gated [V: `grep -n "cfg(" crates/eml_runtime/src/entries.rs crates/eml_runtime/src/heap.rs crates/eml_runtime/src/services.rs` and the `rows` files show only test cfgs], so one literal serves all targets, features, profiles and the profiling build; the test runs in each (D-S1-12) and pins that.
- **Three crates.** `forbid(unsafe_code)` on `eml_native` and `eml_aot` makes "emitting an object runs no code" a crate property; "only `jit.rs` names `JITModule`" becomes a graph edge.
- **x86_64 baseline.** The lowering emits no instruction with an optional-feature lowering [V: `grep -rhoE 'ins\(\)\.[a-z_0-9]+' crates/eml_native/src crates/eml_clink/src | sort -u` lists no `ceil`, `floor`, `trunc`, `nearest`, `popcnt`, `clz`, `ctz`, `fma`, `bswap` and no 128-bit atomic]. SSE2 costs nothing today and needs no CPU check at start.
- **No unwind tables.** cranelift-object 0.138.1 does not implement `__eh_frame` for Mach-O [V: the doc comment of `ObjectBuilder::unwind_info`, src/backend.rs:144-165]; nothing unwinds through eml frames.

### Cost model (AOT against JIT, fast path)

| operation | JIT (`Absolute`) | AOT (`Linked`) |
|---|---|---|
| eml -> eml call, tail call | `call`/`jmp rel32`, `bl`/`b` | same |
| entry call | x86_64 `movabs` + indirect `call`; aarch64 literal load + `blr` | `call rel32` / `bl` |
| non-`blocking` C call | absolute indirect call | direct call; a dynamic library adds the linker's stub (one indirect jump), as for C |
| address of a slot, constant, closure entry | PC-relative `lea` / `adrp+add` | same instructions [V x86_64] |
| dtor address (handle creation) | one load from `d:` | same |
| `Std.Atomic.add` | host's best | LSE on macOS, LL/SC on Linux aarch64 |
| start-up | compile | relative relocations of the image's pointers, then `fill_data` |

Size: the exported wrappers cost 12 KB in a stripped hello-sized executable against the same library without exports (1,000,432 against S2's 988,144 bytes; the exports keep LTO from pruning) [V: K-local].
Given up in AOT: CPU features above the table's baseline; constants created without start-up work; unwind tables and debug info; return-address signing and BTI; checked mode; inlining of runtime entries into generated code. None is on a measured hot path today; each has its revisit condition in section 8.
Range: all eml code is one image. x86_64 `rel32` reaches 2 GiB. aarch64 `bl` reaches 128 MiB; beyond it the linker inserts veneers between input sections, hence per-function sections on aarch64 ELF [I]. Veneers clobber x16/x17, which Cranelift's `tail` convention never uses for values [V: registry cranelift-codegen-0.138.1 isa/aarch64/inst/regs.rs:122-138, abi.rs:1710].
Self-hosting: a compiler is one big image with many functions and long instance names. Calls stay direct at any size, start-up is linear and small, no executable memory is needed, long names cannot break a link, and per-function reuse stays open for build times.

## 3. Alternatives considered and rejected

- `is_pic=true` for AOT: a GOT load per address, and no GOT on COFF [V].
- Doors inside `Image`: mixes what persists across loads with what one run enters.
- Exporting audit rows: symbols the roadmap's test forbids, for calls that are never emitted.
- `cfg`-gating the Tls and Gui rows by feature: the entry table, the ID and the lowering would differ per variant; a library without the feature already has the rows with bodies that reach no TLS or toolkit code [V: K-local, no-feature library: 13 `eml_x_Tls*` defined, 0 `aws_lc`/`rustls` symbols in any linked probe].
- Pure escape without a cap: a link failure that depends on the linker and on a literal's length.
- Hashing every name: unreadable symbols for nothing.
- Dtor by `func_addr` with a GOT: the only GOT use left; unsupported form on COFF.
- A second mapping of `link` items in `eml_clink` next to build.md's `library_args`: one ordering function serves both.
- Reserving exactly the names the library defines (`eml_x_`, `eml_rt_`, `eml_abi_`, `eml_fatal`, `eml_app`, `eml_prof_`, ...): a list that every new runtime symbol family must edit, kept only so that test fixtures keep their names.
- `Local` symbols for data: symbol-table bytes proportional to the program's string literals, for names no linker binds.
- A `const` assertion of the ID: needs a const evaluator of the text next to `text()`.
- Escape only in AOT, or a per-kind mangling table: host knowledge in the lowering; a second name table.
- `#[no_mangle]` wrappers in `eml_rtlib` through an X-macro: restructures 17 modules to move 10 lines (kept only as K-B's fallback).
- Two concrete tables (`FAST`, `CHECKED`) instead of a generic one, or a checked library variant: checked bodies in every library build; the roadmap's symbol test forbids `Checked` in an app.
- An AOT-only image serializer with the JIT untouched: two producers of a trusted structure (A3's spike fallback).
- Self-relative offsets instead of pointers in `Image`: every reader in the runtime changes for a start-up cost nobody has measured.
- A start-up routine in the object that builds the tables: code where data suffices.
- Static rc-0 constant objects: the object writer would be a second producer of heap objects outside the Verus-checked `eml_heap`.
- `eml_c$<name>` bound by linker options (`--defsym`, `-alias`, `/ALTERNATENAME`): three mechanisms, none of which works for a symbol in a shared library on ELF.
- ID = crate version or git revision alone: either never changes during development or needs a build script and a `.git`.
- ABI check at start only: a mismatched app would already have linked mismatched code; the roadmap asks for link time.
- Two crates with the JIT inside `eml_native`: the AOT host would depend on cranelift-jit.
- x86-64-v2 baseline: needs a CPU check at start and buys nothing for today's instruction set.
- Outline atomics on Linux aarch64 through the `eml_x_Atomic*` entries: a second lowering of three rows per target.

## 4. Amendments to decided policy

The user approved A1-A4, A6 and A7 with the plan; they go in as written. Only A3 keeps a fallback, because spike K-A can still force it.

- **A1 (native.md 「ライブラリと記号」 step 2, declarations.md 「`link`」).** "A symbol is searched in the `link` items of the declaring module" becomes "in the `link` items of the whole program, in order of first appearance". Evidence: the system linker cannot bind one symbol name to two libraries; build.md D-S3-10 states one global order for `eml build`.
- **A2 (roadmap: "`eml_clink::define_bridge`").** The bridge and `c_signature` move to `eml_native` (`bridge::define`); `eml_clink` loses Cranelift.
- **A3 (native.md 「`Image`」: "`Image`はJITのホストが作り、その表の記憶もJITのホストが持つ").** The lowering emits `App` and the tables as module data. Fallback, only if K-A shows data relocations failing on a target that stays in D-S1-18: `eml_aot` gets its own serializer producing the same layout from `Lowered`; the JIT keeps `Tables`; D-S1-8's types are still needed; U6 is replaced by a serializer unit and H-1 applies to it alone.
- **A4 (roadmap: "`eml_c$`と`eml_cd$`をリンクのときに結ぶ").** They bind at link time by being the C symbol; the two prefixes disappear.
- **A5 (roadmap: 「ファイルのコードをコンパイラのプロセスに置く関数は、`unsafe fn`にする」). Ruled** (the Fable ruling of 2026-12-11, which the user's ruling R4 follows): the sentence binds only functions that load stored code into the compiler's process; the JIT entries, which generate code in memory from a `Trusted`, are outside it. The rule, written into docs/spec/lir.md 「エンジンの約束」 as a new numbered rule with a pointer from architecture.md 「公開の面と`unsafe`」: *Machine code becomes executable in the compiler's process only when an engine generates it there from a `&Trusted`. A function that makes code from stored bytes (an object file, a cache entry, a built app) executable in the compiler's process is an `unsafe fn`; its promise is that the bytes are the unmodified output of this build of eml's code generator for a `Trusted` program, for this build's runtime ABI. The libraries named by a program's C declarations are not under this rule; R-13 covers them.* `unsafe fn` under this rule after this stage: none. `execute`, `execute_with`, `NativeMachine::load` stay safe. At Close the roadmap sentence is replaced by this statement: `eml build` passes the same `eml_lir::Trusted` to the code generator as the JIT, `eml_aot::object` is a safe function, the JIT entries stay safe functions that take `&Trusted`, and a function that loads emitted code back into the compiler's process, if one is ever added, is an `unsafe fn` under the rule above.
- **A6 (roadmap: 「関数の公開の記号は、そのLIRの名前を1対1にエスケープしたもの」).** One-to-one escape up to 1024 bytes; above it the hashed form with the exact clash check (D-S1-1). Evidence: rationale.
- **A7 (native.md 「エントリ」: "エントリに`#[no_mangle]`は付けない", "2つのモードを名指すのは`mode.rs`だけ").** Rewritten for D-S1-4; follows from the roadmap's "エントリを公開の記号にし", listed because it edits existing spec text.
- **A8 (roadmap: 「同じネイティブのABI (物体の配置、`Ctx`のずれ、エントリのシンボル、externの語のABI)」; 「識別子を`eml_heap`の定数からどう導くか」).** The identifier is derived in `eml_runtime::abi` from `eml_heap`'s constants, the image layout, the entry table and the `eml_extern` tables (D-S1-12), not from `eml_heap`'s constants alone; all four named components are in it.
- The decided four variants stand (S2-5).

## 5. Assumptions made

| assumption | status | impact if false |
|---|---|---|
| cranelift-object 0.138.1 / object 0.40 can be added (network at execution; `crc32fast` is also missing from the local registry) | open | stage blocked at U9; U1-U8 do not need them |
| `tail`/`return_call` objects, `Hidden` and `Local` `$` symbols, anonymous data, colocated import calls, per-use signatures, `Abs8` data relocations of the four kinds, `.note.GNU-stack`, PIE link | [V] x86_64 Linux; [I] aarch64 Linux, macOS, Windows (COFF emission [V], link not) | spike K-A decides before U1; a failing target stays JIT-only in this stage |
| Symbols of 1024 bytes link everywhere | [V] GNU ld; [I] elsewhere | lower the cap constant; nothing else changes |
| `export_name` wrappers stay global and unrenamed in the staticlib and are dropped when unreferenced | [V] ELF; [I] Mach-O, COFF (`/OPT:REF` needs each wrapper to be a COMDAT, rustc's default [I]) | spike K-B; outcome rule below |
| `MARK` (an exported static nothing references) stays in the staticlib | [I] | `process::start` reads `abi::MARK` (it does: D-S1-8's `ptr::eq`), which roots it |
| Mach-O: cranelift-object prefixes `_` to every symbol, so `eml_app`, entries and C symbols meet Rust's and C's names | [I] | spike K-A; a mismatch is fixed in `eml_aot` alone |
| lld/GNU ld insert aarch64 veneers between per-function sections | [I] | images over 128 MiB of eml code fail to link on aarch64 Linux; status.md limit |
| `prepare` is where R-17 is checked today | [I] | U6 moves it from wherever it is; same result |

## 6. Implications for implementation

Constraints: no `cranelift_native` outside `eml_jit`; no `unsafe` in `eml_native`/`eml_aot`; `eml_runtime`'s run path still reads neither `entries::<M>()` nor `abi::text()`; code comments cite docs/spec only.

### Spikes, before U1 (throwaway; nothing reaches `main`)

What they need: (1) network access to crates.io for `cranelift-object =0.138.1`, `object 0.40`, `crc32fast`; (2) a pushed branch `spike/native-aot` holding one workflow file that triggers on `push` to that branch (a `workflow_dispatch` trigger only works for a workflow file that already exists on the default branch [I]) with one job per runner: `ubuntu-24.04`, `ubuntu-24.04-arm`, `macos-15`, `windows-2025`; (3) the branch is deleted afterwards. Pushing the branch is the orchestrator's call.

- **K-A, the object contract.** Start from `spike/k-a` (`src/main.rs`, `main.c`; it passes on x86_64 Linux). Extend: take the D-S1-18 row of the runner (triple, `has_lse` on macOS, per-function sections on aarch64 Linux); add an `atomic_rmw add`; symbol lengths 1024 and 4096; link with S3's D-S3-8 argv for the target, the linker found as D-S3-9 says; replace `main.c` by an equivalent Rust checker linked as an object so that no C compiler is needed on Windows. Pass on a target: exit 0, stdout `dtor ok` and `4618`; the object has no GOT relocation and no absolute relocation in a code section; on macOS `LC_BUILD_VERSION` minos is 11.0. Optional, not blocking: two functions 130 MiB apart on aarch64 Linux (veneers).
- **K-B, exports and dead-strip (S2's SP-1 with the real exports).** Start from `spike/k-b` (S2's probe crate plus D-S1-4's macro text; add `abi::MARK`). Per runner build the library with no feature and with `tls`; link three executables each: no object; an object referencing `eml_fatal`; an object referencing `eml_fatal` and `eml_x_TlsErrorMessage`. Record for each: symbols matching `aws_lc`, `rustls`, `eml_x_`, `eml_rt_`, `Checked`, `eml_abi_` (ELF/Mach-O symbol table; Windows `/MAP`). Pass for the no-feature library: 0 `aws_lc`, 0 `rustls`, 0 `Checked`, only referenced entries (by address, D-S1-4). The `tls` library's row is recorded for S2's per-format symbol lists. x86_64 Linux result of this round: no-feature passes; `tls` leaves 17 `aws_lc` symbols.

Gate: K-A failing on a target removes that target from D-S1-18 for this stage (decided fallback in docs/future/native.md 「未決の論点」); K-A failing on all, or data relocations failing anywhere, switches to A3's fallback before U3 is written. K-B outcome rule (S2's, confirmed): if on a target the linker does not drop unreferenced wrappers of the `base` library, this design is unchanged; "no TLS or toolkit code in a `base` app" holds by construction, the cost is size, the address assertion of D-S1-4 runs only on the targets where K-B showed the drop, and the roadmap gets an entry for that target's dead-strip. If on a target the wrappers are not global in the archive (the link of a referencing object fails), the fallback is: `eml_runtime` gains `export_entries!()`, which expands the same `__export!` rows, each of the 17 table modules providing its rows through a callback macro, and `eml_rtlib` invokes it, so the wrappers are `export_name` items of the staticlib's own crate; names, D-S1-4's rules and the ID do not change.

Order against runtime.md: its U1-U6 go before U1; the tests this design adds are then written with `RunConfig::new`, and U8 moves files S2's mass edit has already touched. S2's U7 follows U4, S2's U8 follows U4 and K-B. "The JIT host's `execute`" is `eml_native::execute` before U8 and `eml_jit::execute` after.

### Units, in order (each one commit; "suite" = `cargo test --workspace -q` and `cargo clippy --all-targets -- -D warnings` pass)

| unit | work | depends | completion beyond suite | spec written |
|---|---|---|---|---|
| U1 | `names::symbol`/`names::name`, the cap and the clash map (symbol -> name) inside today's lowering state; every `declare_function` uses it; `f:` -> `Hidden`; data anonymous, with name -> `DataId` in the same state; `data_symbols` reads it | K-A | `cargo test -p eml_native names::` (round trip over all 256 bytes; refusals; a 1025-byte escape takes the hashed form; a forced clash is `SymbolClash`); `grep -rn 'declare_data(' crates/eml_native/src` prints nothing; CLIF snapshots byte-identical | native.md 「関数の形」: new 「記号の名前」 |
| U2 | C imports by C symbol, per-use signature; `d:` slots, `Import::Dtor` deleted; `eml_extern::c_symbol`, its `eml_hir` diagnostic and its check in the lowering (it becomes `Failure::CSymbol` when U6 introduces `program`; until then the lowering's existing failure type carries it); the fixture rename; `Linker` flat (A1); delete `eml_c$`/`eml_cd$` | U1 | `grep -rn 'eml_c\$\|eml_cd\$' crates docs/spec` prints nothing; `grep -rn 'func_addr' crates/eml_native/src/lower/c.rs` prints nothing; `grep -rnE 'eml_fixture_|eml_test_c_|eml_test_dtor|eml_no_such_symbol' crates tests docs/implementation docs/spec` prints nothing; new tests: `eml_extern` unit test of `c_symbol` (each reserved form, each malformed form, plain names pass); `eml_hir` test and one `check-fail` UI file for `symbol "main"` and `drop "eml_x_free"`; a `Trusted` with `symbol: "eml_fatal"` built through the lib API is refused by the JIT host with the internal error; a dtor and a function sharing a symbol; two signatures of one symbol | native.md 「Cの関数の呼び出し」「ライブラリと記号」; declarations.md 「`extern "C"`」 (the rule and the two stated limits); diagnostics.md (the new code); testing.md lines naming the fixtures |
| U3 | `image.rs` of D-S1-8 (`App`, `Doors`, `DoorRow`, `Doors::entrances`, `CRow`, `CCall` repr, `DATUM_C` index). The JIT host fills `Doors` and calls `Doors::entrances`, and builds the new `CRow`; it constructs no `App` (no interim `abi`) | U2 | `rows/blocking.rs`, `c.rs` name no `CFunction`; `grep -rn 'Entrances {' crates --include=*.rs` hits only `eml_runtime/src/image.rs` and files under `tests/` | native.md 「`Image`」 |
| U4 | `entries!` `export` marker, `__export!`; `eml_runtime::abi` with the full text of D-S1-12; the scan test; D-S1-6 (`entry_address` answers `eml_abi_<id>`) with its unit test | U3 | `cargo test -p eml_runtime abi::`; `cargo test -p eml_native abi::`; the profiling-build command of CLAUDE.md passes (it runs `abi::`); `grep -rn '#\[used\]' crates/eml_runtime/src` prints nothing; `cargo build --release -p eml_cli` timed before and after (H-5) | native.md 「エントリ」「記述子の表」; new 「ABIの識別子」 (the text's line kinds, what the ID proves and does not, where the test runs) |
| U5 | `bridge::define` in `eml_native`; `Linked` without bridges; `eml_clink` drops Cranelift (A2) | U3 | `grep -rn cranelift crates/eml_clink` prints nothing | native.md 「橋渡しの関数」; architecture.md 「`eml_clink`の内部」 |
| U6 | `image::emit`, `State`, root thunks and doors in `program`; the checks of D-S1-15's table move; JIT reads the finalized `App` (first use of D-S1-6's arm); delete `Tables`/`Parts`/`Slot`; H-1's debug walk in `crates/eml_native/src/walk.rs`; the scan test `image::one_producer` | U4, U5 | `grep -n 'struct Tables\|struct Parts' crates/eml_native/src/jit.rs` prints nothing; `cargo test -p eml_native image::one_producer` | native.md 「`Image`」「値と定数」「実行の始めと終わり」; lir.md 「追記」 and R-17 |
| U7 | `Imports`, `abi::isa(cpu, imports)`; colocated import calls under `Linked` | U6 | unit test of `abi::isa`: `is_pic` false for both values | native.md 「`eml_enter`」 (flags) |
| U8 | split: `eml_jit` out of `eml_native`; `forbid(unsafe_code)`; move tests as D-S1-14 says; `walk.rs` moves to `crates/eml_jit/src/walk.rs` (it holds `unsafe` reads) and `image::one_producer` scans the three crates; crate-graph tables | U7 | `bash nix/crate-graph.sh --check`; `grep -rn 'cranelift_jit\|cranelift_native\|unsafe' crates/eml_native/src` shows only the `forbid` line | architecture.md 「crateの依存関係」, per-crate sections, and in 「公開の面と`unsafe`」 the pointer to the new rule; lir.md 「エンジンの約束」: paths, and A5's rule as a new numbered rule (next free R-number) |
| U9 | `eml_aot` (`target.rs`, `object`, `TRIPLE`); cranelift-object dependency; tests below | U8 | `cargo test -p eml_aot`; `grep -rn unsafe crates/eml_aot/src` shows only `forbid` | native.md new 「AOTのobject」 (symbols, linkage, target table, `Imports`, relocation rule); lir.md 「エンジンの約束」: `eml_aot::object` joins the paragraph listing the entries that take `&Trusted` (lir.md:1006); surface.rs entries; status.md (fast mode only; aarch64 128 MiB) |

There is no U10: the end-to-end symbol tests on built apps are S3's layer (b) (`crates/eml_cli/tests/aot.rs`, tests `aot::*` and S2's `aot::library::*` L-1 to L-6), bound by D-S1-4's assertion rules.

U9's tests (`crates/eml_aot/tests`, reading the object with the `object` crate, no linker):
- `symbols`: `eml_app` defined and hidden; undefined set = called entries + `eml_abi_<ID>` + declared C symbols; no `eml_rt_audit_`; every defined `eml$` symbol is a function, and is plain and round-trips through `names::name`, or is hashed; the only named data symbol is `eml_app`; no exported symbol; no linker-directive section.
- `relocations` (G-S1-12): no GOT kind anywhere; in code sections only relative and branch kinds; every relocation against an undefined symbol in a code section is a branch.
- `image` (the AOT half of H-1): for a fixed small program (one function, one string constant, one `blocking` C function with a handle), walk `eml_app` by following relocations from the root through `App`, `Image`, each table and row, and print one line per pointer field (`<Type>.<field>[i] -> <name or import>+<addend>`, data targets named through `Lowered`'s name map) and per scalar field; inline `insta` snapshot. The walk uses `offset_of!`/`size_of` of `eml_runtime::image` on the reading side.
- `clif`: `Linked` CLIF of an entry call (`colocated`), of a C call, and of handle creation (load from `d:`).

Test changes by kind:
- pass/fail (only under A2): `crates/eml_clink/tests/bridge.rs` - deleted: `second_finalize_keeps_pointers`, `one_bridge_per_signature` (they pin `Bridges`, which no longer exists; replaced by a test that two `blocking` functions of one C signature define one `eml$bridge$..`). Moved with the same assertions to `crates/eml_jit/tests/bridge.rs`: `an_i32_argument_ignores_the_upper_bits`, `twelve_mixed_arguments`, `negative_i32_result`, `an_f64_result`, `a_void_result_is_zero`, `no_arguments`, `eight_threads`, `an_i32_result_is_extended_by_the_bridge`, `c_signature_has_no_extension`.
- expected-value, scope: CLIF snapshots and symbol assertions that name `eml_c$..`/`eml_cd$..` or show a dtor `func_addr` (clif.rs C section, abi.rs `an_import_gives_its_address`, c.rs, the jit.rs unit test string); `f:` linkage in any snapshot that prints linkage; `data_symbols` listings that gain `d:` rows; `surface.rs` rows for moved or deleted items (`Bridges::get`) and new ones (`App`, `Doors`); source-scan tests' file lists and messages (`placement.rs`, both `trust.rs`); `the_table_has_only_named_prefixes` wording; crate-graph tables.
- expected-value, scope (U2, the fixture rename `eml_fixture_*` -> `fixture_*`, `eml_test_c_pin*` -> `test_c_pin*`, `eml_test_dtor` -> `test_dtor`, `eml_no_such_symbol` -> `no_such_symbol`; reason: D-S1-10 reserves the `eml_` prefix): every expected string or snapshot that prints one of the renamed symbols: `crates/eml_cli/tests/snapshots/integration__repl__transcripts@ffi__fixtures.repl.snap`, `...@ffi__link_error.repl.snap`, `crates/eml_cli/tests/cli.rs:1808` (`link error: symbol "..." was not found`), the C sections of `crates/eml_native/tests/clif.rs`, and any expectation of `crates/eml_cli/tests/prof.rs` / `prof/report.rs` that prints the C symbol. The library name `eml_no_such_library` is not a symbol and stays.
- mechanical (U2, the same rename where no expected value changes): the 13 UI sources `tests/ui/run/ffi/fixture_{bytes,dot,fill,handle,sum12}.em`, `tests/ui/run/async/blocking_fixture_{add,cancelled,fill,gate,many}.em`, `tests/ui/run-fail/async/blocking_fixture_{null_handle,range_panic}.em`, `tests/ui/run-fail/ffi/fixture_null_handle.em`; `crates/eml_cli/tests/ffi/missing_symbol.em`; `crates/eml_cli/tests/repl/ffi/{fixtures,link_error}.repl`; `crates/eml_test_support/src/{fixtures,lib}.rs` and `tests/support.rs`; `crates/eml_native/tests/{c,clif,origins,raise}.rs`; `crates/eml_clink/tests/linker.rs`; `crates/eml_cli/tests/{ui,repl,prof}.rs`, `prof/report.rs`; `docs/implementation/testing.md` (3 lines). The whole scope is the 33 files `grep -rlE 'eml_fixture_|eml_test_c_|eml_test_dtor|eml_no_such_symbol' crates tests docs/implementation` lists at the base commit.
- pass/fail: none from the rename; one new `check-fail` UI file (U2).
- mechanical: test files moved to `eml_jit`, `eml_native::` -> `eml_jit::` paths in eml_cli, eml_test_support, eml_runtime dev-tests.

## 7. Hard problems and health

- **H-1 The emitter writes a trusted layout as bytes.** Resolution, three parts: (1) one writer function per row type, taking the row's fields as arguments named by an exhaustive destructuring pattern of the Rust type (a new field is a compile error), using only `offset_of!`/`size_of`; (2) in debug builds the JIT host walks the finalized `App` before `Loads::push`: `image::emit` returns, in `Lowered`, what it wrote as a list of `(type name, row index, field name, expected)` with `expected` one of scalar, function id + addend, data id + addend, null; the walk reads each row through its Rust type by a `let <Type> { .. } = *row;` pattern and compares field by field, so a wrong offset in the writer shows as a wrong value. The walk is `crates/eml_native/src/walk.rs` from U6 and `crates/eml_jit/src/walk.rs` from U8 (it holds `unsafe` reads, so it cannot stay in `eml_native`); the four targets share one layout and CI runs the suite on each, so this checks the bytes the AOT host also writes; (3) the AOT-only part, which symbol and addend each pointer relocates to, is pinned by U9's `image` snapshot, and its application by the linker by S3's end-to-end run of the UI corpus.
- **H-2 Exported and linked names can collide.** An `export_name` is `unsafe` because a second definition is undefined behaviour or a link error. Resolution: only the 17 real tables export; `the_table_has_only_named_prefixes` pins `eml_x_`/`eml_rt_`/`eml_fatal`; user C symbols `main`, `eml_*`, `eml$*`, `rust_eh_*`, `__rust_*` are refused at the declaration and again in `program` for every `Trusted`; the library's other unmangled globals are pinned by runtime.md's test L-1 (S2-6). Remaining, stated in declarations.md and build.md as D-S1-10's two limits; in addition a `link`ed static library that itself defines a symbol the runtime library defines is not supported (the link may fail with a duplicate-symbol error or bind the library's definition).
- **H-3 The app's `run` rests on a promise no Rust type carries**: that `eml_app` came from `eml_aot::object` over a `Trusted`, for this ABI. Resolution: the mark makes the ABI half a link error (and `ptr::eq` at start); the other half is the stated precondition of the one `unsafe` block in the app's start (S2), the same K-1..K-5 the JIT host states.
- **H-4 The ID sees structure, not meaning** (D-S1-13). Resolution: G-S1-9; the distribution pairs compiler and library and S3's manifest gives the readable error.
- **H-5 Build time and size.** `Fast` entry bodies are compiled in `eml_runtime` and, without shared generics, again where `entries::<Fast>()` is instantiated. Resolution: U4 measures `cargo build --release -p eml_cli`; if it grows by more than 10 %, the `Fast` table's `address` becomes the exported wrapper. Size cost in an app is 12 KB [V].
- **H-6 Two notations.** Resolution: `names::symbol` is called only at `declare_*` (source-scan test); `names::name` is the only way back.
- **H-7 Flat namespace changes which library a symbol comes from** in programs that relied on per-module search. Resolution: stated in the spec in U2; the suite decides whether any test relied on it [I: none]. The reserved prefix does change tests: the fixture rename of U2.
- **H-8 Dead-strip is not a feature switch.** An unreferenced wrapper is dropped, but the archive members its code references are still extracted, and whatever in them is a GC root stays (K-local: aws-lc's constructor `OPENSSL_cpuid_setup` and its teardown, 17 symbols, 33 KB, run at every start). Resolution: code with such roots must be absent from the library an app links, which the decided four variants give (S2-5, S2 G-S2-7).

## 8. Unresolved items

| item | default if work proceeds |
|---|---|
| A5 | ruled: only loaders of stored code are `unsafe fn` under the sentence; none exists after this stage |
| Variants; twins | decided: four variants; twins built in CI, not shipped until `prof-aot`. Neither changes this design |
| The cap 1024 | kept; K-A only confirms it links |
| Checked-mode AOT | none; revisit if a checked library variant is wanted |
| x86_64 above SSE2 | revisit in `native-inline` if it adds instructions with feature-gated lowerings; then add a start-up CPU check |
| LL/SC on Linux aarch64 | revisit when `Std.Atomic` contention is measured on an LSE machine |
| Static constants | revisit when start-up `fill_data` of a self-hosted compiler is measured above a few milliseconds |
| Unwind tables / debug info | roadmap item 「AOTのデバッグ情報」; names, sizes and frame pointers are already there |
| Linkage for reuse | D-S1-20's list, decided by the reuse stage |
| Refusing a declared C symbol that the linked variant defines outside the reserved set | not done; the two limits of D-S1-10 are documented. Revisit if a user hits one: `nix/runtime.sh` can write the archive's unmangled globals into the manifest for `eml build` to compare |

## 9. Additional checks

Reads: roadmap line 36, docs/future/native.md, lir.md 「エンジンの約束」, architecture.md 「公開の面と`unsafe`」, native.md sections, `lower/names.rs`, `abi.rs`, `lower/consts.rs`, `jit.rs`, `eml_runtime` `image.rs`/`entries.rs`/`mode.rs`/`c.rs`/`rows/blocking.rs`, `eml_clink/src/linker.rs`; instruction census; `cfg(` grep over the entry tables; registry reads (cranelift-jit data relocations, aarch64 registers, `ExtFuncData`).

Experiments, all in a scratch directory inside `nix develop .#base`, x86_64 Linux; the repository was not touched; no background task is left running:
- **K-local A** (`spike/k-a`; cranelift-object and object from exp-d by path, `crc32fast` replaced by a 12-line stub crate in scratch). A generator emitting: two `Hidden` `tail` functions joined by `return_call`, one with the symbol `eml$f$3amap$40$5bInt$2c$20String$5d`; a `Hidden` function with a symbol of N bytes; a `Local` C-convention thunk with `call_indirect`; a colocated call to an import; one C import called with two signatures; a `Local` zero-init slot; a `Local` `d:` slot relocated to `puts`; an anonymous blob; a `Hidden` root with relocations to an imported data symbol, the thunk, a function, the blob + 3, `puts`, the slot. Linked with `cc main.c app.o -pie -Wl,--gc-sections -Wl,-z,relro,-z,now -Wl,-z,noexecstack`. Results: exit 0 and the expected value for N = 20, 1000, 4000, 100000, with `is_pic` true and false; relocations as quoted in D-S1-16; `.note.GNU-stack` present; COFF objects emitted for `x86_64-pc-windows-msvc` both ways and dumped with `objdump -r` (`REL32` only with `is_pic=false`; `.refptr.*` with true); `isa::lookup` of the aarch64 triples answers `SupportDisabled`, after the triple string parsed.
- **K-local B** (`spike/k-b`; S2's scratch sources plus D-S1-4's macro applied to every table). `cargo rustc -p eml_rtlib --profile rtlib [--features tls] -- --print native-static-libs` builds. Archive: 340 `eml_x_`, 46 `eml_rt_`, `eml_fatal` global; 0 audit; 0 `Checked`; sections `.text.eml_x_<name>`.

  | library | probe | stripped bytes | `aws_lc` | `rustls` | `eml_x_` | `Checked` |
  |---|---|---|---|---|---|---|
  | no feature | no reference | 1,000,432 | 0 | 0 | 0 | 0 |
  | no feature | `eml_fatal` | 1,000,440 | 0 | 0 | 0 | 0 |
  | no feature | + `eml_x_TlsErrorMessage` | 1,000,456 | 0 | 0 | 5 (one address) | 0 |
  | `tls` | no reference | 1,020,912 | 17 | 1 | 0 | 0 |
  | `tls` | `eml_fatal` | 1,020,920 | 17 | 1 | 0 | 0 |
  | `tls` | + `eml_x_TlsErrorMessage` | 1,065,992 | 17 | 44 | 1 | 0 |

  The 17 are `OPENSSL_cpuid_setup`, `OPENSSL_ia32cap_P`, `CTR_DRBG_clear`, the `CRYPTO_*MUTEX*` and `jent_*` functions they reach; the executable has an `.init_array`. The 5 `eml_x_Tls*` symbols at one address are LLVM's merge of identical bodies.
- Read: `entries.rs` macros, `image.rs` `Door`/`Entrances`, `jit.rs` 561-640 and the `argv` uses, lir.md R-17, exp-d cranelift-object `backend.rs` (build version, `.note.GNU-stack`, relocation mapping), registry cranelift-module `declare_func_in_func`, x64 `emit.rs` `LoadExtName`; runtime.md and build.md (decisions, amendments, requirements, spikes). For the reserved-name scope: `grep -rcE 'eml_fixture_|eml_test_c_|eml_test_dtor|eml_no_such_symbol'` over the tree (33 files) and `grep -rhoE '(symbol|drop) "[^"]*"'` over `.em`, `.rs`, `.repl` (14 distinct fixture symbols plus `eml_no_such_symbol`); `crates/eml_runtime/Cargo.toml` (dependencies `eml_cabi`, `eml_extern`, `eml_heap`, `eml_sched`, `eml_steps`); `eml_extern` `FunctionRow`, `TypeRow`, `EffectRow`, `RuntimeEntry` and the `table!` macro's `ALL`/`row`.
- Not run: any link on aarch64 Linux, macOS or Windows; the repository's test suite; build-time measurement of H-5.

## 10. Conformance criteria

- **G-S1-1** Every symbol of a module-defined function MUST be `names::symbol(name)`; nothing else MUST build such a string; two names MUST NOT share a symbol in one `State`; module data MUST have no symbol except the AOT root `eml_app`.
  - Why: one map is the whole escaping contract; a clash must fail, not bind; data names are not link-level facts.
  - Applies to: `eml_native`, both hosts. Not imports.
  - How to check: design - no other name scheme appears; code - source scan: `declare_function` with a non-import linkage only takes `names::symbol(..)`; `grep -rn 'declare_data(' crates/eml_native/src` prints nothing; the `SymbolClash` test; U9's `symbols` test.
- **G-S1-2** The lowering MUST NOT learn its host beyond `Module` and `Imports`.
  - Why: two hosts of one lowering.
  - Applies to: `eml_native`; a third fact needs a new `Imports`-level decision in the spec.
  - How to check: design - no parameter naming JIT/AOT/format/triple; code - `eml_native/src` has no `cranelift_jit`, `cranelift_object`, `cranelift_native`, `triple()`, `binary_format`.
- **G-S1-3** `App`, `Image` and their tables MUST have exactly one producer, `eml_native::image::emit`.
  - Why: the runtime trusts them.
  - Applies to: both hosts (under A3).
  - How to check: design - hosts only declare the root; code - the source-scan test `image::one_producer` (`crates/eml_native/tests`, beside `placement.rs`): in `crates/eml_native/src`, `crates/eml_jit/src` and `crates/eml_aot/src`, every occurrence of `<T> {` for T in `App`, `Image`, `Doors`, `DoorRow`, `FnRow`, `SiteRow`, `DatumRow`, `MaskRow`, `PapRow`, `CodeRow`, `CRow` is on a line where `let ` precedes it (a destructuring pattern, the form H-1 prescribes for the writers and the walk) and is in `image.rs` or `walk.rs`; anything else, in particular a struct literal, fails. `eml_runtime`'s own sources and tests are outside the scan (`Doors::entrances`, the hand-built `App` of runtime.md U7).
- **G-S1-4** An AOT object MUST reference the runtime only by `Entry.symbol` names of non-audit rows and `eml_abi_<ID>`, and the runtime MUST read the object only through `eml_app`.
  - Why: that pair is the contract the ID covers.
  - Applies to: `eml_aot`, S2's start.
  - How to check: design - no other shared symbol; code - U9's `symbols` test; the `extern "C"` block of `eml_rtlib` declares one static (`grep -c 'extern "C"' crates/eml_rtlib/src/lib.rs` prints 2: that block and `fn main`, S2 D-S2-1).
- **G-S1-5** Entry names MUST come from the `entries!` row; exports MUST be the `Fast` instance of the non-audit rows of the 17 chained tables and nothing else, without `#[used]`; no entry row MUST be `cfg`-gated.
  - Why: single source; dead-strip; no checked or audit symbols in apps; one ID for every variant.
  - Applies to: `eml_runtime`.
  - How to check: design - no hand-written `export_name`/`no_mangle` besides `MARK` and S2's `main`; code - `grep -rln 'no_mangle\|export_name' crates/eml_{rtlib,runtime,sched,io,heap,steps,prof,cabi,extern,tls,gui}/src` lists exactly `eml_rtlib/src/lib.rs` (`main`), `eml_runtime/src/entries.rs` (the macro), `eml_runtime/src/abi.rs` (`MARK`), `eml_prof/src/sys.rs` (the SIGPROF handler), `eml_heap/src/trust.rs` (a string in a lint list) [S2 D-S2-1]; grep `cfg(` in the table files finds only test cfgs.
- **G-S1-6** `eml_aot` MUST lower with `checked: false` and MUST NOT detect the build machine's CPU.
  - Why: roadmap symbol tests; reproducible apps.
  - Applies to: `eml_aot`.
  - How to check: design - target facts come from D-S1-18's table; code - no `cranelift_native`, no `is_*_feature_detected` in `eml_aot`.
- **G-S1-7** `eml_native` and `eml_aot` MUST be `#![forbid(unsafe_code)]`. Machine code MUST become executable in the compiler's process only when an engine generates it there from a `&Trusted`; a function that makes code from stored bytes (an object file, a cache entry, a built app) executable in the compiler's process MUST be an `unsafe fn` whose promise is that the bytes are the unmodified output of this build of eml's code generator for a `Trusted` program, for this build's runtime ABI. Exception: the libraries named by a program's C declarations, which R-13 covers (`Linker::link` stays safe).
  - Why: emitting runs nothing; stored bytes have no type that vouches for them; every in-process path to executable eml code passes through `Trusted`.
  - Applies to: all crates. After this stage no function falls under the second sentence; `eml_jit` is the only crate that could host one.
  - How to check: design - no in-process loading of built artifacts (built apps run as child processes); code - the two `forbid` lines; the rule is in lir.md 「エンジンの約束」; review of any new `mmap`/`dlopen`/JIT-from-bytes in `eml_jit`.
- **G-S1-8** Every layout, offset, constant, entry row or extern row that generated code, the emitter or the passes that shape generated code depend on MUST be in `abi::text()`, written mechanically (from `offset_of!`/`size_of`, the constant itself, or an exhaustive destructuring of the table row).
  - Why: the ID is only as good as its text; the roadmap names the extern word ABI as part of the identity.
  - Applies to: `eml_heap` items `mem.rs` imports; the `repr(C)` types of `image.rs` and every other type the emitter writes (`eml_cabi::CCall`); `image`/`enter` constants `eml_native` imports; the entry table; the `eml_extern` function, type, effect and runtime-entry tables; the workspace version.
  - How to check: design - a new shared item names its `text()` line; code - the scan test `abi::the_text_names_every_shared_item`; `abi.rs` destructures `FunctionRow`, `TypeRow`, `Address`, `EffectRow` without `..`; `abi::tests::the_id_is_the_hash_of_the_text` in the configurations D-S1-12 lists.
- **G-S1-9** A change that `text()` cannot see MUST bump `abi::REVISION`: a thunk's signature, the `tail` convention, a flag of `abi::isa`'s shared row, the meaning of a slot kind or an image field, or what an entry's body does to its arguments beyond what its extern row states.
  - Why: H-4; these are the facts no table dumps.
  - Applies to: `eml_runtime`, `eml_native`.
  - How to check: review; the commit touches `REVISION` and the ID literal.
- **G-S1-10** Generated code MUST name a C function only by its C symbol, with the declaring item's signature at each call, and MUST NOT take the address of an import (`func_addr`, `symbol_value`).
  - Why: link-time binding on every format without a GOT.
  - Applies to: `eml_native`. Not data: `d:` slots, `CRow`, `App.abi`. A C symbol that fails `eml_extern::c_symbol` MUST be refused by `eml_hir` (diagnostic) and by `eml_native::program` (`Failure::CSymbol`).
  - How to check: design - an import's address appears only as a data relocation; code - U9's `relocations` test; the CLIF tests of handle creation.
- **G-S1-11** An object MUST define no `Export`/`Preemptible` symbol and MUST carry no linker directive or library name.
  - Why: an app exports nothing; the link line is S3's.
  - Applies to: `eml_aot`.
  - How to check: U9's `symbols` test.
- **G-S1-12** A `Linked` object MUST have no GOT relocation, and in code sections only PC-relative and branch relocations.
  - Why: position-independent without PIC mode; COFF has no GOT; no text relocation under PIE.
  - Applies to: `eml_aot`, and any lowering change that adds a reference form.
  - How to check: design - a new reference names its relocation; code - U9's `relocations` test.

## Requirements on other designs

- **S2-1** The start reads the object exactly as D-S1-8 says (`eml_app: eml_runtime::image::App`; `Loads::one(&eml_app.image)`; `eml_app.doors.entrances(..)`; `argv` of `eml_app.doors.argv` words; the `ptr::eq` on `abi::MARK`), calls `run::<Fast>` once per process, and its `unsafe` block states H-3. `App`, `Doors`, `DoorRow` and `eml_runtime::abi` are written in U3/U4 of this design; S2's `process::run_app` depends on U3.
- **S2-2** The library build keeps the exported entries and `eml_abi_<ID>` global and unrenamed, adds no `#[used]`, and nothing in `eml_rtlib`, `process` or the run path names `entries::<Fast>()`.
- **S2-3** The library's CPU baseline is at or below D-S1-18's row and its macOS deployment target is 11.0.
- **S2-4** The profiling twin has the same `abi::ID` (the ID test runs under `--config .cargo/prof.toml`); whether it is shipped does not matter to this design.
- **S2-5 (the variants; closed).** Four variants are decided and A-S2-1 is withdrawn, on the measurement of section 9: with exported entries, an app linked against a `tls` library keeps aws-lc's constructor and what it reaches on ELF. The general rule stays as the reason dead-strip is never used to remove feature code (S2 G-S2-7): an unreferenced wrapper *and its callees* vanish only if (1) the wrapper is its own section, atom or COMDAT, (2) nothing roots it (`#[used]`, an export option of the linker, Rust code naming the entry table), and (3) every archive member its code reaches has no GC root of its own (constructor or destructor sections, retain flags, on COFF any non-COMDAT section [I]). In the `base` and `gui` libraries the Tls rows exist with bodies that reach no TLS code (0 `aws_lc`, 0 `rustls` [V]); no entry row is `cfg`-gated (G-S1-5).
- **S2-6** (met by S2's L-1) A test pins the library's defined, unmangled global symbols per variant to: `main`, the exported entries, `eml_abi_<ID>`, `rust_eh_personality`, compiler-builtins (`__*`), LTO's `anon.*`, in the profiling build `eml_prof_on_sigprof`, and what the feature's C code brings (`aws_lc_0_*`, the Qt shim). D-S1-10 reserves `main`, `eml_*`, `eml$*`, `rust_eh_*`, `__rust_*` of this list; the rest (`__*` builtins, `anon.*`, the feature's C names) is D-S1-10's stated limit (1); a new name outside the list is a decision.
- **S3-1** The link line is S3's D-S3-8; this design needs from it: the object before the library, dead-strip on, no option that exports symbols. PIE is fine (G-S1-12). No stripping is needed or harmful; `NOICF` is not needed by this design.
- **S3-2** No mapping of linker output is asked for. The manifest's `abi` line is `eml_runtime::abi::ID` (16 hex digits); `nix/runtime.sh` can read it from the built archive as the match of `eml_abi_[0-9a-f]{16}` (the name is ASCII in the archive on all three formats), which states the library's truth; `eml build` compares it with its own `abi::ID`. When the comparison is skipped or wrong, the linker's own message names the undefined `eml_abi_<id>`; build.md says what that means.
- **S3-3** `eml_aot::object(&Trusted) -> Result<Object, BuildError>` is AS1's function (safe, host target only, callable through the lib API). `Target::HOST` should be derived from `eml_aot::TRIPLE` so that there is one `cfg` table; `TRIPLE == None` is S3's "not supported on this machine". Properties AS1 asks: position-independent (by G-S1-12, not by a PIC flag), `.note.GNU-stack` [V], Mach-O minos 11.0, C functions by their C symbol names.
- **S3-4** On aarch64 Linux the linker must insert range thunks (lld and GNU ld do [I]).
- **S3-5** Library arguments come from S3's `library_args`; A1 makes `eml run` use the same order of first appearance. `eml build` never calls `Linker::link` (S3 G-S3-2).
- **S3-6** App-level symbol tests follow D-S1-4's assertion rules: strip Mach-O's leading `_` before any pattern; absence of entries by address only (the subset test `{eml_x_* defined in the app} ⊆ {eml_x_* undefined in the object}` fails by name because of merged identical bodies [V]); no `eml_x_Tls`/`eml_x_Gui` name pattern for absence; `aws_lc`, `rustls`, `Checked`, `eml_rt_audit_` and toolkit names by name. The address assertion runs on the targets where K-B showed the drop.
- **S3-7** CI runs the end-to-end tests on all four targets, since no ordinary test links.

