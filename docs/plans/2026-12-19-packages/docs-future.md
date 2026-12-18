# docs/futureと概要の書き換えの表 (付録)

SP-R (std-prefixの2つ目のコミット)、SP-C (std-prefixのClose)、MR-C (module-rootのClose) が書き換える文の表である。行の番号は`main` @ `7887db98`のものである。「今の文」は、そのコミットにある断片をそのまま写した。「置き換え」は英語の下書きで、実装者が日本語 (である調、natural-japaneseの規則、日本語とラテン文字やインラインのコードの間に空白を入れない) で書く。

SP-Rの決まり:

- docs/だけを変え、コードもテストも変えない
- selfhost.mdは段を名指さない
- docs/には採った設計だけを書き、退けた案も経緯も書かない
- 引用したどの見出しも、どのコミットでもある
- 段落に触れたら、日本語とラテン文字の間の空白を消す
- 1つの行に1つの綴り: SP-2の`sp2_std.py`は、新しい名前`std.X` (Xは`Prelude`でない) を書いた行を丸ごと飛ばす。そのためSP-Rのどの行も、新しい綴りの`std.X`と、SP-2が改名すべき古い`Std.X`を一緒に持たない。新しい綴りを持つSP-Rの行は`std-prefix`の項目だけで、そこにある`Std.`は残すべき`import Std.Fs`だけである (素の`Std`には点がない)
- SP-Rは、今あるstdのモジュールを`Std.X` (`Std.Test`、`Std.Unsafe`、`Std.Ffi`、`Std.Internal.*`) と綴り、引用の「`Std.…`」をバイトごとに変えない。小文字の`std.`と`core.`は、新しいimportの形と組み込みのパッケージを書くところ (`import std.Fs`、`core.Prelude`、`std.Prelude`、`abi.X`、`runtime.X`) にだけ書く。`Std.X`の名前はSP-2が見出しと引用と一緒に改名する

## 1. SP-R: docs/future/roadmap.md

