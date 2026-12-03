# JT-2 advice (Fable advisor): the "no root" half of H-11's verifier rule

Tags: [V] read in the tree or run; [I] inferred, not run.

## Recommended course (one)

Option E: **the verifier keeps the "root is set" half; the "no root, no parameter" half moves to the VM's run entry, as a refusal in every build, the same one native code already has.**

- `eml_lir` verifier: when `root` is set, it names a function of no parameter whose result is one `obj`, and the entry has exactly one `obj` parameter that is not borrowed. Nothing is said about a root-less entry.
- `crates/eml_vm/src/lib.rs`, `run_recovering` (before `run_entry`, next to the "a loaded entry of another machine" refusal): with no root, an entry whose `FnEntry.arity != 0` is refused with an internal error and nothing runs. Use native's words, `the entry function takes parameters` (`crates/eml_native/src/jit.rs:484`). With a root, check in every build that the start function has arity 0 and the entry arity 1.
- Cost in existing tests: **0**. I ran this refusal in a scratch copy: the whole workspace passes (details under Q3).
- It needs the **Architect** (a (d) amendment), not the user: H-11's rule text changes, and JT-2's test `verify::an_entry_without_a_root_takes_none` becomes a VM test (for instance `machine::an_entry_with_parameters_is_refused_without_a_root`). No kind 1 or kind 2 change outside 7.4 arises.
- It stays inside K1-b's file (`lib.rs`), but it is a behaviour the K1-b row of 7.4.6 does not list, so that row is part of the amendment.

## Q1. What happens today with an entry that has parameters and no root

**VM** [V]
- `Machine::load` / `CodeBase::add` (`crates/eml_vm/src/compile/mod.rs:96-106`) check only that the entry returns at most one value (`MultiValueEntry`). Parameters are not looked at.
- `Task::new` (`crates/eml_vm/src/vm.rs:157-185`) fills the entry's frame with `Word::UNIT` and writes no argument. `run_entry` (`lib.rs:486`) calls it with the entry's index. So every parameter slot holds `UNIT` (bits 1, an immediate), whatever its Repr.
- What the instructions then do with it:
  - `dup` / `decref`: sound. Their contract admits an immediate (`crates/eml_rt/src/heap/mod.rs:2355-2360`, `2845-2850`: "`w`は即値か、..."). A `Lin` parameter is therefore neither freed twice nor counted; it is simply not an object.
  - `int`, `float`: the raw bits 1 are a valid value.
  - `enum`: sound. `data::switch_tag` (`crates/eml_vm/src/data.rs:127-134`) bounds the tag and takes the default.
  - `tobj`: sound at the switch. `Op::SwitchTObj` tests `is_imm()` first (`vm.rs:1183-1191`).
  - **`obj`: undefined behaviour in fast mode.** `Op::SwitchObj` (`vm.rs:1177-1182`) calls `unsafe { ctx.heap().meta(w) }` under the comment "scrutinee の Repr は `obj` なので、語はポインタである". `Heap::meta` requires `w.is_ptr_spec()` (`heap/mod.rs:4356-4363`) and reads a header through `w.as_ptr()`. With `UNIT` that is a read through address 1. The same holds for every operation that reads an `obj` as an object (fields, `unbox`, rows).
- The code already knows this hazard. `run_recovering`'s comment at `lib.rs:408-409` gives it as the reason for P3's machine mark: "引数のない関数として実行すれば、速いモードは物体の引数の代わりに`()`を読む". P3 closed it for a `Loaded` of another machine. It was not closed for the program's own entry.

**Native** [V]: `prepare` (`crates/eml_native/src/jit.rs:470-491`) refuses, in every build, an entry whose `params` is not empty, before a thunk is made. Sound.

**The verifier and `Trusted`** [V]: the verifier has no rule on the entry's parameter list. `entered` (`crates/eml_lir/src/verify.rs:212-215`) marks the entry only for the context-Repr rule and the landed-form rule. docs/spec/lir.md 「実行の前提」 (lines 936-948) lists five premises; none says what the entry's parameters hold. docs/spec/vm.md line 68 says only "`Machine::run(loaded)`は、エントリの関数を`()`で実行する".

**Is it reachable through safe calls?** Not through safe calls alone: every route passes `unsafe fn Trusted::new` (or `unverified`). But it is a hole in that function's contract. A program `fn f(s.0: obj) -> int { switch s.0 ... }` passes the verifier, and nothing in P1's list tells the caller that the VM will put `()` in `s.0`. The first premise ("どの`obj`の値も、作ったときの配置で読み") can be read as covering it, but it does not say so. So: **an `unsafe` precondition that is not stated, with real undefined behaviour behind it in the VM's fast mode.** By CLAUDE.md's soundness rule this is the kind of thing that is settled when found.

