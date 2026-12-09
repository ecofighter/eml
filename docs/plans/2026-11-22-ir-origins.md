# Stage ir-origins: every IR statement carries where it came from, and native code can say so

- Created: 2026-12-10 (replaces the design-level plan of 2026-11-22 in the same file).
- Base: main @ 6efc662c (`Merge branch 'plan/sched-end'`). Every `path:line` below describes this commit.
- Status: plan finalized after review and approved by the user on 2026-12-10 with every default of section 10 (U-1 merge, U-6 no exception assumed, U-7 add the variant) and the guideline amendments of Appendix F.
- Appendix directory: `docs/plans/2026-11-22-profiler/`, shared with `native-prof` (planned together). IO-S commits it reduced to `sampler.md`, which is `native-prof`'s; this plan reads nothing in it, and the Close of `native-prof` deletes it. `docs/plans/2026-11-17-runtime/` is deleted by IO-S; what this plan needs from it is restated in Appendix C.
- Notation: [V: how] verified during planning; [I] inferred. `<dev>` is `nix --extra-experimental-features 'nix-command flakes' develop -c`. All commands run from the repository root, one at a time. `<first>` is the parent of a unit's first commit (recorded in its commit message). `<base>` is 6efc662c. Use `command ls`. IDs: G-n conformance criteria (5.1), D-n decisions, O-n origin invariants, R-keep.. pass rules, IO-n units, CP-n checkpoints, K1/K2/K3-n the test-change ledger (Appendix A), F-n frozen-crate edits (6.1), U-n and R-n open items and risks (10).
- Branch: `plan/ir-origins`, created from 6efc662c by IO-S. One commit per unit.
- Execution decisions (the user's standing decisions; approving this plan confirms them for this stage):
  1. Frozen crates may be edited where a unit needs it; each edit is a row of 6.1 and is named in the commit message. This stage plans one (F-1).
  2. Units may split into several commits, and the commit limit may grow, instead of stopping.
  3. Fable advice and rulings are pre-authorized for the items of D-19.
  4. Pushing `plan/ir-origins` at the checkpoints is allowed; pushing to or merging into `main` is always asked.
  5. Where this plan says "the user chooses", stop and wait.

## 1. Goal and success criteria

- Goal: every statement and terminator of Core IR and LIR carries an origin (a source position and an inline scope); every pass keeps it by a stated rule; the verifiers check it; the position a runtime error reports is the failing statement's origin; and native code, when the run's configuration asks, produces per load a self-contained table from code offsets to (frames of source functions and positions, the role of the instruction, the runtime entry or C function a call enters). No program's behaviour changes, no generated code changes, and no default-printer snapshot changes.
- Success criteria:
  - S-1: G-1..G-16 (5.1) hold at the Close; each unit's completion criteria held at its commit; CP-1..CP-3 passed.
  - S-2: every snapshot printed with the default printers and every CLIF pin is byte-identical to the base; the only expected-value changes are K2-1 and K2-2.
  - S-3: O-1..O-3 hold after every pass over the whole test suite in debug builds; O-4 after translate; O-5 on every load with origins in debug builds, and on the 50 bench programs in both modes (G-o5).
  - S-4: through `NativeMachine::origins()`: a user lambda inlined into a std copy resolves to frames [lambda source at its line, …, the root]; a clause expanded at a `perform` resolves to a `Clause` source under the performing line; a continuation function (`f$kN`, `f{H}$hN`) and an `$owned` copy have the root source of `f`; a `dup` has role `Rc`; an allocation call has role `Alloc` and callee `Entry("eml_rt_alloc_data")`.
  - S-5: `<dev> bash bench/run-gate.sh 6efc662c` exits 0 at the Close (G-gate). The encoded tables are at most 0.6 x the code bytes on every bench program (code bytes: all code the load emits, helpers included, the sum of `machine.symbols()` sizes; amended 2026-12-10, since a self-contained table carries a fixed string table that alone exceeds 0.6 x the program functions of `empty`).
  - S-6: docs/spec holds the rules (D-21); the roadmap's `ir-origins` entry is gone; this plan file is deleted (the `native-prof` plan and the shared directory stay).

## 2. Scope

- In:
  - `eml_lir`: `At`, `ScopeId`, `SourceId`, `Scope`, `Source`, `SourceKind`, `Span`; `Stmt { at, kind: StmtKind }`, `Term { at, kind: TermKind }`; `LirFn.scopes`, `Program.sources`; the module `origins` (the check, `graft`, `compact`, the digest); the origins mode of the text form; `Rhs::Extern.at` and `Call::Par.at` removed; the six passes and `variants.rs`.
  - `eml_core_ir`: the same wrapper types for its own `Stmt`/`Term`, `CoreFn.scopes`, `Program.sources`; `FnBuilder`'s current origin; translate; every sub-pass of optimize; EP; `to_lir`; its text form and verifiers; O-4.
  - `eml_native`: the adaptation; `lower/origin.rs`; roles; `origins.rs` (`Origins` and its reader); `NativeMachine::origins`, `NativeSession::origins`; the digest in the debug comparison; the debug check of O-5.
  - `eml_sched` (frozen; F-1): `RunConfig.origins` and `with_origins`.
  - `eml_cli`, `eml_test_support` and tests: the adaptation; new tests.
  - Documents: D-21.
- Out:
  - Any sampler, profile file, CLI flag, `eml prof` (`native-prof`). No CLI flag sets `RunConfig.origins` in this stage; the cost of building tables is `native-prof`'s bound.
  - Backtraces in runtime errors, and whether tables are always built (`native-backtrace`). DWARF (「AOTのデバッグ情報」).
  - `Image`, `FnRow`, `SiteRow`, `Loads`, `eml_runtime`, `eml_heap`, `eml_steps`, `eml_io`: no change.
  - Marks for tail-call targets and continuation functions (U-4).

## 3. Background (facts at the base)

- B-1 Positions exist only as `at: Option<Loc>` on `Rhs::Extern` and `Call::Par` in both IRs [V: crates/eml_lir/src/lib.rs:530, :745, `Loc` :1158; crates/eml_core_ir/src/lib.rs:405, :552]. `Stmt` and `Term` are plain enums [V: eml_lir lib.rs:193, :260, :411].
- B-2 Translate sets `at` from `Translator::loc(expr)` (the start of the callee's range) [V: translate/mod.rs:842-851; expr.rs:214, :459, :1246, :1279]. The `at: None` externs: expr.rs:1184 (inside `synthesized`), derive.rs:226, :355, :588, display.rs:464, :477, program.rs:738, :820, :890 (all in generated functions), and program.rs:62 (`FnBuilder::concat`, called from user functions; `StrConcat` is `Purity::Pure` and so has no fault site) [V]. A reference to an extern used as a value gets a wrapper `<outer>$externN` whose `extern` statement carries the reference's position [V: expr.rs:209-217; program.rs:536-545].
- B-3 All statements of translate and of EP's helpers go through `FnBuilder::{emit, bind, terminate}`; the builder itself makes terminators in `branch_bool` (:89), `place` (:193, the jumps of a label's pending blocks) and `finish` (:235-256, a jump into a forwarding block becomes a `return`) [V: crates/eml_core_ir/src/builder.rs].
- B-4 Pass order: translate, optimize (`direct::lifted`, `specialize`, `handlers`, `fuse`, `direct::type_direct_only`, `retain_reachable`, with `recompute_yields` between), evidence, `to_lir`, then boxing, flatten, contract, borrow, perceus, reuse [V: optimize/mod.rs:21-37; the two `pipeline.rs`]. Debug builds verify after every pass. `Trusted::new` runs the verifier in every build [V: trusted.rs:22-26]; every LIR verifier entry goes through `verify_at` [V: verify.rs:45-63].
- B-5 The only code that copies statements from one function into another is `optimize::blocks::Renamer::{stmt, term}` (blocks.rs:291-330), used by `fuse/inline.rs` `copy_body` (:358) and `handlers/piece.rs` `clause_blocks` (:202) [V: `grep -rn 'Renamer' crates/eml_core_ir/src`]. Every other copy makes a new function from one function (clones and cut-outs).
- B-6 Native lowering: `function::lower` walks blocks and statements [V: lower/function.rs:22-54]; a faulting statement adds a `SiteRow` through `FnLower::site(at)` [V: lower/unwind.rs:173-187]. `Definer::settle` takes the CLIF text before `define_function`, hashes it, and for a known symbol compares the hash [V: lower/mod.rs:211-255]. `clif()` already clones the function [V: lower/mod.rs:456-472].
- B-7 Cranelift 0.138.1: `FunctionBuilder::set_srcloc` [V: cranelift-frontend frontend.rs:339]; `FunctionStencil.srclocs` is a public field [V: cranelift-codegen ir/function.rs:186]; `Function::display` prints a non-default location and widens the indent [V: write.rs:259-261, :346-348]; `compiled_code().buffer.get_srclocs_sorted()` [V: machinst/buffer.rs:1936; used in the prototype].
- B-8 Planning prototype [V: scratch copy of the base; a counter-valued `set_srcloc` before every statement and terminator in `function::lower` under an environment variable, a hash of `code_buffer()` printed in `settle`, `shown.srclocs.clear()` in `clif()`]: (a) `eml run --load-only` with and without `--debug-heap` on all 50 `bench/*.em`: the (symbol, code hash, size) lists are equal with and without locations in all 100 loads, 1,822 definitions; (b) `cargo test -p eml_native` with locations on: 648 passed, 0 failed (the 45 CLIF pins and `append.rs`'s `CodeMismatch` tests included); (c) range rows per code byte: nbody 1,575 / 37,317, rbtree 718 / 13,940.
- B-9 One load defines program functions and helpers (`eml$raise`, closure entries, `eml$apply$<m>`, `eml$pap$<r>`, thunks); each becomes a `Symbol { name, address, size }`, and `symbols` only grows [V: jit.rs:745-830, :1181]. `NativeSession::extend` appends to the session's one machine [V: session.rs:42-62].
- B-10 `RunConfig` is `#[non_exhaustive]` with `with_*` builders and carries `load_only`, which only `eml_native` reads [V: crates/eml_sched/src/config.rs:171-227; jit.rs:1602].
- B-11 Text form: `pretty` prints no position; `pretty_with_positions` adds ` @"path":l:c` after `extern` and `par`; `parse` reads it [V: crates/eml_lir/src/syntax.rs:1178-1200, :2014-2022]. Test inputs with such trailers: crates/eml_native/tests/{abort,append,clif,programs,rows}.rs, crates/eml_lir/tests/{text,verify}.rs, crates/eml_core_ir/tests/{text,lowering,translate}.rs. `common::read_back` compares printed text and re-verifies; no test compares two `Program` values across a text round trip [V: grep over the four crates' tests].
- B-12 The gate: `bench/run.sh`'s whole-process instruction count includes the load; `bench/run-gate.sh BASE` fails when a row's median exceeds +0.5 % [V: docs/implementation/benchmarks.md 「計り方」 text at :184]. Load breakdown on the base's release binary [V: callgrind, `eml run --load-only --workers 1`]: `fib` 24.79 M in all, `Session::lower` (both IR pipelines) 3.50 M, `NativeMachine::write` 3.11 M, the front end the rest; `rbtree` 63.66 M, `Session::lower` 4.19 M (Core pipeline 3.88 M, `Trusted::new` 0.88 M), `NativeMachine::write` 33.62 M. Whole process: `fib` 37.48 M, `rbtree` 93.47 M [V: benchmarks.md:280, :301]. So the gate leaves the IR pipelines about +5.4 % on `fib` and +11 % on `rbtree`.
- B-13 Counts for the adaptation [V: `grep -rho`]: `Stmt::` tokens: eml_lir src 196 / tests 47, eml_core_ir src 169 / tests 30, eml_native src 33 / tests 1, eml_cli tests 2. `Term::`: eml_lir 119 / 12, eml_core_ir 150 / 4, eml_native 10, eml_cli tests 2.

## 4. Prerequisites

| Needed | For | How to check | If missing |
|---|---|---|---|
| Work tree clean at 6efc662c | IO-S | `git status --short` → no output; `git rev-parse HEAD` → `6efc662c…` | stop; if main moved, re-check section 3's lines |
| Merged `plan/*` branches deleted (the orchestrator does this before the Start); no other stage in flight | the wide diff of IO-1, IO-2 | `git branch --list 'plan/*' --no-merged main` → no output | finish or rebase the other stage first |
| The dev shell with valgrind | G-gate | `<dev> valgrind --version` → prints a version | the gate steps move to a machine that has it |
| Cranelift 0.138.x | D-15 | `grep -n 'cranelift-codegen' Cargo.toml` → `0.138` | re-check B-7 against the new version before IO-9 |
| `docs/plans/2026-11-22-ir-origins.md`, `2026-11-22-native-prof.md`, `2026-11-22-profiler/` and `2026-11-17-runtime/` exist | IO-S rewrites, reduces and deletes them | `command ls docs/plans` | stop |
| The refreshed `native-prof` plan text and its `sampler.md` are final and at hand (the orchestrator supplies them), and the audit of `2026-11-17-runtime/` found nothing that lives only there | IO-S installs them | the orchestrator's go-ahead names the two files | stop. The audit (done in planning) found four items living only there; Appendix E carries them into the roadmap |

## 5. Decisions

### 5.1 Long-term guidelines (changing these requires re-examination)

**D-1 Every statement and terminator has an origin, by type.** `Stmt { at: At, kind: StmtKind }` and `Term { at: At, kind: TermKind }` in both IRs; `At { loc: Option<Loc>, scope: ScopeId }` is `Copy`. A function has `scopes: Vec<Scope>` (never empty; index 0 is the root), `Scope { source: SourceId, parent: Option<At> }`; a program has `sources: Vec<Source>`, `Source { name: String, kind: SourceKind, std: bool, span: Option<Span> }`, `Span { file: u32, start: (u32, u32), end: (u32, u32) }`, `SourceKind { Function, Local(String), Lambda, Handle, Clause(String), Return, Generated }`. The types live in `eml_lir` and both IRs use them.
- G-1 MUST: no statement or terminator of either IR is constructible without an `At`; no other position is on any IR node. Why: one concept, enforced by the compiler. Applies to: eml_lir, eml_core_ir. How to check: `grep -nE '^\s*(pub )?at: Option<Loc>,' crates/eml_lir/src/lib.rs crates/eml_core_ir/src/lib.rs` → no output; `grep -rn 'term_at' crates` → no output.

**D-2 The origin invariants.**
- O-1: every `At.scope` (of statements, terminators and scope parents) indexes the function's `scopes`; `scopes[0].parent` is `None`; every other scope has `parent: Some(p)` with `p.scope` smaller than its own index.
- O-2: every `Scope.source` indexes `Program.sources`; every `Span.file` and every `Loc.file` indexes `Program.files`.
- O-3: an `At` with a position whose scope's source has a span lies in it (`loc.file == span.file`, `start <= (line, column) <= end`). The same for a scope's parent `At` against the parent scope's source. Sources without a span are exempt.
- O-4 (after translate only): in a function whose root source has a span, every statement and terminator has a position.
- O-5: lowering with `RunConfig.origins` gives byte-identical machine code to lowering without.
- G-2 MUST: O-1..O-3 are checked by one function (`eml_lir::origins::check`) on the shared path of every verifier entry of both IRs, so after every pass in debug builds and in `Trusted::new` in every build, from the commit that adds them, with no pass or function exempted. Why: a `Trusted` program's origin indices are in range for the lowering and the tables. How to check: `grep -c 'origins::check' crates/eml_lir/src/verify.rs` → `1`; `grep -c 'origins::check' crates/eml_core_ir/src/verify.rs` → `1`; the `verify::origins_*` tests.
- G-3 MUST: O-4 is its own check, called by `eml_core_ir::pipeline::check` for `Pass::Translate` only (not part of `verify_translated`, which also runs after optimize and on re-parsed default text). How to check: `origins::a_user_function_without_a_position_is_refused`.

**D-3 The pass rules.** A pass obeys, for every statement and terminator it leaves:
- R-keep: moved, rewritten in place, or replaced one for one: it keeps its `At`. A function that is a clone of another clones its `scopes`. A function cut out of another (a continuation, region or join function) takes that function's `scopes` and then drops the scopes none of its statements reach (`origins::compact`; order kept, so O-1 holds). Both keep the root source.
- R-ins: created while the pass processes an existing statement or terminator: it takes that one's `At`. Created at a block's entry before any statement: the `At` of the block's first statement, or of its terminator when the block has no statement.
- R-term: a terminator made from a statement takes the statement's `At`; statements made from a terminator take the terminator's.
- R-inline: copying the body of `g` into `f` at statement `s` appends `g.scopes` to `f.scopes` at offset `k` (`origins::graft`): `g`'s root becomes `Scope { source: g's root source, parent: Some(s.at) }`; every other copied scope and every copied `At` has its scope indices shifted by `k`. Copied statements and terminators otherwise keep their `At` (a callee `return` that becomes a `jump` keeps the `return`'s). Statements and terminators created to enter the body take `s.at`.
- R-new: a function a pass creates that is neither a clone nor cut out of another has `scopes = [root]` whose source D-12 names, and position-less origins `At::unplaced(ScopeId::ROOT)`. Where D-12 says "unplaced", the statement is `At::unplaced(scope)` in the scope named.
- G-4 MUST: every statement-creating site of every pass follows a rule of D-3, as D-12 assigns it; a new site gets its rule in docs/spec in the same commit. MUST NOT: pass code names `At::NONE` (it is for the parser and for tests). Why: an unruled site silently loses attribution; the grep makes "forgot" visible. Applies to: translate, optimize, evidence, `to_lir`, the LIR passes, and every later stage that adds a pass site. How to check: G-none; O-1 and O-3 in debug runs; the per-rule tests of Appendix A.

**D-4 A runtime error's position is the failing statement's origin position.** The lowering takes `SiteRow` from the current statement's `At.loc`. `FnRow.sites`, `SiteRow`, `Image.files` and the runtime's reading of them do not change. Every faulting extern statement keeps the position it has at the base, and none gains one.
- G-5 MUST: every run-fail UI output and every runtime-error assertion is byte-identical to the base; the list of (function, faulting extern, position) over every UI program is identical to the base's (G-fault). MUST NOT: any change under `crates/eml_runtime`, `crates/eml_heap`, `crates/eml_io`, `crates/eml_steps`. How to check: G-std items 3 and 6; G-fault.

**D-5 Text form.** The default printers print no origin and no scope line. `pretty_with_origins` (both crates; replaces `pretty_with_positions`) prints the scope lines of a function and a trailer after each statement and terminator; `parse` reads both. Grammar (the implementer may adjust spelling within G-6):

```
function := <header> "{" scope* block+ "}"
scope    := "scope" "s"N ":" ["std"] kind <string> [span] ["<-" origin]    N counts from 0; s0 has no "<-"
kind     := "function" | "local" <string> | "lambda" | "handle" | "clause" <string> | "return" | "generated"
span     := "@" <path string> ":" L ":" C ".." L ":" C
origin   := "@" [<path string> ":" L ":" C] ["s"N]                        at least one part; no trailer means At::NONE
```

  A statement parsed without a trailer gets `At::NONE` (root scope, no position). A function parsed without scope lines gets `[Scope { source: Generated named as the function, parent: None }]`, and a function whose table is exactly that prints no scope line. A scope line names its source by value, never by index.
- G-6 MUST: (a) the default printers' output is byte-identical to the base for every program; (b) for every program `p`, `pretty_with_origins(parse(pretty_with_origins(p))) == pretty_with_origins(p)` and the re-parsed program passes the same verifier; (c) a text whose only trailers are today's `@"path":l:c` after `extern` and `par` statements parses to those positions and prints back identically in origins mode. Why: existing snapshots and hand-written inputs stay valid; origins are testable as text. How to check: the `text::origins_*` tests of both crates; `common::read_back`; `lowering::every_program_lowers_to_the_same_text` (it prints both IRs in origins mode, so it also pins `to_lir`'s one-to-one copy over every UI program).

**D-6 Origins never change machine code, and a name fixes them.** The lowering reads an `At` for three things only: the point it sets on the builder, the `SiteRow` contents, and the digest of D-18. A function's origins, as a reader observes them (per statement, the chain of frames), are fixed by its name (every inlining, expansion and copy decision is fixed by the name; docs/spec/core-ir.md 「最適化」).
- G-7 MUST: O-5 is checked by the lowering in debug builds (D-17) on every function of every load with origins. MUST: only `crates/eml_native/src/lower/origin.rs` calls `set_srcloc`, and the CLIF dump clears source locations, so CLIF pins and the CLIF hash are the same with and without origins. How to check: `origins::a_load_with_origins_passes_the_code_check`; G-o5; `placement::only_origin_sets_source_locations`; G-snap.
- G-8 MUST: in a debug-build session machine, a function lowered again under a name the machine already has is refused when its origins digest differs (as when its CLIF differs). How to check: `append::a_function_whose_origins_changed_is_refused`, `append::renumbered_files_sources_and_scopes_compare_equal`.

**D-7 Tables are built on request, per load, self-contained.** With `RunConfig.origins == false` the lowering sets no source location and builds nothing. With it, each load (the one `load`, or each `NativeSession::extend`) yields one `eml_native::Origins` holding everything a reader needs. It refers to code only by symbol name and byte offset, and holds only the scopes its points reach.
- G-9 MUST NOT: with `origins == false`, any `set_srcloc` call, any table allocation, any change to `Image`. MUST: `NativeMachine::origins().len()` equals the number of successful loads when `origins` is set and is 0 otherwise; no entry is changed by a later load. How to check: `origins::no_tables_without_the_request`, `session::each_extend_adds_its_own_origins`.

**D-8 The reader interface** (what `native-prof` and later stages read; names are normative, bodies are not):

```rust
// eml_sched (F-1)
impl RunConfig { pub fn with_origins(self, origins: bool) -> RunConfig }      // field `pub origins: bool`, default false

// eml_native
impl NativeMachine { pub fn origins(&self) -> &[Origins] }                    // one per load, in load order
impl NativeSession { pub fn origins(&self) -> &[Origins] }

pub struct Origins { /* private */ }                                           // Clone, Debug
impl Origins {
    pub fn functions(&self) -> impl Iterator<Item = FnOrigins<'_>>;            // program functions this load defined, in definition order
    pub fn function(&self, symbol: &str) -> Option<FnOrigins<'_>>;             // by `Symbol.name`
    pub fn encode(&self) -> Vec<u8>;
    pub fn decode(bytes: &[u8]) -> Result<Origins, Malformed>;
}
pub struct FnOrigins<'a> { /* private */ }                                     // Copy
impl<'a> FnOrigins<'a> {
    pub fn symbol(&self) -> &'a str;
    pub fn root(&self) -> &'a Source;
    pub fn resolve(&self, offset: u32) -> Option<Point<'a>>;                   // byte offset in the function's code
    pub fn rows(&self) -> impl Iterator<Item = (std::ops::Range<u32>, Point<'a>)>;   // ascending, disjoint
}
pub struct Point<'a> { pub role: Role, pub callee: Option<Callee<'a>>, /* private */ }
impl<'a> Point<'a> { pub fn frames(&self) -> impl Iterator<Item = Frame<'a>> } // innermost first, never empty, last is the root scope
pub struct Frame<'a> { pub source: &'a Source, pub at: Option<Position<'a>> }
pub struct Position<'a> { pub path: &'a str, pub line: u32, pub column: u32 }
pub struct Source { pub name: String, pub kind: SourceKind, pub std: bool, pub span: Option<SourceSpan> }   // SourceSpan { path: String, start: (u32, u32), end: (u32, u32) }
#[repr(u8)] pub enum Role { Code = 0, Call = 1, Alloc = 2, Rc = 3, Box = 4, Ev = 5, Yield = 6, Check = 7 }   // + `const fn name()`
pub enum Callee<'a> { Entry(&'a str), C(&'a str), Helper(&'a str) }           // a runtime entry's symbol; a user C function's name; a helper function's `Symbol.name`
```

  - A return address `ra` in a load: find the `Symbol` whose `[address, address + size)` holds `ra - 1` (`NativeMachine::symbols()`, which only grows, in load order); the load that defined it is the one whose `Origins::function(symbol.name)` is `Some`; `resolve(ra - 1 - address)` is the point of the call instruction; `frames()` is the inlined stack, innermost first: frame 0 is (the point's scope's source, the point's position), frame i+1 is (the parent scope's source, the position of the call or `perform` the scope was expanded at). `None` from `function` means a helper (`eml$apply$<m>`, `eml$pap$<r>`, `eml$raise`, a closure entry, a thunk). `None` from `resolve` means a prologue or epilogue instruction.
  - Every call instruction of a program function that returns resolves, at its return address minus one, to a point whose role is `Call` or that has a callee: an eml-to-eml call (direct, `apply`, `clause`, `resume`, and the child applications inside the `par` sequence) has role `Call` and no callee; a call of a runtime entry, the `par` sequence's `eml_rt_fork`, `eml_rt_left` and `eml_rt_join` included (`lower/par.rs` emits them through `call_entry`), has `Callee::Entry`, of a user C function `Callee::C`, of `eml$raise` `Callee::Helper("eml$raise")` under role `Check`. A tail call leaves no return address.
  - `Source.std` is true exactly when the source's declaration is in a standard-library module (D-13); it does not depend on a path, and it is meaningful for sources without a span.
  - A sampled instruction address `pc` resolves at `pc - address`.
  - Symbols and addresses are not in `Origins`; a recorder pairs each load's `Origins` with the symbols that load added.
- G-10 MUST: `Origins` holds no index into the IR, the machine or another load; `decode(encode(o))` equals `o` in every observable (`functions`, `rows`, `frames`); `decode` returns `Err` on any byte string that is not an encoding and never panics; `resolve`, `rows` and `frames` never panic on a decoded value. Why: the profile file is read in another process and may be cut short. How to check: `origins::the_encoding_round_trips`, `origins::every_truncation_is_refused`, `origins::bit_flips_never_panic`.
- G-11 MUST: roles are decided in the lowering (D-16) and are not stored in the IR; `Role`'s numbers and names are fixed. How to check: `origins::the_roles_have_fixed_numbers_and_names`.
- G-15 MUST: every call site Cranelift records for a program function (`compiled_code().buffer.call_sites()`, the return-address offsets) lies, at its offset minus one, in a row whose point has role `Call` or a callee; the lowering checks this in debug builds on every load with origins (D-17) and refuses the load otherwise. Why: a reader that walks return addresses (`native-prof`'s trust rule, backtraces) can tell a call from any other address. Applies to: every lowering that emits a call, now and in later stages. How to check: `origins::every_call_site_resolves_to_a_call_or_a_callee`, `origins::a_raise_call_names_its_helper`; G-o5.
- G-16 MUST: `Source.std` is set by translate from the loader's module origin and by nothing else; a pass that creates a source (R-new) copies it from the function the source is made for, or sets `false` for program-level helpers (D-13). How to check: `origins::std_sources_are_marked`; `origins::a_user_module_named_like_a_std_one_is_not_std`.

**D-9 Placement.** `At`, `Scope`, `Source`, the check, `graft`, `compact` and the digest are `eml_lir`'s (`origins` module). `Origins` and its reader are `eml_native`'s (`origins.rs`), built by `lower/origin.rs`. No crate of the runtime closure gains code except `RunConfig.origins`. No `unsafe` is added.
- G-12 MUST: `<dev> bash nix/crate-graph.sh --check` → exit 0 with the script unchanged (`git diff <base> HEAD --stat -- nix/crate-graph.sh` → no output); `git diff <base> HEAD -- crates | grep -E '^\+.*unsafe (fn|impl|\{)|^\+.*allow\(unsafe_code\)'` → no output.
- G-13 MUST NOT: code or `docs/` outside `docs/plans` cite this plan, its IDs or the stage name. How to check at the Close: `grep -rnE 'ir-origins|IO-[0-9SC]+\b|D-IO' crates docs | grep -v '^docs/plans/'` → no output.
- G-14 MUST: every ordinary test added finishes within 1 s alone; tests go where docs/implementation/testing.md 「テストの置き場所」 puts them; no test-only field, flag, accessor or variant is added. How to check: G-time; `git diff <base> HEAD -- crates | grep -E '^\+.*doc\(hidden\)'` → no output.

Kept in the repository after the Close: docs/spec/lir.md 「出どころ」 (D-1..D-3, D-5), docs/spec/core-ir.md 「位置」 (D-4, translate's rules) and its pass sections, docs/spec/native.md 「出どころの表」 (D-6..D-8, D-16, D-17), docs/spec/lir.md 「追記」 (D-18), CLAUDE.md's invariants (Appendix F's A-1..A-3, written at the Close).

### 5.2 Short-to-mid-term design

**D-10 Helpers (eml_lir).** `ScopeId::ROOT`; `At::NONE`; `At::unplaced(scope)`; `At::at(loc, scope)`; `Stmt::new(at, kind)`, `Term::new(at, kind)`; `Stmt::with(&self, kind)` (same origin). In `origins`: `check`; `graft(host: &mut Vec<Scope>, guest: &[Scope], at: At) -> Shift` with `Shift::apply(At) -> At`; `compact(scopes, every At of the function)`; `digest`.

**D-11 `FnBuilder` (eml_core_ir).** It holds a current `At`; `emit`, `bind` and `terminate` stamp it; `set_at(at) -> At` returns the previous one. A block handed to a label records the current `At` with its pending jump, and `place` gives that `jump` the recorded `At`. `finish`'s `return` that replaces a forwarding `jump` keeps the `jump`'s. Translate sets the position on entering each expression and pattern and restores it on leaving.

**D-12 The rule of every statement-creating site** (functions and lines at the base [V: every construction line listed by script and read; bodies not read in full, AS-6]). Each of IO-3..IO-7 starts by re-listing its files' sites with the command in its Work and matching them to this table. A site with no row: when a rule of D-3 clearly applies, the executor applies it and records the site and rule in the commit message and the spec; when none fits, the unit stops (D-19 item 2).

Translate (IO-2 for the extern and `par` positions, IO-3 for the rest):

| Site | Root source, positions |
|---|---|
| translate/mod.rs `translate` (instance functions, :425), `FnLowering::lower` (:714) | `Function`, named by the HIR function's qualified name without type arguments; span = the smallest HIR range holding every expression and pattern of the body. Every statement and terminator takes the position of the expression or pattern being translated |
| translate/mod.rs `lower_local_functions` (:276-312), lambdas | `Local(name)` or `Lambda`; `Source.name` is the enclosing `Function`'s name; span = the function's or lambda's range |
| translate/expr.rs handle lifting (:781-784): the handle body, `<prefix>$<op>`, `<prefix>$return` | `Handle`, `Clause("<Effect>.<op>")`, `Return`; `Source.name` the enclosing `Function`'s; span = the body's or the clause's range |
| translate/expr.rs `synthesized` (:1092; `$var<N>$<op>`, `$var<N>$return`, :1055-1078, :1135, :1209) | `Generated` named as the function; unplaced |
| translate/expr.rs `extern_wrapper` (:209-217), program.rs `extern_wrapper` (:540): `<outer>$externN` | `Generated`; its `extern` statement has the reference's position (as today), the rest unplaced |
| translate/program.rs `simple` (:399; `$op$…`, `$con$…`), translate/mod.rs `continuation_wrapper` (:769) | `Generated`; unplaced |
| translate/program.rs `extern_call` (:584-620, with the `par` branch :602), `lending_call`, translate/expr.rs `check_index` (:1236), `index` (:1260) | the statement takes the current scope and exactly the position the code passes as `at` today |
| translate/program.rs `blocking_call` (:616-693): `CSubmit`, the `io_wait` call, the `Unpack`, `CTake` | all four take the call's `at` position |
| translate/program.rs `concat` (:58) and every other extern emitted through `bind` without an explicit position | the current `At` (in a user function a position it did not have; these rows are pure and have no fault site, D-4) |
| translate/program.rs `entry` (:709-789; `entry$<name>`, `entry$input$N`, both `EntryCall` forms, `main_value`, the `root_result` extern :738, the show and display calls :870-905) | `Generated`; unplaced |
| translate/program.rs `start` (:791-826; `root$<name>`, `root$input$N`) | `Generated`; unplaced |
| translate/derive.rs `generate` (:65), translate/display.rs `generate` (:46) and `$rest` (:343-374), the `tag$…` and `display$N$M` functions | `Generated`; unplaced |
| translate/pattern.rs (decision trees) | the position of the pattern, or of the `match` when a test serves several patterns |
| builder.rs `branch_bool` (:89), `place` (:193), `finish` (:235-256) | D-11 |

Optimize (IO-3 for `Renamer` and its two callers' scope tables; IO-4 for the rest):

| Site | Rule |
|---|---|
| `direct::lifted`, `direct::type_direct_only`, `recompute_yields`, handlers/touch.rs, tail.rs, liveness.rs | read only, or change `internal`/`split`/`yields` |
| blocks.rs `Renamer::stmt` (:291), `Renamer::term` (:317) | the copier of R-inline: keeps each `At` with the caller's `Shift` applied |
| blocks.rs `empty` (:46), the placeholder blocks of inline.rs (:122, :161) and passing.rs (:392, :448) | a placeholder terminator has `At::unplaced(ROOT)` and is overwritten before the function is left |
| specialize.rs `copy` (:176) | clone of the callee (R-keep) |
| known.rs `rewrite` (:176), `statement` (:276-285), `call` (:310), `emit` (:460) | R-keep: `apply` rewritten to `call`; a wrapper call turned back into its instruction keeps the call's `At` |
| known.rs `closure` (:344), `materialize` (:449) | R-ins with the statement that needs the value |
| known.rs `replace` (:683-729) | R-keep for the replaced statement; an added statement R-ins with it |
| known.rs `drop_unused_closures` (:486), fuse/mod.rs `drop_dead_pure_lets` (:358), fuse/known_con.rs `drop_cons` (:256) | removal only |
| blocks.rs `fold_constant_switches` (:94) | the `jump` keeps the `switch`'s `At` |
| blocks.rs `merge_jumps` (:152, :169) | moved statements and the moved terminator keep theirs |
| fuse/inline.rs `inline_calls` (:115-168), `copy_body` (:358-370) | R-inline with `s` = the call; the `jump` into the body takes `s.at`; a callee `return` made a `jump` keeps its own |
| fuse/known_con.rs `resolve_known` (:165), `split_at_unpacks` (:220-247), `thread_switch` (:405-460), `thread_unpack` (:541-633), `forward` (:661) | a resolved `switch` leaves a `jump` with the `switch`'s `At`; a block split at an `unpack` gets a `jump` with the `unpack`'s; a threaded or forwarded `jump` keeps its own; the `unpack` re-created in a threaded block (:593) takes the original `unpack`'s; moved statements keep theirs |
| fuse/known_con.rs `call_known_closures` (:819-830), `applies_known` (:853) | R-keep (`apply` to `call`) |
| fuse/copies.rs `copy_source` (:394), `build` (:407-510) | clone of the callee's rewritten code (R-keep); the `closure` and `con` re-created at its entry (:489, :510) are unplaced in the root scope |
| fuse/copies.rs `redirect` (:207) | R-keep |
| fuse/mod.rs `placeholder` (:129), `retain_reachable` | a placeholder function has the parser's default table and does not survive the pass; `sources` is not renumbered |

Handler specialisation (IO-3 for `clause_blocks`' scope table; IO-5 for the rest):

| Site | Rule |
|---|---|
| handlers/mod.rs path copies `f{H}`, `round` (:357) | clones of `f` (R-keep); the `handle` statement replaced by the call of the copy keeps its `At` |
| handlers/mod.rs `site_stmts` (:402, :434) | the statements that replace a `handle` or `perform` take its `At` |
| handlers/piece.rs `inline_clause` (:163-176), `clause_blocks` (:202-249) | R-inline with `g` = the clause function, `s` = the `perform`; the `jump` that replaces the clause's `resume` keeps the `resume`'s `At` |
| handlers/piece.rs `clause_with_k` (:288), `clause_with_continuation` (:391-453): `<g>{k}`, `<g>{k}{…}` | clones of `g` (R-keep); statements created inside take the `At` of the statement being rewritten |
| handlers/mod.rs `build_tail` (:949-965), `end` (:1263-1284) | the tail call of a clause copy at a `perform`, the `closure` of the continuation function, a `never` operation's call of the clause, and the `return` made after them take the `perform`'s `At`; the call of the `return` clause at the handle site takes the `handle`'s |
| handlers/mod.rs `region` (:1192) with piece.rs `region` (:56-121): `f{H}$hN`, `f{H}$hjJ` | cut out of `f{H}` (R-keep with `compact`); the `call` and `return` that close a region (:91-95) take the `At` of the statement or terminator the region was cut at |
| handlers/passing.rs `receive` (:140-200), `build` (:294-520), `finish` (:555-634), `build_tuple` (:668-675) | rewritten in place block by block: a rebuilt terminator keeps the original's `At`; state variables, `Returned` tuples, their `unpack`s and the returns and jumps built from them take the `At` of the call, `perform` or terminator they serve |

Evidence passing and `to_lir` (IO-6):

| Site | Rule |
|---|---|
| evidence/split.rs `continuation` (:297): `f$kN`, `f$jJ` | cut out of `f` (R-keep with `compact`) |
| evidence/split.rs `emit` (:366-399), `bind` (:471), `slow_path` (:505-550), evidence/mod.rs `yield_switch` (:170), `dummy` (:189), helpers.rs `yield_dummy` (:288-296) | the yield test, the slow path, the dummy values and the calls of continuation and join functions take the `At` of the call they follow, or of the terminator they replace |
| evidence/handlers.rs `lower` (:131-219) with `bind`, `handle`, `perform`, `masked_call` (:636-744) | the statements that replace `handle`, `perform`, `resume` and `mask` take that statement's `At`; explicit drops R-ins |
| evidence/handlers.rs `into_entry` (:376-513) | in place on the clause function: the statement that replaces the tail `resume` (:454) keeps its `At`, the inserted restore (:461) takes it, the prologue (:490-504) is a block-entry insertion, the new `return` (:467) takes the replaced terminator's |
| evidence/handlers.rs `yielding_entry` (:549-610): `<g>$entry` | R-new with root source = `g`'s root source; unplaced |
| evidence/helpers.rs `id`, `compose`, `prompt`, `resume`, `rewind`, `mask` (:18-222), evidence/mod.rs `reserve` (:138) | R-new with a `Generated` source named as the function; unplaced |
| lowering.rs `stmt` (:73-81), `terminator` (:91-98) | one for one: every `At`, every scope table, `sources` |

LIR (IO-7):

| Site | Rule |
|---|---|
| boxing.rs `convert` (:391-415), `rebind` (:443), `conform` (:231), `stmt` (:565-578), `term` (:657-677) | `box`/`unbox` take the `At` of the statement or terminator being processed |
| boxing.rs `place_field_conversions` (:357) | block-entry insertion |
| boxing.rs `run` (:289), flatten.rs `run` (:136) | the terminator taken out and put back keeps its `At`; the stand-in is a placeholder |
| variants.rs `make` (:63), copy form of `<f>$uniform` (:330) | clone of `f` (R-keep) |
| variants.rs `build` thin form (:319-326), `placeholder` (:357) | R-new with root source = `f`'s root source; unplaced |
| flatten.rs `stmt`, `bind`, `bind_struct`, `bind_never`, `unbox_struct`, `build_box` (:242-570) | every statement that replaces one statement takes its `At` |
| flatten.rs `term` (:591-629) | R-keep; statements created for a terminator take its `At` |
| flatten.rs `remove_unused_reads` (:662-685), contract.rs `remove_dead_lets` (:181) | removal only |
| contract.rs `tail_call` (:62-118) | the `tail` terminator takes the call statement's `At` |
| borrow.rs `build` (:558): `<f>$owned` | clone of `f` (R-keep) |
| borrow.rs `demote` (:710-725) | `let r = call` and `return r` both take the tail call's `At` |
| borrow.rs `reuse_sources` (:505), retargeting (:686) | R-keep |
| perceus.rs `insert_rc`, `stmt` (:324-383), `term` (:463-465), `take` (:548), `discard` (:274-283), `resolve` (:620-648) | `dup`, `decref`, `release` and the lets of `discard` take the `At` of the statement or terminator they are inserted for; at a block's entry, R-ins' second clause |
| reuse.rs `stmt` (:218), `apply` (:567-631) | a statement that gains or becomes a token form keeps its `At`; `drop_token` takes the `At` of the statement it is placed before, or R-ins' second clause |

**D-13 `SourceKind`, names and `std`.** As D-1 and the translate rows. `Source.std` is `module.origin.is_std()` of the module that holds the declaration the source is made from (eml_hir program.rs:37): the function, lambda, handle or clause itself, and for a `Generated` source the declaration it was generated for (a derived instance, a display function, an `$op$`/`$con$` wrapper, an `<outer>$externN` wrapper, a `$var` clause function). `Generated` sources with no declaration behind them (`entry$…`, `root$…`, EP's `id$`, `compose$`, `prompt$`, `resume$`, `rewind$`, `mask$[…]`) have `std: false`; their kind tells a reader what they are. `Source.name` is what a tool shows as the function: for `Function` the qualified name the instance names start with; for the nested kinds the enclosing `Function`'s name; for `Generated` the generated function's own name at creation. Sources are interned by value in `Program.sources`.

**D-14 `RunConfig.origins` (F-1).** `pub origins: bool`, default `false`, `with_origins`. `NativeMachine` reads it where it builds `lower::Lowering` (`jit.rs:707`): `Lowering { checked, origins }`.

**D-15 `lower/origin.rs`.** It owns the function's points and the builder's source location:
- `FnLower::at(at, role)`: called before lowering each statement and terminator, and once before the entry safepoint with `(At::unplaced(ROOT), Role::Check)`; it records the current `At` (which `site()` reads; `site` and the six row lowerings lose their `at` parameter) and, when `origins` is on, interns the point `(at, role, None)` and sets the builder's source location to its index.
- `FnLower::role(role)`: the part changes, the `At` stays.
- `FnLower::calling(callee, |fx| …)`: the closure emits one call instruction under the point `(at, role, Some(callee))`; the previous point is restored after it.
- With `origins` off none of the three touches the builder.
- After `define_function`, `Definer::settle` reads `compiled_code().buffer.get_srclocs_sorted()` and makes the function's rows (offset range to point index); ranges with the default location make no row. `clif()` clears `srclocs` on its clone.
- Helper functions set nothing and have no table.

**D-16 Roles** (the role of the part; `at()` sets the statement's first role, which is the row whose instructions the statement kind names):

| Role | Instructions |
|---|---|
| `Code` | what the statement computes: inline rows (`Lowering::Inline`, `Lowering::Atomic`), arithmetic and comparison `prim`s, `unpack`, field reads, `const`, `return`, `jump`, `switch` |
| `Call` | argument setup and the call of: a direct call, `apply`, `clause`, `resume`, a tail call, `par` (the `eml_rt_fork`/`left`/`join` sequence), a called row (`Lowering::Called`), a C function, `CSubmit`, `CTake` |
| `Alloc` | `con`, `closure`, evidence objects: the entry call and the field stores; token tests and in-place construction |
| `Rc` | `dup`, `decref`, `release` (the inline part and the slow call), `drop_token` |
| `Box` | `box`, `unbox`, `UnboxStruct`, including a box's allocation call |
| `Ev` | evidence lookup, the clause entry read, `evv` swaps, masks (the `prim`s of lower/effects.rs that are not yields) |
| `Yield` | the yield-status test after a call and its landing, continuation construction, `yield_to`, `yield_abort`, the unwind cleanup blocks |
| `Check` | the entry safepoint, the failing branch of an inline row and its `eml$raise` call, the fault-word test after a called row, after `eml_x_c_handle_new` and after `eml_x_c_take`, a C argument's range check and its cold path, and in checked mode every audit and count call |

  Callee: `Callee::Entry(symbol)` on every call that `call_entry` (function.rs:185) or an audit emits; `Callee::C(name)` on a user C function's call; `Callee::Helper("eml$raise")` on the raise call of a failing branch; `None` on eml-to-eml calls, which are always emitted under role `Call`. A call of `eml$apply$<m>` or `eml$pap$<r>` is part of an `apply` and has role `Call`.

**D-17 The debug check of O-5.** In a build with debug assertions, when `origins` is on, `Definer::settle` compiles each function a second time from a clone with `srclocs` cleared and compares the two code buffers and relocation lists; a difference fails the load with a `LoadError` naming the symbol (a new variant). Release builds do not compile twice. The comparing function has a unit test with two differing buffers. From IO-10 on the same place checks G-15: every recorded call site's offset minus one lies in a row whose point has role `Call` or a callee, and the number of recorded call sites equals the number of call instructions (`call`, `call_indirect`, `return_call`, `return_call_indirect`) in the compiled function (amended 2026-12-10); otherwise the load fails with the same kind of error.

**D-18 The cross-load comparison.** `eml_lir::origins::digest(program, function) -> u64` hashes, in order, for each statement and terminator, its frame stack by value: per frame the source (kind, name, `std`, span with its path) and the position (path, line, column). It names no file, source or scope index (a per-scope chain hash makes it linear). In `Definer::settle`, when `known.hashes` is `Some`, a program function's hash is over (CLIF text, digest); helpers hash the CLIF text alone. A mismatch is `Failure::Mismatch` as today. Release builds and one-shot machines compute no digest.

**D-19 Where a Fable ruling is needed (pre-authorized).**
1. The check of D-17 refuses any function (IO-9 on, G-o5, CI).
2. A site of a pass can follow no rule of D-3, or following its row of D-12 breaks O-1..O-3.
3. The digest comparison refuses a function in an existing REPL or session test.
4. Any change that would add `unsafe`, or touch `Image`, `FnRow`, `eml_runtime` or `eml_heap`.

**D-20 Encoding (private to `eml_native::origins`; the default to start from).** One byte of version; a string table; sources (with `std`); per function: symbol, scopes as `(source, parent point + 1)`, points as `(zigzag line delta, column, file, scope, role, callee + 1)`, rows as `(offset delta, length, zigzag point delta)`, all LEB128. `decode` validates every index and that rows are ascending and disjoint, and bounds every count by the bytes that remain before allocating. Any encoding that meets G-10 and the 0.6 bound is acceptable.

**D-21 Documents per unit** (wording given in English here; the unit writes it in Japanese, plain style, no space between Japanese and Latin characters or inline code, following the `natural-japanese` skill on this machine; existing headings are cited with their exact text).

| Unit | Document, section | Content |
|---|---|---|
| IO-S | docs/future/roadmap.md 「段の列」 `ir-origins` and `native-prof`; 「その後の項目」 `native-backtrace`, `prof-tasks`, `prof-aot`, `prof-repl` (new) and the four carried items | Appendix E, verbatim |
| IO-0 | docs/implementation/testing.md 「よく使うコマンド」 | the command that prints the positions of faulting externs and when to compare |
| IO-1 | docs/spec/lir.md new section 「出どころ」 | D-1's types; O-1..O-3; the rules of D-3; the text form |
| IO-1 | docs/spec/lir.md 「LIR の命令」 (:28 and the `extern` bullet), 「実行時エラー」, :248 (`$owned` copies) | `extern` and `par` have no `at`; an error's position is the statement's origin position |
| IO-1 | docs/spec/native.md 「`Image`」 (:158-159), 「巻き戻しの地点」 (:313), 「externの失敗」 (:389) | a site row is the failing statement's origin position |
| IO-1 | docs/implementation/testing.md 「LIR のテキストの形」 | `pretty_with_origins`; the round-trip rule |
| IO-2 | docs/spec/core-ir.md 「位置」; docs/implementation/testing.md 「Core IR のテキストの形」 | every statement and terminator has an origin (cite lir.md 「出どころ」); what position an `extern` or `par` statement has |
| IO-3 | docs/spec/core-ir.md 「位置」, 「インライン化」, 「handler への特殊化」 | the sources translate records; O-4; R-inline at the two copiers |
| IO-4, IO-5 | docs/spec/core-ir.md 「最適化」's subsections (「既知の閉包」, 「複製」, 「融合」, 「既知のコンストラクタ」, 「handler の複製」, 「節の写しの、継続についての複製」) | each sub-pass's rule, beside the transformation |
| IO-6 | docs/spec/core-ir.md 「evidence passing」 (「EP が作る補助の関数」, 「継続の関数」, 「yield の地点」), 「Core IR から LIR への変換」 | EP's rules |
| IO-7 | docs/spec/lir.md 「出どころ」, and one sentence in 「box の挿入」, 「開く」, 「縮約」, 「借用の推論」, 「Perceus」, 「reuse」 | the LIR rules |
| IO-8 | docs/spec/lir.md 「追記」 | the debug comparison covers origins by a digest over frame stacks |
| IO-9 | docs/spec/native.md new section 「出どころの表」; docs/implementation/architecture.md 「`eml_native` の内部」, 「CLI と lib API」; docs/implementation/testing.md 「`eml_native` の検証」 | D-6, D-7, D-8, D-15, D-17; `lower/origin.rs`, `origins.rs`, `RunConfig.origins`, `origins()` |
| IO-10 | docs/spec/native.md 「出どころの表」 | D-16: roles and callees |
| IO-11 | docs/spec/native.md 「出どころの表」; docs/implementation/testing.md 「よく使うコマンド」 | `encode`/`decode` and what `decode` guarantees; the sweep's command |
| IO-C | docs/implementation/status.md, benchmarks.md 「今の数値」, architecture.md, CLAUDE.md (if approved), roadmap.md | the Close |

## 6. Implementation constraints and conventions

- One heavy process at a time (cargo, nextest, valgrind). A command that moves to the background is waited for or stopped before the unit ends.
- TDD: each unit writes its new tests first and sees them fail for the stated reason.
- Code and `docs/` never cite this plan or its IDs. The spec states the invariants and rules in its own words; comments cite spec sections.
- Comments explain why. No hacks to keep tests (G-14). A kind 1 or kind 2 change that Appendix A does not list stops the unit for a plan amendment approved by the user.
- Ad-hoc `.em` runs only under `timeout 20` with an RSS cap, one at a time.
- `verify_scopes` in `eml_lir` is the existing check of variable scopes after boxing; the origin check is `origins::check`.

### 6.1 Frozen-crate edits

| # | Unit | Crate, files | Edit | Reason |
|---|---|---|---|---|
| F-1 | IO-9 | `eml_sched`: `src/config.rs` | `RunConfig.origins`, its default, `with_origins` | D-14; the engine reads it as it reads `load_only` |
| | all | `eml_heap`, `eml_steps`, `eml_io`, `eml_runtime` | none | G-5 |

### 6.2 Test rules and kinds

Kinds follow testing.md 「テストの変更の運用」. Appendix A is the ledger.

## 7. Implementation tasks

| ID | Commit title | Based on | Depends on |
|---|---|---|---|
| IO-S | `Start ir-origins` | all | - |
| IO-0 | `Print the positions of faulting externs` | D-4 | IO-S |
| IO-1 | `Give LIR statements an origin` | D-1, D-2, D-4, D-5, D-10 | IO-0 |
| IO-2 | `Give Core IR statements an origin` | D-1, D-2, D-5, D-11 | IO-1 |
| IO-3 | `Record origins in translate` | D-12 (translate, the copiers), D-13, O-4, R-inline | IO-2, CP-1 |
| IO-4 | `Keep origins through specialize and fuse` | D-3, D-12 | IO-3 |
| IO-5 | `Keep origins through handler specialisation` | D-3, D-12 | IO-4 |
| IO-6 | `Keep origins through evidence passing` | D-3, D-12 | IO-5 |
| IO-7 | `Keep origins through the LIR passes` | D-3, D-12 | IO-6 |
| IO-8 | `Compare origins across loads` | D-18 | IO-7, CP-2 |
| IO-9 | `Build the origin tables in native code` | D-6..D-9, D-14, D-15, D-17 | IO-8 |
| IO-10 | `Give origin points roles and callees` | D-16 | IO-9 |
| IO-11 | `Encode the origin tables` | D-8, D-20 | IO-10 |
| IO-C | `Close ir-origins` | D-21 | IO-11, CP-3 |

Nothing runs in parallel. Gates (each command's expected result is stated):

- **G-std** (every commit):
  1. `<dev> cargo fmt --check` → exit 0
  2. `<dev> cargo clippy --all-targets -- -D warnings` → exit 0
  3. `<dev> env INSTA_UPDATE=no cargo test --workspace -q` → exit 0
  4. `<dev> bash nix/crate-graph.sh --check` → exit 0
  5. `git status --short` → no output
  6. `git diff --stat 6efc662c HEAD -- crates/eml_heap crates/eml_steps crates/eml_io crates/eml_runtime` → no output
- **G-snap** (IO-1..IO-11): `git diff <first> HEAD -- crates/eml_native/tests/clif.rs | grep '^[-+]' | grep -v '^+++\|^---'` → no output. And no expected value is removed: `git diff -U0 <first> HEAD -- 'crates/*/tests' 'crates/*/src' | grep '^-' | grep -v '^---' | grep -E '@r?#*"|^-\s+[^/ ].*\\n"|assert_snapshot|insta::'` → no output, except in IO-3 the lines of K2-1 and K2-2 (`git diff --stat <first> HEAD -- crates/eml_core_ir/tests` there names `translate.rs`, `common/mod.rs`, `origins.rs`, `main.rs` only).
- **G-fault** (IO-1..IO-7, IO-C): `<dev> cargo nextest run -p eml_core_ir --test integration --run-ignored only --no-capture -E 'test(=lowering::faulting_extern_positions)' 2>/dev/null | grep '^fault ' | sha256sum` → the hash in IO-0's commit message.
- **G-none** (IO-7 on): `grep -rn 'At::NONE' crates/eml_core_ir/src/optimize crates/eml_core_ir/src/evidence crates/eml_core_ir/src/translate crates/eml_core_ir/src/lowering.rs crates/eml_core_ir/src/builder.rs crates/eml_lir/src/boxing.rs crates/eml_lir/src/variants.rs crates/eml_lir/src/flatten.rs crates/eml_lir/src/contract.rs crates/eml_lir/src/borrow.rs crates/eml_lir/src/perceus.rs crates/eml_lir/src/reuse.rs | grep -v '/tests.rs:'` → no output.
- **G-time** (every unit that adds tests; `<filter>` is the unit's new tests): `<dev> cargo nextest run -j 1 -E '<filter>' 2>&1 | grep -E 'PASS \[ +[1-9][0-9]*\.[0-9]+s\]'` → no output. And where the unit says so: `<dev> cargo nextest run -p eml_core_ir --test integration --profile timing -j 1 -E 'test(=lowering::every_program_lowers_to_the_same_text)' 2>&1 | grep -cE 'PASS \[ +[0-4]\.[0-9]+s\]'` → `1`.
- **G-gate** (IO-2, IO-3, IO-7, IO-11, IO-C; on a clean tree): `<dev> bash bench/run-gate.sh 6efc662c` → exit 0; its table goes in the commit message (amend the unit's commit message, or record it in the checkpoint's note when the commit is already pushed).
- **G-o5** (IO-9, IO-10, IO-11, IO-C; by hand, dev profile so the check of D-17 runs): `<dev> cargo nextest run -p eml_cli --test integration --run-ignored only --no-capture -E 'test(=bench::origins_do_not_change_the_code)'` → 1 passed; the figures it prints go in the commit message (from IO-11 on, `max table/all code` is at most 0.6; see S-5).

### IO-S: `Start ir-origins`

- Purpose: the first commit of the two stages planned together: this plan, the refreshed `native-prof` plan, the shared appendix directory, the removal of the plans they supersede, the roadmap entries in their new wording, the baseline.
- Targets: `docs/plans/2026-11-22-ir-origins.md` (rewritten); `docs/plans/2026-11-22-native-prof.md` (rewritten with the refreshed plan the orchestrator supplies); `docs/plans/2026-11-22-profiler/`: `sampler.md` added, `design.md` and `prototype.patch` deleted; `docs/plans/2026-11-17-runtime/` deleted; docs/future/roadmap.md.
- Work:
  1. Check every prerequisite of 4; `git switch -c plan/ir-origins 6efc662c`.
  2. Baseline on the base tree: G-std; `<dev> cargo nextest list --workspace 2>/dev/null | wc -l` (recorded in the commit message).
  3. Install the three plan texts; `git rm` the two old files of the profiler directory and the whole runtime directory.
  4. Roadmap: apply Appendix E exactly (the `ir-origins` and `native-prof` entries of 「段の列」; the 「その後の項目」 items it names: `native-backtrace`, `prof-tasks`, `prof-aot`, the new `prof-repl`, and the four items carried from the runtime group's appendix). Nothing else in the roadmap changes.
- Completion criteria: G-std; `command ls docs/plans/2026-11-22-profiler` → `sampler.md` only; `command ls docs/plans | grep -c '2026-11-17-runtime'` → `0`; `git show --name-only --format= HEAD | grep -v '^docs/plans/2026-11-22-ir-origins.md$\|^docs/plans/2026-11-22-native-prof.md$\|^docs/plans/2026-11-22-profiler/\|^docs/plans/2026-11-17-runtime/\|^docs/future/roadmap.md$'` → no output; `grep -rn '2026-11-17-runtime\|profiler/design.md\|prototype.patch' docs crates CLAUDE.md | grep -v '^docs/plans/'` → no output (plans may cite the deleted files by commit); `<dev> cargo test -p eml_cli --test integration citations` → exit 0.
- Test changes: none.
- Left to the implementer: none. The orchestrator does this unit itself (it holds the other stage's texts).
- Pitfalls: the commit message lists the deleted plan files and says that their content is in git history (`git log -- docs/plans/2026-11-17-runtime`) and that the audit found nothing living only there. This unit does not edit the content of the `native-prof` plan or of `sampler.md`.
- Review: Sonnet.

### IO-0: `Print the positions of faulting externs`

- Purpose: the base's list of (program, function, faulting extern, position), so that D-4 is compared, not argued.
- Targets: `crates/eml_core_ir/tests/lowering.rs`; docs/implementation/testing.md 「よく使うコマンド」.
- Work:
  1. Add `#[ignore = "prints the positions of faulting externs; compared by hand when the positions of statements change"] fn faulting_extern_positions()`: for every UI program `every_program_lowers_to_the_same_text` walks, on the final LIR (after `reuse`), for every `extern` statement whose row has `faults` (the predicate the lowering uses, lower/rows.rs:148) and every user C call that can fault, print one line `fault <program path>\t<function name>\t<extern name>\t<path>:<line>:<column>` or `…\t-` when it has no position; lines sorted.
  2. Run G-fault's command without `sha256sum` piped to `wc -l`, then with it; put both values in the commit message.
