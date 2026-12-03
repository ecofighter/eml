# JT-3a review (`Prepare the native run for the scheduler`): adversarial, fresh

Staged diff at HEAD 5a5cbee4, base f1f843d2. Read-only: no cargo or build. One experiment ran outside the repository (Python + ctypes against the system glibc 2.44, in the session scratchpad).

## Findings

### F-1 (should-fix; not soundness): `stack::the_caller_pair_brackets_the_stack_pointer` can fail for reasons unrelated to the code, because glibc caches thread stacks
- Where: `crates/eml_nrt/src/stack.rs`, the test, `assert!(SIZE / 2 < width && width <= SIZE, ...)` on a thread spawned with `stack_size(4 << 20)`.
- What: glibc's `get_cached_stack` (nptl/allocatestack.c) reuses the smallest cached stack that is at least the requested size and at most 4x that size. It then reports the larger block's size. `pthread_getattr_np` / `pthread_attr_getstack` report the real block, so `caller()` correctly returns a width of up to 16 MiB for a 4 MiB request.
- Evidence (system glibc 2.44, threads created through `pthread_attr_setstacksize`, the same path Rust's `Builder::stack_size` takes): a thread of 8 MiB is joined, then a thread of 4 MiB is started, and `pthread_attr_getstack` reports `0x800000` for the second thread. After a 16 MiB thread exits, a 4 MiB request again gets `0x800000`, the smallest cached block. A fresh 4 MiB request reports `0x400000`.
- Consequence: the test fails, with `caller` correct, whenever a thread whose stack is between 4 and 16 MiB has exited earlier in the same process. Two cases:
  1. `cargo test` (one process per binary) with `RUST_MIN_STACK` between 4 and 16 MiB in the environment. libtest's per-test threads then leave 8 MiB stacks in the cache.
  2. A later unit test in `eml_nrt --lib` that starts and joins a sized thread in that range. JT-3b adds `stack::a_small_calling_thread_refuses_a_merged_run` "(sizes its own thread)", `exec::` tests, and possibly `sequence::run` workers with a small `Options.stack`.

  Under nextest (one process per test) it cannot happen today. That makes it latent, and order-dependent once it appears.
- Fix: keep the lower bound and make the upper bound robust. Option (a): `width <= 4 * SIZE` with a comment naming glibc's stack cache. It still catches a base far below the stack, though the "top - 16 MiB" mutant would then need a larger offset. Option (b): pick a `SIZE` no other thread in the binary can be near: some other thread would have to have a stack between SIZE and 4·SIZE. Either way the comment should say why the bound is not `SIZE`.

### F-2 (should-fix; docs): architecture.md 「外部 crate」 now omits `eml_nrt` from the `libc` and `windows-sys` rows
- Where: `docs/implementation/architecture.md` 「外部 crate」, rows `libc` and `windows-sys`.
- What: both rows list which crate uses the crate for what. The `libc` row covers `eml_io` (unix: sockets, `pthread_sigmask`, ...), `eml_sched` (unix: `Doorbell`) and `eml_vm` (unix tests). The `windows-sys` row covers `eml_io` (IOCP, Winsock, ...). This commit adds `libc` under `cfg(unix)` and `windows-sys` under `cfg(windows)` to `eml_nrt` (`pthread_getattr_np`, `pthread_attr_getstack`, `pthread_attr_destroy`, `gettid`, `getpid`, `pthread_get_stackaddr_np`, `pthread_get_stacksize_np`, `GetCurrentThreadStackLimits`), and neither row says so.
- The report's claim "architecture.md has no per-crate external list to edit" is not true of this section. The brief asked for 「外部 crate」 "if it lists them".
- Consequence: the docs no longer describe the tree (JG-13). The section is where a reader looks for why the runtime closure links `libc`.
- Fix: one clause in each row ("`eml_nrt`はunixだけで依存し、呼ぶスレッドのスタックの範囲 (`stack.rs`の`pthread_getattr_np`…) に使う" and the Windows counterpart). The `eml_nrt` bullet of 「crate の依存関係」 could also say "(unixでは`libc`、Windowsでは`windows-sys`にも)", as the `eml_sched` bullet does; that one is optional.

### F-3 (should-fix, decide before JT-3b; design, not soundness): `start` / `resume` / `job` as `Option<Door>` departs from H-2
- Where: `crates/eml_nrt/src/image.rs` `Entrances { .., start: Option<Door>, resume: Option<Door>, job: Option<Door> }`.
- What: H-2 says "three stubs the code generator emits once per machine … the stand-in tests of `eml_nrt` supply Rust thunks". So from JT-3b on, every real run has all three stubs, and the stand-ins are meant to supply thunks. The report says the `Option` exists "because the stand-in tests of `eml_nrt` that run only a root need not supply them". After JT-3b, `None` would only ever come from a test. That is a test-only shape on a production type, which CLAUDE.md ("no … flags, test-only fields") and JG-10 rule out. It also invites a `None` arm in `NativeExec::enter`.
- Failure if JT-3b reaches `None` where a stub is needed: as long as the arm is an `expect` or a returned error, it is a Rust panic or internal error in `Exec::enter` (the loop records the panic; runtime.md 「runの手順」 4), not UB. It would become unsound only if someone used `unwrap_unchecked` or a dummy thunk. Nothing in this commit reads the fields.
- `root_result: Option<Door>` is what H-2 asks for and is legitimately optional. Not part of this finding.
- Fix (Steward's choice): either JT-3b turns the three into `Door` (stand-ins pass Rust thunks, as H-2 says) and the plan records this, or the three fields are dropped from this commit and arrive with the stubs in JT-3b. The second avoids touching all seven literals twice. In this commit only the `None` literals in tests and `jit.rs` would change.

### F-4 (nit; docs): vm.md's list of `Finished`'s fields does read as complete; it is already wrong, and the plan rules it stays as it is
- Where: `docs/spec/vm.md:1141`: "`Machine::run`、`run_shown`、`eml_vm::execute`は、成功すると`Finished { stats, exit, preemptions, workers, placed, placed_tasks, pinned_tasks, placed_jobs }`を返す", then one gloss per field.
- My reading: the list is a struct pattern without `..` and is followed by a gloss for every field named, so it reads as the complete list. It is not complete: `holds_raised` and `holds_lowered` were already missing at the base, and this unit adds three more fields the VM returns. I disagree with the report's reason ("does not read as complete"). The outcome is right anyway: plan 7.2 JT-3a says "vm.md's list of `Finished`'s fields is not edited [A]", and JG-1 allows vm.md edits only for sentences a unit makes false. This sentence was false before this unit.
- Fix: record it for whoever restates vm.md (JT-21, or the VM's retirement). The smallest true edit would be a trailing `..` in the pattern. Not for this commit.

### F-5 (nit; docs): the runtime.md sentence and the `config.rs` comment describe a mapping no engine implements yet
- runtime.md 「runの手順」 6: "`Finished`の`claims`、`join_waits`、`reorders`は、同じ名前のこの数の欄で、VMはどれも0を報告する". `config.rs`: "スケジューラが`Outcome.counts`に数える". In this commit no engine passes `Outcome.counts` into `Finished`. Native code still reports 0, which native.md 「実行の始めと終わり」 states ("スケジューラが数える欄は0"); that statement is still true. Read strictly, the runtime.md sentence is a naming statement and is true. Read as "these fields carry the counts", it is true only from JT-3b. Acceptable, but JT-3b's Fable reviewer should check that it then holds.
- `config.rs`: the doc comment is attached to `claims` only, so rustdoc shows nothing for `join_waits` and `reorders`. The same pattern exists for `holds_raised` / `holds_lowered`. Also, "…取った仕事の数、`fork::wait_join`の呼び出しの数、頭でない項の選びと128より短い予算が切れた数の和" can be read as one sum of all three. A per-field `///`, mirroring `sequence::Counts`, would be clearer. Names and meanings match `sequence::Counts` (claims, join_waits, reorders) and `fork::wait_join` exists (`crates/eml_sched/src/fork.rs:71`).

### F-6 (nit): an overlong `# Safety` comment line in `run.rs`
- `crates/eml_nrt/src/run.rs:50`: "/// コードへの正しい呼び出しであるか、そのコードの規則を守る代役を走らせる。代役は`ctx`をworkerのスレッドの上でだけ使い、emlのコードかエントリの" is 94 characters (the neighbouring lines are 54 to 85). The partial rewrap after the rename left it long. Rewrap the paragraph. The contract itself is the same as before, with the new names.

### F-7 (nit): the Miri `ignore` reason is half accurate
- `#[cfg_attr(miri, ignore = "Miri runs neither inline assembly nor these OS calls")]`. Inline assembly (`arch::stack_pointer`) alone justifies the ignore. As far as I know, Miri does shim `pthread_getattr_np` and `pthread_attr_getstack` on Linux, because std uses them (unverified here). Shorten the reason to the inline assembly.

### F-8 (nit): `result_rc` placement against H-2
- H-2 has "`main` (thunk, code, `result_rc`)". The implementation keeps `result_rc` and `argv` on `Entrances`. The doc says `result_rc` is about "エントリの結果". With `root_result` set, the entry is `root_result`, not `main`, so which call `argv[0]` / `result_rc` refer to becomes ambiguous. Settle this in JT-3b when `root_result` gets used. Harmless now.

## What I checked, in order, and what I found

1. **Behaviour unchanged.** `run.rs`: `Start` -> `Entrances`, `start.thunk` / `start.entry` / `start.argv` / `start.result_rc` -> `entrances.main.thunk` / `.main.code` / `.argv` / `.result_rc`, and three zero fields in `finish`. Control flow, the gate channel, the spawn, ordering and every `unsafe` block are as before. The `# Safety` of `run` states the same contract in the new names; `finish`'s `# Safety` is renamed only. `jit.rs`: the literal and the `run_in` parameter are renamed, and `None` is passed for the four new fields. Nothing else changed. OK.
2. **`Finished`.** `config.rs` gains the three fields plus `not_run`. There are six literals (`config.rs` `not_run`, `eml_vm/src/lib.rs:731`, `eml_nrt/src/run.rs:246`, three in `eml_cli/tests/ui.rs`); a grep found no other `Finished {` literal and no `..Finished` struct update. `git diff --stat f1f843d2 -- crates/eml_sched/src` lists only `config.rs`; `crates/eml_vm`'s staged diff is only `src/lib.rs` (3 lines). Names match `sequence::Counts`. runtime.md: see F-5. native.md "ほかの数はどれも0 … スケジューラが数える欄は0" is still true. vm.md: see F-4.
3. **`Entrances` and `Door`.** The shape follows H-2 except for F-3 and F-8. `unsafe impl Sync for Entrances`: its comment is still true, because no safe API reads through any pointer (all fields are `pub` data; calling a `Thunk` or dereferencing needs `unsafe`), and only `run` uses `main`/`argv`. `Door` has no `unsafe impl` and needs none: it is `!Send`/`!Sync` by its raw pointer and is reached across threads only through `&Entrances`. If JT-3b moves a `Door` by value to another thread, it will need `Send`; that is for JT-3b to settle. Surface test: `names_memory` matches the tokens, `*mut`/`*const` and type aliases (so `Thunk`, an alias naming `*mut`, is caught: `Door::thunk`), but not struct names. `Entrances::main: Door` and `Option<Door>` therefore escape, exactly as the already-present `Image::functions: Slice<FnRow>`, `FnRow::name: Str`, `DatumRow::text: Str`, `DatumRow::items` do. The blind spot was there before and is of the same kind, not a new one. The three FIELDS replacements are correct and sorted.
4. **`stack.rs`.**
   - Linux: `getattr_np` (an early `None` if it is non-zero, with nothing read or destroyed), then `getstack`, then `destroy`, which runs whether or not `getstack` succeeded; `None` is returned after destroy if `getstack` failed. `addr` from `pthread_attr_getstack` is the lowest address, so no `addr + size` is computed. `top.saturating_sub(8 MiB)` cannot underflow. `base < top` is checked in `caller`. The clamp only raises `base`, so it is conservative in every case, including a process forked from a non-main thread, where `gettid() == getpid()` but glibc reports the pthread block.
   - macOS: `high.addr().checked_sub(size)`, where `pthread_get_stackaddr_np` returns the high end. Correct.
   - Windows: `low` from `GetCurrentThreadStackLimits`. Correct, and the feature `Win32_System_Threading` is in the workspace's `windows-sys` features.
   - `arch::stack_pointer`: `mov rsp` / `mov sp` on x86_64 and aarch64 (non-Windows) and x86_64 Windows. Elsewhere (`unsupported.rs`, aarch64-Windows included) it returns a local's address, which is fine because native code does not run there. "top" is the SP at the call and "base" the lowest address, as H-1 uses them.
   - `cfg` arms: linux, macos, windows, and `None` otherwise. `libc` (unix) and `windows-sys` (windows) are already in the lock (`windows-sys 0.61.2`), so no new package is added. `nix/crate-graph.sh` tables list only `eml_*` edges, and its runtime-closure TOOL/TLS/GUI regexes do not match `libc`/`windows-sys`. The strata rule forbids only edges to compilers, engines and tools, so the dependency is admitted.
   - `expect(dead_code)`: precedent exists (`eml_io/src/driver/backend.rs`, `eml_io/src/sys/mod.rs`). It fails the build once `caller` is used, so it hides nothing. The helpers are reached only through `caller`; the report says the cross lines passed on four targets, which I did not re-run.
   - The SAFETY comments state true contracts.
   - The test pins the bracket on both threads and the width on the sized thread, but see F-1. It is independent of machine speed.
   - First-thread branch: I found no clean way to test it. A `harness = false` integration test runs on the first thread but cannot reach a `pub(crate)` `caller`. Making the lib's unit tests `harness = false` would drop libtest for all of them. libtest starts a thread per test even with `--test-threads=1` (the implementer measured this). `fork` from a test gives `tid == pid` but not glibc's first-thread path, and it is unsafe in a multithreaded process. I agree it stays untested without a hook.
   - Notes for JT-3b's Fable (unverified): glibc's first-thread base can lie inside the kernel's `stack_guard_gap` (it caps at the previous mapping, not at the gap), and Windows' `low` includes the guard region. The margins H-1 states (2 MiB, 1 MiB) are above both.
   - `trust.rs`: `stack.rs` is in FILES (content scan) and UNSAFE_FILES (it starts with `#![allow(unsafe_code)]`), which is the right kind. architecture.md's unsafe-file list follows.
5. **`execute_native`.** The scoped thread borrows `program`, `linked`, `config` (all outlive the scope) and moves `host`. `join` followed by `resume_unwind` keeps the payload, and because the panic was joined, `thread::scope` does not panic again. The result type is unchanged. Users: `eml_cli/tests/ui.rs:255` and `execute_finished` (`Engine::Native`). No user reads the thread name, a thread-local or the stack. `thread::current()` assertions in `eml_vm/tests/seat.rs` and `eml_rows/tests/gui.rs` are VM runs. `eml_vm/tests/spawns.rs` scans only `eml_vm`, `eml_io`, `eml_cli`, so it needs no change.
6. **Docs.** native.md 「`Image`」 and 「実行の始めと終わり」 (steps 3 and 4 and the `run` signature) follow the rename and are true as staged. architecture.md 「`eml_nrt`の内部」 is true. runtime.md: F-5. No stage, unit or `docs/plans/` citation appears. No added line has a space between Japanese and Latin text or inline code (grep over added lines). 「CLI と lib API」 is not yet written: I agree the sentence is not yet true, so it belongs to JT-3b.
7. **Scope and kinds.** No snapshot changed. The `ui.rs` edits are the three literals only. By-name lists: `trust.rs` and `surface.rs`. There is no hook, no `pub` added for a test, and no `allow` hiding dead code. `grep -rn 'thread_local!' crates/eml_nrt/src crates/eml_native/src` prints nothing.
   - S-5: a cleaner wording than naming one test line is the rule architecture.md already uses for `rows::call` and `#[used]` (「crate の依存関係」, the `eml_nrt` run-path bullet: "`#[cfg(test)]`のmoduleの中の行は数えない"). Applying that to S-5's grep matches JG-2's own wording ("outside its `#[cfg(test)]` modules"). It needs no `pub` and no hook, and it stays correct when JT-3b adds more sized test threads.

## Not checked
- I did not build, run tests, clippy (native or cross), Miri or ASan; the report's results for these are taken as reported.
- The macOS and Windows arms and the behaviour of `rustc`'s `expect(dead_code)` on targets other than the cross lines.
- Whether Miri shims `gettid`.
- Whether glibc places the first thread's base inside the guard gap.

## Verdict
No blocking and no soundness finding; behaviour is unchanged. Commit after F-1 (test robustness) and F-2 (the 「外部 crate」 rows) are fixed, or after the Steward accepts them as stated. F-3 should be decided and written into the plan before JT-3b starts. F-4 to F-8 are nits.

---

## The Steward's verdicts (2026-12-02)

No soundness finding, no blocking finding. Gates on the staged tree: green (`jt/JT-3a-gates/`).

| Finding | Verdict | Action |
|---|---|---|
| F-1 the stack test can fail when `caller` is right (glibc reuses a cached stack up to 4x the request) | accept | the sized thread's width is bounded by `4 * SIZE` with the reason in a comment, and `SIZE` chosen so that the "too low by 16 MiB" mutant is still killed; the three mutants shown again |
| F-2 architecture.md 「外部 crate」 omits `eml_nrt` in the `libc` and `windows-sys` rows | accept | both rows name `eml_nrt` and what it uses them for |
| F-3 `start` / `resume` / `job` as `Option<Door>` is a test-only shape on a production type | accept | the three fields leave this commit and arrive as plain `Door` with the stubs in JT-3b (the code generator always emits them; the stand-ins supply Rust thunks). `root_result: Option<Door>` stays: a program without `root` has none. Amendment S-33 (t): JT-3a's "with the stub fields" becomes "with `root_result`; the three stub fields arrive with the stubs in JT-3b" |
| F-4 vm.md's list of `Finished`'s fields does read as complete | accept the reading; the Architect's rule (8.1) then applies | the three fields are added to that list with "the VM reports 0", smallest edit. That the list already lacks `holds_raised` / `holds_lowered` predates this stage: recorded for the Architect, not edited here |
| F-5 runtime.md and `config.rs` describe a mapping no engine implements yet; two fields undocumented | accept | each field has its doc comment; the texts say what is true now (what each counts in the scheduler's `Counts`; both engines report 0 in this commit's tree: say only that the VM reports 0 and nothing about native code that is false) |
| F-6 an overlong comment line in `run.rs` | accept | rewrapped |
| F-7 the Miri `ignore` reason | accept | names inline assembly only |
| F-8 `result_rc`'s place and doc | accept as a doc fix | it stays a field of `Entrances`; its doc says whose result it describes (the entry's: `root_result`'s when set, else `main`'s) |
| S-5 | the reviewer's wording adopted | the plan's S-5 and JG-2 say "lines inside `#[cfg(test)]` modules are not counted", as architecture.md already says of the run-path grep |

## Review of the fixes

Fresh, read-only (staged tree at HEAD 5a5cbee4; no cargo, no build). Every verdict in the table is carried out as stated. One minor finding and one informational note; no soundness finding, nothing blocking.

### R-1 (minor; contract text, not reachable in the tree): `result_rc`'s new doc describes a mapping `run` does not implement, and `run`'s `# Safety` does not name `result_rc` at all
- Where: `crates/eml_nrt/src/image.rs:229` (`/// エントリの結果が、runの手放す数える語かどうか。エントリは、`root_result`があればそれで、なければ`main`である。`), the same sentence in native.md 「`Image`」, against `crates/eml_nrt/src/run.rs` `finish` (`} else if entrances.result_rc { ... entrances.argv.cast::<Word>().read(); ... decref(result)`) and `run`'s `# Safety` (lines 45-54).
- What: as staged, `run` never reads `root_result`. It calls `main` and, when `result_rc` is true, decrefs `argv[0]` after `main`. A caller that sets `root_result: Some(..)` and sets `result_rc` from the doc (that is, from `root_result`'s result) gets `main`'s result decref'd under `root_result`'s rule. If `main`'s result is not a counted word, that is UB. `run`'s `# Safety` states no requirement on `result_rc` (`entrances.argv`は引数と結果の場所を持つ only). That gap predates this unit, since `Start::result_rc` was not in the contract either, but F-8's wording now makes the doc contradict the code. native.md's 「runが読むのは`main`、`argv`、`result_rc`だけで、`NativeMachine`は`root_result`に`None`を渡す」 is true, and it is also the only hint a reader gets. No caller in the tree passes `Some`, since all five literals pass `None`.
- Fix (small): add one clause to `run`'s `# Safety`: `entrances.result_rc`が真なら、`main`の呼び出しが`argv[0]`に残す結果はrunが持つ数える語である. Alternatively, make `result_rc`'s doc say what holds now: it describes `main`'s result, and `run` does not read `root_result`. The next unit then restates both when `run` starts using `root_result`. Either fix is acceptable before commit. Deferring it to JT-3b is also acceptable if the Steward records it, because nothing reaches the gap.

### N-1 (informational; no change needed): the F-1 bounds, checked per platform
- Lower bound `SIZE / 2 < width` (1 MiB on a 2 MiB thread):
  - glibc: `pthread_getattr_np` reports `stackblock_size - guardsize`, with the guard outside the 2 MiB. `top` sits below the TLS block, `struct pthread` and a few frames, so the width is about 2 MiB minus a few KiB. With 64 KiB pages on aarch64 the guard is still subtracted outside the request.
  - macOS: libpthread puts the guard outside `stacksize`, so the width is about 2 MiB.
  - Windows: Rust passes `STACK_SIZE_PARAM_IS_A_RESERVATION`. 2 MiB is a multiple of the 64 KiB granularity and is at least the default reserve of the test binaries (the `/STACK:8388608` in `crates/eml_cli/build.rs` is `-bin=eml` only). `low` is the reservation base, guard included, so the width is about 2 MiB.
  - No correct `caller` comes near 1 MiB on any of these.
- Upper bound `width <= 4 * SIZE`:
  - macOS and Windows do not hand out a larger stack for a 2 MiB request. macOS has no stack cache; Windows rounds only to 64 KiB.
  - On glibc, `get_cached_stack` compares against `size = request + guard`, so a reused block can be up to `4 * (SIZE + guard)`. It then reports up to `4 * SIZE + 3 * guard`. The width is that minus TLS, `struct pthread` and frames, so it can exceed `4 * SIZE` only if some earlier thread in the same process requested a stack of 8 MiB plus 1 to 3 guard pages and left it cached. This is contrived, so no change is needed. The comment (「求めた大きさの4倍までのもの」) is accurate to that approximation.
- Mutants: `top` gives `None`, caught by the `expect`. `top - 1 MiB` gives width exactly 1 MiB, which fails the strict `<`. `top - 16 MiB` gives width 16 MiB, which is more than 8 MiB. All three are still killed.

### Items checked, no finding
- F-3: `Entrances` is `{ main: Door, argv, result_rc, root_result: Option<Door> }` and nothing else. All five literals (`jit.rs`, `eml_native/tests/common/native.rs`, `eml_nrt/tests/run.rs` x2, `tests/services.rs`) follow. A grep finds no leftover `Start` of `eml_nrt` and no `start`, `resume` or `job` field. native.md 「`Image`」, architecture.md 「`eml_nrt`の内部」 and the comments name only what exists, except for R-1. `surface.rs` lists `Door::code`, `Door::thunk` and `Entrances::argv`, which matches its token rule (`main: Door` and `Option<Door>` escape it, the same pre-existing blind spot as `Slice<FnRow>`).
- F-4: vm.md has a 1-line diff. It adds `claims, join_waits, reorders` to the pattern plus 「`claims`、`join_waits`、`reorders`には、VMはどれも0を報告する。」, and nothing else.
- F-5: each field has its own `///`.
  - `claims`: `Run::claimed`, called from `idle::scan`.
  - `join_waits`: `Run::join_wait`, whose only caller is `fork::wait_join`.
  - `reorders`: `core.rs`, the non-head picks and budgets under 128.
  - The texts match `sequence::Counts`, and "VM reports 0" matches `eml_vm/src/lib.rs`. Nothing is said about native code. Relative to HEAD, `crates/eml_sched` changed only in `src/config.rs`.
- F-2: both rows name `eml_nrt` with the calls `stack.rs` makes, and the edited `windows-sys` row lost its old spaces. F-6: the paragraph is rewrapped with the same text. F-7: `ignore = "Miri does not run inline assembly"`. F-8: done, see R-1.
- `run.rs`: the diff is the rename, the three zeros, the `enter(..)` call reformatted, and the comment rewrap; no control flow changed. `jit.rs`: the import, the literal and the `run_in` parameter rename only.
- Scope: no snapshot is staged. `crates/eml_vm` changed only in `src/lib.rs` (3 lines). In the added lines outside `docs/plans`, a grep finds no space between Japanese and Latin text or inline code and no stage or unit name.

### Verdict
Ready to commit. R-1 is a one-clause contract or doc fix the Steward may take now or record for JT-3b. It is not a blocker, because no caller can set `root_result`.

## The Steward's verdict on the fix round (2026-12-02)

Ready to commit. R-1 (the `result_rc` doc says the entry is `root_result` when set, while `run` does not read `root_result` yet and its `# Safety` states no requirement on `result_rc`): not reachable (every literal passes `None`); carried into JT-3b's brief, which rewrites `run` and its `# Safety`. Final gates: `jt/JT-3a-gates-2/`.
