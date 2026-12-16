# S2 response (F): a test library in pure eml

## What I changed in r2, and why

The main conclusion of r2 holds: `Std.Test` in std, no `extern`, no language rule, shipped in `port-base`, no new stage. The corrections are below; each is marked "(F)" in the text.

1. **A file that never calls `run` passed.** A program that prints and returns exits 0 [V: `f-probe-norun.em` on the r2 binary, exit 0]. The pass condition of the runner of files is now "exit code 0 and the last stdout line is the summary line".
2. **The runner's working directory was unspecified.** p3 run from another directory ended as `runtime error: cannot open data.txt` with no summary [V]. The runner now fixes the cwd.
3. **`port-base` duplicated a runner.** `module-root` already adds "a runner of rooted directories with a split for the 1 s rule" [V roadmap.md:54]. `port-base` now uses that runner; `module-root` gets one clause.
4. **`driver-eml` reused code of a stage it does not depend on.** `eml-pkg` is order-free and not a prerequisite of `driver-eml` [V roadmap.md:105, 123]. The text is now "one core, written by whichever stage closes first".
5. **G-2 contradicted the positions route.** r2 forbade any `extern` in `Std.Test` and also named "an `extern` row that reads the caller's origin" as the post-freeze route. Now: `Std.Test` declares no `extern`; what it needs from the runtime is a general std function in another module.
6. **The pre-freeze check was not a decision.** "If writing tests turns out to need a language feature, decide it" has no owner or record. `bench-compiler-v2`'s plan now records a verdict (default: none), and the trial covers the shapes that carry the 2,449 tests: about half are snapshots (1,221 of 2,449 [V grep]).
7. **The corpus trial could not be written as stated.** std has no directory listing (`Std.Fs` has `read_text` and `write_text` only [V std/Fs.em]). The trial reads its cases from a list file, which is also what `port-syntax` says [V roadmap.md:71].
8. **Promotion was deferred on a wrong reason for half of it.** Only *inline* expected texts need CST rewriting. Expected texts in files are rewritten with `Fs.write_text`. File goldens with an accept flag are now part of the pre-freeze trial; inline promotion stays deferred.
9. **Helpers sat in production directories.** `<Layer>/Testing.em` is checked by grep only. Default is now a test root (`--root compiler/tests`, modules `Testing.<Name>`), which the production build does not pass, so a production import of a helper fails to compile. `<Layer>/Testing.em` is the fallback if `module-root`'s design cannot do it.
10. **Added: production code never imports `Std.Test`.** Then it is outside the tree the bundle builds and its API is not bound by the transition procedure [V selfhost.md「言語の凍結と移植の間の規則」].
11. **Roadmap drafts trimmed to policy.** 「決めたこと」 is policy and details belong to the stage's design [V roadmap.md 「進め方」]. The `eml-pkg` draft no longer fixes flags, 60 s or `SLOW` lines.
12. **G-5 narrowed, G-9 dropped as a criterion.** "std tests MUST stay UI tests" had no end condition. G-9 was a check on this document's own drafts, not on the implementation; it is now a note in §5.

---

Tags: [V] verified (how is given), [I] inferred. r2's [V] results come from the binary `/tmp/claude-1000/-home-arakaki-Projects-eml/904bcbc4-e46b-4561-9559-8192c66ebd2a/scratchpad/patterns/wt-target/release/eml` (HEAD 4eebf3c3 plus `std/Test.em` and its `STD` row). I re-ran p3 and p5 on it and got the quoted outputs [V].

## 1. Conclusion

1. **Yes, a small library is needed: the std module `Std.Test`**, written in eml with no `extern` and no language support, shipped in `port-base`. [V: embedded and run]
   - **Public items:** the effect `Check` with `check_failed`, `data Test <e>`, `test`, `group`, `check`, `check_eq`, `check_text`, `run`.
   - **Consumers:** `compiler/tests/` from `port-base` on; later `runtime/`, `driver/` and user packages.
   - **Not consumers:** `tests/ui` (snapshot-based, moved 1:1). Production modules never import it (F).