- Completion criteria: G-std; the command prints the same hash on two runs; `wc -l` is greater than 0.
- Test changes: one new ignored test.
- Left to the implementer: how the test finds a row's `faults` for C functions.
- Pitfalls: the line format is fixed here; IO-1 and IO-2 rewrite the test's body for the new types (kind 3) and must not change a printed byte.
- Review: Sonnet.

### IO-1: `Give LIR statements an origin`

- Purpose: the shared types, the LIR wrappers, the origins text mode and the checks; the extern position moves from the instruction to the statement in LIR. Every origin except those positions is `At::NONE`; nothing observable changes.
- Targets: `crates/eml_lir/src/` (lib.rs, new origins.rs, syntax.rs, text.rs, pretty.rs, verify.rs, check.rs, unwind.rs, liveness.rs, the six passes and variants.rs for the wrapper only), `crates/eml_core_ir/src/lowering.rs` and whatever else in `eml_core_ir` names LIR's `Stmt`/`Term`, `crates/eml_native/src/{jit.rs,lower/*.rs}`, the tests of the three crates and `crates/eml_cli/tests/{ui,scaling}.rs`; documents of D-21.
- Work:
  1. Tests first (new, in `crates/eml_lir/tests/`): `text::origins_round_trip` (scope lines of every kind, with and without `std`, positioned and unplaced trailers on statements and on each terminator form), `text::a_function_without_scope_lines_prints_none`, `text::todays_position_trailers_read_back`, `verify::origins_*` (one rejecting program per clause of O-1, O-2, O-3), `origins::graft_shifts_scopes_and_parents`, `origins::compact_keeps_the_reached_scopes_in_order`.
  2. Add D-1's types and D-10's helpers; `LirFn.scopes`, `Program.sources`; wrap `Stmt` and `Term`; remove `at` from `Rhs::Extern` and `Call::Par`.
  3. Text: the trailer and the scope lines (D-5); `pretty_with_origins` replaces `pretty_with_positions`.
  4. `origins::check` on `verify_at`'s shared path.
  5. Passes and `variants.rs`: compile with the wrapper. A statement or terminator that exists before the pass keeps its `At`; every created one gets `At::NONE` for now. Every function made from another function's statements (`$owned`, the copy form of `$uniform`) clones its `scopes`; every other created function gets the parser's default table.
  6. `to_lir`: an `extern` or `par` statement's `At` is `At::at(loc, ROOT)` from Core IR's `at`; every other `At::NONE`; each function gets the default table.
  7. `eml_native`: match on `.kind`; `FnLower` keeps the current statement's `At` and `site()` reads its position; remove the `at` parameters of `called_row`, `inline_row`, `atomic_row`, `c_row`, `c_submit`, `c_take`.
  8. Documents of D-21 for IO-1.
