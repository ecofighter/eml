# JT-3b review (fresh adversarial reviewer)

Reviewed: `git --no-pager diff --no-ext-diff --cached` at HEAD 403a6d05 (`plan/jit-tasks`), read-only. Nothing in the repository, the index or the working tree was changed. One experiment ran outside the repository (a standalone `rustc` program in the scratchpad, after `pgrep` printed nothing; finding 5). No cargo, Miri or test ran in the repository; the gate results quoted are the Steward's `JT-3b-gates.out`.

## Verdict

No memory-safety defect found in the pointer rule, the factory, the fatal path or the stack limits; I agree with the Architect that the `ManuallyDrop` fix is in and that `exec.rs` keeps H-2 points 1 to 4. Not ready to commit as staged: one contract-chain gap needs a ruling (finding 1), and four should-fix items (2 to 5) are cheap. The rest are nits.

## Findings

### 1. should-fix, needs a ruling before the commit; **soundness: yes** (contract chain; reachability of UB not verified). `eml_nrt::run::run` does not discharge one clause of `sequence::run`'s `# Safety`, and the safe API can break it

- Where: `crates/eml_nrt/src/run.rs:56-69` (`run`'s `# Safety`), `:107-109` (the `SAFETY` comment on `sequence::run`); `crates/eml_native/src/jit.rs` (`NativeMachine::new` / `run`, both safe); `crates/eml_cli/src/lib.rs` `execute_on` (safe).
- What: `crates/eml_sched/src/sequence.rs:169` says, inside `# Safety`: 「このrunが動く間、ほかのrunは`start.config.control`を使わない」. `run`'s `# Safety` asks only that the call not overlap another run of the same `image`; the `SAFETY` comment lists SM-5, SM-9, `cells`, `owners` and R-3 and is silent on the `Control`. `NativeMachine::new(&config, ..)` clones the `RunConfig`, so two machines share one `Arc<Control>`, and two safe `NativeMachine::run` calls (or two `execute_on` calls with one `&RunConfig`) on two threads run two `sequence::run`s on one `Control` at once.
- Evidence: docs/spec/lir.md R-1 lists exactly this as *not* a safety promise (「1つの`Control`を同時に使う2つのマシン…`Control`から読んだ値は、どの`unsafe`の操作も守らない」). `grep -rn 'ほかのrun' crates/eml_sched/src` finds only that doc line; no `unsafe` block in `eml_sched` cites the clause, so it is probably conservative. Before this unit `eml_nrt::run` did not call `sequence::run`, so this commit is the first production caller that owes the clause.
- Consequence: an `unsafe` precondition is left to safe callers who are told (R-1) they need not keep it. Either R-1 or the frozen `# Safety` is wrong; this is the "precondition safe code can break" case of CLAUDE.md.
- Fix: the Architect rules which. If the clause is behavioural, restate it so in `sequence.rs` (a frozen item: the Architect's) and cite R-1 in `run.rs`'s `SAFETY` comment. If it is load-bearing, `run`'s `# Safety` gains it and the safe machine API must enforce it.

### 2. should-fix; **soundness: yes** (defence in depth; no reachable path known). `settle`'s success row reads every heap without looking at `ran` or `driver_kept`

- Where: `crates/eml_nrt/src/run.rs:252-256` (`kept` computed, then `None => finish(..)`), `finish` `:338-365`.
- What: with `stop == None`, `finish` reclaims, flushes and checks every `Retired`'s `Ctx`, and only afterwards the loop at `:275-279` leaks the panicked or kept ones. P-6 ("never read") and the `Workers` duty (「`driver_kept`が真なら…どのヒープも落とさず、回復せず、確かめない」, `eml_sched/src/exec.rs:131-133`) then rest on "a panic or a kept driver always records a stop", which is `eml_sched`'s internal argument (`sequence.rs` callback: 「記録そのものが巻き戻らない限り…それは起こらない」), not part of `Outcome`'s contract. `exec.rs:136-137` says the opposite: 「`Outcome`は、どのヒープが操作の途中かもしれないかを言わない。factoryは、`run`が返したものを自分の`Retired`に持つ」. `Retired.ran` exists for this and the success row does not read it.
- Evidence: a peer whose `Run::record` unwound returns `Err(Halt::Panicked)` with nothing recorded (`recorded` is `None` on a peer; only the calling thread's `finish` records `PANICKED`, from its own flags). `run::end::fatal::a_kept_driver_leaks_every_heap` covers `kept` only with a stop.
- Fix: in `settle`, take the success row only when `!kept` and every `r.ran == Ok(())`; otherwise an internal error with no check. Two lines, plus one `end::` case each.

### 3. should-fix; soundness: no. A `with_driver` machine stays in the merged seat after its driver is spent

- Where: `crates/eml_native/src/jit.rs` `seated` (sets `config.seat` once), `enter` (`self.driver.take()`).
- What: the seat is fixed at construction but the driver is consumed by the first `run` / `call`. A second run on the same machine is `Seat::Merged` with no injected driver: the real clock, and N workers if `Limits.workers > 1` (`sequence::run` refuses N > 1 only when a driver is injected).
- Consequence: contradicts H-1 / Y-2 ("a native run is `Seat::Separate`, except a run with an injected driver, which is one worker in the merged seat") and docs/spec/native.md 「実行の始めと終わり」 step 2 (「そのrunはworkerを1つ持ち」). native.md step 3 says `run` and `call` may be called again.
- Fix: choose the seat in `enter` from the driver taken for that run (still one place), or refuse a second run of such a machine. Add the case to `run::`.

### 4. should-fix; soundness: no. The schedule-dependent interrupt message: a consequence of the design that the docs do not state, and that no test pins in the seat users get

- What: a stop bit is raised on every worker's word (`eml_rt/src/control.rs:441-450`), so in the separate seat the main worker's loop can execute `Step::Stop` → `record_bits` (`Cause::Fault`, `<native code>`) before worker 0's safepoint records the function and halts (`Cause::Halt`). `settle` takes the first record. It holds for INTERRUPT, TERMINATE and MEMORY (`STOP_BITS`, `eml_sched/src/run.rs:39`), and at N > 1 in either seat.
- Judgment: (a) not an implementation bug of this unit: H-6's "the first recorded stop decides" implies it. (b) The VM does not have it: it runs its own scheduler (`grep 'sequence::\|Cause::' crates/eml_vm/src` is empty) and native.md item 4 says 「VMは、走っていた関数を名指す」; I did not read how the VM picks among workers at N > 1 (unverified). (c) native.md does not state it truthfully: item 4's new 「ループが項を開く前に読んだ止まり」 reads as worker 0's loop before the root item, and 「安全点」 still says a stop is 「関数の入口での`RunFault::Stopped(stop)`として記録し…runを終える」. Nothing says that the same Ctrl-C in running code reports either the function or `<native code>` depending on the schedule. (d) Running the new test merged is a fair pin of the safepoint's naming, but it leaves `eml run --native` (separate) with no test of an interrupt during the run.
- Existing tests: none became flaky. I checked every native assertion on a stop message: `cli.rs:1307`, `:1582` and `api.rs:435`, `:1178`, `:1296` are prefix-only or VM; `raise.rs:217` fails inside the extern (`over_budget` raises no bit); the depth limit is per worker. `machine.rs:414` is before the run (deterministic).
- Fix (Architect's choice): either one sentence in native.md 「VMとの違い」 item 4 and 「安全点」 stating the schedule dependence plus a separate-seat test that accepts exactly the two messages; or, better for users and for the restated signal tests of later units, let `settle`'s `Cause::Fault(RunFault::Stopped(s))` row prefer a retired worker's recorded error for the same `s` (lowest index). That is the same stop with a place, not "an error another worker recorded later".

### 5. should-fix; soundness: no. `run::an_injected_driver_runs_one_merged_worker` can fail under `cargo test` (one process): a 2 MiB request can be given an 8 MiB cached stack

- Where: `crates/eml_native/tests/run.rs` (`run_on(2 << 20, true, ..)` expects `TOO_SMALL`).
- Evidence (ran, scratchpad `exp/cache.rs`, glibc on this machine): after an 8 MiB thread ended and with the only 2 MiB cached stack busy, a 2 MiB request reported width `0x7fec68` (> 4 MiB); a 1 MiB request reported `0xfec68`. The same binary starts 8 MiB worker threads (`calls.rs:111`, `apply.rs:139`: `Options.stack: 8 << 20`, worker 0 of a separate run). `eml_nrt/src/stack.rs` already knows the rule (「1 MiBを求めれば4 MiBを超えない」) and uses 1 MiB.
- Consequence: under `cargo test --workspace -q` (CLAUDE.md's local full run) the merged run proceeds, prints `1\n`, and the test fails, depending on which test threads are alive. nextest (one process per test) is not affected, which is why the 2,000-iteration stress did not see it.
- Fix: do not size the refusal by 2 MiB. Load on the large thread and run on a 1 MiB thread if the machine can move, or assert the refusal only in `stack::a_small_calling_thread_refuses_a_merged_run` and keep here the 16 MiB case and the separate-seat case.

### 6. nit; soundness-adjacent. The `detached` assertion was dropped in the commit where a `Ctx` first crosses threads

- `debug_assert!(detached(&ctx))` (HEAD `run.rs`) is gone; `Retired` now carries the `Ctx` from the worker's thread to the calling thread (T18: `jmp` and `runtime` null). `enter::detached` is left with test callers only (`tests/stub.rs`), i.e. a `pub` item kept for tests, still in `surface.rs`. Fix: assert it in `on_worker` for `ran != Err(Halt::Panicked)` before building `Retired`.

### 7. nit; soundness: no (documentation of an `unsafe fn`). `returned` reads `argv[0]` unconditionally

- `exec.rs:195` reads `entrances.argv` on every normal return; HEAD read it only under `result_rc`. `run`'s `# Safety` says only 「`entrances.argv`は引数と結果の場所を持つ」. The JIT is safe by the verifier (`the function returns no values`, `eml_lir/src/verify.rs:498`), but a stand-in under `run`'s contract with an empty `argv` is now UB. Say "at least one readable word" in `run`'s `# Safety`. `returned`'s own `# Safety` also omits what its `decref` needs (with `result_rc`, `argv[0]` is a counted word the run owns).

### 8. nit; soundness: no. Stale `SAFETY` on `unsafe impl Sync for Image`

- `image.rs:208-214`: 「workerが書くのは`DatumRow.slot`を通してだけで…最初のエントリの前である」. The calling thread now writes the slots, before any thread starts (`fill_data` before `sequence::run`). The argument is stronger; the comment should say so.

### 9. nit; soundness: no. The flush rule has a hole on rows the loop records

- `settle`'s `Cause::Fault` row returns without a flush; HEAD flushed on every failure. With worker 0 between items (after `main` returned, and from the next unit on an idle worker 0) a Ctrl-C ends the run with buffered output unwritten until the caller drops the host. `eml` is saved by drop order (the host dies inside `execute_on` before `eprintln!`); a lib caller that keeps a `HostRef` is not. Related: a leaked `Ctx` (panic, kept driver) keeps a `HostRef`, so a `StdHost`'s buffer is then never written for any worker. Either flush once in `settle` on the non-panicked, non-kept rows, or say in native.md that only halting items flush.

### 10. nit. Placement patterns are evadable; point 3 for `enter` is review-only

- `the_exec_file_takes_no_reference_to_the_owner` misses `&mut *(this)`, `&mut *{ this }`, an alias (`let p = this; &mut *p`) and `NonNull::as_mut`. `eml_enter_has_one_caller` misses `use .. as`, a function value and a macro. Cheap strengthening that checks point 3 mechanically: in `exec.rs` outside tests, the text from `unsafe fn enter(` to `eml_enter(` contains no `&` (true today: the only borrows before the call are places).

### 11. nit. `with_core`'s stated guarantee is overstated (see D)

### 12. nits
- `run::TOO_SMALL` and `run::CALLER_LEAST` are `pub` with users only inside the crate (`stack.rs` tests); `pub(crate)` suffices.
- The Miri filter's new `stack::` selects two tests that are both `#[cfg_attr(miri, ignore)]`; harmless, adds nothing.
- docs: runtime.md 「今は根の項にだけ入る」 and testing.md 「今は…まだどのテストも通らない」 are phrased as a point in time; state the fact without "now / not yet".
- native.md 「`real`より下には少なくとも3 MiBがあり」 (unchanged text): on a started thread it is 3 MiB minus the distance from the stack's top to `on_worker`'s SP (about 5 KiB measured) minus the guard page.

## A. The pointer rule

1. Point 1: holds. `NativeExec::run` (`exec.rs:47-59`) makes `this = &raw mut self`; `Published::new` sets `ctx.runtime` from `&raw mut (*this).worker` on the `Ctx` at `&raw mut (*this).ctx` (`ctx_of`; `ManuallyDrop` is `repr(transparent)`), once, before `run(this)`; `Published::drop` clears it on return and on unwind. `eml_enter` receives `ctx_of(this)`; entries reach the `Worker` only by `worker::of(ctx)`.
2. Point 2: holds. Between `Published::new` and the guard's drop `run` names only `this`; `self` is destructured after the block. No `Box`, no `&mut NativeExec`; `on_worker` moves the `NativeExec` into `run` and uses only the returned triple.
3. Point 3: holds. `with` borrows `(*worker_of(this)).core` and `*ctx_of(this)`, disjoint, ending with `f`. Locals of `enter` live across `eml_enter`: `this` (raw), `entrances` (a by-value copy read through `*(*this).entrances`), `thunk`, `code` (`Copy`), `item` (owned; `Item` has no `Drop`). No reference. After the call every borrow is re-derived: `returned` (block-scoped), `fatal` (its `worker` borrow is dead before `stop`), `stop`, `flush`.
4. Point 4: holds. `Worker { core, tables: &Tables, root, exit, panic, error, counts }` has no `Ctx`; `Ctx` holds only the raw `runtime`. `worker::of` ties the `&mut Worker` to the `&mut Ctx` borrow, so an entry never holds both live (`services.rs` takes `core.index()` in one statement).
5. The Miri test runs on a real `NativeExec<Checked>` and passes the entries the same pointer `eml_enter` gets; both sides write what the other then touches (`set_end` / `set_root` versus `counts`). Mutants A and B are the right pair (the advisor's table and the report agree; I did not rerun Miri). Missed by all three of Miri, placement and review-by-grep: a reference held across `eml_enter` inside `enter` (finding 10), and a future `Worker` field that reaches the `Ctx` (point 4 has no mechanical check).
6. Unwinding: `callback` in `sequence.rs` catches every stage, so `run(this)` does not unwind; if it did, the guard clears `runtime`, the `Ctx` leaks, the core drops on its thread. `with` and `enter` keep no state (SM-5). The fatal path lands inside `eml_enter`, called from `enter`: the frames cut are generated code, the thunk and the shim's (which parks before `eml_fatal`); no Rust guard is skipped (`Published` is in `run`'s frame above; no scheduler frame is below `enter`). The `Ctx` is dropped only in `settle` (`ManuallyDrop::into_inner`), on the calling thread after every join; a `settle` panic leaks rather than drops.
7. Root items: `Root(Main)` calls `main`; an `exit` abort writes the code and returns `Halt::Stopped` with no error (row 3). With `root_result`, `main`'s result goes to `Worker.root` (one reference, worker 0's home ID); `Root(Result)` takes it (`Option::take`, so once), writes it to `argv[0]` and calls the entry. On a stop, a failure or a panic the word stays in the `Worker`, which is dropped with no release: abandoned with the heap. It never crosses a thread (the `Worker` is not `Send`). `NativeMachine` always passes `root_result: None` and refuses an entry with parameters, so compiled code does not reach `Root(Result)`. The `Entry` and `Job` arms set the error, flush and return `Halt::Stopped`; no program (task rows and `par` are refused when compiling) and no test reaches them. Not done here: the limit class at an item's open (JT-4's).
8. Fatal outcomes: `FATAL_PANICKED` writes `Worker.error` and returns `Halt::Panicked` before any `Ctx` access; `on_worker` skips the stats; `settle` leaks. Others go to `Worker.error` and `Halt::Stopped` with a flush.

## B. The run

9. `# Safety`: sufficient except findings 1 and 7. The calling thread is measured once, before `Tables`, `fill_data` and `sequence::run`. Limits: started thread `SP - Options.stack + 3 MiB` (SP read in `on_worker` on that thread); calling place `base + 4 MiB`; separate seat with no usable pair: `usize::MAX` (the main worker runs no code in this commit). "Too small": merged returns `TOO_SMALL` before anything starts; separate is unaffected. See the statement below.
10. `on_worker`: `Ctx` in `ManuallyDrop` from `for_worker`; `set_stack_limit`, `attach`, `take_core` (a `None` is answered, not panicked), `Worker::new`, `M::stats`: nothing fallible (P-3). Slots and the region are built before `sequence::run`, and every factory attaches before its callback (P-4). An unwind in the factory aborts in `own_worker` with no heap dropped.
11. `settle` matches H-6 rows 1 to 5; row 6 with finding 2. `Engine::end` runs once over every heap after reclaim with the calling place last (P-5). A panicked `Ctx` is not flushed, checked or dropped (P-6) given finding 2. `Heap::drop` touches no other heap's pages (`eml_rt/src/heap/walk.rs:990-1001`), so dropping the others while one is leaked is sound. `Finished`'s `claims`, `join_waits`, `reorders` come from `Outcome.counts` (S-11).
12. The seat: `eml_nrt::run` only reads `config.seat`; `seated` is the one chooser (finding 3). `with_driver` is `pub unsafe fn`; its `# Safety` states R-3 and nothing untrue. Two workers with a driver are refused by `sequence::run`. `IoDriver`: `mem.rs` `pub use` plus one `REEXPORTS` row: consistent with 5.5 and `only_mem_names_eml_rt` (G4 passed).
13. Deleted cleanly: `Options.masked`, `masked_run`, the spawn, the gate channel, `WORKER`, `enter::enter`; no leftover reference in code or docs. No mask is lost: in the separate seat `sequence::run` starts worker 0 unmasked, then masks the calling thread, and starts the others masked, as before.
14. `take_notice(core.index())` is right (the stop word's index, not `Heap::worker()`); `ctx.poll` reads the `Ctx`'s own word. Nothing else in `services.rs` assumes one worker.

### What bounds a frame against the guard page (point 9, as the Architect asked)

- Generated code: `crates/eml_native/src/abi.rs:28-30` sets `preserve_frame_pointers`, `enable_probestack = true`, `probestack_strategy = inline` for every function, adapter, helper and thunk (one ISA, no per-function override). A frame larger than a page touches its pages in order, so it cannot step over a guard page. Every function's entry safepoint compares SP, after its frame is made, with `real`. The largest single frame is `eml$apply$m`, about `24·m` bytes (1.5 MB at 65535), probed; its `n < m` arm checks before nesting. An ordinary function's frame has no hard cap but is probed.
- Runtime entries: Rust frames; rustc (pinned 1.99.1) emits inline probes on x86-64 and `__chkstk` on Windows MSVC; no workspace setting turns probes off (none in `Cargo.toml`, `.cargo`, the flake). For aarch64 I rely on rustc's inline probes since 1.77 (not checked on this tree). The entry stubs have fixed small frames.
- So the worst case of a wrong limit or a deep entry is a fault on the guard (glibc's one page under a started stack; the kernel's limit and gap under the first thread; Windows' guard page), which aborts: not a silent write. Exceptions, all outside this unit: C code compiled without stack-clash protection whose single frame exceeds what is left (docs line 345 assumes it faults); `eml_clink`'s bridges are compiled without `enable_probestack` (small frames); a caller-provided stack with no guard.
- Margins as built: started thread, `hard` and `real` sit 1 MiB and 3 MiB above `SP - Options.stack`, which is below the true base by the thread's top-of-stack overhead (about 5 KiB here), never above it (glibc may hand out a larger cached stack: only more room). Linux first thread: glibc's base can be low by the kernel's 1 MiB gap, or by the size of args and environment (up to a quarter of the rlimit); 2 MiB covers the gap and all but an extreme environment, where the cost is a guard fault. The 8 MiB clamp only raises the base. Windows: the reported low end includes the guard pages; 2 MiB covers it. macOS: not examined beyond the code.

## C. Across threads

Only worker 0 runs items. No word crosses a thread: `argv` is written by the caller before the run and read after the join; the root handle stays in worker 0's `Worker`. `NativeExec` (raw pointer field) and `Worker` (`WorkerCore` has `PhantomData<*const ()>`) are not `Send`; the diff adds no `unsafe impl`; `NativeWorkers` is `Sync` through the existing `Sync` of `Image` and `Entrances`. `Retired` moves the detached `Ctx` to the calling thread (finding 6). In the separate seat the calling thread builds a `Ctx` at slot N, parks, and its heap is reclaimed last and checked. Slots are written before any thread starts, so generated code (invisible to TSan) reads them after a spawn's happens-before.

## D. `worker::tests::with_core`: confirmed, with one correction

It is inside `#[cfg(test)] pub(crate) mod tests`, nothing `pub`, no `unsafe impl` (`Lend` is `Sync` by `AtomicPtr` and a fn pointer). The body runs inside `on_worker` under `catch_unwind` (so a failing test does not abort through the factory), the factory never calls its callback, and the core is dropped there in every test that uses it. Correction: `R: Send` alone does not stop a core leaving, because `f` is not required to be `Send`; `let mut s = None; with_core(|c| s = Some(c))` compiles. No test does it, and `f: Send` cannot be added (the bodies capture raw `Ctx` pointers), so the doc comment should say "by convention" (nit 11). It builds no `Worker` state that production cannot reach in a way that hides a bug: the tests publish with `set_runtime` directly, which the placement scan skips as test code.

## E. Tests

Placement: they scan what they claim and skip `#[cfg(test)]` items correctly, with the gaps of finding 10. `end::` covers rows 1, 2, 3, 5 by runs and rows 4, 6 and P-5 in `run::end`; `an_entry_panic_reads_nothing` kills "drop" and "flush" but cannot see a read. `hooks::the_frame_chain_reaches_eml_enter`: enough for S-10 here; Rust frames keep no frame pointer, so the chain ends at `eml_enter`'s record by construction. Test health: no sleep, no duration, joins only, `fatal::` naming kept, the two-worker test sets `Limits.workers`, no test hook; findings 4 and 5 are the exceptions. Expected values changed only as 7.4 lists; no snapshot.

## F. Standing rules

`crates/eml_sched/src` untouched; `crates/eml_vm` only `tests/spawns.rs`; S-2's grep is empty; no asm in `src` beyond the stubs (`tests/hooks.rs` has three naked thunks, test code); `trust.rs` lists `exec.rs`; no `surface.rs` entry needed; the CI Miri step keeps its three filters and adds two. `SAFETY` comments name the right clause except findings 1, 7, 8.

## G. Docs

True of the tree except: finding 3 (step 2's "that run has one worker"), finding 4 (the schedule dependence is not stated), nit 12. They describe no later unit's work as done, name no stage, cite no `docs/plans/` path; the spaces flagged in added lines are inside cited heading names.

## Not checked

Miri, tests and benches were not rerun; the macOS and Windows paths of `stack.rs` and `hooks.rs` were read, not run; rustc's aarch64 probes; how the VM picks a stop among workers; whether the `Control` clause of finding 1 protects anything; `nrt_bench`, `abi.rs` and `stub.rs` edits beyond a skim; the item-5 claim about a second signal in native.md.

## Review of the fixes

Fresh reviewer, read-only, against the staged tree over 403a6d05 (41 staged files; `crates/eml_sched/src/sequence.rs` is the one new since the first review). Nothing in the repository, the index or the working tree was changed; no cargo, Miri or test was run (every claim below is from reading the staged files; the gate numbers quoted are `JT-3b-fix-gates.out` / `JT-3b-gates-2.out`). Claims I could not settle by reading are marked unverified.

### Verdict

No soundness defect found in this round. `settle` follows H-6 row by row, the heap decisions come from `Retired.ran` and `driver_kept`, the naming rule has no "take before search" mistake left, and a flush touches no heap. Not quite ready as staged: finding F1 is a statement in docs/spec/native.md that is false in the seat users get (two sentences, plus the Architect's wording of the flush rule), and F2 is a surviving mutant of the naming rule (one test case). Neither needs a production code change. With F1 and F2 in: ready to commit. F3 to F8 are nits.

### F1. should-fix; **soundness: no**. "A worker whose entry panicked is not flushed" is true of the `Ctx` and false of the output: the host is one per run, and in the separate seat the main worker's flush writes it

- Where: docs/spec/native.md:165 (「エントリがpanicしたworkerは書き出さない。」), :182 (「どのworkerの出力も、runの終わりに書き出す。ただし、エントリがpanicしたworker…も書き出さない」); `crates/eml_nrt/src/run.rs:303-313` (`settle`'s loop); `crates/eml_nrt/tests/end.rs:233` (`end::fatal::an_entry_panic_reads_nothing`).
- What: `Ctx::flush` is `host_flush(&self.host)` and nothing else (`crates/eml_rt/src/heap/ctx/io.rs:268-277`), and every worker's `Ctx` holds a clone of the same `HostRef` (`run.rs:189` `env.host().clone()`; `HostRef::clone` shares the `Arc<dyn Host>`, `eml_rt/src/host.rs:43-47`). In a separate-seat run (every `NativeMachine::new` run, so `eml run --native`) an entry panic on worker 0 records `Cause::Halt`; the main worker's loop leaves by `Step::Stop` with `Ok(Left::Done)` (`eml_sched/src/drive.rs:166-169`), so its `Retired.ran` is `Ok(())`; `flush = stop.is_some() && !kept` is true and `settle` flushes the main worker's `Ctx`, which writes everything the panicked worker buffered. The same holds at N > 1 in either seat.
- Evidence that nothing pins it: `an_entry_panic_reads_nothing` runs `RunConfig::default()` (merged, one worker), the only shape in which "flushes == 0" holds. In the separate seat the same stand-in would count one flush (by reading; not run).
- Why it matters: the spec states an output fact that the staged code does not have in the default seat; the rule "never flush a panicked worker's `Ctx`" protects nothing but the `Ctx` read (which is P-6's point), and a reader of native.md will expect the buffered output of a panicked run to be withheld.
- Fix: no code change. Say what is true: the run does not call `flush` on a panicked worker's `Ctx` (P-6: the `Ctx` is not read), and since the host is the run's, the flush of any other worker's `Ctx` writes that output too; only a run whose every worker panicked, or whose driver kept operations, or that ended with no stop uncleanly, writes nothing. H-6's flush sentence in the plan has the same wording (the Steward's). Optionally add the separate-seat case to `end::fatal` (expects one flush, zero drops) so the two seats are both pinned.

### F2. should-fix (test gap); **soundness: no**. No test separates "the same stop" from "any stop-bit stop"

- Where: `crates/eml_nrt/src/run.rs:321-327` (`lowest`), tests `run::end::a_stop_bit_stop_names_the_lowest_worker_in_code`, `run::end::a_halt_on_a_stop_bit_names_the_lowest_worker_in_code`.
- What: the mutant `.filter(|r| r.error.as_ref().and_then(stop_bit).is_some())` (drop the comparison with `stop`) passes every case: case 1 has both workers on `Interrupted`; its second half has `Ended` (not a stop bit) and `None`; the Halt cases have both on `Terminated`; the last has `DepthLimit` (not a stop bit). So nothing holds "an interrupt and a terminate raised together: a lower worker that halted on the other bit is not reported in place of the first stop", which is the brief's item 3 ("the same stop").
- Fix: one case in each test: first record `Cause::Fault(Stopped(Interrupted))` with worker 0 on `Stopped(Terminated)` in `f` and worker 1 on `Stopped(Interrupted)` in `g`, expecting `g`; and `Cause::Halt` by worker 1 on `Terminated` with worker 0 on `Interrupted`, expecting worker 1's. `MemoryLimit` appears in no test either; one of the two cases can use it.

### F3. nit; **soundness: no**. `services::fatal::an_interrupt_in_a_separate_run_names_the_function`: one exit path leaves the latch closed, and the address round-trip does not expose provenance

- `crates/eml_nrt/tests/services.rs:165-188`. `done` is stored only after `run_f_seated` returns. If the run panics on the calling thread (a `debug_assert!` in the runtime, the `expect` paths), `started` may never be set and `done` never is: the scoped thread spins forever and `thread::scope` never returns, so a failure shows as a hang. Set `done` from a drop guard. No duration decides the outcome, and an interrupt raised before the stand-in reaches its first safepoint cannot hang (the stand-in sets `started` itself, after `begin_run`, and stop bits are not lowered; the first safepoint then reads the bit). The stand-in ends only through `eml_fatal`, which is what the run's contract allows.
- `:181` passes `(&raw const started).addr() as u64` and the thunk rebuilds the pointer with `as *const AtomicBool` (`:155`): `addr()` does not expose the provenance, so the rebuilt pointer has none under the strict model (the file is `cfg(not(miri))`, so no gate sees it). Use `expose_provenance()` as `crates/eml_nrt/src/heap.rs:438` does.

### F4. nit; **soundness: no**. A refused merged run spends the driver, and the docs do not say so

- `crates/eml_native/src/jit.rs:692-697`: `enter` takes the driver before `eml_nrt::run` refuses a too-small calling thread (or `sequence::run` refuses N >= 2), and the driver is dropped with that refusal. `run::a_run_after_the_driver_is_spent_is_separate` depends on exactly this (`[Err(TOO_SMALL), Ok(None)]` on a 1 MiB thread): its first run never ran. `with_driver`'s doc and native.md step 2 say "the next run takes the driver" and "the runs after it are separate"; add "also when that run is refused". The test therefore shows the second run after a refused first run only; the seat after a merged run that really ran is the same code path (one `match`), so I do not ask for another case.
- Also there: `self.driver.take()` and the seat write come before `self.tables.as_ref().expect("a program is loaded")`; harmless (`prepare` runs first), noted only because the take is not undone on that panic.

### F5. nit; **soundness: no**. docs/spec/native.md wording

- :178 「報告する誤りはそれによらない」 overstates: it holds given the same set of workers that halted on that stop. Which bit is first when two are raised together, and whether a worker was still in code, stay schedule-dependent (the advisor's list). One qualifying clause.
- :261 (「安全点」) drops 「同じ止まりで」 and says 「関数を名指す」: a worker that met the bit inside a runtime entry carries `RunFault::Extern(Fault::Stopped(s))` named `<native code>` (`exec.rs:227-231`, `fault()` uses `NATIVE_CODE`), and it is still the one reported. Item 4 of 「VMとの違い」 (:476) is right as written (its "entry reports a fault" clause covers that case).
- The fix report says the table has seven rows; native.md's table has six and carries the `driver_kept` row as the sentence at :180. True of the code; only the report's count is off.
- No stage, unit or `docs/plans/` name in added doc lines; the only Japanese/Latin spaces in added doc lines are inside cited heading names.

### F6. nit; **soundness: no**. Spaces in comments of lines this unit adds

- `crates/eml_nrt/src/run.rs:1-2, 152, 192`, `crates/eml_nrt/src/exec.rs:185, 192`, `crates/eml_nrt/tests/services.rs:2-3`: `docs/spec/native.md の「…」`, `docs/spec/vm.md の「…」` keep the space between the path and `の` (CLAUDE.md: remove them from any paragraph you edit). Mechanical.

### F7. nit; **soundness: no**. Placement scans: what they do and do not see

- `enter_holds_no_reference_across_eml_enter` scans the squeezed, test-stripped text from `unsafe fn enter(` to the first `eml_enter(` for `&`: it scans what it claims (today that span has no `&`, and comments there have none either). It cannot see a reference bound without `&` (`let ref mut w = (*this).worker;`, a helper that returns a reference made from the raw pointer). The widened owner scan refuses the listed forms and `=this;` / `=this,` / `=this as` after squeezing; a copy through a function argument or a tuple (`let (p, _) = (this, 0);`) escapes. As far as a text scan goes this is what the brief asked; point 3 stays "placement and review".

### F8. nit; **soundness: no**. Residual condition of the `Control` ruling (not this round's defect; unverified)

- The ruled sentence says no `unsafe` operation of the scheduler is guarded by a `Control` value. Spot-check: `Shell::finish` runs `end_checks` (and so the callback's `cells::sweep_all`) only when `!has_stop && control.exit_code().is_none()` (`sequence.rs:885`), and a foreign END makes loops leave `Ok` early. So `Control` values decide whether and in which state the sweep runs; the sweep's own `SAFETY` comment (`sequence.rs:608-614`) argues from the joins, the recorded panics, the kept drivers and the loop's `Ok`, not from a `Control` value, and `cells::sweep_all`'s `# Safety` is C1, C3, C4 plus quiesced drivers. I read no path where the early-ended state breaks those, but I did not read `cells.rs` through; this is the advisor's condition and the plan's owed `Script` tests (END and an exit code raised from outside), and nothing native reaches it in this unit (no task, no `par`).

### Item by item

1. **The `Control` sentence.** `git diff --cached -U0 -- crates/eml_sched/src`: five added comment lines and one changed comment line, no code line. The paragraph stands before `# Safety` with the ruled meaning; the remaining list (SM-5, SM-9, SM-7, C1 to C4, `set_end`, `owners`, R-3) is unchanged otherwise and is what the body's `unsafe` blocks cite. `eml_nrt::run`'s doc (:57-59, outside `# Safety`), the `SAFETY` comment (:112-115) and runtime.md 「runの手順」 say the same, and agree with docs/spec/lir.md R-1 as it already stood. Nothing false found; F8 is the one residual.
2. **`settle`.** Rows as H-6. `kept` = any `driver_kept`; `clean = !kept && all ran == Ok(())`; `flush = stop.is_some() && !kept`. Enumeration (per `Retired` at the end: K = leaked, D = dropped, F = flushed then dropped):
   - `stop: None`, clean: `finish` reclaims (calling place last), flushes, checks, `Engine::end` once; then every `Ctx` D (no second flush). An error inside `finish` returns it and still drops: all heaps are quiescent, so sound.
   - `stop: None`, some `ran != Ok`, no kept: internal error; nothing reclaimed, flushed or checked; `Panicked` K, the others D unflushed.
   - `stop: None`, kept (any `ran`): internal error; every `Ctx` K; no heap read.
   - `Cause::Halt`, error present / absent with `exit` / absent without, no kept: `Err(e)` / `Ok(Finished{exit})` / internal; `Panicked` K, the others F. Only `Retired.error` and `Retired.stats` are read to decide.
   - `Cause::Fault(f)`, no kept: `Err(f)` or the named stop-bit error; `Panicked` K, the others F.
   - any stop, kept: the same result from `Retired.error` / `exit` / `stats` only; every `Ctx` K, none flushed.
   - No combination reads, flushes or drops a `Panicked` worker's `Ctx` or any `Ctx` of a kept run, and none leaks a `Ctx` that should be dropped. `Outcome.exit` is never used for a heap decision; `Outcome.stop` only chooses, among heaps already cleared by `ran` and `driver_kept`, between the end checks and a plain flush. A `Stopped.worker` with no `Retired` falls to rows 4/5 by `exit` (reads no heap).
3. **Naming.** `stop_bit` accepts `Stopped(s)` and `Extern(Fault::Stopped(s))` for `Interrupted`, `Terminated`, `MemoryLimit` only. `Cause::Halt`: the halting worker's error is read by reference, then `lowest` searches every worker including it (the first version's mistake is gone; the non-stop-bit branch takes the halting worker's error only). `Cause::Fault`: `lowest(..).unwrap_or(<native code>)`. Deterministic for a given set of `Retired.error` (unique slots, `min_by_key`); an error on a different fault or a different bit is never chosen (code right, untested: F2); the main worker is slot N, so last in the separate seat, and the clause is vacuous in the merged seat (no `Place::Main`). Reads `Retired.error` only.
4. **Flush.** Sound on every row where it runs: `Ctx::flush` reads only `Ctx.host` and calls `Host::flush` (safe code, R-4; `StdHost` locks through its poison-tolerant `lock`); it reads no heap block, so a worker cut by `eml_fatal` leaves nothing a flush walks, and the worker's own `stop` already flushed the same `Ctx` on its thread. No subset restriction is needed for safety. Its consequence for the docs is F1. The "`None`, otherwise" row flushes nothing, as its row says.
5. **Seat per run.** One place (`jit.rs:692-697`), on every run, from the driver that run takes; `eml_nrt::run` reads `config.seat` and measures the calling thread on every call, so the merged check is per run; `with_driver`'s `# Safety` is R-3 and its body only stores the box. `Image`'s `Sync` comment relies on `run` / `call` taking `&mut self`, which `enter(&mut self)` keeps true. F4.
6. **`argv`.** `run`'s `# Safety` now promises one readable, initialised word whatever the result count; `returned`'s `# Safety` states the read and what `decref` needs; both allocations are `.max(1)`; every in-tree caller passes at least one word (`end.rs`, `hooks.rs`, `stack.rs`, `services.rs`, `run.rs`, `common/native.rs`, `exec.rs` tests). `Root(Result)` writes `argv[0]`, covered by the same word. Nothing else reads past it.
7. **Tests.** `no_stop_*`: assert the error, zero flushes, zero drops; they are in `end::fatal` (they leak). Naming: F2. `a_fault_row_writes_the_output_before_its_error`: checks empty before, written after; the poisoned-mutex guard in its writer is test-only and sound. `a_run_after_the_driver_is_spent_is_separate`: F4. Separate-seat stand-in: F3. Machine interrupt test: on `NativeMachine::new`, no thread of its own, no duration; the write raises the bit and the next entry safepoint names `f`. Multi-worker cases build their `Control` with `workers: n` explicitly. No test-only hook and no new `pub` for a test (`detached` was `pub` at HEAD and has its production caller back; `TOO_SMALL` / `CALLER_LEAST` are `pub(crate)` because `stack.rs`'s in-crate tests use them).
8. **Nits as fixed.** The `detached` assertion short-circuits on `Panicked`, so it never reads that `Ctx`; `Image`'s `SAFETY` and `fill_data`'s `# Safety` now describe the calling thread writing before any thread starts; `with_core`'s doc states the convention. The stat is 41 files with `sequence.rs` the only new path; I had no snapshot of the pre-fix index to diff line by line, so "nothing outside the brief changed" rests on the fix report's file list and the gates (K1 to K4 unchanged, plan `cmp` same).
9. **Docs.** True of the staged code except F1 and the wording of F5.

### Not checked

No test, Miri or mutant was rerun; F1's flush count in the separate seat and F2's surviving mutant are from reading. `cells.rs` was not read through (F8). The line-by-line difference between the pre-fix and post-fix index.

---

## The Steward's verdicts on the review of the fixes (2026-12-02)

No soundness finding in the fix round; the gates on the fixed tree are green (`jt/JT-3b-gates-2/`).

| Finding | Verdict | Action |
|---|---|---|
| F1 "a worker whose entry panicked is not flushed" is true of the `Ctx`, false of the output | accept, as a wording fix (the ruled code rule, which `Ctx` `settle` flushes, is unchanged; reported to the Architect, whose sentence for native.md this corrects) | native.md and the plan's H-6 sentence say: `settle` flushes through every `Ctx` it drops; a panicked worker's `Ctx` is never used; a flush goes to the run's one shared host and reads no heap, so what a panicked worker had buffered is still written when another worker's `Ctx` is flushed. A separate-seat case pins it |
| F2 no test separates "the same stop" from "any stop-bit stop" | accept | a naming case with two different bits (interrupt and terminate) and one with the memory limit; the mutant "the comparison dropped" shown killed |
| F3 a failure of the separate-seat interrupt test would show as a hang; `.addr()` | accept | a drop guard sets `done` on every exit path; the latch pointer is passed with its provenance kept |
| F4 a refused merged run still spends the driver | accept | the docs of `with_driver` and native.md say so; the test's reliance on it is named in a comment |
| F5 native.md overstates schedule independence; "the same stop"; the `Extern` form | accept | the two sentences reworded |
| F6 spaces between a `docs/` path and `の` in comments this unit adds | accept | removed |
| F7 the placement scans' usual evasions | noted | nothing more a scan can do; review holds the rest |
| F8 `Control` values decide whether and in what state `cells::sweep_all` runs | noted | the Architect read that path (11.1); the owed `Script` tests are in the plan |

---

## Review of the second fix round

Fresh reviewer, read-only, against the staged tree over 403a6d05 (41 staged files, nothing unstaged). No cargo, test, Miri or mutant was run; the mutant results quoted are the fixer's (`JT-3b-fix-report-2.md`), the gate numbers are `JT-3b-gates-3.out`.

### Verdict

**Ready to commit.** No soundness finding; F1 to F6 are fixed as the Steward ruled. Three wording nits (N1 to N3) that do not block.

| Finding | Fixed | Soundness defect |
|---|---|---|
| F1 | yes (docs true in both seats; the separate-seat test pins it) | no |
| F2 | yes (both bits and the memory limit; the mutant is killed by reading as well) | no |
| F3 | yes (drop guard; exposed provenance) | no |
| F4 | yes | no |
| F5 | yes (N2) | no |
| F6 | yes | no |

### 1. No production behaviour changed

- How checked: the current `git diff --cached` is byte-identical (`cmp`) to the fixer's `work/fix2/after.diff`; diffed against `work/fix2/before.diff` with the `index` and `@@` lines removed, the round changes exactly the seven files the report names. The baseline is the fixer's own snapshot (written 00:00, the time of the fix brief); I have no independent pre-round index.
- Non-test lines changed: `jit.rs` two doc-comment lines of `with_driver`; `exec.rs` two comment lines (the space before `の`); `run.rs` four comment lines (the same). Every other changed line is in `#[cfg(test)] mod end` of `run.rs`, in `tests/end.rs`, `tests/services.rs`, `eml_native/tests/run.rs`, or docs/spec/native.md.
- Read once more as staged, nothing contradicts the previous review:
  - `settle`: `kept` = any `driver_kept`; `clean = !kept && all ran == Ok(())`; `flush = stop.is_some() && !kept`; the loop skips (leaks) every `Ctx` when `kept` and any `Ctx` whose `ran == Err(Halt::Panicked)`, and otherwise takes it out of `ManuallyDrop`, flushes when `flush`, drops. Results are decided from `Retired.error`, `exit` and `stats` only.
  - `lowest`: filter `stop_bit(error) == Some(stop)`, `min_by_key(slot)`, `take`. `stop_bit`: `Stopped(s)` or `Extern(Fault::Stopped(s))` for the three bits only.
  - `exec.rs`: `fatal` with `FATAL_PANICKED` writes `Worker.error` and returns before any `Ctx` access; `stop` and the `Ended::Exit` arm flush the worker's own `Ctx` on its thread; `on_worker` reads no stats of a panicked `Ctx` and the `detached` assertion short-circuits on `Panicked`.
  - Seat: one place, `jit.rs` `enter`, per run, from `self.driver.take()`.

### 2. F1

- native.md, the 書き出しの規則 sentence (「エントリがpanicしたworkerの項は、その`Ctx`を使わないので書き出さない」): true, `fatal` returns `Halt::Panicked` without reaching `stop`.
- The flush paragraph: true of `settle` in both seats. Merged, one worker: the only `Ctx` is the panicked one, nothing is flushed, which the last sentence allows (it is conditional on another worker's `Ctx` being flushed) and `an_entry_panic_reads_nothing` pins (0 flushes). Separate: the main worker's `ran` is `Ok(())`, its `Ctx` is flushed, the host is the shared one. The plan's H-6 sentence (line 207) says the same.
- Soundness of writing a panicked worker's buffered output: yes. `Ctx::flush` is `host_flush(&self.host)` with `ensures *final(self) == *old(self)`; it is called on the main worker's `Ctx`, never the panicked one; the host is the run's one `Arc<dyn Host>`, safe code (R-4); no block of the panicked heap is read. A panic inside a host write releases the host's lock by unwinding, so the later flush cannot deadlock on it.
- The test `end::fatal::a_panicked_workers_output_is_written_by_another_flush`:
  - Shape: `separate()` sets `Seat::Separate`; the thunk runs on worker 0's started thread, `println`s through its own `Ctx`, leaves a `Counted` `Foreign`, calls the panicking shim. It is the shape claimed.
  - Asserts: the error `a runtime entry panicked`; `written == b"buffered\n"`; `DROPS == 0`. All three present.
  - No latch, no wait, no thread of its own, no duration: the run joins its threads and returns. The outcome is decided by `settle` alone.
  - `Buffered` moves bytes to `written` only in `flush`, so "written" means a flush after the write; the fixer's mutant (no flush when any worker panicked) gives `left: []`, which shows nothing else flushes.
  - `DROPS` is a static shared with `an_entry_panic_reads_nothing`; both only assert zero and nothing increments it without a bug, so the shared process of `cargo test` does not make them interfere.
  - The thunk's `unsafe` block: `line` is a `Word` (no destructor) and `typed` a raw pointer, so nothing with a destructor lives across the call that ends in `eml_fatal`; the SAFETY comment names the right contract.
  - In `mod fatal`, so the LeakSanitizer line skips it (it leaks a heap). `tests/main.rs` declares `end` under `cfg(not(miri))`: no Miri line runs it.

### 3. F2

- `a_stop_bit_stop_names_the_lowest_worker_in_code`, new cases (first record by slot 2, the main worker's loop):
  - first `Interrupted`; worker 0 `Terminated` in `f`, worker 1 `Interrupted` in `g` -> `g`. Under "any stop bit" the answer would be `f`.
  - first `Terminated`; worker 0 `Interrupted` in `f`, worker 1 none -> `<native code>` `Terminated`. Under "any stop bit": `f`.
  - first `MemoryLimit`; worker 0 `Interrupted` in `f`, worker 1 `Extern(Fault::Stopped(MemoryLimit))` in `g` -> `g`'s `Extern` error. Under "any stop bit": `f`.
- `a_halt_on_a_stop_bit_names_the_lowest_worker_in_code`, new case: `Cause::Halt` by worker 1 on `Terminated`, worker 0 on `Interrupted` -> `g`. Under "any stop bit": `f`.
- So each new assertion separates the two rules, for interrupt against terminate in both directions and for the memory limit.
- Against the plan's sentence (5.3 H-6, line 206): the reported error is that of the lowest-numbered worker that halted in code on the SAME stop, the main worker last, `<native code>` when none did; its bracket counts the `Extern` form as the same stop. The memory-limit case is consistent: worker 0's error is on another bit and is not a candidate; worker 1 is the only worker on `MemoryLimit`. One thing to know when reading it: the case names the `Extern` error `g`, where production always names an `Extern` stop `<native code>` (`exec.rs` `fatal`, `FATAL_FAULT`). The synthetic name is what lets the assertion tell worker 1's error from the fallback, so I would keep it.

### 4. F3

- `Done(&done)` is bound inside the scope closure before `run_f_seated`. It drops on a normal return and on an unwind out of the closure, before `thread::scope` joins; the spawned thread then sees `done` and returns. A run that fails before the stand-in sets `started` now fails the assertion instead of hanging. No duration decides the outcome.
- Pointer: `(&raw const started).expose_provenance() as u64` out, `std::ptr::with_exposed_provenance::<AtomicBool>(.. as usize)` back, dereferenced while `started` is alive (the run returns inside the scope). Correct, and it is the same form as `crates/eml_nrt/src/heap.rs`. Under Miri's strict-provenance flag an exposed-provenance round trip is rejected by design, but the question does not arise: `services.rs` is `#![cfg(not(miri))]` and `main.rs` gates the module too, so no Miri line runs this test.

### 5. F4, F5, F6

- F4: true. `enter` takes the driver before `eml_nrt::run` can refuse, so a refused run spends it; `with_driver`'s doc, step 2 of native.md and the comment on `run::a_run_after_the_driver_is_spent_is_separate` say so.
- F5: true. 「実行の始めと終わり」 states the independence given the same workers stopped in code on that stop and names the two things the schedule still decides. 「安全点」 keeps 「同じ止まりで」 and gives the `Extern` form its `<native code>` name.
- F6: the listed lines have no space before `の`. A scan of every line this round added for a space between Japanese and a Latin character or inline code finds only two, both inside cited heading names that docs/spec/vm.md spells that way (「extern の中断」, 「`Async` のタスク」).
- No added line names a stage, a unit or `docs/plans/`.

### 6. Nits, none blocking

- N1. native.md, the flush paragraph: 「誤りを返す前に」 does not fit the `Cause::Halt` / no error / `Some(n)` row, where the run has a recorded stop, `settle` flushes the same way, and the result is `Finished`, not an error. Dropping 「誤りを返す前に」 or writing 「結果を返す前に」 makes it exact. The plan's sentence ("on every row with a recorded stop") is already right.
- N2. native.md, the schedule sentence names 「worker 0がコードの中にいたか」. True while only worker 0 runs items; it becomes too narrow when other workers run code, so the unit that adds that has to reword it.
- N3. `Buffered::write` uses `lock().unwrap()` and is reached from `println` inside an `extern "C"` thunk; a poisoned lock would abort, not fail the test. Nothing poisons it.

### Not checked

No test, Miri, sanitizer or mutant was rerun. The pre-round baseline is the fixer's snapshot. Beyond the three source files and the docs paragraphs named in the brief, the unit was not reread; the first two reviews stand for the rest.

## The Steward's verdict on the second fix round (2026-12-03)

Ready to commit; no soundness finding in the last Fable check. N1 to N3 (two wordings in native.md's flush and naming paragraphs; a `lock().unwrap()` in a test host) are carried to JT-3c, which edits the same paragraphs when other workers' items run code. Final gates: `jt/JT-3b-gates-3/`.

---

## Review of the difference after the bench gate (lazy stack query, host flush)

Fresh reviewer, read-only. Compared `0ffd62cb` with the index (`git diff 0ffd62cb --cached`) for `crates/eml_nrt`, `crates/eml_native`, `crates/eml_cli`, docs/spec/native.md, docs/implementation/testing.md. Nothing in the repository, the index or the working tree was changed; no cargo, test, Miri or mutant was run (every claim is from reading the staged files; the mutant and gate results quoted are the implementers').

### Verdict

**Ready to commit.** No soundness finding. Both rulings are implemented as ruled; the difference contains nothing beyond them, their tests and docs, and the bench import. Six nits (D1 to D6): four wordings in the docs, one cheap test case, one note. None blocks.

### Findings

#### D1. nit; **soundness: no**. native.md's "at every end" is not true of the two returns before `sequence::run`
- Where: docs/spec/native.md 「実行の始めと終わり」 (「runはどの終わり方でもHostを1回だけ書き出し…」); `crates/eml_nrt/src/run.rs:88-90` (`TOO_SMALL`), `:95` (`fill_data(..)?`).
- What: the merged refusal and a constants error return without calling `settle`, so the host is flushed zero times; so does an unwind out of `sequence::run` or `settle`. Nothing of this run was written on those paths (no thread started, no code ran), and `0ffd62cb` behaved the same, so the behaviour is right; only the sentence is wider than the code. A caller that shares the `Arc<dyn Host>` and had output buffered before the run keeps it buffered (as before).
- Fix: 「`sequence::run`を呼んだrunは、どの終わり方でも…」 or one clause that the refusals before the run sequence write nothing.

#### D2. nit; **soundness: no**. Table row 2's 「`Ctx`を使わない」 against the drop on that row
- Where: native.md, the row 「なし。それ以外」; `run.rs` `settle`'s last loop.
- What: on that row with no kept driver `settle` still drops every `Ctx` whose worker did not panic (`drop(ManuallyDrop::into_inner(r.ctx))`): a heap walk, `Foreign` destructors run. That is correct and the panic paragraph below says it, but 「`Ctx`を使わない」 in the row reads as "untouched". The flush report itself notes "used means read or flushed".
- Fix: 「どのヒープでも解放を取り込まず、確かめない。書き出しに`Ctx`を使わない」 or similar.

#### D3. nit; **soundness: no**. 「安全点」: "every safepoint ... stops the run with the depth-limit error" is slightly more than the service does
- Where: native.md 「安全点」 second bullet; `crates/eml_nrt/src/services.rs:24-49`.
- What: under `stack_limit == usize::MAX` the inline compare (`sp <u limit`, `eml_native/src/mem.rs:322-326`) is always true, the cold path calls `eml_nrt_safepoint`, which polls the stop word FIRST and only then compares SP: a pending stop bit is reported as that stop, otherwise `DepthLimit`. Either way the run stops; the error is not always the depth limit. (Also true but unsaid: the thunk and the frame set-up of the first function precede the first safepoint. Moot today, see A.)
- Fix: 「…止める (待っている止めるビットがなければ深さの上限の誤りで)」.

#### D4. nit (test gap); **soundness: no**. Nothing pins "a flush error wins over a leak report on the success row"
- Where: `run.rs` `finish`; tests `run::end::the_success_row_flushes_the_host_once`, `run::end::a_flush_error_is_the_runs_only_on_the_success_row`.
- What: the first test has a working host with a leak, the second a failing host with no leak. The mutant `let f = host.flush(); <end checks>?; f.map_err(..)?` (flush in place, its error reported after the checks) passes every test, while native.md's order (「Hostを1回書き出し (…誤りはそのfaultになる)、どのヒープでも`check_finished`…」) and the report's reading 2 say the flush error comes first.
- Fix: one assertion: `settled(outcome(None, leak_in_the_peer(on())), &failing.host())` is the `Output` error (and the count becomes 5).

#### D5. nit; **soundness: no**. testing.md: 「その`Ctx`を使わずに…ことを数で確かめる」
- The counts show one host flush and zero `Foreign` destructors. Whether the flush went through the panicked `Ctx` is not observable by a count (`Ctx::flush` is the same host call); it holds by the code (`settle` has no `Ctx` flush left). Fix: 「runがHostを1回だけ書き出し、…走らせないことを数で確かめる」 and leave the `Ctx` clause to native.md.

#### D6. note; **soundness: no** (unverified by a run). A host whose `flush` panics now unwinds out of `run` on the merged all-panicked row too
- `HostRef::flush` calls safe host code. One way an entry panics is a panic inside a custom `Host::write` holding its own `Mutex`; a later `flush` that does `lock().unwrap()` then panics. At `0ffd62cb` the merged one-worker run called nothing on that host (the separate seat already flushed through the main worker's `Ctx`); now `settle` calls it on every row. The unwind leaves `settle` with every `Ctx` still in `ManuallyDrop` (leaked, never dropped mid-walk), so it is sound; `StdHost` uses its poison-tolerant `lock`. Nothing to change; the test hosts' `lock().unwrap()` (the earlier N3) is the in-tree instance and nothing poisons them.

### A. Ruling 1 (stack)

- One call site: `grep` over `crates/eml_nrt/src`, `eml_native/src`, `eml_cli/src` finds `stack::caller()` at `run.rs:88` only, inside `if merged`; the others are `stack.rs`'s definition and its `#[cfg(test)]` module. Merged path: unchanged in effect (measure, filter by `CALLER_LEAST`, `TOO_SMALL` before `Tables`, `fill_data`, `sequence::run`); the old code computed the same `Option` and tested it under `merged`.
- Separate seat: `caller` is `None`, `calling()` is `Place::Main`, `limit(Place::Main)` is `usize::MAX` (the value `0ffd62cb` already used for an unmeasurable thread). In the merged seat the `map_or` default is unreachable (`caller` is always `Some` after the refusal).
- No program code runs on the main worker's thread:
  - (i) `eml_steps::plan::next`: `Step::Root(..)` only under `Seat::Worker0`; the main seat gets `Stop`, `Ready`, `Look`, `Inbox`, `Return` (never `Detached`, `Foreign`, `Idle`; `next_keeps_the_rules`). So the only items it can open are an `Entry` from its ready list or inbox (a `Job` needs `Foreign`, which is not planned for it, or a join's own list). The one way into code is `E::enter` (`eml_sched/src/drive.rs:334`, the only call).
  - (ii) `NativeExec::enter`: `Item::Entry(_) | Item::Job(_) => return stop(this, internal("native code runs no task or job item"))`, before the single `eml_enter` call; `Root(Result)` without a door or a root also returns before it. `stop` flushes the worker's own `Ctx` on its own thread and returns `Halt::Stopped`.
  - (iii) If code did run: the inline test is `sp <u stack_limit`, true for every SP; the cold path calls `eml_nrt_safepoint`, which compares only `stack_pointer() < ctx.stack_limit()` and records `DepthLimit` (or a pending stop first, D3) and ends through `eml_fatal`. No `hard` / `real` / `base` is computed anywhere from the limit (`grep stack_limit`: the one read in `services.rs:45`, the CLIF load in `mem.rs`, the one write in `run.rs:198`), so there is nothing to misjudge. The `n < m` arm of `eml$apply$m` uses the same compare and service.
  - Also on the calling thread in the separate seat: `fill_data`, the main worker's loop, `settle` (reclaim, checks, `Ctx` drops with `Foreign` destructors). None is generated code and none reads `stack_limit`.
- Nothing else was derived from the pair: `NativeWorkers.caller` is read only in `limit` (and only its `base`); hooks, `Limits`, `Signs` take nothing from it.
- Other workers: `limit` for `place != calling()` is `arch::stack_pointer() - options.stack + 3 MiB`, read in `on_worker` on the started thread, unchanged.

### B. Ruling 2 (flush)

Returns of `eml_nrt::run`:
| Path | Host flushes by the run's end | Note |
|---|---|---|
| merged, calling thread too small or unmeasurable | 0 | before anything is built; nothing written (D1) |
| `fill_data` error | 0 | no thread started, no code ran (D1) |
| `sequence::run` refuses (returns an `Outcome` with a `Cause::Fault`) | 1, error ignored | `sequence::run` returns `Outcome`, not `Result`; every refusal goes through `settle` |
| success row (`stop: None`, clean) | 1 in `finish`, after both reclaim loops, before `check_finished`, the parked-fault check and `Engine::end`; its error is the run's (`?`) | same position as the old per-`Ctx` loop; `success` is true so the later flush is skipped, also when `finish` returns an error |
| `None`, unclean (panicked worker or kept driver) | 1, error ignored | |
| `Cause::Halt` with an error / with `exit` / with neither | 1, error ignored | the `exit` row stays `Ok(Finished{exit})` |
| `Cause::Fault` | 1, error ignored | |
| any stop with a kept driver | 1, error ignored | every `Ctx` leaked as before |
| unwind out of `sequence::run` or `settle` | 0 | not a return; `thread::scope` has joined, the `HostRef` is dropped by the unwind (D6) |

- `success == (stop.is_none() && clean)` is exactly the guard of the `finish` arm, so the two flush sites are exclusive and exhaustive: once per `settle`. `let _ = host.flush()` cannot touch `result`.
- After every join: `settle` is called only with `sequence::run`'s return value, and `sequence::run` joins inside its `thread::scope` (native.md and the earlier reviews; `sequence.rs` untouched by this unit).
- Inside a `Host` method: not reachable. `settle` runs on the thread that called `run`, after the run sequence; no `Host` method in the tree calls `run` or a machine. (A user `Host` that started a run on itself from `write` would deadlock on its own lock: safe code.)
- No `Ctx`, no heap: `HostRef::flush` is `host_flush(self)`; `settle` and `finish` contain no `ctx.flush()`. A panicked worker's `Ctx` is touched nowhere: `finish` runs only when every `ran == Ok(())` and no driver is kept; the last loop skips `kept` and `Err(Halt::Panicked)`. Leak / drop decisions are byte-for-byte the earlier ones apart from the removed flush (`if kept || r.ran == Err(Halt::Panicked) { continue }`, then drop).
- The worker's own flushes (`exec.rs` `stop()` and the `Ended::Exit` arm; `exec.rs` is identical to `0ffd62cb`): consistent with H-6 and with native.md's 書き出しの規則 paragraph, which stays. Sound: the worker's own live `Ctx`, on its own thread, inside `enter` with no borrow alive; `fatal` returns `Halt::Panicked` before reaching `stop`.
- Twice: a run whose worker halts with `Halt::Stopped` calls the host's flush twice (the worker's, then the run's). The output lives in the host's FIFO buffer, so the second writes only what other workers buffered after the first, in order; nothing is duplicated or reordered. The CLI prints the error after `run` returned; `eml_cli` and `eml_native` are identical to `0ffd62cb`, and the flush now happens no later than before on every row (earlier on the kept-driver, unclean and merged all-panicked rows, where it used to wait for the host's drop), so output-before-error is kept or improved.
- Not checked: whether a `Ctx` drop can write to the host after the non-success flush (a destructor that prints). I know of none; if one existed its bytes would wait for the host's drop, as at `0ffd62cb` for the last `Ctx`.

### C. Tests of the difference

- `run::end::fatal::no_stop_with_a_kept_driver_reads_no_heap`, `..no_stop_with_a_panicked_worker_reads_no_heap`: the internal error, `flushes == 1`, zero `Foreign` destructors. "Not checked / not reclaimed" is carried by the error equality (a `finish` result would differ), as before.
- `run::end::fatal::a_kept_driver_with_a_stop_writes_the_output`: 1 flush, `out\n` written, 0 destructors. `run::end::the_success_row_flushes_the_host_once`: 1 flush on success and 1 with a leak reported (so the flush is before the checks). `run::end::a_flush_error_is_the_runs_only_on_the_success_row`: the `Output` fault on success; the stop's error on `Cause::Fault`, the worker's on `Cause::Halt`, `Ok(Some(3))` on exit; 4 flushes. `end::fatal::an_entry_panic_reads_nothing` (merged): 1 flush, 0 destructors. `end::fatal::a_run_whose_every_worker_panicked_writes_its_output` (merged) and `..a_panicked_workers_output_is_written_by_the_runs_flush` (separate): `buffered\n`, 1 flush, 0 destructors.
- Placement: every test that leaks a heap or reaches `eml_fatal` is in a `fatal` module (`run.rs:965` onward; `tests/end.rs` `mod fatal`). The two new tests outside it drop every `Ctx` (the leaked `Data` goes with its heap, as in the existing `a_leak_in_a_peers_heap_is_reported`).
- No thread of a test's own, no latch, no duration: `settle` cases are single-threaded; the three run cases end by the run's joins, and no worker flushes on those paths (a panicked worker returns before `stop`, the main worker leaves by `Step::Stop`), so the count 1 does not depend on the schedule.
- Mutants, by reading: (1) `!success && !kept`: both kept tests see 0 flushes: killed. (2) no flush when every worker panicked: the two merged run tests: killed; the "any worker panicked" variant is killed by the unclean-panicked case and the separate run. (3) end flush unconditional: success rows count 2 (and 5 in the failing test): killed. (4) a stop row's flush error replaces the result: all three non-success assertions of the failing-host test: killed. Also killed: "success flush error ignored", "success flush after the checks". Surviving: D4.
- No test asserts `limit(Place::Main) == usize::MAX` in the separate seat or that a separate run does not query (the latter needs a hook; correctly not added). No test-only hook, no new `pub`: `Counting` and `kept` are inside `#[cfg(test)] mod end`; `Buffered.flushes` is in `tests/end.rs`.

### D. Everything else in the difference

- Files changed against `0ffd62cb` in the unit's paths: `crates/eml_nrt/examples/nrt_bench.rs`, `crates/eml_nrt/src/run.rs`, `crates/eml_nrt/tests/end.rs`, docs/spec/native.md, docs/implementation/testing.md. `crates/eml_native`, `crates/eml_cli`, `exec.rs`, `stack.rs`, `services.rs`, `worker.rs`: no difference, so the pointer rule, the seat per run and the safepoint are as reviewed.
- `nrt_bench.rs`: the `Heap` import beside `eml_enter` plus `pin_one_page`, which is the bench pin commit's content.
- `run.rs` production lines: the `caller` branch; `settle`'s `host` parameter, `success`, the one `let _ = host.flush()`, the drop without a flush; `finish`'s `host` parameter and its one flush; comments. `lowest`, `stop_bit`, `slot`, the table rows' results, `on_worker`, `fill_data`, `finished`: untouched.
- `run.rs` test lines: `settled` / `settled_three` helpers (expectations of the eight naming assertions unchanged), `Counting` replacing `fatal::Flushes`, the new and changed cases of C.
- native.md also drops 「worker 0が」 for 「workerが」 in the schedule sentence (the earlier N2) and loses the old flush paragraph with its 「誤りを返す前に」 (the earlier N1). Nothing else.

### E. Docs

- 「実行の始めと終わり」 step 1 (measure in the merged seat only) and step 2 (the separate seat does not measure; the main worker's limit is one under which no code runs; a small calling thread is fine): true. Step 2's reason 「メインのworkerがコードを動かすのは固定したタスクのためだけで、ネイティブのコードはタスクの項を動かさない」 states the design and immediately says no task item runs; it does not claim the lazy measurement exists.
- 「安全点」: `usize::MAX` for the separate seat's main worker, `real` for the others, set once by the factory: true (D3 for the error named).
- The flush sentence: 「成功の行でだけ」 is exact. The "success row" is the table's first row, which includes its end checks, and the next paragraph puts the flush before `check_finished`, so a flush error is reported instead of a leak: the code does that (`?` before the checks). "Only when the run otherwise succeeded" would have been wrong. Remaining inexactness: 「どの終わり方でも」 (D1), row 2's 「`Ctx`を使わない」 (D2). 「エントリがpanicしたworkerの`Ctx`は使わない」: true.
- The end-check paragraph (「Hostを1回書き出し (`HostRef::flush`。誤りはそのfaultになる)」): true. Its opening 「止まりのないrunは…取り込み」 is the success row only (row 2 says the unclean one reclaims nothing); unchanged text.
- testing.md: true (D5 for "by counts").
- Added lines: no stage, unit or `docs/plans/` name; no space between Japanese and Latin or inline code (regex scan of every added line of the five files: none); nothing describes later work as done.

### Not checked

No test, Miri, sanitizer or mutant was run. `sequence.rs`'s joins and the CLI's print order rest on the earlier reviews plus the fact that those files are unchanged. `HostRef::flush` itself (reviewed separately) beyond its body and `ensures`. The macOS / Windows paths. Whether any `Ctx` drop writes to the host.

## The Steward's verdict on the difference after the bench gate (2026-12-03)

Ready to commit; no soundness finding. The implementer's two readings are confirmed by the review (the worker's own flush before `Halt::Stopped` stays, H-6; 「成功の行でだけ」 is exact). D1 to D5 (three wordings in native.md, one in testing.md, one missing assertion: a flush error wins over a leak report on the success row) are carried to JT-3c, which edits the same paragraphs and tests; D6 noted. Final gates: `jt/JT-3b-gates-5/`.