2. **Layers.**
   - **Library, one process:** labelled checks that do not stop the test, per-test `Panic` isolation, groups, a name filter, `--uncaught`, exit code 0 or 1. The collector is outside `try_panic`. [V p3]
   - **Runner of files, one child process per file:** discovery, a fixed cwd (F), isolation from limits, IO failures and `exit`, a time limit, parallelism, the ignore mark. A file passes when it exits 0 and its last stdout line is the summary (F).
     - Until `eml pkg test` exists, it is the Rust runner that `module-root` adds (F).
     - After, it is `eml pkg test`. It and `driver/`'s UI runner share one core.
   - **Golden output:** inline `check_text`. Expected texts in files with an accept flag are tried before the freeze (F).
   - **Deferred:** property tests, rewriting inline expected texts, source positions, discovery by naming.
3. **Where tests live.**
   - Entry files under `compiler/tests/<Layer>/`, testing `pub` items only. No `pub tests` in production modules.
   - Shared helpers are modules `Testing.<Name>` under the test root `compiler/tests` (F). Fallback: `<Layer>/Testing.em`.
4. **No language support before `language-cut`: the bet is sound, and its loss is bounded.** (F: reasons restated)
   - Names and labels are run-time strings [V p5]. Multi-line and raw string literals exist for inline texts [V lexical.md:90-91].
   - The verdict is recorded in `bench-compiler-v2`'s plan after a trial of the three heavy shapes (§5.2).
   - If positions are wanted later, there are two routes, in this order:
     1. A general std function that returns the current backtrace as text, built on the tables of `native-backtrace`. It is an `extern` row with no front-end special case, which the freeze allows [V selfhost.md]. It loses frames that ended in a tail call [I], and it needs the tables at run time, which is an open point of `native-backtrace` [V roadmap.md:57].
     2. An implicit caller location (the shape of `HasCallStack` or `#[track_caller]`). This is a language addition and goes through the "追加の行" path: one commit over Rust, `spec/` and every ported part of F [V selfhost.md].
   - Neither route is closed by the freeze, so deciding "none" now costs at most route 2 later.
   - A `test` declaration is not needed at any point: it buys discovery, and discovery is tooling.
5. **std is the right home.** (F: reasons added in §2)
6. **Roadmap.** No new stage. Amend `module-root`, `port-base`, `bench-compiler-v2`, `packages`, `eml-pkg`, `driver-eml`; add 4 items to 「その後の項目」. In selfhost.md, rewrite 基準52 and add a 「道具」 bullet.
7. **`patterns`: no effect.** The library uses no guard, `as` or or-pattern. [V: p3 to p6 type-check on HEAD]

## 2. Rationale

**Why a library.**
- The port stages move unit tests [V roadmap.md:71-79]; `port-base` creates `compiler/tests/` [V roadmap.md:60].
- The front-end crates hold 279 + 2449 `#[test]` [V dossier §5]. In `tests/` of the five crates, 1,221 of 2,449 are `assert_snapshot!` or `assert_debug_snapshot!` calls (syntax 142/418, hir 159/387, types 388/545, core_ir 373/563, lir 159/536) [V grep] (F).
- Byte-equality with stage 0 (基準37) covers layer outputs, not F-only APIs [I].

**Why std, and not a package or `compiler/Base`.** (F)
- `runtime/` and users cannot import `compiler/` once the DAG exists [V selfhost.md「移植の構成」].
- A separate package cannot exist before `packages`, and the first consumer is two parts earlier. Until then the only shared place is std.
- std changes that need no front-end special case are a standing exception to the freeze [V selfhost.md].
- `Std.Test` is used only by test entry files and test helpers. The bundle builds the production trees, so `Std.Test`'s path and API are not under the transition procedure, and they may change freely after the tag [V selfhost.md: "バンドルが組む木が使うstdのパスとAPI"]. This holds only while production modules do not import it (G-6).
- In the split of std into layers, `Std.Test` goes in the top layer (it uses `Env.args`, `println`, `exit`). Whether it becomes a toolchain package of its own under root `Std` is that stage's decision; the module path does not change either way [I].
- Precedents with the library in std: Go `testing`, Zig `std.testing`. Rust keeps `test` as a toolchain crate beside std, which is the same position after the layer split.

**Why the collector is outside `try_panic`.** p3's "fail then panic" printed `before`, `also before: expected 1, got 2`, `panicked: division by zero`, in that order [V, re-run].

**Why labels and no positions.**
- `try_panic` returns only the message [V stdlib.md「`try_panic`」].
- p5 printed `FAIL square/two: square 2: expected 4, got 5` [V, re-run]. The runner of files prints the file, so a failure is located by (file, test name, label).
- `--uncaught` locates a panic [V p3].
- Alcotest and tasty-hunit (before `HasCallStack`) ran large suites on names and labels alone [I: background knowledge] (F).

