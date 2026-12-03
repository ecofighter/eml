# JT-3b advice (Fable advisor)

Read-only consultation on the staged work at HEAD 403a6d05 (`plan/jit-tasks`). Nothing in the repository was changed. Miri experiments ran in a scratch copy of the working tree (`/tmp/claude-1000/-home-arakaki-Projects-eml/913032c8-a80f-45d1-966d-511a679c5944/scratchpad/eml`, driver script `.../scratchpad/tools/mut.py`), each mutant under `-Zmiri-strict-provenance` (SB) and `-Zmiri-strict-provenance -Zmiri-tree-borrows` (TB), command `cargo miri test -p eml_nrt --lib -- exec::`.

## 1. The pointer rule and its Miri test

### 1.1 The implementer's analysis is right (verified)

| Mutant (applied to the staged `crates/eml_nrt/src/exec.rs`) | SB | TB |
|---|---|---|
| base (staged) | pass | pass |
| M1, the plan's: `with` = `let owner = &mut *this; f(&mut owner.worker.core, &mut owner.ctx)` | pass | pass |
| MA: `Published::new` publishes through a reference: `set_runtime((&mut (*this).worker as *mut Worker<'_>).cast())`, test unchanged | **UB** (`trying to retag from <..> for Unique permission ..., but that tag does not exist in the borrow stack`) | pass |
| MA + T2 (T2 = the test's second `with` closure also writes a core byte, `core.set_end(Word::UNIT)`) | **UB** | **UB** (`reborrow through <..> at alloc..[0x10] is forbidden`) |
| T2 alone on the staged code | pass | pass |
| MC: `NativeExec::run` writes `self.worker.counts[2] = 1` by name after `Published::new`, before `run(this)` | **UB** | pass |
| MC read: same with a read by name | pass | pass |
| MC2: `this = &mut self` (not `&raw mut self`) and the same by-name write | **UB** | **UB** |
| MC3: `this = &mut self` and a by-name read | pass | pass |
| MH same bytes: in the test, `let owner = &mut *this; entry(c); owner.worker.counts[0] += 0;` (the entry wrote `counts[0]`) | **UB** | **UB** (`read access through <..> is forbidden`) |
| MH other bytes: same, then `owner.worker.counts[3] = 0` (the implementer's variant) | **UB** | pass |
| MH worker: `let w = &mut *worker_of(this); entry(c); assert_eq!(w.counts[0], 2)` | **UB** | **UB** |

So: M1 passes both models for the reason the implementer gave. `&mut *this` is a child of the one raw pointer; it is dead before the next entry, and neither model objects to a dead reference being invalidated.

### 1.2 When a reference is actually undefined behaviour here

- **A reference derived from `this` (any of owner, `Worker`, core, `Ctx`) that is created and last used between two entries: never UB** in either model, whatever it covers (M1).
- **A reference live across an entry** (created before `eml_enter`, used after): SB rejects the later use whenever the entry touched any byte of the reference's range, and an entry's `&mut *worker` (`worker::of`, `crates/eml_nrt/src/worker.rs:182`) retags the whole `Worker`, so every held reference to the owner or the `Worker` dies. TB rejects only when the later use touches a byte the entry *wrote* (MH same / other bytes). In the real `enter` the fields read after the entry (`error`, `exit`, `root`, the core) are exactly the ones entries write, so a held `&mut Worker` there is UB in both models; a held reference that is a *function argument* (protected) is immediate UB in TB as soon as the entry writes under it.
- **A pointer published through a reference** (MA): UB in SB at the first `with` / entry interleaving; UB in TB once the loop's closure writes a `Worker` byte between two entries (which the real loop does: `schedule`, `set_end`, the ready queue).
- **The owner used by name while published** (MC, MC2): a write by name is UB in SB always, in TB only if `this` came from a reference (`&mut self`); with `&raw mut self` TB gives the raw pointer the local's own tag and accepts it. That acceptance is a property of today's TB, not something to lean on.
- **Two overlapping `&mut` in `with`, or `Worker` containing `Ctx`** (point 4): UB in both as soon as both are used; the shim holds `&mut Ctx` (protected) and `&mut Worker` at once.

### 1.3 H-2's five points classified

| Point | SB | TB | Class |
|---|---|---|---|
| 1 one raw pointer; `ctx.runtime` derived from it by a raw place | needed (MA) | needed once the loop writes the `Worker` between entries (MA+T2) | soundness, both |
| 2 no reference to the owner while published | needed for references made from the owner itself or by name (MC) and for any reference used across an entry; **not** needed for a short reborrow of `this` (M1) | needed only for the across-an-entry, same-bytes or protected case, and for `this`-from-a-reference (MC2) | the "used across an entry" and "not from the owner by name" parts are soundness; "no `&mut *this` at all" is discipline that makes the first two checkable by grep |
| 3 `with`'s two `&mut` from field places, ended at return; nothing held across `eml_enter` | needed | needed (same bytes / protected) | soundness, both |
| 4 `Worker` and `Ctx` do not contain each other | needed | needed | soundness, both |
| 5 the placement test | - | - | discipline (a syntactic over-approximation of 2 and 3) |

### 1.4 What the Miri test and its mutants should be

The plan's mutant cannot fail, in any model, with any test sequence, because the mutated `with` breaks no rule of either model. The sentence has to change. Recommended (for the Architect to rule, as the implementer rightly did not settle it):

1. Test: keep `exec::with_then_an_entry_then_with`, and make **both** sides write what the other side then reads: the `with` closure between the entries writes a core byte (T2; any `&mut self` method of `WorkerCore` that writes a field of the core itself: `set_end` does, `swap_holds` / `next_owner` do not, they write behind an `Arc`), and the entries write the `Worker` (they do: `counts`). Verified: T2 on the staged code passes both models.
2. Mutant A (kills in both, verified with T2): "`Published::new` publishes a pointer made through a reference" (`&mut (*this).worker as *mut _`). This pins point 1.
3. Mutant B (kills in both, verified as MC2): "`run` takes `this` from `&mut self` and writes the owner by name while published". This pins point 2's real content. (MC alone, with `&raw mut self`, is SB-only; record it as such.)
4. Point 3's "`enter` holds nothing across `eml_enter`" is **not reachable by this test**: the test never runs `enter`, since Miri cannot run the asm stub. MH shows both models reject the violation when the same bytes are touched, but that mutant edits the test, not the code. Point 3 for `enter` is therefore held by the placement test plus the Fable review, and the plan should say so instead of implying Miri covers it. Do not add a `cfg(miri)` or test-only stand-in for `eml_enter` to close this; that would be a test back door.

Plan sentence, proposed: "Miri (both models) `exec::with_then_an_entry_then_with` on a real `NativeExec`: `with` (the closure writes the core), a `plain` entry and a `shim` (both write the `Worker` through `ctx.runtime`), `with` again (writes the core), a second entry. Two mutants fail under both models and the unit report shows them: `Published::new` publishes a pointer made through a reference; `run` takes `this` from `&mut self` and writes the owner by name while published. A reborrow of `this` that ends inside `with` is not undefined behaviour in either model; it is forbidden by the placement test so that 'no reference across an entry' can be checked by grep. `enter`'s side of point 3 is held by the placement test and review; Miri does not run `eml_enter`."

### 1.5 Does the staged `exec.rs` keep the rule? Yes, with three notes

Read: `NativeExec::run` (43-55), `Published` (59-80), `ctx_of` / `worker_of` (83-92), `with` (98-105), `enter` (107-149), `returned`, `fatal`, `stop`, and `worker::of`.

- Kept: `this = &raw mut self`; the owner is not named between `Published::new` and the guard's drop; `ctx.runtime` comes from `&raw mut (*this).worker`; `with`'s pair is two disjoint field places; nothing is live across `eml_enter` (`entrances` is a by-value copy); `fatal`'s `worker` borrow is dead before `stop` re-derives; `ManuallyDrop<Ctx<M>>` is `repr(transparent)`, so the cast in `ctx_of` is right; an unwind out of `run(this)` drops the guard (clears `runtime`), leaks the `Ctx` and drops the core on its thread; `with` and `enter` keep no state, so SM-5's "callable after an unwind" holds.
- Note 1 (SM-9, fix in this unit): in `NativeWorkers::on_worker` (`run.rs` 171-206) the `Ctx` is a bare local from `Ctx::for_worker` until `NativeExec::new` wraps it. Between them run `set_stack_limit`, `attach`, `take_core`, `Worker::new` and `M::stats(&ctx, &worker)`. An unwind there drops the `Ctx` while other workers run, which SM-9 and runtime.md 「panic」 ("フレームの巻き戻しが`Ctx`を落とさずにリークするように") forbid; the abort at the thread root comes after the drop. Wrap it in `ManuallyDrop` at creation and let `NativeExec::new` take the wrapped value.
- Note 2 (`&'t Tables` instead of `*const Tables`): no aliasing problem. `Tables` is built before `sequence::run`, never written during the run, and a `&mut Worker` retag does not reach through the field. The one cost: `worker::of` returns `&'a mut Worker<'a>` for a caller-chosen `'a`, which launders the invariant lifetime, so safe code holding that reference could store a shorter-lived `&'a Tables<'a>` into `tables`. Nothing assigns `tables` today. Accept the deviation (it avoids an `unsafe impl Sync`) and add to `of`'s `# Safety` that the caller does not replace `tables`; or have `of` return `&'a mut Worker<'static>`-shaped access only through methods. The first is enough.
- Note 3: `Published::drop` and `with` after `Halt::Panicked` make a `&mut Ctx` to a `Ctx` that may be mid-operation. That is fine: only library invariants can be broken, the bytes stay valid for the type, the closure does not read it, and the guard's write is the one H-2 allows.

## 2. A panicked worker's `Ctx`: leak

Evidence.
- `Heap`'s `Drop` (`crates/eml_rt/src/heap/walk.rs:992`) runs `reclaim()` (takes in the remote frees), `finalize_all()` and returns the pages. `finalize_all` (`walk.rs:393`) `requires self.wf()`, walks every block of every page and calls each live `Foreign` destructor. So dropping **does** read and traverse the heap's own metadata. It touches no other heap's pages or `RemoteSink` and never calls `decref` (the comment above the impl), so order among heaps is free and "after every thread joined" is the only cross-heap condition.
- docs/spec/object-model.md T7 (line 1459) and line 934: eml_rt promises that a heap can be dropped after an unwind *from the places T7 lists*; the VM relies on that and drops a panicked worker's `Ctx` after the join (`crates/eml_vm/src/workers.rs:166-168`). H-6's sentence is this VM rule.
- docs/spec/runtime.md 「panic」 (line 260): "エンジンのエントリがヒープの操作の途中でpanicしうるときは、`Halt`が`Panicked`だったworkerについて、呼ぶ側はそのどれもしない" (drop, traverse, recover); `Halt::Panicked`'s own doc (`crates/eml_sched/src/exec.rs:12-13`) says the receiver detaches the heap and follows and checks nothing in it; SM-9 says a lent `Ctx` after `Halt::Panicked` is not dropped.
- The native shim catches **every** panic of an entry body (`crates/eml_nrt/src/entries.rs:211-227`), not only those at T7's places. A panic at any other place inside eml_rt is, by T7's own wording, outside what the proof assumes, and `FATAL_PANICKED` is reported as the internal error `a runtime entry panicked`, that is as "the trust was broken somewhere".

Judgment (inferred from the above, not tested): dropping after the join is sound exactly when the caught panic came from a T7 place or from outside eml_rt; leaking is sound unconditionally (nothing is read, freed or unmapped; other heaps' pointers into its pages stay valid; no other heap's drop touches it). The engine cannot tell which case it is in, and the run already ends in an internal error, so the cost of the leak (the heap's memory, and `Foreign` destructors that never run: unflushed `FileOut` buffers, unreaped children, until the process exits) is acceptable. The implementer's reading is the right one; H-6 and P-6 as written cannot be followed without contradicting runtime.md, and the plan should be amended.

Recommended sentences.
- Plan H-6: "After `Halt::Panicked`: the `Ctx` is detached and wrapped and then leaked by `settle`: never flushed, read, checked, recovered or dropped (docs/spec/runtime.md 「panic」: a shim catches a panic wherever the entry body raised it, so the heap may be mid-operation, and dropping a heap walks it). Every other worker's `Ctx` is dropped by `settle` after `sequence::run` returned, that is after every thread joined."
- Plan P-6: "a panicked worker's heap is never read or dropped | `end::fatal::an_entry_panic_reads_nothing` (nothing is flushed, and a `Foreign` object left in that heap never has its destructor run)". The destructor counter is what makes the test kill the mutant "`settle` drops it".
- native.md 「実行の始めと終わり」 (English draft, to be put into Japanese by the project's translation rule): "A worker whose entry panicked leaves its `Ctx` to the run's end, which leaks it: it does not drop it, follow it or check it, because dropping a heap walks its blocks and the panic may have stopped a heap operation halfway (docs/spec/runtime.md 「panic」). The destructors of the `Foreign` objects in that heap do not run, and its memory stays until the process ends. The other workers' heaps are dropped after every thread joined."
- Out of this unit, for the Architect: object-model.md line 934 states the VM's opposite rule. It is consistent only under T7; it goes away with the VM, and nothing here needs it changed.

## 3. "`eml_enter` has one caller": delete the wrapper

Evidence.
- `eml_enter` itself is already public (`crates/eml_nrt/src/enter.rs:8`, re-exported at `lib.rs:32`; `tests/regs.rs` calls it by symbol), and its `# Safety` already covers the question: "`thunk`が実行系のエントリを呼ぶなら ... `ctx.runtime()`は`worker::of`の約束のとおりに置いた生きている`Worker`を指し" (the arch files). The wrapper `enter` (`enter.rs:62`) is `unsafe` with "the same as `eml_enter`", so it adds no capability and is **not a soundness hazard**: a caller that enters code whose entries read `ctx.runtime` without a published `Worker` breaks a stated precondition (and `worker::of` asserts non-null).
- Its callers after this unit: `src` test modules only (`rows.rs:208` in `mod fatal`, `entries.rs:1019/1126/1212` below `#[cfg(test)]` at 275), `tests/stub.rs`, `tests/services.rs`, `eml_native/tests/abi.rs`, `examples/nrt_bench.rs`. No run-path caller remains. So it has become a `pub` item kept for tests and a bench, which the project forbids, and it makes S-2 / H-2 point 5 true only with a qualifier.

Recommendation: delete `enter::enter`. Its callers call `eml_enter` directly (the public, documented stub they are testing or measuring). The decoding of the packed word, which `exec.rs` now does by hand (`(packed >> 32) as u32`, line 133), becomes one safe function used by the run path and available to tests (for example `Fatal::of(packed: u64) -> Option<Fatal>`); that is a shared production item, not a test hook. The placement test then states the literal rule: outside `#[cfg(test)]` modules, `crates/eml_nrt/src` calls `eml_enter` at one site, in `exec.rs`. The test edits keep every expected value, so they are kind 3 (the commit message is the record). This follows the plan as written; no amendment is needed for it.

## 4. `interrupted in <native code>`: the design implies it

- The stop is recorded by the scheduler's loop before `Root(Main)`, as `Cause::Fault(RunFault::Stopped(Interrupted))`; H-6 row 5 names every `Cause::Fault` `<native code>`, and docs/spec/native.md agrees independently: line 159 ("駆動が自分で作る誤りは、関数の名前を`<native code>`とし") and line 444 item 4 (a fault names a function only where the runtime knows a code address: a safepoint, an arithmetic fault). No code ran, so there is no address. The new message is the design's.
- There is no design-true way to keep `entry$main`. It would need `settle` to know that no item had run and to invent the entry as the place of a fault the scheduler recorded; that is a special case added to keep a test, which the project rules out.
- What the old test covered beyond the message: (a) the stop bit survives the run's start, still covered by the new value; (b) a function-entry safepoint names its function, still covered at the service level by `crates/eml_nrt/tests/services.rs:131-138` (`interrupted in \`f\``, interrupt raised inside the run). Suggest to the Architect: accept the new value as a kind-2 change, rename the test to what it now shows (a stop before the first item), and, if compiled-code coverage of (b) is wanted, add a test that raises the interrupt from inside the run rather than before it. That decision is the user's through the Architect, as stated.

## Verified and inferred

- Verified by running: every row of the table in 1.1; that the scratch runs left the repository untouched (`git status --porcelain` shows only the staged `M` / `A` rows).
- Verified by reading: `Heap::drop`, `finalize_all`'s `requires`, T7, runtime.md 「panic」, the shim's `catch_unwind`, `eml_enter`'s `# Safety`, the wrapper's callers, native.md 159 / 444, `on_worker`'s bare `Ctx`.
- Inferred: the TB behaviour of a protected (argument) reference under an entry's write (from the model, not run); that no native entry panic can be shown to be at a T7 place (hence the leak); that `Tables` is never assigned through `worker::of`.
