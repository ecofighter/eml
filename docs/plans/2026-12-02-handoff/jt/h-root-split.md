# JT-1 (h): the root split in the VM (K1-b)

Read at f1f843d2 (branch `plan/jit-tasks`). Tags: [V] read in the tree, [I] inferred, not run.

## Answer

**Yes, for the code**: the VM can call the start function and pass its result to the entry by changing only its run entry, all in one file, `crates/eml_vm/src/lib.rs`; `root_result` and both VM root arms (`Extern::AsyncRootStart`, and `Extern::AsyncTakeResult | Extern::AsyncRootResult` in `vm.rs` `async_op`) stay as they are. No change to `vm.rs`, `code.rs`, `compile/`, `sched.rs`, `workers.rs` is needed [V for what each needs, I for the whole until JT-2 builds it].

**But for the docs: no.** vm.md has sentences that the split makes false (list below), and JG-1 says vm.md is not edited. That is a 9.6 item ("vm.md must change"); the question is in `JT-1-question-root.md`.

## Where the VM's run enters the entry function today [V]

1. `Machine::load` / `Machine::extend` (`lib.rs`) call `CodeBase::load` / `extend` (`compile/mod.rs` `add`), which return the `CodeBase` index of `program.entry` (`links.functions[program.entry.0]`); `Machine::loaded` wraps it in `Loaded { machine, entry }`.
2. `Machine::run` -> `run_recovering` -> `run_entry(entry, shown)` (`lib.rs`): `Task::new(code, entry, max_depth)` builds the bottom frame (`FINISH`, one result slot) and the entry's frame, `pc = entry.start`; no argument is written (slots start as `Word::UNIT`).
3. `run_entry` -> `run_scheduled` (`lib.rs`) -> `entry_body` (`lib.rs`, on worker 0's thread in both seats) -> `vm::run(code, ctx, task, &mut sched, counts)` (`vm.rs`), which loops `step` until `Op::Finish` with `sched.current == ENTRY` calls `finish` (`vm.rs`: the end-of-run checks `take_slot`, `cells::drain`, `left_at_end`, `has_children`, then the `exit` branch or the release of the result when `ret_rc && !keep_result`) and returns `Ok(())`.
4. Today an `Async` main's `entry$main` calls `Std.Async.root` (`root f = root_result (root_start (bottom f))`). **The VM's wait is in the `root_start` arm, not in `root_result`**: `AsyncRootStart` opens the root scope, starts the root task on this worker, registers `WaitToken(sched.current)` on the root scope, writes the handle and `switch_away`s with `TaskState::WaitingCell(root)`; the entry's `Task` is resumed when the root scope closes. `root_result` then calls `cells::take(.., Take::Run, ..)`, which does not wait (`cells.rs` module doc: `Take::Run` is called after the root's wait woke with `closed`). H-11's phrase "`root_result` waits by token as today" is therefore inexact: on the VM the token wait stays where it is, inside `root_start`, which after the split runs in the start function.

## The K1-b change, by name (all in `crates/eml_vm/src/lib.rs`)

- `Loaded`: one more hidden field, the start function's `CodeBase` index (`Option<u32>`), filled in `Machine::load` / `extend` / `loaded` from `program.root`: `self.code.index.functions[&program.function(root).name]` (`Index.functions` is `pub(crate)`, filled by `add` for every function of the program). Alternative: `CodeBase::load` / `extend` return both indices, which touches `compile/mod.rs` and `code.rs` too; the name lookup keeps the change in `lib.rs`.
- `run_recovering` / `run_entry`: with a start function, `Task::new(code, start, max_depth)` with `keep_result = true`, so that `finish` does not release the handle the start function returns (`keep_result` exists for `run_shown`).
- `entry_body` (the one caller of `vm::run` for worker 0): when the first `vm::run` returns `Ok(())` and `task.exit` is `None`, re-arm the `Task` on the entry (`Task::new(code, entry, max_depth)`, or the same `Task` with its fields reset so `peak_stack` keeps the first part's length), write the handle into slot 0 of the entry's frame (`task.stack[task.base]`; arguments live in slots `0..arity`, as `Task::enter_in_place` writes them), `keep_result` as the caller asked, and call `vm::run` again. An error or `exit` in the first part never reaches the entry: the handle is left in the heap that recovery drops, as H-11 says for every failed path.
- `Task`'s fields are `pub(crate)`, so no `vm.rs` item changes. The re-armed `Task.entry` must be the entry's index: `CodeBase::error` names a failure re-raised by `root_result` from `functions[task.entry].name` minus `entry$` (`code.rs`), which keeps vm.md line 343 true ("`main`").

What the change relies on and is not yet run [I]:
- `finish` runs at both `Finish`es. At the first one the root scope has closed, so every task of the run is `Phase::Finished`; `left_at_end` reads only unfinished task cells, submitted op cells and job cells, so it answers false; the root scope cell and the root task's untaken result are not "left" (they are released by `root_result`'s `take` in the second part). Today the same `finish` runs after `root_result` and `<after>`, which start no task, so the registry seen by the first `finish` differs from today's only by the untaken result and the unreleased root scope.
- `END` is raised only after `vm::run` returns to `entry_body` and `shutdown` drops, so workers 1..N-1 and the separate main worker are still live for the second part.
- `peak_stack`: `Scheduler::peak_stack` takes `max(peak_depth, task.depth_offset + task.stack.len())`; a fresh `Task::new` for the second part forgets the first part's length unless the `Task` is reused. The entry's own frames are small next to the root task's, so `peak_stack` is not expected to change, but no test pins an Async main's absolute `peak_stack` (searched: `peak_stack`, `allocations`, `rc_increments`, `evidence_steps`, `peak_objects` in the test files that mention `Async`; `eml_vm/tests/io.rs` compares differences between round counts, `eml_cli/tests/{ui, cli}.rs` drop `peak_stack`; `eml_vm/tests/bench.rs` pins no `Async` program).