**Why process isolation lives outside the library.**
- `try_panic` does not catch IO failures, `exit`, limits or checked-heap errors [V stdlib.md]. p3 from the wrong directory ended the whole file at the first IO failure, with no summary [V] (F).
- `Async.timeout` acts only at cancel points [V stdlib.md:1210].

**Why the summary line is part of the pass condition.** (F)
- A file whose `main` never reaches `run` exits 0 [V]. So does a test that calls `exit 0` [I].
- The summary is the last thing `run` prints before returning or `exit 1` [V `std/Test.em`].

**Why separate test files and no `pub tests` export.**
- Module surfaces are compared values (基準45-47) [V]. A `pub tests` value would put test code into each surface and into F's own compile [I].
- Module paths are `UIDENT ('.' UIDENT)*` [V grammar.md:55], so nothing under root `compiler` can import through the lowercase `tests`. A second root `compiler/tests` makes `compiler/tests/Testing/X.em` the module `Testing.X`, and the two roots cannot name the same file [I: `module-root` is not designed] (F).

**Why each test file is its own entry.** The entry module is `Main` whatever the file name [V modules.md]. Arguments after the file go to the program [V p3].

## 3. Alternatives rejected

- **`test` declarations or `expect` (Zig, Roc):** a language rule ported through every layer, for discovery only.
- **Implicit caller location now:** a special case in the type checker and in evidence passing, before any eml test has shown labels to fail. Route 2 stays open (F).
- **A position literal passed by hand (`check_eq #pos …`):** noisier than a label and says less (F).
- **Attributes, or naming discovery with a generated `main`:** no reflection exists; discovery is tooling and can come later.
- **`pub tests` exported from production modules:** test code in surfaces and in F's compile.
- **Library in `compiler/Base/` or a `testlib/` root:** `runtime/` and users cannot share the first; the second needs a `--root` in every user command until packages (F).
- **Helpers in `<Layer>/Testing.em` as the default:** production directories then hold test code, and only grep keeps production from importing it (F). Kept as fallback.
- **A second Rust runner in `port-base`:** `module-root` already owns one (F).
- **Exit code alone as the pass condition:** passes a file that runs no test (F).
- **Collector inside `try_panic`:** loses the checks that failed before a panic.
- **Parallelism and timeouts inside `run`:** cannot contain limits, `exit` or loops with no cancel point.
- **Moving `tests/ui` to assertions:** loses both modes, workers, seeds and `RunStats` pinning; `driver-eml` fixes a 1:1 move [V roadmap.md:123].
- **A separate stage:** the library is 90 lines and its first consumer is `port-base`.

## 4. Assumptions

- `module-root` lets an entry file lie under a root, and lets one root lie inside another (`compiler` and `compiler/tests`) [I]. If not, use the fallback of §1.3. (F)
- `packages` compiles a package's `tests/` as part of the package, so test files import modules the package does not show outside [I]. Drafted as a 論点 of `packages` (§5.2). (F)
- A file stays within 1 s when it imports only `Base/` and few modules; p3 took 25 ms [V r2 `time`]. Heavier files carry the mark.
- A tail-resumptive `fn` clause of `Check` runs on the performer's stack, so a backtrace taken in the collector would include the test body [I]. Needed only for positions route 1. (F)

## 5. Implications for implementation

### 5.1 `Std.Test`

Source as probed: `/tmp/claude-1000/-home-arakaki-Projects-eml/904bcbc4-e46b-4561-9559-8192c66ebd2a/scratchpad/patterns/wt/std/Test.em` (90 lines). Signatures are unchanged from r2:

```haskell
pub effect Check where
  check_failed : String -> Unit           -- once; the collector records and resumes

pub data Test <e> =
  | Test String (Unit -> <Check, Panic | e> Unit)

pub test       : String -> (Unit -> <Check, Panic | e> Unit) -> Test <e>
pub group      : String -> List (Test <e>) -> List (Test <e>)      -- names become "prefix/name"
pub check      : String -> Bool -> <Check> Unit
pub check_eq   : (Eq a, Show a) => String -> a -> a -> <Check> Unit  -- label, expected, actual
pub check_text : String -> String -> String -> <Check, Panic> Unit  -- label, expected, actual
pub run        : List (Test <IO | e>) -> <IO, Panic | e> Unit
```

