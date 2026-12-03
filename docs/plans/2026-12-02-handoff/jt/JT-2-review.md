# JT-2 review (fresh adversarial reviewer): `Split the root entry at its wait`

Reviewed: `git --no-pager diff --no-ext-diff --cached` on `plan/jit-tasks` (HEAD 6aac4481, base f1f843d2), without the plan file.
Tags: [V] read in the tree or run by me; [I] inferred, not run.
No cargo, no build. Experiments: the two binaries the implementer left in the scratchpad (`scratchpad/jt2/eml-base`, `scratchpad/jt2/eml-new`), run from `scratchpad/jt2rev/` under `timeout`. Nothing in the repository was changed.

## Findings

### F1. should-fix (not soundness): lir.md R-17 and core-ir.md say something native code does not do

- Where: `docs/spec/lir.md` 「エンジンの約束」 R-17 (staged line 976); the same claim in `docs/spec/core-ir.md` 「変換の規則」 ("エンジンは始めの関数を先に呼び、その結果を持って、同じrunのうちにエントリの関数へ渡す").
- What: R-17 says "エンジンは、…あれば始めの関数の結果を渡す。どちらのエンジンも、どのビルドでも、…これを確かめる。…`root`があれば、引数を取る始めの関数と、引数がちょうど1つでないエントリを断る". Native code never reads `Program.root`.
- Evidence [V]: `grep "\.root\b" crates/eml_native/src crates/eml_nrt/src` finds nothing. `NativeMachine::prepare` (`crates/eml_native/src/jit.rs:470-491`) checks only `!entry.params.is_empty()`. So natively: (a) no program gets the start function's result; every verified program with `root` is refused with the root-less words `the entry function takes parameters`; (b) a `Trusted::unverified` program with `root` set and an entry of no parameter is not refused: the entry runs and the start function never does.
- Soundness angle: none [V]. An entry that expects the handle has a parameter, and `prepare` refuses every entry with a parameter in every build, before the thunk. Case (b) passes nothing to an entry that takes nothing.
- Consequence: the spec states a current-state fact that is false for one engine (CLAUDE.md: docs are the source of truth and describe the present).
- Fix, smallest first:
  1. Wording that is true now (no code): say in R-17 that the VM passes the start function's result, and that native code does not call a start function: it refuses every entry that takes a parameter, so it runs no verified program that has `root`. Soften core-ir.md's "エンジンは" to the VM the same way. The later native unit rewrites the sentence.
  2. Or a check in `prepare`: `Loaded`/the tables carry "has a root", refused after the existing parameter check. It cannot fire for a verified program (the verifier forces one parameter, which the existing check refuses first), so no native test or UI count changes [I]. It touches `eml_native`, which this unit's brief keeps out; that is the Architect's call. The `EN:` text is the Architect's, so the wording change is too.

### F2. should-fix: vm.md's first sentence of the `root_start` / `root_result` item (line 870) is false by the unit's own criterion

- Where: `docs/spec/vm.md:870`, first sentence: "`root_start`と`root_result`は、エントリの関数の`Task`の上、つまりタスクの外で動く".
- Evidence [V]: the unit edited lines 716, 800 and 817 to "始めの関数 (REPLの入力ではエントリの関数) の`Task`" for exactly this reason, and 817 now reads "`root_start g`: セルを持たない、始めの関数 (…) の`Task`の上でだけ動き". For `main`, `root_start` runs on the `Task` built on `root$main` (`run_entry`: `Task::new(code, first, ..)`), whose `Task.entry` is the start function. 870 and 817 now contradict each other.
- The implementer's reading ("エントリの関数の`Task`" = the run's bottom `Task`) is not vm.md's usage after this diff.
- Fix: the smallest edit, as at 817: "始めの関数かエントリの関数の`Task`の上". H-11 lists 870 without limiting it to the last sentence.
- Related nit, same file: 871 keeps "どちらもセルを持たない`main`の`Task`の上で動くので…その`Task`は…待つ". The two rows now run on two `Task` values (`*task = next`); only the first waits. Loosely true, imprecise.

### F3. should-fix: `docs/implementation/architecture.md:344` is made false and was not edited