| ID | 行 | 今の文 (断片) | 置き換え (英語の下書き) |
|---|---|---|---|
| ROAD-0a | 48 | `モジュールの循環、`--root`を使って計画で決めた目標を満たしたとき` | "…module cycles and packages (a path dependency, and `tests/` entries with a test-only dependency), and meets the targets set in the plan" |
| ROAD-0b | 48 | `最初の段は、既定では`module-root`にする。` | "The first stage is `std-prefix` by default." |
| ROAD-1 | 50 | `module-root`の項目の全体 | 下の`std-prefix`と`module-root`の2つの項目 |
| ROAD-2 | 54 | `front-seam`: `` `check`、`run`、`build`の要求の手順 ``の後と、`前提: なし` | 挿す: "(the request carries the package graph, that is, every package's name, its library directory as shown, its dependency keys and the grant bit of the `unsafe` permission, and the root's test-only dependencies; and the target, an entry or a library's module list. Module texts return as answers keyed by (package, module path), of four kinds: the text; not found; a case near miss, with the actual name; unreadable, with a kind)"。足す: "Decide whether answers cross as one callback per query, or as F returning the missing keys and S repeating the request with more texts. Both give the same output, because F asks for each key at most once per load." 前提: `module-root` |
| ROAD-3 | 55 | `interface-export`の項目の全体 | 下 |
| ROAD-4 | 56 | `port-base`の項目の全体 | 下 |
| ROAD-5 | 57 | `bench-compiler-v2`: `モジュールの循環、`--root`を使い` | "module cycles and packages (a path dependency, and `tests/` entries with a test-only dependency)"。「決めたこと」の最初の文の後に足す: "`compiler_ref` is a package that depends on the package `compiler` by path." |
| ROAD-6 | 77 | `repl-seam`: `SがREPLのセッションを持ち、Fは入力ごとの要求に答え、後の要求の出力が依る状態を持たない。` | "S owns the REPL session and its import overlay. With each input's request it sends the package graph, and the pinned module texts as an overlay of the source. F answers each request and keeps no state that later requests depend on." |
| ROAD-7 | 81 | `front-retire`: `` `eml check`、`eml fmt`、`eml lsp`をFへ回す。 `` | "`eml check` (with the whole-library check of `--manifest`), `eml fmt` and `eml lsp` go to F. The manifest reader, discovery and the package graph stay in S." |
| ROAD-8 | 88 | `abi-export`の項目の全体 | 下 |
| ROAD-9 | 89 | `driver-std`: `` `Fs`のメタデータ、`list_dir`、 `` | "`Fs` metadata, `Fs.canonicalize`, `Env.current_dir`, `list_dir`, …" |
| ROAD-10 | 97 | `ffi-core`: `` `unsafe`の許しは木の規則 ``から`裁定: 誰が`Unsafe`を持てるか。`まで | "The `unsafe` permission (tier 1) follows selfhost 「層とFFIの規則」. This stage puts `trust` and the imports of `Std.Unsafe` and `Std.Ffi` under it, with the same diagnostic as `extern "C"` and `link`." 側はFのまま |
| ROAD-11 | 99 | `packages`の項目の全体 | 下 |
| ROAD-12 | 100 | `tiers`の項目の全体 | 下 |
| ROAD-13 | 101 | `eml-pkg`の項目の全体 | 下 |
| ROAD-15 | 104 | `std-layers`の項目の全体 | 下 |
| ROAD-16 | 70 | `port-hir`: `モジュールと項目の鍵、比べられる面、ソースの重ねと探した道の記録を入れる。` | "Add the module key (package, path) and the item key, comparable interfaces, the source keyed by (package, module path) with structured answers, and the record of the keys asked. The overlay is S's. The corpora include inputs with packages (dependencies, test-only dependencies, a granted and an ungranted dependency with `extern "C"`), so E1064, E1065 and the display per place are compared too." |
| ROAD-17 | 119 | `driver-eml`: `` `prof`を書く。 ``の後と前提 | 足す: "The manifest reader, discovery and the package graph move from S to eml; S's errors need not match byte for byte. The eml manifest reader is written by whichever of this stage and `eml-pkg` closes first." 前提に`driver-std`を足す |
| ROAD-18 | 61 | `FFIとパッケージと層を入れ、` | "add the FFI, packages' exports and versions, and the tiers," |
| ROAD-19 | 95 | `FFIの低い層の機能、パッケージ、層をFに入れる。` | "Add to F the FFI's low-level features, packages' exports and versions, and the tiers." |

(ROAD-14は欠番である。)

項目の全体の下書き:

- **`std-prefix`**: Make the standard library the two builtin packages `core` and `std`, and give import paths a lower-case package segment.
  - **Import paths.** User code writes `import std.Fs` and `import core.X`. A builtin package's own modules import each other without the prefix.
  - **Old forms.** For a standard module, `import Fs` is E1026 with a help naming `import std.Fs`, and `import Std.Fs` is E1026. There is no root `Std` and no fallback to the standard library.
  - **The two Preludes.** `core.Prelude` holds the basic types, the classes and their instances, `Panic` and the standard operators. `std.Prelude` holds `IO`, `println`, `eprintln`, `exit`, `fail_io`, `IOError`, `try_io`, `Cmd` and the mode types. Every module implicitly imports the `Prelude` of each builtin package it can see. Neither Prelude is importable.
  - **`core`'s boundary.** `core` has no dependency, its only extern effect is `Panic`, and its extern rows are `Pure` or `Panics` and do not write.
  - **Names.** Builtin modules are named `core.X` and `std.X` at every layer: IR, instance and extern names, runtime row names, `eml build`'s runtime choice, display and diagnostics.
  - **Reserved package names.** `std`, `core` and `alloc`.
  - **Migration.** Every program, test, bench and document that names the standard library is rewritten. The expected-value changes are scoped in the plan.
  - Side stage 0 and S, priority (1). Premise: none. Design: modules.md 「標準ライブラリ」.