- Completion criteria: G-std; G-snap; G-fault; G-time with `<filter>` = `test(/origins/)`; `grep -nE '^\s*(pub )?at: Option<Loc>,' crates/eml_lir/src/lib.rs` → no output; `grep -rn 'pretty_with_positions' crates/eml_lir crates/eml_native` → no output; no LIR text input changes: `git diff <first> HEAD -- crates/eml_native/tests crates/eml_lir/tests | grep -E '^-.*@\\?"'` → no output.
- Test changes: K3-1. New tests as step 1.
- Left to the implementer: the spelling of the text form within G-6; helper names beyond D-10; error message wording; how each pass threads the wrapper (a per-pass "current origin" is what IO-7 needs).
- Pitfalls: visitors and matches written without `..` must keep naming every field of the kind; do not add `..` to get through. `unwind.rs` indexes statements by position; the wrapper does not change positions. The trailer of a `switch` comes after its closing brace.
- Review: Sonnet.

### IO-2: `Give Core IR statements an origin`

- Purpose: the same for Core IR; translate keeps positions on exactly the statements that have them today; the first measurement of the wrappers' cost.
- Targets: `crates/eml_core_ir/src/` (lib.rs, builder.rs, text.rs, pretty.rs, verify.rs, lowering.rs, translate/, optimize/, evidence/ for the wrapper), its tests; documents of D-21.
- Work:
  1. Tests first: `text::origins_round_trip` for Core IR, `verify::origins_*` (through `verify_translated` and `verify_evidence`), `builder::a_jump_to_a_label_keeps_the_origin_of_its_block`.
  2. Wrap `Stmt` and `Term`; `CoreFn.scopes`, `Program.sources`; remove `at` from `Rhs::Extern` and `Call::Par`; `pretty_with_origins`.
  3. `FnBuilder` as D-11. Translate: where the code passes `at: Some(loc)` today, the statement is emitted under `At::at(loc, ROOT)`; everywhere else the current origin is `At::NONE`. Functions get the default table.
  4. Optimize and EP: existing statements keep their `At`, created ones get `At::NONE`. Every function made from another function's statements (specialize and fuse copies, path copies, clause copies, region and join functions, continuation functions) clones its `scopes`; every other created function gets the default table.
  5. `to_lir`: one for one (`At`, `scopes`, `sources`).
  6. `origins::check` on the Core verifiers' shared path.
  7. Documents of D-21 for IO-2. Then G-gate.
