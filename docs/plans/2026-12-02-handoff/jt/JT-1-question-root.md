# JT-1 question for the Architect: the root split and vm.md (before JT-2)

From JT-1 (h), part 1. Evidence: `.git/nc-keep/jt/h-root-split.md`.

The code question of H-11 is answered **yes**: the VM's K1-b change fits in `crates/eml_vm/src/lib.rs` alone (`Loaded` carries the start function's index looked up by name in `CodeBase.index.functions`; `run_entry` starts the `Task` on the start function with `keep_result`; `entry_body` calls `vm::run` a second time on the entry with the handle in slot 0). Both VM root arms and `root_result` are unchanged.

Two points need a ruling before JT-2:

1. **vm.md becomes false in up to six places, and JG-1 says vm.md is not edited** (9.6: "vm.md must change"). After JT-2:
   - line 68: "`Machine::run(loaded)`は、エントリの関数を`()`で実行する" (with `Program.root` the run calls the start function, then the entry with the handle);
   - line 716 and line 800: "`root_start`を呼んだエントリの関数の`Task`…" / "エントリの関数はいつもスタックを持ったまま根を待つ" (the caller of `root_start` becomes the start function);
   - line 870, last sentence: "`root_start`はエントリの関数からしか呼ばれない";
   - line 871: "rowに`Async`を持つ`main`のエントリの関数は、`Std.Async.root`を通して`root_start`と`root_result`を呼ぶ" (plainly false: neither goes through `root`);
   - line 817 is borderline ("セルを持たないエントリの関数の`Task`の上でだけ動き").
   The Critic's check covered line 343 only, which stays true. The code comment of the `AsyncRootStart` arm in `vm.rs` ("translateはエントリの関数からだけ呼ぶ") goes stale too, and `vm.rs` is outside K1-b.
   Options as I see them (the Architect rules): (a) JT-2 edits these vm.md sentences (and the one `vm.rs` comment) as a new K1 clause and a JG-1 exception; (b) vm.md stays false until `vm-retire` deletes it, with the stale sentences recorded in the ledger; (c) another reading of "the entry function" that keeps them true.

2. **H-11's "`root_result` waits by token as today" is inexact.** On the VM the token wait is in the `root_start` arm (`WaitToken` on the root scope, then `switch_away` with `WaitingCell(root)`); `root_result` calls `cells::take(.., Take::Run, ..)`, which does not wait. After the split the wait therefore happens inside the start function's `Task`, before the first `Finish`, and `finish` runs at both `Finish`es of the run (at the first, every task is finished, so `left_at_end` answers false [I]). The design's outcome is unchanged; the wording of H-11 / Y-15 may want a correction, and the Fable review of JT-2 should check the double `finish`.

Added by the Steward after the unit's review (F-10): "the VM's run entry alone" in H-11 is, concretely, one file, `crates/eml_vm/src/lib.rs`, but several items of it: `Loaded` (the start function's index), `load` / `extend` (looking it up by name), `run_recovering` / `run_entry` (starting the Task on the start function) and `entry_body` (the second `vm::run` on the entry with the handle). Neither VM root arm and no other file changes. Does that count as "the run entry only" in your condition of H-11, or does the question return to you in full?