**Who can reach it in practice** [V]: only tests. Outside tests, `eml_cli` alone makes a `Trusted`, from its own pipeline, and translate's `entry` reserves a function of zero parameters (`crates/eml_core_ir/src/translate/program.rs:720`, `self.reserve(0)`). No existing test runs such an entry on the VM (the probe under Q3).

**New or old?** Old. `git diff --stat f1f843d2 HEAD -- 'crates/*/src'` is empty; the three commits since the base touch no `src/`. This stage did not introduce it.

## Q2. After JT-2

(a) `root` set, entry with exactly one `obj`: the first half of the rule guarantees the count and the Repr for every `Trusted::new` program. That the `obj` is a `Task` handle is P1's (the layout premise and "externの行は、標準ライブラリのシグネチャの型の値を受け取る"); the verifier cannot check it and need not. A `Trusted::unverified` program is under P6. I still recommend the VM checks the two arities in every build (one comparison per run), so that the engine's argument count never rests on the verifier alone; native code will have the same check where JT-3/JT-7 build `Root(Main)` / `Root(Result)`.

(b) `root` not set, entry with parameters:
- Native: refused (`jit.rs:484`). Sound.
- VM: as Q1, `UNIT` in every slot, undefined behaviour if an `obj` parameter is read as an object. JT-2 does not make this worse, but with option A it stays.

One more thing the rule must say for (a): **the entry's parameter is owned.** `LirFn::pinned()` (`crates/eml_lir/src/lib.rs:131-143`) lists the functions that may not have a lent parameter, and the program's entry is not among them (it could not be: `pinned` sees one function, and until now an entry had no parameter). The verifier starts a lent parameter with an owned count of 0 (`verify.rs:731-735`). If borrow inference ever lent the entry's `t`, the engine's one reference would never be released. That is a leak, not undefined behaviour, but it breaks "produced once and consumed once". Today `root_result` holds its argument, so inference should keep `t` owned [I]. Put "not in `borrowed`" in the verifier rule and a test beside `verify::an_entry_with_a_root_takes_one_obj`, so the property is checked and not incidental.

## Q3. The options

| | Sound on the VM | Sound natively | Engine and entry agree | Expected values changed | Who decides |
|---|---|---|---|---|---|
| A: "root is set" half only | no: the Q1 hole stays | yes | only with a root | 0 | Architect |
| B: both halves in the verifier | yes | yes | yes | about 372 texts, the spec example among them | user (kind 2 outside 7.4) |
| C: the "none" half in `Trusted::new` or `CodeBase::add` | yes | yes | yes | at least 61 [I: `trusted` 1, `unwind` 20, `clif` 27, native `machine` 2, VM 10, `session` 1]; `add` is outside K1-b | user |
| D1: "an entry named `entry$...` has no parameter without a root" | no: a first-function entry still runs with `UNIT` | yes | no | 0 [I] | Architect |
| D2: "a root-less entry's parameters are of a Repr where `UNIT` is valid" | yes (it must exclude `obj`) | yes | no | most of the 372 [I]: the pass tests take `obj` parameters | user |
| **E: A plus a refusal at the VM's run** | **yes** | **yes** | **yes, on both engines, by the same check at the same place** | **0 [V]** | **Architect** |

Why E and not B. The 372 texts are, almost all, tests of a pass or of the verifier on one function; they are never run. The text form has no way to say "this program has no entry": `Reader::finish` (`crates/eml_lir/src/syntax.rs:465-474`) takes `entry$main` or else function 0. It does not even carry a real entry faithfully: `session::a_list_display_walks_its_spine_in_a_tail_calling_helper` fails under B because a REPL program's entry is `entry$input$N`, so re-reading its text makes the first function the entry. A verifier rule on "the entry" therefore mostly judges a function that is not an entry. The property the Architect wants (the engine and the entry agree on the arguments) is a property of running, and native code already enforces it at exactly that point. E makes the VM do the same.

Evidence for "0" [V]. In a scratch copy of the tree (outside the repository, since deleted of nothing in the repository) I added to `run_recovering`, before `run_entry`:
`if self.code.functions()[loaded.entry as usize].arity != 0 { return Err(RuntimeError::Fault { fault: RunFault::Internal("PROBE ..."), .. }) }`.
- `cargo nextest run --no-fail-fast -p eml_lir -p eml_core_ir -p eml_vm -p eml_native`: `1921 tests run: 1921 passed, 5 skipped`.
- `cargo nextest run --workspace --no-fail-fast`: `5593 tests run: 5593 passed, 45 skipped` (the same totals as the baseline in `log.md`).
- Not covered by this run: the 45 ignored tests, the Miri and sanitizer lines, the tls-off and gui-off runs. The implementer runs the unit's gates as usual.
- The ten `eml_vm` tests of the implementer's probe only load, dump or extend; none runs its entry (they pass with the refusal).

What E changes in the docs (all in files JT-2 already edits): vm.md line 68 ("エントリの関数を`()`で実行する") gains the refusal and the root case; lir.md's verifier rule is the one-sided rule; lir.md 「エンジンの約束」 can state, beside P3, that both engines refuse in every build an entry whose parameters do not match what the engine passes (not a caller's promise). With that, P1 needs no new premise.