The contract of `run`, written in `docs/spec/stdlib.md`「`Std.Test`」 in the implementing commit:
- **Arguments (`Env.args`):** `--uncaught` is a flag; every other argument is a filter. A test runs if its full name contains any filter; with no filter all run.
- **Order:** list order.
- **Output:** per failing test, one line per recorded failure in order, `FAIL <name>: <message>`. A caught `Panic` is recorded last as `panicked: <message>`.
- **Summary:** the last line of stdout is `<p> passed, <f> failed`. It is printed on every path where `run` returns or exits. (F: stated as a guarantee, because the runner relies on it)
- **Exit:** `exit 1` if f > 0, otherwise a normal return.
- **`--uncaught`:** the selected tests run without `try_panic`; a `Panic` ends the program as a runtime error with its position, and no summary is printed. Only for locating a panic.
- **Messages:** `check`: the label. `check_eq`: `<label>: expected <show e>, got <show a>`. `check_text`: `<label>: first difference at line <n>; actual:\n<actual>`, lines from 1.
- **Test bodies:** a body must not capture a `Lin` value (E3001 at `test`) [V p4]; open resources inside the body [V p3 "file"].
- **Imports:** write `import Std.Test`, since a user-root `Test.em` shadows `import Test` [V modules.md:80].
- **No `extern` in `std/Test.em`.** A runtime facility it needs later (a backtrace) is a function of another std module. (F)

The contract of the runner of files (F). It applies to the Rust runner and to `eml pkg test`:
- **Command:** `eml run --root compiler --root abi --root compiler/tests <file>` for the `compiler` tree.
- **cwd:** the repository root; the package root once packages exist. Test files name data files relative to it.
- **Pass:** exit code 0 and the last stdout line matches `<p> passed, 0 failed`. On failure, show stdout and stderr with the file name.
- **Mark:** `-- ignore: <reason>` in the leading comment lines, read as text. It follows the form of the UI header marks [V dossier §1: `-- workers: skip (..)`]. Marked files leave the ordinary run.
- **Time:** the 1 s rule per file is checked locally, one file at a time; CI does not judge speed [V testing.md:1015].

Files the implementing commit touches for the std module:
- `std/Test.em`; the `STD` row in `crates/eml_hir/src/lib.rs`; the module list in `docs/spec/modules.md`「標準ライブラリ」 [V line 69]; `docs/spec/stdlib.md`「`Std.Test`」.
- UI tests in `tests/ui/run/std/`: one passing file; one failing file with a check failed before a panic and `--- exit: 1 ---`.
- `docs/implementation/testing.md`「テストの置き場所」: `compiler/tests/`, the test root, the mark, the pass condition.

### 5.2 Roadmap amendments (English draft; translate into the doc's Japanese)

These are policy only; flags, limits and output forms are for each stage's design (F).

**`module-root`, extend the clause "根を付けたディレクトリを流すテストの走らせ手と、1秒の規則のための分け方を足す" with:** (F)
> The runner runs each entry file of a directory as a child `eml run` with the given roots and a fixed working directory. An entry file may lie under a root, and a root may lie inside another root.

**`port-base`, append to 決めたこと; change 側 to "stage 0とF":** (F: no second runner; test root)
> Add `Std.Test` to std, written in eml with no `extern`: an effect for failed checks that records and resumes, named tests in an explicit list, and `run`, which prints a summary line and exits 1 on any failure. Each file under `compiler/tests/<Layer>/` is an entry file whose `main` calls `run`; it tests `pub` items only, and helpers shared by test files are modules under the root `compiler/tests`. The runner of rooted directories runs these files; a file passes when it exits 0 and ends with the summary line. Files marked `-- ignore: <reason>` in their leading comment lines leave the ordinary run and run in job `selfhost`. Production modules import neither `Std.Test` nor the helpers.

**`bench-compiler-v2`, append to 決めたこと:** (F: three shapes, a recorded verdict)
> Write `compiler_ref`'s tests with `Std.Test` in the three shapes the port will carry: tests made at run time from a list file of cases, inline expected texts, and expected texts in files with a way to accept changed output. The plan records, as a condition of the tag, whether tests need a language rule (a caller location, a declaration); the default is none.

**`packages`, append a 論点:** (F)
> 論点: the entry files of a package's `tests/` are compiled as part of the package and import the modules it does not show outside.