- Evidence [V]: "変換は、渡されたエントリの関数を`()`で呼ぶ関数`entry$<名前>`を足す (rowに`Async`があれば、その関数を`Std.Async.root`に渡す。[Core IR]の「変換の規則」)". After this unit that holds only for a REPL input; for `main` translate adds `root$main` and an `entry$main` that takes the `Task`.
- architecture.md is not under the VM freeze. Fix: one clause (REPL input: `Std.Async.root`; `main`: the start function and the entry).
- Also stale, lower weight: `docs/future/async.md:20` "根はエンジンが始めるものでなく、エントリの関数が`root`を呼ぶことで始まる" (for `main` the engine now calls the start function). Either here or in the unit that prunes `docs/future`; name it in the digest.

### F4. should-fix: the skip on `task.exit` has no test, and a safe one exists

- Where: `crates/eml_vm/src/lib.rs` `entry_body`, `&& task.exit.is_none()`.
- Evidence: translate cannot produce an `exit` on the start function's own `Task`. I confirmed that a parameterless `main` must be total: `main = pick (deep 2000)` with a `Panic` row is rejected by E2002 "`main` takes no parameters, so it cannot perform `Panic`" [V, both binaries]. An `exit` in the root task ends the run with `Stopped(Ended)`, an `Err`, which the `result.is_ok()` half covers. So no existing test reaches the `exit` half; the mutant "drop `&& task.exit.is_none()`" survives [I, not run].
- The implementer did not run it "because it would execute UB". It need not: after an `exit` the bottom slot is still `()` (`unwind` returns at `FINISH if task.exit.is_some()` without writing it, `vm.rs:1630`), so under the mutant the entry gets `()`; an entry that only `decref`s its parameter (an immediate is admitted) and prints is harmless.
- Fix: `machine::an_exit_in_the_start_function_skips_the_entry` on hand-written LIR: the start function calls the `exit` row; assert the exit code, that the entry's line is not printed, checked and fast.

### F5. nit: `machine::a_root_with_other_arities_is_refused` does not cover an entry of no parameter under a root

- Evidence [V]: its two programs are "start takes one" and "entry takes two". The mutant `arity(loaded.entry) != 1` -> `> 1` survives [I]. With it, `next.set(0, handle)` would write slot 0 of an entry frame that has no parameter slot: an index panic or a clobbered local and a leaked handle, bounds-checked, not UB.
- Fix: a third program, `fn entry$main() -> unit`, with `unverified`.

### F6. nit: the comment and the report misstate the `exit` path of the first part

- Where: `entry_body`'s comment "誤りか`exit`で終わればエントリには行かず、根の`Task`はヒープとともに捨てる"; report, "`exit` in the first part … `Ran::Abandoned` … recovers without end checks".
- Evidence [V]: an `exit` on the start function's own `Task` makes `finish` take its `exit` branch and return `Ok`. `run_entry` then passes `result?`, runs `check_finished`, `check_heap` and `at_run_end`, and returns `Ran::Done` with the code; no recovery. `Ran::Abandoned` is only the `Stopped(Ended)` path (an `exit` in a task).
- Not a leak: on that path the handle does not exist. `exit` can run on that `Task` only before `root_start` returns (after it there is only `Ret`, a safepoint and `Finish`), and unwinding releases the frame's owned words. So H-11's sentence ("no end check runs on those paths") is not literally what happens for this one path, harmlessly. Fix the comment's wording; tell the Architect.

### F7. nit: testing.md 「LIR のテキストの形」 enumerates every line kind and now omits `root`

- Evidence [V]: testing.md:413-415 gives the order (layouts, effects, C handles, C functions, functions) and the parse errors per line; `grep -c root` on the section's rules finds no `root <名前>` line. lir.md now says it and cites this section for the entry rule. Not false, but the grammar's home is incomplete (the new error is `unknown function`). One sentence there would do.

### F8. nit: leftovers

