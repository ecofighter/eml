# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Overview

eml is an experimental functional language exploring "linear types × algebraic effects" (Rust, Cargo workspace, edition 2024). Source files use the `.em` extension.
The documentation lives under `docs/`; start from `docs/README.md`. `docs/spec/` is normative (what to implement); split into the language, unsafe, internal and toolchain groups (docs/README.md の「文書の扱い」), `docs/implementation/` covers architecture, testing, diagnostic presentation and the current status, and `docs/future/` holds future designs (native code, FFI, async, multicore, roadmap, stdlib notes).

## Rules

- The documents under `docs/` are the source of truth.
- eml is unreleased and under development, so ignore backward compatibility and develop aggressively: change syntax, APIs, internal representations, and diagnostics freely, without deprecation paths or compatibility shims.
- Put a concise, refined implementation first. Accept a reasonable cost in revising tests, in further design discussion, and in implementation effort to reach it.
- When work runs into a major soundness or memory-safety problem (an `unsafe` boundary safe code can reach, a precondition safe code can break, aliasing, or a lifetime that crosses the fatal path or a thread), consult a strong advisor such as Fable before settling the fix; don't decide on the implementer's or a reviewer's judgment alone.
- When a test fails and there is a sound reason that the test itself is what should change, put the change in the stage's plan under `docs/plans/` with its kind (see Testing); approving the plan is the agreement. Mechanical follow-ups need no agreement.
- The documents under `docs/` describe the current state. They do not name stages, dates, or what came before; that history lives in git (docs/README.md の「文書の扱い」). The only exception is `docs/reports/`.
- A stage's design and plan live in `docs/plans/` and are committed as the stage's first commit; each stage's Close deletes only its own plan file, and stages planned together may share an appendix directory, committed with the first stage's plan and deleted at the Close of the last of them (docs/future/roadmap.md の「進め方」). Code and `docs/` never cite `docs/plans/`; write the `docs/spec/` section in the same commit that implements the rule, and cite that.
- Code comments and docs are written in Japanese. Code comments explain why, not what: do not restate the code, and cite `docs/` paths when pointing at a rule.
- Whenever you write Japanese text (docs under `docs/`, code comments, or anything else), draft it in English and translate it with PLaMo: the `plamo-translate` MCP server's `translate` tool when it is available, else the `plamo-translate` CLI (`plamo-translate --to ja --form plain`). Pass `form: plain` (the docs and comments use the plain style), put code identifiers and `docs/` section names in `glossary` or check them afterwards, and pass the earlier parts of the same document as `history` so terms stay consistent. Review the result before writing it.
- Only where neither `plamo-translate` tool is available (e.g. cloud sessions), follow the `natural-japanese:natural-japanese` skill instead: invoke it before writing and apply its rules to everything you write.
- In Japanese text, put no space between Japanese and Latin characters or inline code (`setup scriptはNixを入れ`, `` `CLAUDE.md`が求める ``). Older text still has such spaces; remove them from any paragraph you edit.
- The CLAUDE.md files (this one and `crates/eml_heap/CLAUDE.md`) hold working rules and pointers into `docs/`. When a stage changes the design, write it in `docs/` and touch a CLAUDE.md only when a rule or a pointer changes, so the two never drift apart.
- Run ad-hoc `.em` programs (`eml run`, `cargo run -p eml_cli -- run`, probes in a scratchpad) under `timeout` (e.g. `timeout 20`). An eml program can legitimately loop forever: a tail-recursive loop that does not allocate hits neither the stack limit nor `max_bytes` (docs/spec/scheduler.md の「上限と割り込み」).
- When a Bash call exceeds its timeout, Claude Code moves it to a background task instead of killing it. Before finishing (above all as a subagent), stop every such task with TaskStop or wait for it to complete; a task left running keeps a finished subagent listed as running and leaves its process behind.

## Commands