- **`module-root`**: Introduce minimal packages shaped like Cargo's, in which a package's name is the prefix of its modules for dependents.
  - **The manifest.** A package is a directory with `eml.toml`, a TOML subset without dates and times. It holds `[package] name`, `[lib] path` (default `src`), and `[dependencies]` and `[dev-dependencies]` given by path. Dependencies form a DAG.
  - **Finding the manifest.** `check`, `run`, `build` and `repl` find it upward from the entry file, never from the working directory, or take `--manifest PATH|none`.
  - **Entries.** An entry lies in its package's targets: the package directory, a non-module file of the library, `tests/`, `examples/` or `benches/`. An entry under no manifest is a single-file program, and its entry module is `Main`.
  - **Imports.** A dependent writes `import compiler.Base.Vec` under its dependency key. A package's own modules are unprefixed. Only direct dependencies are visible. Test-only dependencies are visible only to the root's `tests/` entries.
  - **Names.** Names in IR, dumps and origins carry the package's `[package] name`, for the root and for dependencies alike. Two packages with one name in a graph is an error.
  - **S and the front end.** S reads manifests, lists directories and resolves paths; manifest and package errors exit with code 2. The front end receives the package graph in the request and reads modules only through a source keyed by (package, module path), whose answers are structured data. It writes every diagnostic's text.
  - **The `unsafe` permission.** `extern "C"` declarations and `link` items can be written only in a package that holds the permission: the root package (with its `tests/` entries, the anonymous root and REPL sessions); the builtin package `std`; a dependency whose entry in the root package's manifest has `unsafe = true`. The field has no effect in another package's manifest. Elsewhere, the first such item of a module is E1065.
  - **Library check.** `eml check --manifest PATH` checks the whole library, without `main`.
  - **Tests.** A Rust test runner runs each entry under a package's `tests/` as a child `eml run`, with a fixed working directory. The files directly in `tests/` form one group, and each subdirectory forms one group. The runner honours `-- ignore: <reason>`. `bench/compiler` becomes the package `bench_compiler`, tested by this runner.
  - Side stage 0 and S, priority (1). Premise: `std-prefix`. Design: modules.md 「標準ライブラリ」 and selfhost 「パッケージ、ビルドの道具、stdの層」.
- **`interface-export`**: Make the tables F uses into eml modules generated from Rust.
  - This stage creates the package `compiler` (`compiler/eml.toml`, with its library in `compiler/src/`).
  - `eml interface` writes two files: `compiler/src/Gen/Interface.em` (the extern and prim rows, and `LIR_VERSION`) and `compiler/src/Gen/Std.em` (the embedded standard library, from the trees `core/` and `std/`).
  - CI's `--check` fails when a generated file is stale or `LIR_VERSION` was not raised.
  - Side S, priority (1). Premise: `module-root`. Design: selfhost 「継ぎ目」.
- **`port-base`**: Build the base of `compiler/`.
  - **Layout.** The library `compiler/src/` is split into `Base/`, `Diag/`, `Syntax/`, `Hir/`, `Types/`, `CoreIr/`, `Lir/`, `Driver/`, `Gen/` and `Tools/`. Import cycles stay inside one directory (modules.md 「import の循環」), so each layer is one flat directory, and no module lies directly in `compiler/src/`.
  - **Containers.** The containers on `Ref`, with a hand-written `Hash` (FNV cut to 32 bits).
  - **Diagnostics.** `Diagnostic`'s data, sources and positions.
  - **CI.** Add CI job `selfhost`, and write the front end's unit table in selfhost 「移植の構成」.
  - **Tests.** Each file under `compiler/tests/<Layer>/` is an entry whose `main` calls `Std.Test`'s `run`, and it tests only `pub` items. Shared test helpers form the package `compiler/testing/` (`import testing.X`), a test-only dependency of `compiler`. The package test runner runs these files, which pass on the condition of stdlib.md 「`Std.Test`」. A file whose leading comment line is `-- ignore: <reason>` leaves the ordinary run and runs in job `selfhost`.
  - Production modules do not import `Std.Test`.
  - **Done when:** one million inserts and lookups keyed by `String` agree with `Map`; `compiler/` builds on CI's four targets; in job `selfhost`, `eml check --manifest compiler/eml.toml` and `eml check --manifest compiler/testing/eml.toml` report no error.
  - Side stage 0 and F, priority (1). Premises: `module-root`, `spec-groups`, `diag-render`, `native-backtrace`, `front-seam`, `interface-export`. Design: selfhost 「移植の構成」.