**`eml-pkg`, replace "`compiler/tests/`をRustの走らせ手から移す" with:** (F: trimmed)
> Add `eml pkg test`: it runs each entry file of a package's `tests/` as a child process with a time limit and in parallel, under the same pass condition and ignore mark as the Rust runner. Move `compiler/tests/` off the Rust runner and delete that runner's use for it.

**`driver-eml`, after "UIテストの走らせ手を`driver/`に書き、スナップショットを1対1で移す (期待値は変えない)", add:** (F: no hidden prerequisite)
> The UI runner and `eml pkg test` have one core that starts, time-limits and parallelizes child processes; whichever of the two stages closes first writes it.

**「その後の項目」「実行系」, add 4 items:**
- Property tests in `Std.Test` (generators and shrinking).
  - Reason for deferring: std has no random module, and the port's evidence is byte-equality and the mutation corpora.
  - Condition to revisit: a unit of `compiler/` or `runtime/` needs randomized inputs that a corpus does not give, or std gets a random module.
- Rewriting an inline expected text of a failed `check_text` in place. (F: inline only)
  - Reason for deferring: it needs CST rewriting, which the rewriting tool provides. Expected texts in files are accepted without it, and a failure prints the whole actual text.
  - Condition to revisit: the rewriting tool exists and inline expected texts change in bulk.
- Source positions in `Std.Test` failures. (F: two routes)
  - Reason for deferring: the file, the test name and the label locate a failed check, and `--uncaught` shows a panic's position. A backtrace function in std gives positions without a language rule but loses tail-called frames; an implicit caller location is a language addition.
  - Condition to revisit: a failing check cannot be found from its file, name and label, or a caught `Panic` has to be rerun with `--uncaught` often enough to cost time.
- Discovery of tests by naming, with a generated `main`.
  - Reason for deferring: explicit lists need no reflection.
  - Condition to revisit: a test is found that was written but never listed.

Check against 「進め方」: stage names appear only in the roadmap drafts; the 「その後の項目」 items name no stage and carry both a reason and a condition; the amendments are 決めたこと or 論点 [V roadmap.md:13-41 read].

### 5.3 selfhost.md amendments (English draft)

**「移植の構成」 基準52, replace with:** (F: summary line, test root, no import of `Std.Test` from production)
> 基準52 (while tests that build `compiler/` exist):
> - Each `.em` under `compiler/tests/<Layer>/` is an entry file whose `main` calls `Std.Test`'s `run`. It passes when it exits 0 and its output ends with the summary line. It tests `pub` items only.
> - Modules outside `compiler/tests/` import neither `Std.Test` nor the helper modules of the test root.
> - The ordinary run keeps the 1-second rule per file. Files marked `-- ignore: <reason>` in their leading comment lines leave the ordinary run and run in job `selfhost`.
> - The local loop tests with F1, and CI tests with F2.

**「移植の構成」, in the paragraph after the table, after "`compiler/`は`--root compiler --root abi`で組む", add:** (F)
> Its tests add `--root compiler/tests`.

**「道具」, add a bullet:** (F: shortened to what outlives the implementing stage)
> Tests: eml code is unit-tested by eml programs that use `Std.Test`, with no language support. One runner of files starts each test file as a child process, and the UI-test runner uses the same core. UI tests stay snapshot tests.

No stage name appears in the selfhost.md drafts, and 基準52 keeps its condition in parentheses [V by reading the drafts against roadmap.md:27].

## 6. Unresolved items, with defaults

- **Helper location** (F): default the test root `compiler/tests` with modules `Testing.<Name>`; fallback `<Layer>/Testing.em` plus the grep of G-6. `module-root`'s design decides.
- **File goldens in `Std.Test`** (F): default a function `check_file label path actual` and a `run` flag `--accept` that writes the actual text with `Fs.write_text`. `bench-compiler-v2`'s trial decides the form; adding the flag changes `run`'s contract, so it is a plan row (G-8). Not probed [I].
- **`--workers 1` in the runner:** default not passed. `Std.Test` needs no workers [V].
- **Async tests:** allowed via `Test <IO, Async>`. Not probed.
- **Where std's pure-function tests go once std is a package with `tests/`** (F): default they stay UI tests; a stage that moves any lists them as pass/fail changes.

## 7. Additional checks