## vm.md sentences the split makes false (vm.md is not edited, JG-1) [V]

- line 68 (「追記」): "`Machine::run(loaded)`は、エントリの関数を`()`で実行する" — with `Program.root` set the run first calls the start function and then the entry with the handle.
- line 716 (「`Async`のタスク」): "`root_start`を呼んだエントリの関数の`Task`をスタックを持ったまま待たせること" — the caller of `root_start` becomes the start function.
- line 800 (the token wait): "`root_start`を呼んだエントリの関数のVMの`Task`が…エントリの関数はいつもスタックを持ったまま根を待つので" — same.
- line 817 (`root_start g`): "セルを持たないエントリの関数の`Task`の上でだけ動き" — readable as "the run's bottom `Task`", which stays true; borderline.
- line 870 (last sentence): "`root_start`はエントリの関数からしか呼ばれないので" — false (the start function calls it).
- line 871: "rowに`Async`を持つ`main`のエントリの関数は、`Std.Async.root`を通して`root_start`と`root_result`を呼ぶ" — false: the start function calls `root_start` and the entry calls `root_result`, neither through `Std.Async.root`.
- Code comment in `vm.rs`'s `AsyncRootStart` arm: "根はエントリの関数からだけ始まる。`root`はstdの外から呼べず、translateはエントリの関数からだけ呼ぶ" — stale after JT-2, and `vm.rs` is outside K1-b.
- line 343 stays true [V: `code.rs` names it from `task.entry`, provided the re-armed `Task.entry` is the entry]: the re-raised failure is named from the entry (`entry$main` -> `main`).

## Kind-2 list of 7.4.2 row 1 (texts that print the entry of an `Async` main)

Searched: `grep -rn 'Async.root\|root_start\|root_result\|root@' crates/*/tests --include=*.rs --include=*.snap --include=*.lir --include=*.txt`; `grep -rln 'root_start\|root_result\|Async.root@\|entry\$main' tests docs/spec bench`; `grep -rn 'Async.bottom\|bottom@' crates/*/tests`; every `disasm` / `disassemble` user in `crates/eml_vm/tests` for an `Async` program.

| Test | File | What changes | Crate (K1?) |
|---|---|---|---|
| `r#async::an_async_main_is_wrapped_in_root` | `crates/eml_core_ir/tests/async.rs` | the inline snapshot of `entry$main` after Translate (`call "Std.Async.root@[Unit]"(&main)`) becomes the split pair; its doc comment cites core-ir.md 「変換の規則」 | `eml_core_ir` |
| `miri::a_blocking_call_runs_on_the_test_driver` (and `miri::a_blocking_call_lends_a_large_array_on_the_test_driver`, which runs the same text) | `crates/eml_vm/tests/miri/blocking.lir`, checked against the pipeline's output by `crates/eml_vm/tests/miri.rs` (`BLOCKING_LIR`, not under Miri) | `entry$main` (lines 142-144: `root_start` and `root_result` in one function) is rewritten from the pipeline's output: a `root$main`, an `entry$main(t)` and the `root` line of the text form | `eml_vm` (K1-a, expected value) |
| `lowering::every_program_lowers_to_the_same_text` | `crates/eml_core_ir/tests/lowering.rs` | no pinned text: compares the Core IR and LIR printers over every UI program; it holds if both print `root` the same way | `eml_core_ir` (no expected value changes) |

No other test prints the Core IR or LIR of an `Async` main (`eml_lir/tests/text.rs` has none), and no VM dump prints an `Async` main's entry (the `disassemble` users in `eml_vm/tests/{machine, ffi, roots, codegen, apply, structs, scaling}.rs` load hand-written LIR without `Async` rows). Tests that must stay unchanged: those that pin the name `main` of a failure re-raised by `root_result` (vm.md line 343), the extern-table, std-signature and held-argument tests (`crates/eml_core_ir/tests/externs.rs` lines 625-722 name `root_start` / `root_result` only as rows).

For 7.4.6: the run-entry file of K1-b is `crates/eml_vm/src/lib.rs`; the test whose dump prints the entry of an `Async` main is `crates/eml_vm/tests/miri/blocking.lir` (with its checker `crates/eml_vm/tests/miri.rs`, whose code does not change).