- **`abi-export`**: Generate the runtime's ABI constants from Rust into the package `abi` (`abi/eml.toml`; modules `abi.X` in `abi/src/`). `compiler` reads it as the path dependency `abi`. CI's `--check` rejects stale output. `abi_text()` built from the generated modules equals Rust's. Side S, priority (1). Premise: `interface-export`. Design: selfhost 「移植の構成」.
- **`packages`**: Widen what a package shows to its dependents, and give packages versions.
  - It covers: re-export `pub import`; the export list `[lib] exports`, which only narrows the package that writes it; whether the orphan rule widens to packages; `[package] version` and `{ path, version }`.
  - Every field only adds; manifests written today stay valid. Each field changes Rust S's manifest reader, the request and F in one commit (criterion 39, kind 7).
  - 論点: how two versions of one `[package] name` are told apart in IR names. Default: a graph holds one version per name, so the name stays the identity.
  - Side F and S, priority (1). Premise: `front-retire`. Design: selfhost 「パッケージ、ビルドの道具、stdの層」.
- **`tiers`**: Introduce the tiers.
  - It covers: the meaning of the capabilities `internal`, `builtin` and `kernel`; the file `toolchain` at the toolchain root, which lists the toolchain packages by their directory under the root, with their capabilities; `--toolchain-root`, the only override and not a safety boundary (the builtin packages are never read from it); `pub(internal)`; the first `Std.Internal.*` module and its visibility rule; the generalization of E1033, the extension of E1032, and the order of the visibility scopes in modules.md; `Unsafe` on the held rows of case A.
  - The file `toolchain`, `--toolchain-root` and the capabilities in the request are S additions (criterion 39, kind 7).
  - Demotions are listed as pass/fail changes.
  - No bump inside the stage: `compiler/`, `driver/` and `abi/` do not use the tier syntax yet, and the next bump is the transition.
  - Rulings: the final table of held rows and `Unsafe`; how capabilities are decided; how the capability file is written.
  - Side F and S, priority (1). Premise: `packages`. Design: selfhost 「層とFFIの規則」.
- **`eml-pkg`**: Build the first form of the build tool `eml pkg`. Order is free.
  - It covers: version resolution and the lock file; executables named in the manifest (`[[bin]]`, kind 7); `eml pkg test`, which runs each entry under a package's `tests/` as a child process, in parallel, with a time limit. Its pass condition and `ignore` mark are those of the Rust runner (`crates/eml_cli/tests/runner.rs`). `compiler/`'s tests move to it, and that runner is no longer used for `compiler/`.
  - The eml manifest reader is written by whichever of this stage and `driver-eml` closes first. It reads exactly Rust S's fields.
  - Side F, tool. Premises: `packages`, `driver-std`. Design: selfhost 「パッケージ、ビルドの道具、stdの層」.
- **`std-layers`**: Split the standard library into layers.
  - Modules of the package `std` that satisfy `core`'s boundary move to `core`. The boundary: no dependency; `Panic` as the only extern effect; extern rows that are `Pure` or `Panics` and do not write. A module moves by adding a forwarding module first.
  - Decide whether to use the name `alloc` or to drop its reservation.
  - Bump: one inside the stage. Side F, priority (1). Premise: `tiers`. (SP-Cが`core`の境界の節の引用を足す)

## 2. SP-R: docs/future/selfhost.md