- Completion criteria: G-std; G-snap; G-fault; G-time with `<filter>` = `package(eml_core_ir) & test(/origins|a_jump_to_a_label/)`; G-1's two greps; `grep -rn 'pretty_with_positions' crates docs | grep -v '^docs/plans/'` → no output; `<dev> cargo nextest run -p eml_core_ir --test integration -E 'test(=translate::every_extern_call_carries_the_position_of_its_callee) | test(=translate::each_reference_to_an_extern_as_a_value_gets_its_own_wrapper) | test(=translate::a_saturated_fork_join_is_a_par_call) | test(=translate::the_file_table_holds_only_the_paths_that_positions_use) | test(=lowering::every_program_lowers_to_the_same_text)'` → 5 passed; G-gate.
- Test changes: K3-2. New tests as step 1.
- Left to the implementer: as IO-1.
- Pitfalls: an inlined `extern` statement keeps its position only if the copier keeps the `At` (it replaces today's copied `at` field); G-fault and the run-fail UI tests catch a loss. `common::read_back` re-parses default text: it must pass without scope lines. If G-gate fails here, R-3 applies before any pass unit starts.
- Checkpoint: CP-1 after this unit.
- Review: Sonnet.

### IO-3: `Record origins in translate`

- Purpose: translate gives every function its root source and every statement of a function written by the user its position; the two cross-function copiers shift scopes in the same commit, so O-3 holds after every pass from here on; O-4; the measurement of the positions' cost.
- Targets: `crates/eml_core_ir/src/translate/*.rs`, `builder.rs`, `pipeline.rs`, the O-4 check; `optimize/blocks.rs` (`Renamer`), `optimize/fuse/inline.rs` (`inline_calls`, `copy_body`), `optimize/handlers/piece.rs` (`inline_clause`, `clause_blocks`); `crates/eml_core_ir/tests/{translate.rs,common/mod.rs,origins.rs (new),main.rs}`; docs/spec/core-ir.md.
- Work:
  1. List the function-creating sites: `grep -n 'FnBuilder::new\|fn synthesized\|fn simple\|fn extern_wrapper\|fn continuation_wrapper' crates/eml_core_ir/src/translate/*.rs`; match each to D-12's translate table.
  2. Tests first (`crates/eml_core_ir/tests/origins.rs`): `translate_gives_every_user_statement_a_position` (a call, a `match`, a lambda, a local function, a `handle` with a clause and a return clause: the origins text); `generated_functions_are_unplaced` (`entry$main`, a derived method, an `$op$` wrapper, `f$extern0` with its one positioned statement); `instances_share_one_source`; `a_user_function_without_a_position_is_refused` (O-4 on a hand-built program); `an_inlined_call_adds_a_scope_under_the_call` (two levels: the inner scope's parent is in the outer scope); `an_expanded_clause_is_a_scope_under_the_perform`; `std_sources_are_marked` (a `Std.List` function, a derived instance of a Prelude type and `entry$main`: true, true, false); `a_user_module_named_like_a_std_one_is_not_std` (a user `List.em` imported beside `Std.List`, through `core_text_files`-style modules).
  3. Sources and root scopes per D-12 and D-13; positions per D-11; O-4 in `pipeline::check` for `Pass::Translate`.
  4. R-inline at the copiers: `Renamer` takes a `Shift` and applies it to every `At` it copies; `inline_calls` and `inline_clause` call `origins::graft` with the call's or the `perform`'s `At` before copying. The statements these two functions create themselves stay `At::NONE` until IO-4 and IO-5 (they have no position, so O-3 exempts them).
  5. Update K2-1 and K2-2. Documents of D-21 for IO-3. Then G-gate.
- Completion criteria: G-std (it runs O-1..O-3 after every pass and O-4 after translate over the whole suite, with no exemption); G-snap with K2-1 and K2-2; G-fault; G-time with `<filter>` = `package(eml_core_ir) & test(/^origins::/)` and its second command; G-gate.
- Test changes: K2-1, K2-2. New tests as step 2.
- Left to the implementer: which HIR range is a source's span, within "it holds every expression and pattern of the body"; the exact position of statements a construct emits for itself (a `match`'s tests, an `if`'s `switch`), within "the construct's own position"; a per-line cache for line and column.
- Pitfalls: restore the position on leaving an expression. A lifted function's positions come from the enclosing body, but its root source is its own, with its own span. `Program.files` now holds every file with a translated function. Why O-3 holds here without the later units: clones and cut-outs carry their function's table since IO-2; the only statements that move between functions go through `Renamer`, shifted in this unit; every statement a pass creates has no position yet.
- Review: Sonnet; the reviewer confirms B-5 still holds (`grep -rn 'Renamer' crates/eml_core_ir/src` names only blocks.rs, inline.rs, piece.rs).

### IO-4: `Keep origins through specialize and fuse`

- Purpose: D-12's optimize table.
- Targets: `crates/eml_core_ir/src/optimize/{specialize,known,blocks}.rs`, `optimize/fuse/{mod,inline,known_con,copies}.rs`; `crates/eml_core_ir/tests/origins.rs`; docs/spec/core-ir.md.
- Work:
  1. List the sites: `grep -n 'At::NONE' <the unit's files>`; match each to D-12 (AS-6's rule for a site without a row).
  2. Tests first (through `core_until(.., Pass::Optimize)` and the origins printer): `a_lambda_inlined_into_a_std_copy_keeps_its_source` (`map (fn x -> x + 1) xs`); `a_copy_has_the_source_of_its_callee`; `a_folded_switch_leaves_a_jump_with_its_origin`; `a_reopened_wrapper_call_keeps_the_calls_origin`; `the_jump_into_an_inlined_body_has_the_calls_origin`.
  3. Implement the rows; replace every `At::NONE` in these files.
  4. Spec per D-21.
- Completion criteria: G-std; G-snap; G-fault; G-time (`<filter>` = the five tests); `grep -n 'At::NONE' crates/eml_core_ir/src/optimize/specialize.rs crates/eml_core_ir/src/optimize/known.rs crates/eml_core_ir/src/optimize/blocks.rs crates/eml_core_ir/src/optimize/fuse/*.rs` → no output.
- Test changes: new tests only.
- Left to the implementer: how a sub-pass carries the current origin.
- Pitfalls: `copy_body` copies terminators too. Unused scopes may remain in a host function after dead code goes; only cut-outs compact.
- Review: Sonnet.

### IO-5: `Keep origins through handler specialisation`

- Purpose: D-12's handlers table.
- Targets: `crates/eml_core_ir/src/optimize/handlers/{mod,piece,passing}.rs`; tests; docs/spec/core-ir.md.
- Work: as IO-4 steps 1, 3, 4, with tests first: `the_jump_that_replaces_a_resume_keeps_its_origin`; `a_region_function_has_its_functions_source_and_only_its_scopes` (`f{H}$hN`, `f{H}$hjJ`; the table is compacted); `state_threading_takes_the_origin_it_serves`; `the_return_clause_call_has_the_handles_origin`; `a_never_operations_clause_call_has_the_performs_origin`.
- Completion criteria: G-std; G-snap; G-fault; G-time; `grep -rn 'At::NONE' crates/eml_core_ir/src/optimize` → no output.
- Test changes: new tests only.
- Left to the implementer: as IO-4.
- Pitfalls: `passing.rs` rebuilds a function block by block; each rebuilt block's terminator is made from the original's (R-keep) or from a statement (R-term). `region` cuts at a statement index: the closing `call`/`return` take the origin of the statement at the cut. `compact` runs after the cut-out's statements are in place.
- Review: Sonnet.

### IO-6: `Keep origins through evidence passing`

- Purpose: D-12's EP table.
- Targets: `crates/eml_core_ir/src/evidence/{mod,split,handlers,helpers}.rs`, `lowering.rs`; tests; docs/spec/core-ir.md.
- Work: as IO-4 steps 1, 3, 4, with tests first (through `Pass::Evidence`): `a_continuation_function_has_its_functions_source_and_only_its_scopes` (`f$kN`, `f$jJ`); `the_yield_test_takes_the_calls_origin`; `a_lowered_perform_keeps_its_origin`; `an_entry_function_is_unplaced_under_its_clauses_source`; `helpers_are_generated` (`prompt$`, `resume$`, a `mask$[…]`).
- Completion criteria: G-std; G-snap; G-fault; G-time; `grep -rn 'At::NONE' crates/eml_core_ir/src/evidence crates/eml_core_ir/src/lowering.rs | grep -v '/tests.rs:'` → no output.
- Test changes: new tests only.
- Left to the implementer: as IO-4.
- Pitfalls: `into_entry` edits a clause in place: its prologue is a block-entry insertion.
- Review: Sonnet.

### IO-7: `Keep origins through the LIR passes`

- Purpose: D-12's LIR table; from here no pass code names `At::NONE`.
- Targets: `crates/eml_lir/src/{boxing,variants,flatten,contract,borrow,perceus,reuse}.rs`; `crates/eml_lir/tests/origins.rs`; docs/spec/lir.md.
- Work: as IO-4 steps 1, 3, 4, with tests first (hand-written LIR with trailers, one pass each, origins printer): `a_conversion_takes_the_origin_of_its_consumer`; `the_copy_form_keeps_origins_and_the_thin_form_is_unplaced`; `the_leaves_of_a_statement_share_its_origin`; `a_tail_call_takes_the_calls_origin`; `an_owned_copy_keeps_origins`; `a_demoted_tail_call_gives_both_statements_its_origin`; `rc_statements_take_the_origin_they_are_inserted_for` (a `dup` before a use, a `decref` after a last use, a drop at a block's entry); `a_drop_token_takes_the_next_origin`.
- Completion criteria: G-std; G-snap; G-fault; G-none; G-time; G-gate.
- Test changes: new tests only.
- Left to the implementer: as IO-4.
- Pitfalls: Perceus inserts both before and after the statement it processes; both take that statement's origin. `reuse.rs::apply` reorders statements: moved ones keep theirs.
- Checkpoint: CP-2 after this unit.
- Review: Sonnet.

### IO-8: `Compare origins across loads`

- Purpose: the digest and the debug comparison (G-8), before any table work, so that AS-4 is tested on every REPL and session test first.
- Targets: `crates/eml_lir/src/origins.rs` (`digest`), `crates/eml_native/src/lower/mod.rs` (`settle`); `crates/eml_lir/tests/origins.rs`, `crates/eml_native/tests/append.rs`; docs/spec/lir.md 「追記」.
- Work:
  1. Tests first: `origins::the_digest_ignores_numbering` (two programs equal up to the order of `files` and `sources`, with scopes appended in a different order and an unused scope in one); `origins::the_digest_sees_a_moved_statement` (one position or one scope parent differs); `append::a_function_whose_origins_changed_is_refused`; `append::renumbered_files_sources_and_scopes_compare_equal` (debug-build session machine, as the existing `CodeMismatch` tests).
  2. `digest` per D-18; `settle` hashes (CLIF text, digest) for program functions when the machine compares.
- Completion criteria: G-std; G-snap; G-none; G-time; `<dev> cargo nextest run -p eml_cli --test integration -E 'test(/^repl::/)'` → exit 0; `<dev> cargo nextest run -p eml_native --test integration -E 'test(/^(session|append)::/)'` → exit 0.
- Test changes: new tests only.
- Left to the implementer: the hasher (deterministic within a process, like `settle`'s).
- Fable: D-19 item 3 if a REPL or session test is refused.
- Review: Sonnet.

### IO-9: `Build the origin tables in native code`

- Purpose: `RunConfig.origins`; one point per statement and terminator; rows; `Origins` and its reader in memory; the debug check of O-5.
- Targets: `crates/eml_sched/src/config.rs` (F-1); `crates/eml_native/src/{lib.rs,jit.rs,session.rs,origins.rs (new)}`, `lower/{origin.rs (new),mod.rs,function.rs}`; `crates/eml_native/tests/{origins.rs (new),placement.rs,session.rs,main.rs}`; `crates/eml_cli/tests/bench.rs`; `crates/eml_cli/tests/surface.rs` if the surface test asks; documents of D-21.
- Work:
  1. Tests first, in `crates/eml_native/tests/origins.rs` unless named otherwise: `no_tables_without_the_request`; `one_origins_per_load`; `a_load_with_origins_passes_the_code_check` (`tests/ir/mask.lir`, `tests/ir/multi_resume.lir` and at least ten inline programs that together contain every `StmtKind`, every `TermKind`, a called row, an inline row, an atomic row, a C call, `par`, `con` with and without a token, `box`/`unbox`, a yielding call and an effect `prim`, in fast and checked mode: each loads with `origins` on, and its `clif(name)` texts equal those of a machine without); `a_statement_resolves_to_its_position_and_scope` (two nested scopes: frames, innermost first); `rows_are_ascending_and_disjoint`; `helpers_have_no_origins`; `only_referenced_scopes_are_kept`; `the_roles_have_fixed_numbers_and_names`; `placement::only_origin_sets_source_locations` (`set_srcloc` occurs in `lower/origin.rs` and nowhere else under `crates/eml_native/src`); `session::each_extend_adds_its_own_origins`; a unit test of D-17's comparing function; in `crates/eml_cli/tests/bench.rs` the ignored `origins_do_not_change_the_code` (each of `PROGRAMS`, both modes, loads with `origins` on in a debug build; it prints per program the rows, the points, the code bytes, the largest scope table of a function and the sum of the scope tables, and at the end the maxima).
  2. F-1; `Lowering.origins`; `lower/origin.rs` with `at()` only: the role of a point is the statement's first role (D-16's table read by statement kind), no callee; rows in `settle`; `jit.rs` builds one `Origins` per load from the rows and points, `program.files`, `program.sources` and each function's `scopes`; `origins()` on the machine and the session; `clif()` clears `srclocs`; D-17's check.
  3. Run G-o5; record its figures.
  4. Documents of D-21 for IO-9.
- Completion criteria: G-std; G-snap; G-none; G-time (`<filter>` = `package(eml_native) & test(/^(origins|placement|session)::/)`); G-o5; `grep -rn 'set_srcloc' crates/eml_native/src | grep -v 'lower/origin.rs'` → no output; `git diff --name-only <first> HEAD -- crates/eml_sched` → `crates/eml_sched/src/config.rs` only.
- Test changes: new tests only; K3-3 if it applies.
- Left to the implementer: the in-memory layout of `Origins`; whether points are interned by a map or by comparing with the last point; private names; how the sweep drives a machine through `eml_test_support`.
- Pitfalls: with `origins` off, `at()` still records the current `At` for `site()`. Point indices go into `SourceLoc::new`; `!0` is the default location and never a point index. Read locations from the compiled code's buffer after `define_function` and before the context is cleared. The second compile of D-17 needs its own `Context`.
- Fable: D-19 item 1 if the check refuses any function.
- Review: Sonnet; the reviewer checks D-6's "three uses of an `At`" by reading every use of the current `At` in `lower/`.

### IO-10: `Give origin points roles and callees`

- Purpose: D-16 at the part level; S-4.
- Targets: `crates/eml_native/src/lower/{origin,function,call,apply,c,par,rc,data,effects,unwind,safepoint,audit,rows}.rs`; `crates/eml_native/tests/origins.rs`; `crates/eml_cli/tests/{origins.rs (new),main.rs}`; docs/spec/native.md 「出どころの表」.
- Work:
  1. Tests first: `a_dup_is_rc`, `an_allocation_is_alloc_with_its_entry`, `a_c_call_names_its_function`, `the_yield_test_is_yield`, `the_entry_safepoint_is_check`, `audits_are_check_in_checked_mode`, `the_failing_branch_of_an_inline_row_is_check`, `a_raise_call_names_its_helper`, `every_call_site_resolves_to_a_call_or_a_callee` (a hand-written program with a direct call, an `apply`, a `clause`, a `resume`, `par`, an entry call, a C call and a failing inline row loads with origins on in both modes; amended 2026-12-10: the per-function equality lives in D-17's debug check, which also compares the number of recorded call sites with the number of call instructions in the compiled function, so the test pins it on every load without a public hook), a unit test of the call-site check with a site under a `Code` point; through the whole pipeline (`crates/eml_cli/tests/origins.rs`, with `eml_test_support`): S-4's four cases on `.em` text.
  2. `FnLower::role` and `FnLower::calling` (D-15) at every part D-16 names; the call-site check of D-17 (G-15); the call-emitting sites are found with `grep -n 'call_entry\|\.ins()\.call\|call_indirect\|return_call' crates/eml_native/src/lower/*.rs`.
  3. G-o5. Documents of D-21 for IO-10.
- Completion criteria: G-std; G-snap; G-none; G-time; G-o5; `grep -rn 'set_srcloc' crates/eml_native/src | grep -v 'lower/origin.rs'` → no output.
- Test changes: new tests only.
- Left to the implementer: the classification of each `Prim` and lowering helper within D-16; a part the table does not name takes the statement's first role.
- Pitfalls: the call-site check is what finds a call emitted under a non-`Call` role without `calling`: fix the site, never the check. `calling` must restore the previous point even when the closure switches blocks. `audit.rs` has two forms: `FnLower::audit`/`count` get role `Check` and restore the role before; the form that lowers helper functions sets nothing.
- Review: Sonnet.

### IO-11: `Encode the origin tables`

- Purpose: `encode`/`decode` (G-10) and the 0.6 bound.
- Targets: `crates/eml_native/src/origins.rs`; `crates/eml_native/tests/origins.rs`; `crates/eml_cli/tests/bench.rs`; documents of D-21.
- Work:
  1. Tests first: `the_encoding_round_trips`, `every_truncation_is_refused` (every prefix of an encoding), `bit_flips_never_panic` (each single-byte change either decodes to a value whose every row resolves and whose frames iterate, or is refused), `a_wrong_version_is_refused`; the sweep also prints `encode().len()` over the code bytes per program and asserts at most 0.6.
  2. `encode`/`decode` per D-20.
  3. G-o5; G-gate. Documents of D-21 for IO-11.
- Completion criteria: G-std; G-snap; G-none; G-time; G-o5 with `max table/all code` at most 0.6; G-gate.
- Test changes: new tests only.
- Left to the implementer: the encoding within G-10 and the bound.
- Pitfalls: keep the program of `bit_flips_never_panic` small so the test stays under 1 s.
- Checkpoint: CP-3 after this unit.
- Review: Sonnet.

### IO-C: `Close ir-origins`

- Purpose: the roadmap's Close, in one commit.
- Work, in the roadmap's order:
  1. `spec/`: no stage name and no "now…, later…" note.
  2. Measure (`eml_lir` and `eml_core_ir` changed): `<dev> bench/scripts.sh` first (a row out of range → a separate `Resize bench rows` commit before this one, and the measurements below are taken after it); then `<dev> bench/run.sh`, `<dev> bench/heap.sh`, `<dev> bench/scripts.sh` on that tree; replace the tables of docs/implementation/benchmarks.md 「今の数値」.
  3. docs/implementation/status.md: origins exist in both IRs; native tables on request; no CLI flag yet.
  4. docs/implementation/architecture.md: the `eml_lir` and `eml_core_ir` sections name the statement types and the `origins` module.
  5. docs/future/roadmap.md: delete the `ir-origins` entry and nothing else of 「段の列」. Where another entry or item names `ir-origins` (in its 前提, or in the prose of its sub-bullets, e.g. `native-backtrace`'s 後に回した理由 and 見直す条件), rewrite that text to name what the stage delivered (the origin tables) instead of the stage, and change nothing else; the `native-prof` entry's wording is otherwise the one IO-S installed. Anything deferred during execution goes to 「その後の項目」 with its two sub-bullets.
  6. docs/overview.md and docs/README.md only where changed.
  7. CLAUDE.md: the amendments A-1..A-3 of Appendix F.
  8. Delete `docs/plans/2026-11-22-ir-origins.md` and nothing else under `docs/plans/`; before that, confirm each of D-1..D-9 is in the document 5.1's last line names. `2026-11-22-native-prof.md` and the shared `2026-11-22-profiler/` stay; the Close of `native-prof` deletes them.
  9. The commit message: what moved where, K2-1 and K2-2 with reasons, K3 scope, the gate's table, the table-size figures, F-1.
- Completion criteria: G-std; G-fault; G-none; G-o5; G-gate (run on IO-11's commit or later, before the benchmark tables are replaced); G-13's grep; G-12's and G-14's greps; `command ls docs/plans | grep -c ir-origins` → `0`; `command ls docs/plans/2026-11-22-profiler` → `sampler.md`; `grep -rn 'ir-origins' docs crates | grep -v '^docs/plans/'` → no output; the overall verification of 9.
- Pitfalls: after the merge, delete `plan/ir-origins` locally and on origin (asked like any push to main).
- Review: Sonnet; a fresh Fable review of the whole stage's diff against G-1..G-16 before the merge, if the user wants it.

## 8. Execution order and checkpoints

Linear: IO-S, IO-0, IO-1, IO-2, CP-1, IO-3, IO-4, IO-5, IO-6, IO-7, CP-2, IO-8, IO-9, IO-10, IO-11, CP-3, IO-C.

| Checkpoint | After | Condition before the next unit |
|---|---|---|
| CP-1 | IO-2 | CI green on all jobs; G-gate recorded |
| CP-2 | IO-7 | CI green on all jobs; G-none; G-gate recorded |
| CP-3 | IO-11 | CI green on all jobs (the debug check of D-17 has run on every target's tests); G-o5 and G-gate recorded |

CP procedure (execution decision 4), one command at a time: `git push -u origin plan/ir-origins`; `gh workflow run ci.yml --ref plan/ir-origins`; `gh run list --branch plan/ir-origins --workflow ci.yml --limit 1 --json databaseId,headSha,status` until `headSha` is `git rev-parse HEAD`; `gh run watch <databaseId> --exit-status` → exit 0. A red job: read `gh run view <databaseId> --log-failed`; a timing flake on a slow runner may get a larger allowance once confirmed to be timing; anything else is fixed in an added commit and the procedure repeats.

## 9. Verification

- Baseline (IO-S, on 6efc662c): G-std passes; the nextest count. IO-0: the fault list's hash.
- Overall (IO-C, on the Close commit): G-std; `<dev> cargo nextest run` → exit 0; `<dev> cargo nextest run --profile timing -j 1` → exit 0; G-fault; G-none; G-o5; G-gate; G-1's, G-12's, G-13's and G-14's greps; `grep -rn 'set_srcloc' crates/eml_native/src | grep -v 'lower/origin.rs'` → no output; CI green on all jobs.
- Manual checks by the user: none expected.

## 10. Risks and unresolved items

| ID | Item | Impact | How / when resolved | Default if unresolved |
|---|---|---|---|---|
| R-1 | A statement-creating site has no row in D-12, or a row's wording does not fit the body | lost attribution | each of IO-3..IO-7 lists sites first | AS-6's rule: apply the D-3 rule that clearly fits and record it; stop only when none fits (D-19 item 2) |
| R-2 | The check of D-17 refuses a function | "origins never change code" is false | IO-9 on, G-o5, CI on other targets | stop; Fable re-examines (the fallback to evaluate: a run with origins executes code compiled with locations and says so) |
| R-3 | G-gate fails (the load grows past the gate) | every run pays | IO-2 (wrappers), IO-3 (positions), IO-7, IO-11 | remedies in order: a per-line cache for line and column in translate; `Loc.line` as a non-zero integer so that `At` is 16 bytes; boxing the largest `StmtKind`/`TermKind` variants so the wrapper adds no padding. If the gate still fails, stop: the user chooses between an exception recorded with the measured table and a redesign (U-6) |
| R-4 | O-3 cannot hold for some translate site (a statement whose position is outside its function's range) | the check fires in IO-3 | IO-3 | that statement is unplaced; if a whole construct is affected, stop for an amendment |
| R-5 | Encoded tables over 0.6 x on a program | file size | G-o5 at IO-11 | drop the separate points of calls without a callee |
| R-6 | The digest comparison refuses a function in a REPL or session test | "a name fixes its origins" fails somewhere | IO-8 | stop; Fable (D-19 item 3); the comparison is never dropped silently |
| R-7 | K2-2's test loses its meaning (the file table now holds every translated function's file) | a test to rewrite | IO-3 | keep it with the new expected table and a rewritten comment; deleting it would be kind 1 |
| R-8 | IO-1 or IO-2 is too large to review as one commit | review quality | at the unit | split by crate directory into commits that each pass G-std |
| R-9 | Scope tables grow large in a function with many inlined calls and many cut-out functions | memory in the compiler; table size | the sweep prints the largest and the total scope tables from IO-9 on | cut-outs compact (D-3) and `Origins` keeps only reached scopes (D-7), so the cost is per reached scope. If the total over a bench program exceeds its statement count, add `compact` at the end of `fuse` and of handler specialisation for every function |
| U-1 | The roadmap entry said the extern position stays as it is; this plan merges it (D-4) | a roadmap sentence changes at IO-S | the user approves the plan | merge |
| U-3 | `Origins` lives in `eml_native`; a runtime reader (`native-backtrace` in a shipped app) would need it lower | a later move | `native-backtrace`'s design | `eml_native` |
| U-4 | Marks for continuation functions ("resumed") and tail-call targets | report wording in `native-prof` | `native-prof`'s design may ask | not provided |
| U-5 | The cost of building tables (load with `origins` on) | unknown until a flag exists | `native-prof` measures it | `native-prof`'s plan carries the bound |
| U-6 | Whether the +0.5 % gate can be met is not measured | the stage may stop at IO-2 or IO-3 | R-3 | no exception is assumed; the user decides with the measured table if the remedies do not suffice |
| U-7 | A new `LoadError` variant for D-17's refusals (code changed by origins; a call site without a call point) | public enum grows | the user approves the plan | add it (debug builds only produce it) |

## Appendix A: Test-change ledger

- K1 (pass/fail): none.
- K2 (expected values):
  - K2-1 (IO-3): the inline snapshots of `crates/eml_core_ir/tests/translate.rs` that print through `common::core_text_with_positions` (renamed): `every_extern_call_carries_the_position_of_its_callee`, `each_reference_to_an_extern_as_a_value_gets_its_own_wrapper`, `a_saturated_fork_join_is_a_par_call`. Reason: the origins printer shows scope lines and the position of every statement and terminator. The `extern` and `par` trailers those tests pin must be unchanged within the new text.
  - K2-2 (IO-3): `translate::the_file_table_holds_only_the_paths_that_positions_use`: the expected `program.files` and its comment. Reason: every translated function's statements now have positions, so more paths enter the table.
- K3 (mechanical, expected values byte-identical):
  - K3-1 (IO-1): tests of `eml_lir`, `eml_native`, `eml_core_ir`, `eml_cli` that construct or match LIR statements or terminators (`Stmt::Let { .. }` becomes `StmtKind::Let { .. }` under `.kind`); `pretty_with_positions` → `pretty_with_origins`; the body of `lowering::faulting_extern_positions`.
  - K3-2 (IO-2): the same for Core IR; `common::core_text_with_positions` renamed.
  - K3-3 (IO-9): `crates/eml_cli/tests/surface.rs` entries, only if the surface test demands entries for the new public items [I: they name no runtime memory].
  - No assertion is weakened: no test compares `Program` values across a text round trip at the base (B-11). If one turns up, changing it is kind 2 and stops the unit.
- New tests: named in the units.

## Appendix B: Fallback rules

- A unit whose completion criteria cannot be met stops; it does not weaken a criterion.
- A kind 1 or unlisted kind 2 change stops the unit for an amendment.
- D-19's items go to Fable; the ruling is recorded as an amendment of this plan in its own commit.

## Appendix C: Settled in planning (do not relitigate)

- Origins on every statement and terminator of both IRs (the user's decision of 2026-11-22; it reversed "positions on LIR calls only").
- The stage order of roadmap 「段の列」.
- Wrapper structs for statements and terminators; no marker statements, no side tables, no roles in the IR.
- One position concept; `SiteRow` and `Image.files` unchanged; tables on request; `Origins` outside `Image`; 8 roles; no function flags; `Source.std`; `Callee::Helper`; the digest over frame stacks; O-5 and the call-site rule as debug checks; the existing run gate.
- The plan layout (the orchestrator's decision): IO-S installs both plans and the shared directory and deletes the superseded plans; each Close deletes only its own plan file; the Close of `native-prof` deletes the shared directory.
- From the runtime group's decisions, the only parts this stage rests on, restated: the entry descriptor's `class` is a fixed `#[repr(u8)]` enum (delivered; `native-prof` maps `Callee::Entry` to it through `eml_runtime::entries`); `lower/audit.rs`'s `FnLower` form emits through the function's builder (delivered [V: audit.rs:190-206]); the task layer's lowerings and the root entries (`root$<name>`, `entry$<name>`, `entry$input$N`) get roles and rules here (D-16, D-12).

## Appendix D: Planning measurements

B-8 (code identity, CLIF pins, row density) and B-12 (load breakdown). The prototype patch is not kept; it is the three hunks B-8 describes.

## Appendix E: The roadmap text (IO-S)

IO-S applies these edits to docs/future/roadmap.md verbatim. E.1 to E.3 come from the two refreshed plans; E.4 carries the four items that the audit of `docs/plans/2026-11-17-runtime/` found living only there (the native-aot build-time fallback and the hosts without an engine, D-NC-6 and 01 §12; the native-inline candidate list, the old D-11; the two top-level-value notes, 01 §15.3). The fifth finding of that audit (process rules: plans in English, the Fable designer/Sonnet review flow, the Fable-limit fallback) lives in the user's standing instructions and is not repository content.

### E.1 「段の列」

Replace the `ir-origins` entry with:

```
- `ir-origins`: Core IRとLIRのどの文と終端にも、出どころを持たせる。出どころは、ソースの位置と、その文が通ってきた展開のスコープである。関数はスコープの木を持ち、プログラムはソースの関数の表を持つ。複製、本体を丸ごと写す変種、継続の関数は、もとの関数と同じソースの関数を保つ。どのパスも、決めた規則で出どころを保つ。動かした文と書き換えた文は出どころを保ち、足した文はそれが仕える文の出どころを取り、展開は呼び出しを親にするスコープを足す。`perform`の地点に節を展開することも展開として扱う。2つのIRのverifierは、パスのたびに出どころを確かめる。位置を持つのは出どころだけである。`extern`と`par`の文が実行時エラーのために持っていた位置は、その文の出どころの位置になり、実行時エラーの表示は変わらない。ネイティブのコードは、求められたときだけ、読み込みごとに「関数のコードのずれから、展開したフレームの並び、命令の役割 (計算、呼び出し、確保、RC、箱、evidence、yield、確かめ)、呼び出しが入るエントリかCの関数へ」の表を作る。表は読み込みごとに閉じていて、バイト列に書いて読み戻せる。出どころは生成したコードを変えない。debugビルドは、表を作る読み込みのたびに、位置を付けずに下ろしたコードと比べてそれを確かめる。IRの既定のテキストの形は出どころを書かないので、既定の形のスナップショットは変わらない。タスクの層が足す下ろし方は役割を持ち、`main`とREPLの入力の根のタスクのエントリの関数を作る箇所は規則を持つ。REPLのdebugビルドは、同じ名前のコードを比べるときに、番号によらない形にした出どころも比べる。プロファイラ、実行時エラーのbacktrace、AOTのデバッグ情報が、この表を読む。前提: なし。設計: [Core IR](../spec/core-ir.md)の「位置」、[Core IR](../spec/core-ir.md)の「最適化」
```

Replace the `native-prof` entry with:

```
- `native-prof`: `eml run --prof FILE`が、LinuxとmacOSで、速いモードのネイティブのrunの時間のプロファイルを記録する。`eml prof report`、`eml prof folded`、`eml prof export`は、それをソースの関数、行、展開したフレーム、役割ごとに、表、畳んだスタック、Firefox ProfilerのJSONで示す。生成したコードはプロファイルを取っても取らなくても同じで、実行系のどのエントリも旗を確かめない。記録するrunだけで始まるsampler専用のスレッドが、emlのコードを動かしているworkerに`SIGPROF`を送る。監視のスレッドは関わらない。ハンドラは自分のスレッドのフレームの鎖を根までたどり、戻り先の番地をworkerごとの輪に書く。ハンドラはlockを取らず、何も確保せず、スレッドローカルを使わず、Cのライブラリの関数を呼ばない。workerは、自分のループが動く間、ハンドラがスタックポインタで引く表に登録される。登録は一度だけ書く記録で、解放しない。測る時間は動いているworkerの実時間で、CPU時間ではない。空いているworker、joinを待つworker、Parkしているworkerは、samplerのスレッドが状態として記録する。実行系は名前を引かない。道具が、コードを読み込んだときにその読み込みの出どころの表と記号をファイルに書くので、途中で終わったrunが残したファイルも読める。samplerは実行系の閉包の中の自分のcrateに置く。スタックの語を読むことはプロファイルの仕様の信頼の一覧の行になり、`eml_heap`もスケジューラの信頼の一覧も変えない。x86_64のLinuxでは、workspaceをフレームポインタ付きでビルドする。Windowsでは`--prof`は使い方の誤りである。`blocking`のCの呼び出しとプールの仕事はサンプルに取らない。前提: `ir-origins`。設計: [ネイティブ化の設計](native.md)の「目的と範囲」
```

### E.2 「その後の項目」: the profiler items

Replace the `prof-tasks` entry's first paragraph (its two sub-bullets stay) with:

```
- `prof-tasks`: タスクの行とスケジューラの手順の地点が、プロファイルに出来事を書く。書くのは、タスクの始まり (番号と、始めた側のスタック)、中断 (スタックと操作)、再開、終わり、`par`のforkとjoin、`blocking`のCの呼び出しとプールの仕事の受け付けと完了である。出来事は普通のコードから、ハンドラが書くのと同じworkerごとの輪に書く。そのため輪には、ハンドラが割り込みうる書き手と、その書き手が書いている間はハンドラにサンプルを飛ばさせる旗が加わる。driverのプールのスレッドもsamplerに自分を登録し、仕事の番号を付けてサンプルに取る。`eml prof report`は、タスクごとと待ちごとの表を持ち、タスクのフレームの上に始めた側のスタックをつなぐ。手順の地点を時刻付きでworkerごとの輪に記録する項目は、ここに入れる。前提: `native-prof`
```

In `prof-windows`, replace the sentence 「監視のスレッドがworkerを止め、スタックの限った範囲を写して、動かし直す。」 with:

```
samplerのスレッドがworkerを止め、スタックの限った範囲を写して、動かし直す。
```

Replace the `prof-aot` entry's first paragraph (its two sub-bullets stay) with:

```
- `prof-aot`: 組んだアプリのプロファイル。`eml build --prof`は、出どころの表と記号をバイナリの隣のファイルに書き、samplerのcrateをリンクして、`EML_PROF`がファイルを名指したらsamplerを始めるアプリを作る。`eml prof report`はその2つを読む。実行系は名前を引かないので、バイナリは記号を除いたままにできる。こうしたアプリの実行系のライブラリは、コンパイラが既定でフレームポインタを残さないターゲットでは、フレームポインタ付きでビルドする。どのアプリにもsamplerを入れるかは、この項目の設計で決める。前提: `native-aot`、`native-prof`
```

Add after `prof-aot`:

```
- `prof-repl`: `eml repl --prof FILE`が、REPLのセッションの時間のプロファイルを記録する。samplerはセッションの間1つで、どの入力のrunにもまたがる。道具は、入力ごとに、その入力の出どころの表と記号から読み込みの記録を1つ書く。報告は`eml run --prof`と同じである。前提: `native-prof`
  - 後に回した理由: セッションの読み込みとrunは、`eml run`とは別のコードが動かし、別のテストを持つ。プログラムのプロファイルは、そのファイルを`eml run --prof`で動かせば取れる。
  - 見直す条件: セッションの中にしかないコードのプロファイルを取りたい人が出たとき。
```

### E.3 「その後の項目」: `native-backtrace`

(`native-backtrace`の文の置き換え) 「表をいつも作るかと、`extern`の文の位置を出どころにまとめるかは、この項目の設計で決める。」を「表をいつも作るかは、この項目の設計で決める。`extern`の文の位置は、`ir-origins`が出どころにまとめる。」にする。

### E.4 Carried from the runtime group's appendix

Append to the `native-aot` entry of 「段の列」, at the end of its 論点 (before 「前提: なし。」):

```
実行系の静的ライブラリのビルドの時間が問題になったら、`eml_runtime`が検査モードのfeatureを宣言し、検査モードのエントリをそのfeatureの下に置く。今は、どのアプリも検査モードの記号を参照しないので、リンカがそれを捨てる。実行可能なメモリを禁じるホストと、Craneliftのバックエンドがないターゲットでは、今はemlのプログラムを動かす実行系がない。前者にはこの段のAOTが答える。
```

Append to the `native-inline` entry of 「段の列」, before 「前提: `native-aot`。」:

```
展開の候補は、コンテナの行 (`*Length`はロード1つ、`*Get`と`*Set`は範囲の比較とロードかストアに冷たい誤りの道を足したもの)、`StrByteLength`、`BytesLength`、`ShowBytesLength`、`ChanToCell`、`AsyncJobCell`である。文字列とバイト列の比較、連結、表示、I/Oの行、`FloatMod`は呼び出しのまま残す。タスクの行は展開しない。
```

Append to the item 「トップレベルの値のコンパイル時の計算」, at its end:

```
処理系にはインタプリタがないので、コンパイル時の計算は、道具が初期化の式をネイティブのコードで動かして与える (例えば`eml check --eval`) か、入れないかのどちらかになる。
```

Insert into the item 「トップレベルの値を一度だけ評価すること」, before its last sentence (「評価した値を凍結すると…」):

```
起動時に評価するなら、読み込み定数と同じく、どのスレッドよりも前にネイティブのコードで評価し、そこで起きた`Panic`は値を名指すrunの誤りにする。
```

## Appendix F: Guideline amendments (approved by the user on 2026-12-10)

| # | Where | Amendment | Unit |
|---|---|---|---|
| A-1 | CLAUDE.md, the invariant "A function's name fixes its code and ABI…" | append: "and its origins as a reader sees them (docs/spec/lir.md の「出どころ」); the debug comparison of appended code checks both" | IO-C |
| A-2 | CLAUDE.md, the invariant on the two IR layers | add: "Every statement and terminator carries an origin; a pass that creates one follows the rule docs/spec/lir.md の「出どころ」 gives its site, and a new site adds its rule there in the same commit" | IO-C |
| A-3 | CLAUDE.md, the topic table | a row "Origins → docs/spec/lir.md の「出どころ」, docs/spec/core-ir.md の「位置」, docs/spec/native.md の「出どころの表」" | IO-C |
| A-4 | docs/future/roadmap.md | Appendix E | IO-S |
| A-5 | docs/spec/native.md 「出どころの表」 | "A lowering added to `eml_native` sets its role through `lower/origin.rs`; no other module sets a source location"; IO-10 adds: "a lowering that emits a returning call emits it under role `Call` or names its callee" | IO-9, IO-10 |
| A-6 | `eml_sched` as a frozen crate | F-1: `RunConfig.origins` | IO-9 |

CLAUDE.md is written in English; the amendments are added in English in its style.