The dev environment is a Nix flake (`direnv` with `use flake`). Its toolchains (fenix's stable, pinned in `rust-toolchain.toml`, and a nightly in `.#miri`), its devShells (the default, `.#base` without Verus, `.#miri` and `.#cross`) and its systems are in docs/implementation/architecture.md の「リポジトリ」. Every shell sets `CARGO_HOME` to a directory of its own, so rustup's `~/.cargo/bin` proxies do not shadow fenix's `cargo-clippy` / `cargo-miri`.

```sh
cargo build                          # all crates
cargo test --workspace -q            # all tests: the local full run, one process per test binary (`cargo test -p` for a short loop on one crate)
cargo test --config .cargo/prof.toml --target-dir target/prof -p eml_prof -p eml_sched -p eml_runtime -p eml_native -p eml_jit -p eml_cli -p eml_test_support -q   # the profiling build: the tests that need a recording exist only here; `cargo build --release -p eml_cli` with the same two arguments makes the `eml` that records
cargo nextest run                    # the same tests as CI runs them, one process per test (about 10x slower on the macOS dev machine); the 1 s rule is measured with `-j 1`
cargo nextest run -p eml_syntax --test integration parser::empty_file   # a single test
cargo nextest run -p eml_cli --test integration -E 'test(ui::)'   # UI tests
cargo insta review                   # accept snapshots
cargo run --profile fuzz -p eml_fuzz -- run --seed N --seconds 60   # random programs, run in several ways that have to agree; exits 1 on a finding (docs/implementation/testing.md の「生成したプログラムの比較」)
cargo clippy --all-targets -- -D warnings && cargo fmt
bash nix/crate-graph.sh [--check]    # the crate graph: --check compares the edges, the `[features]` sections and the re-exports with the script's tables (CI's step `crate graph`); without an argument it prints the tables to paste in after a change
bash nix/recursion.sh [--check]   # the recursion registry of the seven front-end crates (docs/implementation/architecture.md の「各段階の規律」)
cargo run -p eml_cli -- check [--manifest PATH|none] [--front PROGRAM] <file.em>    # or: check --manifest PATH (the library check), run [--manifest PATH|none] [--front PROGRAM] [--debug] [--stats] [--load-only] [--workers N] [--gui native|stub] [--link KEY=VALUE]... [--prof FILE] [--prof-hz N] <file.em> [args...] (`eml <file.em>` is the same), repl [--manifest PATH|none] [--debug] [--link KEY=VALUE]... [file.em], prof report|folded|export FILE; the flags are in docs/implementation/architecture.md の「CLI と lib API」
cargo run -p eml_cli -- debug cst FILE | debug types [--manifest PATH|none] [FILE] | debug core --after translate|optimize|ep [--manifest PATH|none] FILE | debug lir --after boxing|flatten|contract|borrow|dispatch|perceus|reuse [--manifest PATH|none] FILE   # the dumps to compare: dump on stdout, diagnostics on stderr (docs/implementation/testing.mdの「dumpの形」)
cargo run -p eml_cli -- lir < REQUEST   # the front end's side of the seam: reads a request on stdin, writes the headed LIR text or a missing-keys reply (docs/spec/seam.md); `--front PROGRAM` runs PROGRAM as `PROGRAM lir` instead of compiling in-process
bash bench/compile.sh [--only REGEX]   # the compile-time watch rows: load and check Ir per doubling; exits 1 when a load ratio exceeds 2.3, a `cat_` row's increment ratio exceeds 2.3 (instructions) or 3.0 (RSS), plist's RSS 200 MB or compiler's RSS 8 KiB per generated line, or compiler's largest program leaves [50,000, 90,000] lines (Linux; docs/implementation/benchmarks.md の「コンパイルの規模の測り方」)
bash bench/compiler.sh [--only REGEX]  # the small compiler at scale: run Ir, RSS and stack per doubling, nesting rows and five profile shares; exits 1 when a gate fails (Linux; docs/implementation/benchmarks.md の「小さなコンパイラの計測」)
bash nix/runtime.sh [--prof]         # build the four runtime libraries into target/lib/eml/runtime (with --prof, the profiling twins into runtime-prof); `eml build` needs them (docs/implementation/distribution.md の「配布物の配置」)
cargo run -p eml_cli -- build [--manifest PATH|none] [--front PROGRAM] [--profile console|gui] [-o PATH] [--link KEY=VALUE]... [--linker PROGRAM] [--link-arg ARG]... <file.em>   # a native executable and its notice (docs/spec/build.md); target/prof/release/eml needs EML_RUNTIME_DIR="$PWD/target/lib/eml/runtime" (a relative value is read against the cwd)
cargo verus verify -p eml_heap       # Verus proofs of eml_heap
cargo verus verify -p eml_steps      # Verus proofs of eml_steps (docs/implementation/testing.md の「`eml_steps`の検証」)
nix build                            # build the eml binary (eml_cli) with its runtime libraries in $out/lib/eml/runtime; $out/share/doc/eml/ gets LICENSE.txt, THIRD-PARTY-LICENSES.md, GPL-3.0.txt and LGPL-3.0.txt
```

Everything else (Miri, the sanitizers, verusfmt, the explorer, cross-target and feature-combination clippy, the tls-off and gui-off tests, the CI workflow lint, the license and WinUI-binding scripts, the benches, the dev profile and the debugger build) is in docs/implementation/testing.md の「よく使うコマンド」.

Cloud sessions need the setup script of docs/implementation/testing.md の「クラウドのセッション」 (`README.md` keeps an identical copy). If `flake.lock` changed since the environment cache was built, run `nix/prefetch-inputs.sh` before `nix develop`.

## Architecture

A batch pipeline whose dependencies flow strictly top to bottom. Each crate's dependencies, features and contents are in docs/implementation/architecture.md の「crate の依存関係」 and its per-crate sections.

```
eml_cli          check / run / build / repl / debug / lir; the only pipeline driver (`Session`), the REPL front end (`Repl`) over `eml_jit::NativeSession`, and the seam's two sides (`seam`, `FrontEnd`); stage features types < core < run, plus tls and gui (default) and gui-native
eml_rtlib        the runtime library an app links (staticlib, four variants by features tls and gui, built in profile `rtlib`): the declaration of `eml_app` and a C `main` that calls `eml_runtime::process::start`; depends on eml_runtime alone
eml_sched        the runtime layer under native code (the task-cell core, run errors, the main worker's `Park`, run config and results) and the scheduler native code runs on (docs/spec/scheduler.md)
eml_io           IoDriver implementations (the real driver over epoll, kqueue and IOCP, and the deterministic test driver), the driver factory (`Clock`, `Timebase`), `Doorbell`, the interrupt handlers, the physical-memory query and the real hosts
eml_tls          rustls client connection, sans-IO; depends on no eml crate
eml_gui          the native GUI toolkit layer, the headless stub backend and, under its feature native, the AppKit, Qt 6 and WinUI 3 backends; depends on no workspace crate
eml_clink        the C linker: the C library and symbol resolution; the only libloading user; no Cranelift
eml_aot          the AOT host, `#![forbid(unsafe_code)]`: writes a `Trusted` program's object with cranelift-object for the compiler's own target (`eml_aot::object`); it never runs code
eml_jit          the JIT host over the code generator: `NativeMachine`, `execute`, `NativeSession` for the REPL (one machine and one heap kept across inputs), and the process-wide bridge table
eml_native       the native code generator, `#![forbid(unsafe_code)]`: the LIR-to-CLIF lowering, the `App` and `Image` tables, the origin tables, and the C bridges and `c_signature`; it never makes code executable (docs/spec/lir.md の「エンジンの約束」, R-18)
eml_runtime      the runtime native code calls: the entries, the entry stubs `eml_enter` / `eml_fatal`, the run driver, and what the built-ins are at run time (the extern row list, load-time constants, the `concat` bodies, the user C call pieces, the `std.Tls` and `std.Gui` arms), and the process layer `eml_runtime::process` (limits, worker count, signal handlers, run config, exit codes) that `eml run` and `eml repl` share
eml_prof         the time profiler: the profile file's records and their reader in every build and, in the profiling build (`cfg(eml_prof)`), the sampler (the registration table, the signal handler, the ticker thread); depends on no workspace crate
eml_cabi         the C call boundary: Bridge, Dtor, CCall, Linked
eml_steps        the scheduler's decisions as functions proved with Verus, and the kernel that owns the protocol state (`Board`, `Slot`, `Set`, each worker's deck, and the `Hand` that forks and joins), proved against its state machine (`proto`), the world outside the run (`world`) and the claims (`claims`); depends on vstd and its state-machine macros (`verus_state_machines_macros`) alone
eml_heap         runtime core under native code; depends only on vstd, verified with Verus
eml_core_ir      typed HIR -> Core IR (translate -> optimize -> evidence), then `to_lir` and the LIR passes
eml_lir          LIR (leaf crate on `eml_extern` only): types both IRs share, boxing -> flatten -> contract -> borrow -> Perceus -> reuse, verifier
eml_types        Kind / type / row inference, class constraints; linearity, multiplicity, and exhaustiveness checks
eml_hir          module loading, CST -> HIR, name resolution
eml_syntax       logos lexer, layout stage, event-based parser, rowan CST, typed AST wrappers
eml_diagnostics  Diagnostic, FileId / SourceFiles, the renderer that follows docs/implementation/diagnostics.md の「表示」
eml_extern       dependency-free extern row types, the built-in table and the description of user C functions
eml_fuzz         development-only binary: random well-typed programs, compiled with and without `optimize`, run in both modes and compared (docs/implementation/testing.md の「生成したプログラムの比較」); no crate depends on it
```

These invariants hold across crates; keep them when you change anything:

- Each stage is a pure function `fn stage(&In) -> (Out, Vec<Diagnostic>)` with no global mutable state, so it can later move onto queries (salsa). The exception is `eml_core_ir`, which takes only an error-free program and returns a `Program` (docs/implementation/architecture.md の「各段階の規律」).
- The data a function may recurse over is set by docs/implementation/architecture.md の「各段階の規律」; a new recursion cycle gets a row with its tag in the table of `nix/recursion.sh`.
- Never stop on errors. `eml_cli::Session` is the only pipeline driver (the CLI, UI tests and `eml_test_support` all go through it); each stage method runs every stage up to its own and returns all their diagnostics, sorted, and `Session` keeps no intermediate results. The parser recovers with `ERROR` nodes; type checking onward inserts an `Error` type and suppresses cascading diagnostics. `Session` is `Send + Sync` (asserted in `crates/eml_cli/tests/api.rs`).
- The parser follows rust-analyzer (event stream -> rowan tree). The layout stage inserts virtual layout tokens the parser emits no events for, so the CST is always lossless; grammar rules are confined to `eml_syntax/src/grammar/`.
- From HIR onward, nodes are referenced by IDs and analysis results live in side tables. HIR keeps only the positions of written names and nodes; derived layout is computed from the source text where needed.
- Built-ins are `extern` declarations backed by one table in `eml_extern`, and only standard-library modules (`core/` and `std/`, embedded as `eml_hir::CORE` and `eml_hir::STD`) may write `extern`. Tests tie the table to `core/` and `std/` (`eml_hir`) and to the Reprs of the std signatures (`crates/eml_core_ir/tests/externs.rs`), so a new extern needs a table row and its std declaration together.
- The front end (`eml_hir`) touches neither the file system nor manifests: it reads modules only from a source keyed by (package, module path). `eml_cli::package` owns discovery, manifests and the package graph, and `package/graph.rs` is the only production code that decides `unsafe_ok`; `seam::read_request` copies the request's bits (docs/spec/modules.md の「モジュール」, docs/spec/modules.md の「パッケージ」).
- Later stages add types only through `TypeStore::substitute`; `TypeStore::intern` is crate-private.
- Two IR layers with separate types: Core IR is the semantic layer, LIR is Core IR after evidence passing with RC, boxing and tail calls explicit. Each crate's `pipeline.rs` knows only its own pass order. Verifiers and linearity checks run in debug builds after the passes, so a pass that breaks an IR rule fails loudly there. Every statement and terminator carries an origin; a pass that creates one follows the rule docs/spec/lir.md の「出どころ」 gives its site, and a new site adds its rule there in the same commit.
- A function's name fixes its code and ABI, and its origins as a reader sees them (docs/spec/native.md の「出どころの表」): instance names depend only on type arguments, optimize's copies are keyed and named by what they specialize, `internal` marks the ABI by name, and an engine that appends code (the REPL) appends it by name under "same name, same code" (docs/spec/lir.md の「追記」); the debug comparison of appended code checks both. Do not make a function's code depend on the rest of the program.
- Native code places work by fixed rules: a `par` fork stays in its worker's latent ring, seen by no other worker, until it is promoted (after `BEAT` function entries, before a C call, or when the ring is full), and promotion puts the right child on its worker's deck without a lock; a `compute` job goes on its worker's open list; that worker takes the work back itself or another worker (never the main worker) takes it when idle; `Async` tasks round-robin over workers 1..N-1 at `start`; pinned tasks run on the main worker. No task ever moves; each worker has its own `Ctx` and heap, and on the real clock its own I/O driver (docs/spec/scheduler.mdの「仕事の一覧」, docs/spec/scheduler.mdの「メインのworker」, docs/spec/native.mdの「`par`」, docs/spec/native.mdの「時計」, docs/spec/native.mdの「タスク」).
- The crates fall into three strata, the runtime closure a shipped native app links, the compilers and engines, and the artifacts, and no edge points from the runtime closure to a compiler or an engine. Re-exports, feature declarations, `#[cfg(test)]` code in the runtime crates and what `eml_runtime`'s run path may reach follow docs/implementation/architecture.md の「crate の依存関係」; `nix/crate-graph.sh --check` pins the edges, features and re-exports, so a change to one edits the script's tables in the same commit.
- No safe function of any crate but `eml_test_support` reaches undefined behaviour, with any features and however it is called (docs/spec/lir.md の「エンジンの約束」). Classify each function, public or private, as docs/implementation/architecture.md の「公開の面と`unsafe`」 says; a safe public item that names runtime memory gets an entry with a reason in `crates/eml_cli/tests/surface.rs` (docs/implementation/testing.md の「公開の面の検査」).
- Diagnostic codes are defined in a per-stage `codes` module (e.g. `eml_syntax::codes`, E0xxx). E0004 (not yet supported) means the same at every stage, so it lives in `eml_diagnostics` (`NOT_YET_SUPPORTED`, `Diagnostic::not_yet_supported`).