| ID | 行 | 今の文 (断片) | 置き換え (英語の下書き) |
|---|---|---|---|
| SELF-1 | 56の後 | — | 「用語」の新しい行: "- std: the standard library, that is, the builtin packages `core` and `std` (the trees `core/` and `std/`). Written plainly, std means both; one of them is written 'the package `std`' or 'the package `core`'." |
| SELF-2 | 124 | `出力はソースのファイル、引数、REPLの要求だけで決まり` | "Its output depends only on the request (the package graph included), the source's answers and the arguments, and not on…" |
| SELF-3 | 126 | `` (`compiler/Gen/Interface.em`と`compiler/Gen/Std.em`) `` | `` (`compiler/src/Gen/Interface.em` and `compiler/src/Gen/Std.em`) `` |
| SELF-4 | 141 | `` Cのstdを`compiler/Gen/Std.em`として埋め込む `` | "…embeds C's std as `compiler/src/Gen/Std.em`" |
| SELF-5 | 185 | 行 `` \| `compiler/`をパッケージに分ける \| … \| `` | 行を消す |
| SELF-6 | 195 | `移り変わりの範囲は、バンドルが組む木 (`compiler/`、`driver/`、`abi/`)、` | "…the trees the bundle builds (`compiler/`, `driver/`, `abi/`) and their manifests (the fields and package rules the bundle's S reads), …" |
| SELF-7 | 231 | `モジュールの循環、`--root`を使って` | "module cycles and packages (a path dependency, and `tests/` entries with a test-only dependency)" |
| SELF-8 | 275 | `` importするのは`Rt.Abi`だけである `` | "Its only dependency is the package `abi`." |
| SELF-9 | 276 | `` \| `Rt.Abi.*`。初めは `` | "\| The package `abi`, with modules `abi.X`. At first…" |
| SELF-10 | 281 | `` 木は、パッケージを入れるまではディレクトリで、 ``から`` `Tools/`、`tests/`に分ける。 ``まで | "Each tree is a package with a manifest, and path dependencies make them a DAG (`driver` → `compiler` → `abi`, `driver` → `runtime` → `abi`). Each package's library is `src/`, and its tests are entries under `tests/`. Test helpers form a separate package beside `src/` (`compiler/testing/`), which is a test-only dependency. `compiler/src/` is split into `Base/`, `Diag/`, `Syntax/`, `Hir/`, `Types/`, `CoreIr/`, `Lir/`, `Driver/`, `Gen/` and `Tools/`." |
| SELF-11 | 285 | `モジュールの鍵は (出どころ、パス) で、出どころは利用者の根、パッケージ、stdのどれかである。` | "A module's key is (package, path). The package is a `[package] name`, `core`, `std` or the anonymous root, never a load index or a package number." |
| SELF-12 | 289 | 基準49の`(同):`の後 | "The source is keyed by (package, module path), and its answers are structured data: the text; not found; a case near miss, with the actual name; or unreadable, with a kind. F writes every diagnostic's text and asks for each key at most once per load. Its output does not depend on the order or the time of the answers. The REPL's overlay is S's, and it comes over the source with each request. The output lists every key F asked the source for, with the kind of the answer." |
| SELF-13 | 292 | `` `Base/`より多くをimportする`compiler/`のテストには`#[ignore]`を付け、ジョブ`selfhost`で流す。 `` | "A `compiler/` test file that imports more than `Base/` carries `-- ignore: <reason>` on its leading comment line, and runs in job `selfhost`." |
| SELF-14 | 316 | `パッケージはmanifestを持ち、ビルドの道具 (`eml pkg`) はcargoに似た形 (依存の解決、ロックのファイル、キャッシュ) で組む` | "The build tool (`eml pkg`) adds version resolution, the lock file and the cache, in Cargo's shape. The manifest grows only by additions, so a manifest written now stays valid." |
| SELF-15 | 317 | `stdは、Rustのcore、alloc、stdに似た層に分ける。低い層は確保もI/Oも要らない` | "std is the builtin packages `core` and `std`. The package `core` holds no effect that reaches outside the process: it has no dependency, its only extern effect is `Panic`, and its extern rows are `Pure` or `Panics` and do not write. Allocation is no boundary, because every eml value lives on the heap. Modules of the package `std` that satisfy this rule move to `core`. `alloc` is reserved, and is either used or released when the layers are split." |
| SELF-16 | 327 | `` manifestに`unsafe = true`を書いたパッケージ。根のパッケージ、1つのファイル、REPLは暗に持つ ``。次の欄の`` `extern "C"`のすべての形、 `` | "The package `std` and the root package hold it. The root package is the package of the entry or the REPL session, fixed by the command's arguments, including its `tests/` entries, the anonymous root of a single file, and REPL sessions. Another package holds it only when the root package's manifest marks its dependency entry `unsafe = true`. The package `core` does not hold it."。「足すもの」の欄: "…every form of `extern "C"`, `link` items, …" |
| SELF-17 | 328 | `` 能力`internal`を持つパッケージ (stdのパッケージ、 ``と`` (根`Rt`)、 `` | "packages with the capability `internal` (the builtin packages `core` and `std`, …" と "(`abi.X` and `runtime.X`), " |
| SELF-18 | 331 | 段落の全体 | "The file `toolchain` at the toolchain root lists the toolchain packages other than the builtin ones, by their directory under the root, with their capabilities (`runtime`: `internal` and `kernel`; `abi`, `compiler` and `driver`: `internal`). The capabilities of the builtin packages `core` and `std` (`internal` and `builtin`) are fixed by the compiler. Their meaning is built into the compiler, and their assignment is data of the tree. A package holds capabilities only when its identity, its canonical directory, is the directory that `toolchain` lists under the toolchain root. A name grants none. The root is set by the installation or named by `--toolchain-root`. The builtin packages are never read from `--toolchain-root`; the compiler that builds always uses its embedded ones. The tier-1 permission is not a capability: the table above decides it. Reserved package names are `core`, `std` and `alloc`; no module root is reserved. The internal modules of the package `std` are `Std.Internal.*`." |
| SELF-19 | 361 | `能力を与えるのは、ツールチェーンの根の`toolchain`に挙げ、その根から読んだパッケージだけである。` … `manifest、環境変数、ほかの旗は能力を与えず` | "Only packages whose canonical directory is a directory that the toolchain root's `toolchain` lists under that root get capabilities. …A package's name, a manifest, environment variables and other flags grant no capability and name no root." |
| SELF-20 | 369 | 基準84 | "- Criterion 84 (always): the imports written in a toolchain package resolve only through that package's manifest dependencies and the builtin packages" |
| SELF-21 | 410 | 行`誰が`Unsafe`を持てるか` | 行を消す |
| SELF-22 | 413 | `` ツールチェーンのパッケージの中で利用者の根を探さない。`Rt`を`Std`と同じく予約する `` | "Capabilities attach only to packages whose canonical directory `toolchain` lists under the toolchain root. No name is reserved beyond `core`, `std` and `alloc`." |
| SELF-23 | 425 | `` \| 能力のファイルの書き方 \| パッケージを入れる設計 \| ファイル`toolchain`、manifestと同じ書き方 \| `` | "\| how the capability file is written \| the design that introduces the tiers \| The file `toolchain`, in the manifest's TOML subset, lists packages by directory under the root. A name written beside a directory is checked against that package's `[package] name`, and a mismatch is an S error; the name grants nothing \|" |
| SELF-25 | 62 | `その後でFFIとパッケージと層を入れ、` | "Then the FFI, packages' exports and versions, and the tiers come in, …" |
| SELF-26 | 260-266 (基準39) | 項目6の後 | 足す: "7. An addition to S's handling of packages: the readers of the manifest and of the file `toolchain`, discovery, and the package data of F's request. Only for a field, a file entry or request data that the stage's plan lists. The Rust side reads, validates and forwards; the meaning lives in F or in the eml tool. The commit changes every reader (Rust S, and the eml reader once one exists) and F's reading of the request together." 書き方は今の項目に合わせ、行頭を`  7. `にする |

(SELF-24は欠番である。)

## 3. SP-R: docs/future/stdlib.md

| ID | 行 | 今の文 | 置き換え (英語の下書き) |
|---|---|---|---|
| FSTD-1 | 39 | `stdを、Rustのcore、alloc、stdに似た層に分ける。低い層は確保もI/Oも要らない。` | "Modules of the package `std` that hold no effect reaching outside the process move to the builtin package `core`. `alloc` is reserved, and is either used or released when the layers are split." |

## 4. SP-C: std-prefixのClose

この表の「今の文」は`7887db98`の文である。SP-1、SP-2、SP-5がすでに変えた断片もあるので、Closeの時点の文に当て、置き換えがもうある行は飛ばす。

- docs/future/roadmap.md:
  - `std-prefix`の項目を消す
  - `module-root`の項目の`前提: `std-prefix``を`前提: なし`にする
  - 「最初の段は、既定では`std-prefix`にする」を`module-root`にする
  - `std-layers`の項目と、docs/future/stdlib.md:39 (FSTD-1の文) から、docs/spec/stdlib.mdの「`core`の境界」を引く
- docs/future: 最後のgrep (`git grep -nE '(^|[^A-Za-z_])Std\.[A-Z]' -- docs/future`) がまだ出す`Std.X`を、消した`std-prefix`の項目のほかに手で直す。SP-2の後には何も残らない見込みである
- docs/future/stdlib.md:12の`` `Prelude` の範囲: 今は `Bool`、`Ordering`、… を持つ。 ``を置き換える: "The Prelude is two modules. `core.Prelude` holds `Bool`, `Ordering`, `List`, `Option`, `Result`, `not`, the standard operators and fixities, and the classes `Eq`, `Ord`, `Show`, `Num`, `Div` and `Bits`. `std.Prelude` holds `IO`, `println`, `eprintln`, `exit`, `try_io` and `Cmd`." 引用は残す
- docs/implementation/status.md:

  | 行 | 今の文 | 置き換え (英語の下書き) |
  |---|---|---|
  | 25 | `` Preludeの`try_io`だけがhandleする `` | "only `std.Prelude`'s `try_io` handles it" |
  | 28 | 項目の全体 | "The standard library: the builtin packages `core` and `std` (the repository's `core/` and `std/`) are embedded in the binary. `core.Prelude` and `std.Prelude` are always loaded; other modules load when imported, as in `import std.Fs`." 引用は残す |
  | 58 | `モジュールとしてのPreludeと`Prelude.`の修飾、`の後 | 足す: "imports prefixed by a builtin package's name (an unknown package is E1064)," |
  | 60 | `` `Prelude.Bool` と `Main.Bool` `` | `` `core.Prelude.Bool` and `Main.Bool` `` |

- docs/overview.md:

  | 行 | 今の文 | 置き換え (英語の下書き) |
  |---|---|---|
  | 35 (`IO`) | `Prelude が宣言する` / `Prelude の外から見えず、Prelude の `try_io`` | 3か所とも`std.Prelude` |
  | 36 (`Panic`) | `Prelude が宣言する` / `Prelude の外から見えない。Prelude の `panic`` | 3か所とも`core.Prelude` |
  | 89 | `` 標準ライブラリのモジュール (`Fs`など) も、Preludeのほかはimportして修飾付きで使う。 `` | "The standard library is the builtin packages `core` and `std`. Their modules are imported with the package's name first (`import std.Fs`) and used qualified. The two Preludes are visible without an import." |
  | 90 | `` 標準ライブラリはバイナリに埋め込んだ`std/`のツリーから読み、Preludeは`std/Prelude.em`である。 `` | "The standard library is read from the trees `core/` and `std/` embedded in the binary. The Preludes are `core/Prelude.em` and `std/Prelude.em`. The package `core` holds no effect that reaches outside the process." |

SP-Cの完了の条件 (docs/futureと概要の分):

- `git grep -nE '(^|[^A-Za-z_])Std\.[A-Z]' -- docs/future` → 何も出ない
- `grep -c '`std-prefix`' docs/future/roadmap.md` → `0`
- `grep -cE '^- `module-root`:.*前提: なし。' docs/future/roadmap.md` → `1`
- `git grep -nE '`Prelude.Bool` と|`std/Prelude.em`である' -- docs/overview.md docs/implementation/status.md` → 何も出ない
- `cargo nextest run -p eml_cli --test integration -E 'test(citations::)'` → 通る

## 5. MR-C: module-rootのClose

4と同じく、「今の文」は`7887db98`の文で、Closeの時点の文に当てる。

- docs/future/roadmap.md:
  - `module-root`の項目を消す。後に回した項目は、計画の10の表のとおり「その後の項目」へ移す
  - `front-seam`、`interface-export`、`port-base`の前提から`module-root`を除く (残りがなければ`なし`)
  - 「最初の段は、既定では`module-root`にする」を、利用者が決めた次の段にする (`module-root`の計画の10のQ-19。利用者は`front-seam`に決めた)
  - `spec-groups`の項目 (51) の`` `extern "C"`は今どのモジュールにも開いている ``を置き換える: "`extern "C"` and `link` are open to the packages that hold the `unsafe` permission (declarations.md 「`unsafe`の許し」)"
- docs/future/selfhost.md: `` - ディレクトリ ([モジュールと名前解決](../spec/modules.md)の「import の循環」) はパッケージに含まれ、パッケージはDAGをなす `` (315) の箇条を消す。modules.mdの「パッケージ」がもう書いているためである。どの基準も消さず、番号も変えない
- docs/future/ffi.md:19の表の行`| 1 | 宣言の場所 | 利用者のモジュールに `extern "C"` を書ける。…`の最初の文を置き換える: "`extern "C"` can be written in the modules of a package that holds the `unsafe` permission (the root package, a dependency the root grants with `unsafe = true`, and `std`)." 2つ目の文 (E1033を狭める) は残す
- docs/implementation/status.md:

  | 行 | 今の文 | 置き換え (英語の下書き) |
  |---|---|---|
  | 58 | `エントリのファイルのディレクトリを根にしてimportをたどる読み込み、` | "packages (the manifest `eml.toml`, found upward from the entry file or given by `--manifest`; path dependencies forming a DAG; test-only dependencies; the library `src/` and the entries under `tests/`; imports prefixed by a dependency key; the `unsafe` permission for `extern "C"` and `link`); the single-file program rooted at the entry's directory; the whole-library check `eml check --manifest`;" |
  | 60 | 項目の終わり | 足す: "A module of another package is shown in the form valid where the name appears (`a.Base.Vec.Vec` from a dependent, `Base.Vec.Vec` inside `a`)." |
  | 68 | `再エクスポート (`pub import`)、` | "re-export (`pub import`), a package's export list, the orphan rule per package, package versions and the lock file, `eml pkg`," |
  | 節「C の関数の呼び出し」(237) | — | 新しい項目: "`extern "C"` and `link` can be written in the root package, in the builtin package `std`, and in a dependency that the root package's manifest marks `unsafe = true`; elsewhere they are E1065 ([宣言](../spec/declarations.md)の「`extern "C"`」)." |

- docs/overview.md:
  - 89の`` importの循環は、1つのディレクトリ (名前から最後のセグメントを除いたもの) のモジュールの間でだけ許す ``を置き換える: "A package is a directory with `eml.toml`, holding one library (`src/`) and entries. Dependencies are given by path. A dependency's modules are imported with its key first (`import compiler.Base.Vec`), and the package's own modules without a prefix. Import cycles are allowed only between modules of one directory of one package." modules.mdの「パッケージ」を引く
  - 90の`` ABI の文字列を付けた `extern "C"` は C の関数の宣言で、利用者のモジュールにも書ける。 ``を置き換える: "`extern "C"` with an ABI string declares a C function; it can be written in the packages that hold the `unsafe` permission." 宣言の「`unsafe`の許し」を引く

MR-Cの完了の条件 (docs/futureと概要の分):

- ``grep -c '`module-root`' docs/future/roadmap.md`` → `0`
- `grep -c 'はパッケージに含まれ、パッケージはDAGをなす' docs/future/selfhost.md` → `0`
- `grep -cE '^- 基準[0-9]+' docs/future/selfhost.md` → `94`
- `grep -c 'E1065' docs/implementation/status.md` → `1`以上
- `git grep -n 'どのモジュールにも' -- docs ':!docs/plans' ':!docs/reports' ':!docs/briefs'` → 何も出ない
- `cargo nextest run -p eml_cli --test integration -E 'test(citations::)'` → 通る