If the Architect prefers A without the refusal, then at the least lir.md 「実行の前提」 must gain the missing premise (the VM puts `()` in each parameter of a root-less entry, and the program must be valid so). That closes the contract on paper only; I do not recommend it when the check costs one comparison and no test.

## Q4. The rest of the implementer's plan

Sound as planned [V unless tagged]:
- One run. Put the second `vm::run` directly after the first, inside the `catch_unwind` closure of `entry_body` and before `sched.run.record(result)` (`lib.rs:1213-1216`). Then there is one `Scheduler`, one registry, the same workers, one `record`, one `settle`, one `Shutdown`, one `Finished`. Do not touch anything after `record`.
- The handle's owner. With `keep_result = true`, `finish` does not release slot 0 (`vm.rs:2344-2347`), so after the first `vm::run` the VM holds the one reference in `task.get(0)` (the place `run_shown` reads, `lib.rs:627`). No instruction runs between the two calls, so no stop, error or thread can see the word there. Moving it into the entry's slot 0 hands it to the entry's frame, whose entry row of the unwind table releases an owned parameter if the second part fails. On `exit` or an error in the first part the word is left to the heap that recovery drops. This matches H-11 and P-13.
- Skip the second part when the first returned `Err` or `task.exit` is `Some`: `finish` has then already written the end with `end_with_exit` (`vm.rs:2333-2341`).

Risks to handle:
1. **Read the handle before re-arming, and re-arm with `Task::new`.** `ROOT_BASE`, `ROOT_SIZE` and `header` are private to `vm.rs` (`vm.rs:151-152`, `442`), so `lib.rs` cannot rebuild the bottom frame by hand. Order: `let handle = task.get(0)`; `sched.note_depth(task)`; build `Task::new(code, entry, max_depth)`; copy `worker` (and `depth_offset`, which is 0 for this task); set `keep_result` to what the caller asked; write `stack[base] = handle`; replace `*task`. `entry_body` reads `task` again after the join for `peak_stack` (`lib.rs:1247`), which is why `note_depth` must come first.
2. **Names of errors in the first part.** `CodeBase::error` (`code.rs:321-352`) names a fault by `function_at(pc)`, else `last_ret`, else `task.entry`. In the first part these give `root$main` where today they give `entry$main` (or `Std.Async.root...`). A stop, a memory limit or an internal error raised on the waiting `Task` would print another function name [I]. Deadlock is unnamed, and a failure re-raised by `root_result` is named in the second part from `task.entry`, so those two are safe. The completion line "UI outputs unchanged" decides; if a name changes, it is the unit's stop for the Architect, not something to patch by naming tricks.
3. **`RunStats`.** One more engine entry and one more function replace a call of `Std.Async.root`. Any counter of calls, evidence steps or allocations may move [I]. The implementer's recorded baseline of the 134 stable files is the check; the plan already makes a changed value a stop.
4. **The first `finish`.** It runs `take_slot`, `cells::drain`, `left_at_end` and `has_children` once more than today. 13.8 argues `left_at_end` is false there; nothing I read contradicts it, but it is still [I] until the `Async` UI files run on all worker counts.
5. **Everything that special-cases `program.entry` must also know `root`:** `optimize::reach` (`reach.rs:14, 50`, the root and the renumbering), Core IR `verify.rs:70` and LIR `verify.rs:212` (`entered`), `to_lir` and every LIR pass that rebuilds `Program` (the field must be carried, with renumbering wherever functions are renumbered). Contraction and inlining must not remove `root$main`: being a reach root covers deletion, but check that no pass rewrites its ABI (it has no parameter and one `obj` result, so flatten and boxing have nothing to change [I]).
6. **"Same name, same code".** `entry$main` now has one parameter exactly when `main`'s row has `Async`. That depends on `main`'s type only, so the rule holds; state it in core-ir.md.
7. **The text form.** With a `root <name>` line the entry is still "`entry$main`, else the first function". Write in lir.md that the text form names the root but not the entry, so a reader does not expect the two to be symmetric.

## What I verified and what I inferred

Verified by reading: every file:line above. Verified by running: the two probe runs under Q3; `git diff --stat f1f843d2 HEAD -- 'crates/*/src'`. Inferred: the counts for C, D1 and D2; that borrow inference keeps `t` owned today; risks 2 to 5 of Q4; the fast-mode fault itself (I did not execute a program that reads `UNIT` as an object; the contract of `Heap::meta` and the VM's own comments are the evidence).

The scratch copy and its outputs are under `/tmp/claude-1000/-home-arakaki-Projects-eml/913032c8-a80f-45d1-966d-511a679c5944/scratchpad/` (`probe-vm-refuse.txt`, `probe-vm-refuse-all.txt`). Nothing in the repository was changed; no cargo or rustc process is left.