- `crates/eml_core_ir/src/optimize/reach.rs`: the edited doc comment's second line keeps "`Atom::Fn` で届く…元の順のまま `FnIdx` を振り直す" (spaces; CLAUDE.md: remove them from a paragraph you edit). `ja-space.sh` prints nothing because it reads added lines only [V].
- `r#async::an_async_main_is_wrapped_in_root` no longer tests what its name says (its snapshot is now the split entry, a duplicate of the new translate test's second snapshot). Renaming is a mechanical follow-up.
- `crates/eml_core_ir/tests/.async.rs.pending-snap` is left in the working tree (gitignored, last records `null`; `find` shows no other, and no `.snap.new`).
- `lib.rs`'s diff also touches `Start`, `run_scheduled` (one field passed on) and `EntryArgs`, and adds `Then`: plumbing between `run_entry` and `entry_body`, not named in 7.4.6's K1-b row. Nothing behavioural; say so in the digest.
- `LirFn::pinned()` does not list the entry of a rooted program although the engine enters it with an owned word. Borrow inference cannot lend the parameter today only because `eligible` requires `Mark::Unr` and the `Task` is `lin` (`borrow.rs:269-272`); the new verifier rule is the backstop.

## Point by point

1. **Ownership on the VM.** [V] `AsyncRootStart` writes the handle to `dst`; `Ret` moves it to the bottom frame's slot 0; `finish` skips `decref` because `run_entry` sets `task.keep_result = then.is_some()` (`vm.rs:2344`). `entry_body` copies the word into the new `Task`'s slot 0 and overwrites the old `Task` (a `Vec<Word>`, no release): a move. The entry's `t` is owned (`root_abi`'s borrowed check; `obj lin`), and `root_result` (`cells::take`, `Take::Run`) consumes it on both its outcomes, as it did when `t` was a local. No double release, no leak on success. `Err` from the first part: `run_entry` returns at `result?` before `check_finished` / `check_heap` / `at_run_end`; `finish_run`'s `end_check` and `sweep_all` run only under `result.and_then`; then `recover` or the dropped `Ctx`. Same code for one and several workers and for the separate seat (`entry_body` runs on worker 0's thread; the word never leaves it). The one path where end checks do run without reaching the entry is F6, with no handle alive.
2. **The first `Finish`.** [V] `left_at_end` flags unfinished tasks, queued or submitted op records and job cells; the root's cell is `Finished`, scope cells are not flagged; `has_children` reads this worker's tasks, joins and ready queue. Between the root scope's close and the old single `Finish` there was only `root_result` (no task, no op, no safepoint), so the success path sees the same registry. Difference: the checks now run twice on success, and once on the failed-root path where none ran before (the failure used to leave through `root_result` before any `Finish`). That could turn a root failure into `a task is left at the end` only if the registry is not clean at the root scope's close, which a root that catches and returns would already have reported. Run: `tests/ui/run-fail/async/*.em` (24 files) with `EML_WORKERS=4 --stats` on base and new: 23 byte-identical; the 24th (`signal_wait_deadlock`) depends on when `timeout`'s SIGTERM lands and is empty in 2/20 runs on base and 3/20 on new, so it is not this unit's.
3. **One run.** [V] The second `vm::run` is the next statement after the first, inside the same `catch_unwind` closure and `thread::scope`, before `sched.run.record(result)`; one `Scheduler`, `Run`, registry, `Shutdown`, `settle`. The order is as required: `task.get(0)`; `note_depth`; `Task::new`; `worker`; `keep_result`; `set(0, handle)`; `*task = next`. Condition `result.is_ok() && task.exit.is_none()`. No instruction or safepoint between. Other workers are alive but hold no task then; a stop, an interrupt or another worker's fatal error arriving in the gap is seen at the entry's `Ret` safepoint, as before. There is one more safepoint than before (the start function's `Ret`), after every task has finished. REPL: `Loaded.root` is `None` for inputs, `then` is `None`, `keep_result` is false then set by `shown`: the old path exactly.
4. **`RunStats`.** [V] `peak_stack` is the maximum over `Task`s of `depth_offset + stack.len()`, not a sum; `note_depth` records the first `Task` before it is replaced. Optimize already inlined `Std.Async.root` into the old `entry$main` (base `blocking.lir`), so no frame disappeared. Run: a trivial `Async` main gives identical stats lines (`peak_stack=32`); a point-free `main` whose own evaluation is the deepest point (2047 frames on the start function's `Task`) gives `peak_stack=6157` on both. `tests/ui/run/async` at 4 workers: 89 files, 86 identical, 3 differ in port numbers only. In general the value could differ by a slot only if `root$main`'s frame size differed from the old `entry$main`'s while the first part is the peak [I].
5. **Names.** [V] `Task::new(code, then.entry, ..)`, so vm.md 343 holds. No file under `crates/*/tests` or `tests/ui` other than LIR dumps contains `entry$main`, `root$main` or `Std.Async.root`; no test asserts a function name for the run-entry refusals (`seat.rs`). Now named `root$main` and untested: a driver failure at run start, the `run_entry` refusals, an internal error of the first `Finish`, a stop seen at the start function's `Ret` safepoint, a flush failure after an `exit` in a task. Each is the function the fault is in; no device prints another name.
6. **Diff shape.** [V] `vm.rs`: two comment lines. `lib.rs`: see F8's plumbing note; neither root arm changed; nothing else under `crates/eml_vm/src`; `eml_sched/src`, `std`, `eml_extern`, `eml_native/src`, `eml_nrt` untouched by this unit.
7. **The refusal.** [V] In `run_recovering`, every build, after the machine check and before `run_entry`; `run` and `run_shown` are the only callers; `execute` and `AnyMachine` go through them. Indices come from `Loaded` of this machine; the start function is looked up by name in `code.index.functions`, right under `extend`. `refused()` asserts the message, empty output, a later `extend` and run, checked first then fast. Its bodies read no parameter as an object, so M1 to M3 are harmless. Gap: F5. The check is on arity only; the start function's result Repr rests on the verifier (`Trusted::new`) or P6.
8. **Verifier and passes.** [V] `root_abi` runs first in `verify_at` at every level: no parameter, `rets == [obj]`, entry has one `obj`, not in `borrowed`. `root == entry` is rejected by contradiction; a missing name is a parse error; a borrowed or non-`obj` parameter is rejected and tested. Both `entered` include `root`. `reach` roots and renumbers it; `to_lir`, both printers and the reader carry it; no LIR pass removes or reorders functions (`borrow` appends). Optimize does rewrite `root$main`'s body (the closure becomes the static `bottom@[Unit]{0=main}`), not its name or ABI; nothing calls either function, so neither is inlined or copied. Core IR's verifier has no arity rule of its own; the LIR stages catch it.
9. **Translate.** [V] As specified; `EntryCall::Task` exactly when `instances.root` is set and the entry is not an input, which depends on `main`'s type; inputs keep `reserve(0)` and `Std.Async.root`; no new type is interned (`task_repr` reads the extern row); `bottom@[T]` has the same key as before and the final LIR names it identically.
10. **Native.** F1.
11. **Tests.** [V] The named tests exist and test what they say; expected values changed only in `async.rs` (one inline snapshot) and `blocking.lir`; `the_peak_stack_counts_the_start_function` is deterministic. Surviving mutants: F4, F5, M6 (equivalent), and `next.keep_result` (equivalent while `main` returns `Unit`).
12. **Docs.** F1, F2, F3, F7. Added lines name no stage or unit and cite no `docs/plans/`; `ja-space.sh` is clean; no `unsafe` block was added in `src` (the test's `extend` has its `SAFETY:` naming P2). vm.md still speaks of one `Finish` per run ("`main`の`Finish`", "エントリの関数の結果を手放す") while an `Async` main now reaches it twice, the first keeping its result; under the freeze I leave that to the Architect.

## Not checked

- No test, clippy, Miri or build run by me (the gate is separate). Mutants in F4 and F5 are inferred.
- macOS and Windows paths; the GUI and separate-seat runs beyond reading.
- That `cells::take` consumes the handle when it re-raises: unchanged code, taken from the old behaviour.
- The Japanese beyond spacing, terms and truth of the statements.

## Verdict

No soundness finding and no blocking finding. The handle's ownership on the VM is right on every path I traced, and the refusal closes the gap it was meant to. Before commit: fix F1 (the Architect chooses wording or check), F2, F3; add the test of F4; F5 to F8 are cheap.

---

## The Steward's verdicts (2026-12-02)

No soundness finding and no blocking finding in the review. The gates on the staged tree are green (`jt/JT-2-gates/`).

| Finding | Verdict | Action |
|---|---|---|
| F1 lir.md's new promise and core-ir.md say what native code does not do yet | accept, by wording that is true now | lir.md and core-ir.md say what each engine does as staged: the VM checks the start function and the entry and calls the start function first; native code runs no program with `root` yet (it refuses any entry with a parameter). No change in `eml_native` in this unit (it is not in the unit's files; JT-7 adds the native check, plan 7.2). Reported to the Architect in the digest, whose promise text this narrows until JT-7 |
| F2 vm.md 870, first sentence | accept | one clause |
| F3 architecture.md:344 and docs/future/async.md:20 made false | accept | each corrected by the smallest edit (two files beyond the brief's list; amendment S-31 (t)) |
| F4 the `task.exit.is_none()` skip has no test | accept | a hand-written LIR test in `tests/machine.rs` (K1-d's file; the mutant runs a harmless entry) |
| F5 `!= 1` against `> 1` | accept | the zero-parameter entry under a root joins `a_root_with_other_arities_is_refused` |
| F6 the `entry_body` comment misstates the `exit` path | accept | the comment says what happens: an `exit` on the start function's own `Task` ends the run as done, with the end checks, and no handle exists on that path. H-11's "no end check runs on those paths" is inexact for it: reported to the Architect |
| F7 testing.md 「LIR のテキストの形」 omits `root` | accept | the line kind is added |
| F8 spaces in `reach.rs`'s comment; a test name; a `.pending-snap` left behind; the K1-b row's wording; `pinned()` | accept the first three; the K1-b row of 7.4.6 names the plumbing (`Start`, `run_scheduled`, `EntryArgs`, `Then`) by amendment S-31 (t); `pinned()` not listing a rooted entry is recorded for the Architect (the `lin` mark and the verifier rule stop borrow inference today) |

---

## Review of the fixes

Fresh reviewer, read-only, staged tree at HEAD 6aac4481. No cargo, no build, no program run. Tags: [V] read in the tree; [I] inferred from the code, not run.

### Findings

#### R1. nit (not soundness): R-17's first sentence is still universal over "the engine", and one unverified case falls outside every clause

- Where: `docs/spec/lir.md:976` (R-17), first and last sentences.
- What: "エンジンは、…あれば始めの関数の結果を渡す" and "これはエンジンの確かめで、`Trusted::new`の前提ではない" read as true of both engines for every `Trusted`. For native code and a `Trusted::unverified` program with `root` and an entry of no parameter, neither holds: `prepare` does not look at `root`, runs the entry and never calls the start function.
- Evidence [V]: `crates/eml_native/src/jit.rs` `prepare` checks only `!entry.params.is_empty()`; `grep "\.root\b" crates/eml_native/src crates/eml_nrt/src` is empty. P6 (`lir.md:967`) admits a deliberate violation only if the engine reports it or it only leaks; this case is neither on native code (silently runs), so P6 does not cover it there. No test does it natively.
- Soundness: none [V]. Native code cannot run an entry that expects the handle (one parameter: refused in every build before the thunk is built) and cannot run an entry with unset parameter slots (`self.thunk(&[], ..)` is reached only with `params.is_empty()`). The start function is never the entry. The narrowed clause ("`root`を持ち、verifierを通ったプログラムは実行しない") is exactly right: with `root`, the verifier forces one entry parameter, and `prepare` refuses that with the same words as the VM's root-less refusal (`the entry function takes parameters`). For every program a safe caller can give it (verified only; `unverified` is `unsafe`) the promise holds.
- Fix (optional, wording only): make the first sentence's subject match ("VMは…渡す"), or add "verifierを通らない`root`つきのプログラムをネイティブのコードに渡さないのは呼ぶ側の約束である (P6)". Otherwise leave it to the unit that makes native code read `root`.
- Verdict: F1 fixed as the table asked; this is a residue for the Architect's wording.

#### R2. should-fix (not soundness): the rule F4's test pins is stated nowhere in `docs/`, and the test and the comment cite a section that does not hold it

- Where: `crates/eml_vm/tests/machine.rs` `an_exit_in_the_start_function_skips_the_entry` ("…(docs/spec/vm.mdの「追記」)"); `crates/eml_vm/src/lib.rs` `entry_body` comment (same citation).
- Evidence [V]: `docs/spec/vm.md:68` (「追記」) says only "先に始めの関数を`()`で実行し、同じrunのうちにその結果をエントリの関数に渡す". Nothing in vm.md says that an error or an `exit` of the start function skips the entry. The nearest text is 「`exit`」 item 4 ("エントリの結果は手放さない。巻き戻しは`Finish`のフレームの結果のスロットに何も書かない"), which is what makes the mutant harmless, not the rule.
- Fix: one clause at vm.md:68 ("始めの関数が誤りか`exit`で終われば、エントリの関数は実行しない"; an engine rule, not a scheduler rule), or, if the freeze forbids it, cite 「`exit`」 in the test and report the gap to the Architect.

#### R3. nit: the doc comment of `a_root_with_other_arities_is_refused` no longer describes its programs

- Where: `crates/eml_vm/tests/machine.rs:1388`: "引数はどれも貸された値で、本体は読まない".
- Evidence [V]: `entry$main(t.0: obj)` is owned and `decref`ed in programs 1 and 2; program 3 has no parameter at all. What is true: the parameter that would be left unset (`n.0`, `u.1`) is borrowed and unread, and the zero-parameter entry writes its only local before reading it.
- Fix: say that.

#### R4. nit (scope item 6; not from the fix round): spaces left in an edited paragraph

- Where: `docs/spec/core-ir.md:33`: "[LIR](lir.md) の「関数の ABI」" twice and "[LIR](lir.md) の「エントリの関数の印」". The unit de-spaced the rest of the paragraph ("yield しうる" -> "yieldしうる"). `ja-space.sh` does not see a space after a link's `)`.
- Fix: remove the three spaces before `の` (the titles keep theirs).

### Per item

1. **F1**: fixed. VM clauses true [V]: `run_recovering` refuses before `run_entry`, with no `cfg`, the three cases with the three messages; `run` / `run_shown` are its only callers. Native clauses true [V] (R1). core-ir.md's "ネイティブのコードは、このようなプログラムを実行しない" is true: translate's programs reach an engine only verified. `git diff --cached --stat -- crates/eml_native crates/eml_nrt` is empty.
2. **F2, F3, F7**: fixed, true, minimal [V]. vm.md:870 one clause; no scheduler rule added; no title changed. architecture.md:344: one parenthesis plus de-spacing of that bullet only. async.md row 2: the extra clause ("VMではエントリの関数が…待つ") was false for the same reason as the one the review named, in the same row, so fixing it is inside "smallest edit that makes the sentence true"; the link defines a term the file does not have. testing.md:426 matches `eml_lir/src/syntax.rs:448-471` (the `root` line after the declarations, resolved after numbering). vm.md:871's "その`Task`" imprecision (first review, F2's related nit) is unchanged; left to the Architect.
3. **F4, F5**: the tests test what they claim, checked then fast. Defined behaviour of both mutants, from the code [V for each step, I for the whole run]:
   - F4 mutant: `exit` unwinds to `FINISH` (`vm.rs:3918-3922`, `unwind`), `pop_frame` puts `base` back to `ROOT_BASE`, whose slot was filled with `Word::UNIT` by `Task::new` and is written only by `Ret`; so `task.get(0)` is `()`. `Task::get` / `set` are plain `Vec` indexing (`self.stack[..]`), bounds-checked in every build. The entry's `decref t.0` on `()`: `Heap::decref`'s `# Safety` admits an immediate ("`w`は即値か…") and its contract gives `!w.is_ptr_spec() ==> r is Ok` with the heap unchanged, in both modes. Then a `const` and `println`.
   - F5 mutant: `next.set(0, handle)` is a `Vec` index into a stack of `base + frame_size` words: in bounds when the frame has a slot (the entry has the local `s.0`), an index panic otherwise, never an unchecked write; it relies on no debug check. The entry writes its local before reading; the handle (a `const` string) is at worst left unreleased.
   - Neither test nor mutant reaches undefined behaviour. No soundness finding.
4. **F6**: the comment matches the code [V]: an `Err` skips the entry; an `exit` on the start function's `Task` returns `Ok` from `finish`, so the end checks run and the run ends with the code. The condition and the seven statements are those the first review quotes in its point 3; the round's diff in `lib.rs` is comment-only as far as that comparison can show [I: no earlier copy of the index to diff]. Citation: R2.
5. **F8**: fixed [V]. The rename keeps the body; the snapshot is the unit's kind-2 change; the doc comment is true. `reach.rs`'s comment has no spaces. No `.pending-snap` / `.snap.new` in `git status --ignored`. The plan's two rows carry the new name.
6. **Scope** [V]: `crates/eml_vm` against f1f843d2 lists the four files; `vm.rs` is two comment lines; nothing staged under `std/`, `crates/eml_extern`, `crates/eml_sched`, `crates/eml_native`, `crates/eml_nrt` (the stat against f1f843d2 also shows `crates/eml_native/tests/{placement,rc}.rs`, which are HEAD's commits, not this unit). No unstaged change. Added lines name no stage, unit or `docs/plans/`. Spacing: R4 only.

### Verdict

No soundness finding and no blocking finding. F1 to F8 are fixed as the table asked. Before commit: R2 (one clause or a corrected citation); R3 and R4 are one-line edits; R1 goes to the Architect with the F1 digest.

## Review of the second fix round

Fresh reviewer, read-only, staged tree at HEAD 6aac4481 (everything staged, no unstaged change). No cargo. Tags: [V] read in the staged tree; [I] inferred.

1. **R2 (vm.md 「追記」 sentence)**: true [V]. `entry_body` moves to the entry only when `then.is_some() && result.is_ok() && task.exit.is_none()`. Every non-`exit` end of the first part without a result (extern / arithmetic / heap fault, `Panicked`, `Stopped(Interrupted | Terminated | DepthLimit | ...)`, `Internal`, `Deadlock`, `Driver`, `Park`, and `Stopped(Stop::Ended)` when another task's `exit` discards the run while the start function waits) leaves `vm::run` as `Err`; an `exit` on the start function's own `Task` lands on `FINISH`, `finish` returns `Ok` with `task.exit` set, and the second conjunct skips the entry. The sentence sits in the `Machine::run(loaded)` bullet and adds no scheduler rule. "誤り" is the right word: vm.md 「誤り、止めること、終わり」 defines `RunFault` as 誤り and lists `Panicked`, `Stopped(Stop)`, `Deadlock`, `Driver`, `Park` among its seven forms, and the file already says "`vm::run`が誤りで戻る" and "誤りと`exit`で捨てたrun" for the same set.
   - nit, not blocking [I]: read literally, "始めの関数が…`exit`で終われば" names the start function's own `exit`; another task's `exit` during the wait reaches the entry-skip through `Stopped(Stop::Ended)`, which vm.md treats as "`exit`がrunを捨てた". The sentence is a one-way implication and no reading of it is false.
2. **R3 (doc comment)**: matches the three programs [V]: programs 1 and 2 have `entry$main(t.0: obj)` owned with `decref t.0`; `n.0` (start, program 1) and `u.1` (entry, program 2) are `borrowed` and unread; program 3's entry has no parameter and writes `s.0` before the `tail call`. No Japanese/Latin spacing fault in the comment.
3. **Code under `crates/eml_vm/src`**: `vm.rs` is two comment lines (no non-comment `+`/`-` line) [V]. `lib.rs` changes are confined to `Loaded.root`, `loaded` and its two callers, the refusal in `run_recovering`, `run_entry`, `Start` / `Then` / `EntryArgs` plumbing and the block in `entry_body` [V]; the condition and the seven statements are those the earlier reviews quote. `git diff --cached --shortstat -- crates` is 23 files, 716 insertions, 77 deletions, as the fixer reports; no earlier index exists to diff against, so "unchanged since the Fable reviews" is [I].
4. **R4**: the three `[LIR](lir.md)の` in core-ir.md:33 have no space [V].
5. **Soundness**: nothing new and nothing left open [V/I]. The refusal runs before `run_entry` in every build; the handle is read with bounds-checked `Task::get(0)` only after `finish` returned `Ok` without an exit, with `keep_result` set so `finish` did not release it, and is moved once into the entry's slot 0 (one owner). R1 (lir.md R-17's subject, native + `Trusted::unverified`) stays with the Architect; it is wording, reachable only through `unsafe`.

### Verdict

Ready to commit. No blocking finding; one optional wording nit (item 1) and R1 for the Architect.

## The Steward's verdicts on the fix rounds (2026-12-02)

R2, R3, R4 accepted and done; R1 recorded for the Architect (lir.md's promise reads as true of both engines in its first and last sentences; native code would run an unverified rooted program with a zero-parameter entry without its start function; reachable only through `unsafe`; JT-7 adds the native check). The last Fable check: ready to commit, nothing open on soundness. Final gates: `jt/JT-2-gates-3/`.