The crate-to-spec reading map is in `docs/README.md` (「読む順」). Topics that span crates:

| Topic | Where |
|---|---|
| Crate internals, CLI and lib API | docs/implementation/architecture.md の「CLI と lib API」 and the per-crate sections |
| Module loading, the std modules, REPL sessions | docs/spec/modules.md の「標準ライブラリ」, docs/spec/modules.md の「REPL のセッション」 |
| Packages (manifest, discovery, path dependencies, the `unsafe` permission) | docs/spec/modules.md の「パッケージ」, docs/spec/modules.md の「manifest」, docs/spec/modules.md の「manifestの探し方」, docs/spec/modules.md の「ライブラリの検査」, docs/spec/unsafe.md の「`unsafe`の許し」, docs/implementation/testing.md の「パッケージのテスト」 (the runner of the tests inside packages), docs/implementation/testing.md の「CLI のテスト」 (the CLI tests of packages) |
| The REPL (`eml repl`, `Repl`, `NativeSession`) | docs/spec/repl.md, docs/spec/native.md の「セッション」, docs/spec/object-model.md の「セッションの根」, docs/spec/object-model.md の「回復」, docs/implementation/testing.md の「REPL のセッションのテスト」 |
| Externs, the std signatures, runtime errors | docs/spec/internal.md の「extern の境界」, docs/spec/stdlib.md の「実行時エラー」 |
| `IO` and `Panic` | docs/spec/effects.mdの「組み込みの`IO`」, docs/spec/effects.mdの「組み込みの`Panic`」, docs/spec/native.mdの「externの失敗」 |
| Inference, inclusions, Kind export | docs/spec/types.md の「推論」, docs/spec/types.md の「呼び出しの包含を解く」, docs/spec/types.md の「Kind の書き出し」 |
| Linearity, implicit drops, array `var`s | docs/spec/linearity.md の「暗黙の後始末」, docs/spec/linearity.md の「配列の変数」 |
| `var` from syntax to Core IR | docs/spec/expressions.md の「`var`」, docs/spec/types.md の「`var` の変数」, docs/spec/core-ir.md の「`var` の変換」 |
| Translate, instance names, optimize | docs/spec/core-ir.md の「変換の規則」, docs/spec/core-ir.md の「最適化」 |
| Evidence passing | docs/spec/core-ir.md の「evidence passing」 |
| Reprs, marks, the LIR passes, verifiers | docs/spec/lir.md の「値の表現」, docs/spec/lir.md の「Kind の印」, docs/spec/lir.md の「パスの順番」, docs/spec/lir.md の「verifier」 |
| `std.Async` tasks | docs/spec/stdlib.md の「`std.Async`」, docs/spec/stdlib.md の「取り消し」, docs/spec/stdlib.md の「時間」, docs/spec/stdlib.md の「`compute`」, docs/spec/stdlib.md の「タスクの上限」, docs/spec/tasks.md の「`Async` のタスク」, docs/spec/scheduler.md の「`compute` の仕事」, docs/spec/native.md の「タスクの上限」, docs/spec/tasks.md の「取り消しの届け方」, docs/spec/io.md の「時計と driver」, docs/spec/internal.md の「`extern`」 (held arguments) |
| `std.Chan` and `std.Atomic` | docs/spec/stdlib.md の「`std.Chan`」, docs/spec/stdlib.md の「`std.Atomic`」, docs/spec/tasks.md の「channel」, docs/spec/object-model.md の「論理的な worker ID」 |
| Mutable references (`std.Arena`) and hidden regions | docs/spec/stdlib.md の「`std.Arena`」, docs/spec/types.md の「隠した領域」, docs/spec/effects.md の「組み込みの`Heap`」, docs/spec/object-model.md の「ページの表」, docs/spec/lir.md の「実行の前提」 |
| `std.Stream` and `std.Exec` | docs/spec/stdlib.md の「`std.Stream`」, docs/spec/stdlib.md の「`std.Exec`」, docs/spec/stdlib.md の「パイプライン」 (`.|`), docs/spec/io.md の「時計と driver」 (pipes, waits, file jobs), docs/spec/object-model.md の「`unsafe` の核」 (lent memory) |
| `std.Net` and `std.Signal` | docs/spec/stdlib.md の「`std.Net`」, docs/spec/stdlib.md の「`std.Signal`」, docs/spec/scheduler.md の「上限と割り込み」 |
| `std.Tls` | docs/spec/stdlib.md の「`std.Tls`」, docs/spec/io.md の「時計と driver」 (the test driver's `tls.localhost`) |
| `std.Http` | docs/spec/stdlib.md の「`std.Http`」 |
| `std.Test` (tests written in eml) | docs/spec/stdlib.md の「`std.Test`」 |
| `std.Gui` | docs/spec/stdlib.md の「`std.Gui`」, docs/spec/native.md の「GUIのPark」, docs/spec/scheduler.md の「メインのworkerの待ち」, docs/implementation/architecture.md の「`eml_gui`の内部」, docs/implementation/distribution.md (prerequisites, licensing, AOT rules), docs/implementation/testing.md の「GUIの手での確認」, docs/future/ffi.md の「GUI」 (design and rejected alternatives) |
| User C functions (`extern "C"`, `link`, `--link`) | docs/spec/unsafe.md (the whole file; 「`extern "C"`」, 「`link`」), docs/spec/native.md の「C の関数の呼び出し」 |
| `blocking` C calls | docs/spec/unsafe.md の「`blocking`の宣言」, docs/spec/native.md の「`blocking` の呼び出し」 |
| Unwinding, limits | docs/spec/native.mdの「巻き戻しの地点」, docs/spec/native.mdの「タスクの上限」, docs/spec/scheduler.mdの「上限と割り込み」 |
| Native runtime entries | docs/spec/native.md の「エントリ」 |
| Origins | docs/spec/lir.md の「出どころ」, docs/spec/core-ir.md の「位置」, docs/spec/native.md の「出どころの表」 |
| The LIR-text seam (`eml lir`, `--front`, `FrontEnd`, the dumps) | docs/spec/seam.md, docs/spec/lir.md の「テキストの形」, docs/spec/lir.md の「エンジンの約束」, docs/implementation/testing.md の「dumpの形」, docs/implementation/testing.md の「継ぎ目のテスト」 |
| Compile modes and backtraces (`--debug`) | docs/spec/native.md の「コンパイルモード」, docs/spec/native.md の「バックトレース」 |
| The public surface and `unsafe` (the classification rule, the surface test) | docs/implementation/architecture.md の「公開の面と`unsafe`」, docs/implementation/testing.md の「公開の面の検査」 |
| Runtime objects, `Ctx`, externs in the word ABI | docs/spec/object-model.md, and `crates/eml_heap/CLAUDE.md` |
| The scheduler in `eml_sched` (the run sequence, the worker loop, sleep and wake, the verdict, `par` fork and join, I/O hosting, the clock, signals and the monitor, the pool, the locks' ranks, the hooks, what the kernel's proof covers, the trust list) | docs/spec/scheduler.md (the proof in docs/spec/scheduler.md の「証明すること」); its files in docs/implementation/architecture.md の「`eml_sched`の内部」, its tests in docs/implementation/testing.md の「`eml_sched`のテスト」 |
| The time profiler (`eml run --prof`, `eml prof`, the profiling build) | docs/spec/profile.md, docs/implementation/profiling.md, docs/implementation/testing.md の「`eml_prof`の検証」 |
| `eml build` (the command, its errors, the link, the linker, the runtime dir and manifest, the notice) and the app's start | docs/spec/build.md, docs/spec/native.md の「実行系のライブラリ」, docs/spec/native.md の「アプリの始まり」, docs/implementation/distribution.md の「配布物の配置」 |
| Self-hosting (the route, the bootstrap, the language freeze, the port rules, the tiers) | docs/future/selfhost.md; the stage list in docs/future/roadmap.mdの「段の列」 |
| The implemented language and its limits | docs/implementation/status.md; what comes next and why is in docs/future/roadmap.md |

## Testing

The rules are in docs/implementation/testing.md; where a new test goes is docs/implementation/testing.md の「テストの置き場所」, and the UI tests and their marks are docs/implementation/testing.md の「UI テスト」.

- Work test-first (TDD). Snapshots use `insta`, mostly inline (`@"..."`).
- Test changes come in three kinds (docs/implementation/testing.md の「テストの変更の運用」); approving the stage's plan is the agreement for the first two, and the reason goes in the plan and the commit message:
  - pass/fail changes (moving a test between `run`, `run-fail` and `check-fail`, deleting a test) are listed one by one in the stage's plan;
  - expected-value changes (UI output, diagnostics, stage-dump and `RunStats` snapshots) are described as a scope in the stage's plan;
  - mechanical follow-ups that keep every expected value byte-identical need no agreement; the commit message is the record.
- Never bend the design to keep existing tests unchanged (no parallel enum variants, flags, test-only fields, or spec exceptions for that purpose). Put the test change in the stage's plan instead, stating its kind.
- Every test in the ordinary run is independent of machine speed and finishes within 1 s when run alone (`cargo nextest run -j 1`); the tests that run a directory of files (listed in `.config/nextest.toml`) get 1 s per file and 5 s in all; a test that cannot meet this gets `#[ignore = "<reason>"]` (docs/implementation/testing.md の「性能のテスト」).
- The depth corpus (`depth::`): docs/implementation/testing.md の「深さのコーパス」. Its flat shapes and the `cat_` rows of `bench/compile.sh` come from one table, `crates/eml_cli/tests/depth/shapes/mod.rs`.
- Each crate's integration tests build into one binary, `integration` (`autotests = false`; `tests/main.rs` declares every file as a module). A file not declared there does not run.
- `eml_test_support` (dev-only; stage features `hir` < `types` < `core` < `run`) wraps `eml_cli::Session` for integration tests. Use it only from `tests/` and from `eml_fuzz`, never from `#[cfg(test)]` in `src/`: the crate under test would be linked twice.
- When a stage that touched `eml_heap`, `eml_lir`, `eml_core_ir`, `core/`, `std/` or `bench/` (except `bench/compile/`, `bench/compiler/` and `bench/compiler.sh`) closes, remeasure with `bench/run.sh`, `bench/heap.sh` and `bench/scripts.sh` and replace the tables in docs/implementation/benchmarks.md の「今の数値」, as docs/future/roadmap.md の「進め方」 says. A stage that touched `eml_syntax`, `eml_hir`, `eml_types`, `eml_core_ir`, `eml_lir`, `eml_native`, `eml_jit`, `core/`, `std/`, `bench/compile.sh`, `bench/compile/` or `bench/compiler/` also runs `bench/compile.sh`, which must exit 0, and puts its table there. A stage that touched `eml_heap`, `eml_lir`, `eml_core_ir`, `eml_native`, `eml_runtime`, `eml_sched`, `core/`, `std/`, `bench/compiler/`, `bench/compiler.sh` or `bench/measure.sh` also runs `bench/compiler.sh`, which must exit 0, and puts its tables there; a failing gate blocks the Close (docs/implementation/benchmarks.md の「小さなコンパイラの計測」).
- A change to `eml_heap` has a gate of its own: see `crates/eml_heap/CLAUDE.md`.

## Syntax

The final syntax is defined in `docs/spec/` (`lexical.md`, `layout.md`, `grammar.md`, `declarations.md`, `expressions.md`, `records.md`, `modules.md`; program examples in `examples.md`). When a syntax choice is undecided, lean toward Haskell conventions.