- Re-ran p3 (in its directory) and p5 on the r2 binary: outputs and exit codes as r2 quotes. [V]
- p3 from another directory: `runtime error: cannot open data.txt: not found`, exit 1, no summary line. [V]
- A program with no `run` call: exit 0. [V `/tmp/claude-1000/-home-arakaki-Projects-eml/904bcbc4-e46b-4561-9559-8192c66ebd2a/scratchpad/patterns/f-probe-norun.em`]
- Snapshot share of the front-end integration tests: 1,221 of 2,449. [V `grep -rho` of `#[test]` and `assert_(debug_)snapshot!` in `crates/eml_{syntax,hir,types,core_ir,lir}/tests`]
- `Std.Fs` exports `read_text` and `write_text` only; no directory listing. [V `std/Fs.em`]
- Multi-line strings `"""` and raw strings `r#"…"#` exist. [V lexical.md:90-91]
- `module-root` already carries a runner of rooted directories. [V roadmap.md:54]
- `eml-pkg` is not a prerequisite of `driver-eml`. [V roadmap.md:105, 123]
- After the tag, std is free except for paths and APIs the bundle-built tree uses. [V selfhost.md「言語の凍結と移植の間の規則」]
- Not checked: `--root` behaviour (not implemented), the backtrace route, `check_file`.

## 8. Conformance criteria

- **G-1. Each `.em` directly under a `tests/<Layer>/` directory of `compiler/`, `runtime/`, `driver/` or `abi/` MUST be an entry file whose `main` ends in `Std.Test`'s `run`. Nothing outside `std/Test.em` MAY handle `Check`.**
  - Assertion helpers are ordinary functions that report through `check`, `check_eq` or `check_failed`.
  - Why: one contract with the runner of files.
  - How to check: the runner's pass condition (G-4) fails a file that does not reach `run` (F: replaces the grep for `Test.run`); `grep -rnE "(fn|ctl) check_failed" --include=*.em` hits only `std/Test.em`.
- **G-2. `std/Test.em` MUST declare no `extern` and use no `unsafe` or internal feature. A language rule for tests (declaration, attribute, `expect`, caller location) MUST NOT be added except as the verdict of the pre-freeze trial or, after the freeze, as an approved addition row.** (F: the escape is named; an extern elsewhere in std is allowed)
  - Why: the freeze and the port cost.
  - How to check: `grep -n extern std/Test.em` is empty; the implementing stage's diff of the language group of `docs/spec` adds nothing for tests.
- **G-3. `run` MUST follow §5.1's contract**: collector outside `try_panic`, order of failures, message forms, the summary as the last stdout line, exit 1 iff any failure, the meaning of `--uncaught`.
  - How to check: UI tests in `tests/ui/run/std/` pin a passing file, and a failing file with a check failed before a panic plus `--- exit: 1 ---`.
- **G-4. `run` MUST stay sequential, without timeouts or processes. The runner of files MUST own isolation, the cwd, time limits, parallelism and the mark, and MUST pass a file only on exit code 0 with the summary line last.** (F: pass condition and cwd)
  - There is one such runner at a time: the Rust runner of rooted directories, then `eml pkg test`.
  - How to check: `std/Test.em` imports none of `Async`, `Exec`, `Proc`; a test of the runner feeds it a file that prints and returns without `run`, and a file that fails one check, and expects both to fail.
- **G-5. `tests/ui` MUST NOT be rewritten into `Std.Test` assertions. While std is not a package with `tests/`, new std behaviour tests MUST be UI tests.** (F: end condition)
  - How to check: `grep -rlE "import (Std\.)?Test" tests/ui` lists only the UI tests of `Std.Test`.
- **G-6. Modules outside the test trees MUST NOT export tests, import `Std.Test`, or import a test helper module.** (F: `Std.Test` added; enforced by the roots)
  - Why: surfaces (基準45-47), F's own compile, and keeping `Std.Test` out of the tree the bundle builds.
  - How to check: the production build passes no test root, so a helper import fails to compile; the import scan of 基準43 finds no `Std.Test` import outside `tests/`. With the fallback layout, the same scan also covers `<Layer>.Testing`.
- **G-7. Each test file MUST meet the 1-second rule alone, or carry `-- ignore: <reason>` and run in job `selfhost`.** The mark is the only exclusion.
  - How to check: `cargo nextest run -j 1` on the Rust runner's tests; after that, the per-file times `eml pkg test` reports when run one at a time.
- **G-8. Changes to `run`'s contract (arguments, output, exit) and the deferred kinds (property tests, inline rewriting, positions, discovery) MUST come through a roadmap item or a plan row.** New check functions over `Check` need only a UI test, added by the stage that first uses them.
  - How to check: the stage plan lists the change.
