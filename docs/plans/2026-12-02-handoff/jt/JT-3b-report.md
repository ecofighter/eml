# JT-3b report: STOPPED (two findings for the Architect / Steward); first half partly built, staged, not committed

## For the Architect first

### F-1 (stop, 9.6 "the pointer rule's Miri test cannot be written"): the mutant "`with` reborrows through the owner" is not UB under Miri in either model

`exec::with_then_an_entry_then_with` (unit test, `crates/eml_nrt/src/exec.rs` `mod tests`) runs on a real `NativeExec<Checked>`: `with` (closure reads the `Ctx` and the core), a `plain` entry (`eml_t_touch_plain`, reaches the `Worker` through `ctx.runtime` via `worker::of`) and a `shim` entry (`eml_t_touch_shim`, `Worker` through `ctx.runtime`, plus a heap alloc/decref), both called with the `Ctx` pointer `eml_enter` would receive (`ctx_of(this)`), then `with` again (`reclaim_if_due`), then a second plain entry. It passes under Miri:
- `-Zmiri-strict-provenance`: 1 passed, user 1.57 s
- `-Zmiri-strict-provenance -Zmiri-tree-borrows`: 1 passed, user 1.12 s

Mutant (as specified): `with` body replaced by `let owner = unsafe { &mut *this }; f(&mut owner.worker.core, &mut owner.ctx)`. Result: **passes under both models** (no UB reported). Reason: `&mut *this` is a reborrow derived from the very raw pointer the rule mandates; its lifetime ends when `with` returns, and the later entry's accesses through `ctx.runtime` (derived from the same raw tag) only pop the dead `Unique` (SB) / make the dead child Disabled (TB). Nothing ever uses the reborrow again, so neither model has a violation to report. The test as written by H-2 therefore cannot kill this mutant; I did not invent a different test sequence (that would be settling the rule).

What Miri does catch (tried, for information): holding `&mut *this` across an entry (the H-2 point 3 violation), i.e. `let owner = &mut *this; entry(c); owner.worker.counts[3] = 0;`:
- Stacked Borrows: `error: Undefined Behavior: attempting a write access using <220337> at alloc87884[0x178], but that tag does not exist in the borrow stack for this location`
- Tree Borrows: **passes** (the entry writes `counts[0]`, the owner writes `counts[3]`; TB tracks per location and the written bytes differ).
So point 3's mutant is caught by SB only, and point "with reborrows through the owner" is caught by neither. The Architect has to rule which mutant(s) the Miri test must kill and whether `&mut *this` inside `with` is forbidden by the rule or merely unobservable.

### F-2 (stop, brief: "every existing native test passes unchanged except the listed rows"): one expected value changes outside 7.4

`crates/eml_native/tests/machine.rs` `machine::fatal::a_stop_bit_stops_at_the_next_entry` now fails:
`left: ("", Err("interrupted in `<native code>`"))`, `right: ("", Err("interrupted in `entry$main`"))`.
Cause: the scheduler loop's `Stop` step reads the stop bit before `Item::Root(Main)` and records `Cause::Fault(RunFault::Stopped(Interrupted))`; settle row 5 names it `<native code>`. Nothing on the engine side can keep the old value without bending the table. This is a kind-2 change of a test not in 7.4.2 → needs a plan amendment. I left the test unchanged and failing.

### F-3 (for the Architect, soundness wording): what happens to a panicked worker's `Ctx`

H-6 / P-6 say the `Ctx` after `Halt::Panicked` "is dropped only after every thread joined"; runtime.md 「panic」 says that when an engine entry may panic mid-heap-operation the caller does none of drop / traverse / recover for that worker. Native shims can catch a panic mid-operation. I implemented the conservative reading: `settle` **never drops** a panicked worker's `Ctx` (it leaks it; `run.rs` `settle`, the final loop `if !kept && r.ran != Err(Halt::Panicked)`). Please rule.

## State of the unit

Not whole. First half (root items) is built and staged except the items listed under "Remaining"; the tree builds, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` are clean, but one existing test fails (F-2). Docs: none written (no Japanese prose beyond code comments). Not committed.

Size: `git diff --cached --shortstat -- 'crates/*/src/*'`: 15 files changed, 1148 insertions(+), 368 deletions(-) — inflated by `cargo fmt` re-indenting the test bodies of `entries.rs` / `rows.rs` wrapped in `with_core` (about 500 of those lines are pure re-indentation in test modules). Outside test modules, my count: about 520 changed lines (exec.rs ~230 non-test, run.rs ~330 rewritten, worker.rs ~70, mode.rs ~40, services.rs ~10, jit.rs ~50, image.rs ~15, eml_cli ~15).

Red step: not shown separately (I built the code and tests together while assessing the stop conditions; the honest record is that no red step was captured).

## What is implemented (staged)

- `crates/eml_nrt/src/exec.rs` (new): `NativeExec<'t, M> { ctx: ManuallyDrop<Ctx<M>>, worker: Worker<'t>, entrances: *const Entrances }`, `impl Exec` (`P = Standard`), `Published` guard, `NativeExec::run`. `enter` arms: `Root(Main)` (call `main`, then the exit abort → `Halt::Stopped` with no error and `Control::exit`, or `root` kept in `Worker.root` when `root_result` is set, or `result_rc` release; then `check_finished` → `the evidence list or a yield is left at the end` as an item error), `Root(Result)` (writes `Worker.root` into `argv[0]`, calls `root_result`), `Entry`/`Job` → internal error `native code runs no task or job item` + `Halt::Stopped` (no existing test reaches it). Fatal codes: `FATAL_PANICKED` → `Worker.error = a runtime entry panicked`, `Halt::Panicked`, nothing read from the `Ctx`; others → error into `Worker.error`, flush, `Halt::Stopped`.
- `run.rs`: `run(image, entrances, config, host, options, driver)` measures `stack::caller()` first, refuses a merged run whose calling thread has ≤ 4 MiB (`TOO_SMALL` = SC-4's text), builds `Tables` and the constants region + data slots once, calls `sequence::run` with `Start { owners, host, config, driver }`; `NativeWorkers` (`policy = Standard::of(sched, k)`, N for `Main`; `stack = Some(Options.stack)`; `on_worker`: `Ctx::for_worker`, the one `set_stack_limit` (started thread `base = SP - stack`, `+1 MiB +2 MiB`; calling thread measured `base +2 MiB +2 MiB`; separate seat with an unmeasurable caller: `usize::MAX`), region attach, `take_core`, `Worker::new`, `exec.run(run)`, stats since a base for every heap but worker 0's (as the VM), core dropped on the thread); `Retired<M>`; `settle` per the H-6 table; `finish` (reclaim others then the calling thread's, flush, `check_finished`, parked fault, `Engine::end` over all heaps, stats summed, `Finished.{workers, placed_tasks, pinned_tasks, holds_*, claims, join_waits, reorders}` from `Outcome.counts`). The thread spawn, the gate channel, `WORKER`, `Options.masked`, `masked_run` deleted; `control.begin_run()` is now `sequence::run`'s.
- `worker.rs`: `Tables<'i>` (built once, shared read-only, `&Image` so no new `unsafe impl`); `Worker<'t> { core: WorkerCore<Standard>, tables, root, exit, panic, error, counts }`; `#[cfg(test)] mod tests::with_core` (see "eml_sched gives no").
- `services.rs`: `take_notice(worker.core.index())`.
- `mode.rs`: `Engine::end(ctxs: &mut [&mut Ctx], census)` over every heap (one `Owners::check` over all heaps; leaks and census summed).
- `eml_native/src/jit.rs`: `NativeMachine::seated` is the one place the seat is chosen (`Separate`, `Merged` with a driver); `pub unsafe fn with_driver(config, host, driver)` with `# Safety` (R-3); `mem.rs`: `pub(crate) use eml_rt::IoDriver` (no `REEXPORTS` row needed: the script matches `pub use` only). `eml_nrt` re-exports `Seat` (one `REEXPORTS` row changed in `nix/crate-graph.sh`).
- `eml_cli/src/lib.rs`: `masked_run` and its `Masked::new` gone; `eml_vm/tests/spawns.rs` loses the `eml_cli/src/lib.rs` row (7.4.2 row 2) and its comment sentence.
- Tests: `run::a_merged_run_takes_its_limit_from_the_calling_thread` (new), `stack::a_small_calling_thread_refuses_a_merged_run` (new, 1 MiB thread), `exec::with_then_an_entry_then_with` (new, Miri both models pass); `the_worker_stack_is_reserved` and `the_stack_limit_is_three_mebibytes_above_the_base` now on a separate-seat run (7.4.1); the other `eml_nrt/tests/run.rs` and `services.rs` runs go through `sized` (64 MiB thread, merged) (7.4.3); `eml_native/tests/common/native.rs`'s stand-in run uses `Seat::Separate` and the new `driver` argument (mechanical); `entries.rs` / `rows.rs` unit tests wrap their `Worker` in `with_core` (mechanical, values unchanged).

## H-2's five points, as built (for review; F-1 blocks the Miri half of point 5's guarantee)

1. One raw pointer: `NativeExec::run` (`exec.rs`) takes `this = &raw mut self` and passes it to the `run` callback; every access in `exec.rs` goes through `ctx_of(this)` / `worker_of(this)` (`&raw mut (*this).field`). `ctx.runtime` is set once by `Published::new` from `&raw mut (*this).worker`, cleared by `Published::drop` when `run` returns (also on unwind).
2. While set, `NativeExec::run` does not touch `self` by name; no `Box`; no `&mut NativeExec` in `exec.rs` (no `&mut *this` / `&*this`). `entrances` is read by value through `(*this).entrances` (a raw field read).
3. `with`: `(&mut (*worker_of(this)).core, &mut *ctx_of(this))`, both end when `f` returns. `enter`: no reference across `eml_enter`; references are made only after it returns (`returned`, `fatal`, `stop`), each ending in its statement or helper.
4. `Worker` holds no `Ctx` (fields above); `Ctx` holds only the raw `runtime` pointer.
5. Placement test: **not written** (remaining). Note: `eml_enter` is called in `exec.rs` once; `enter.rs`'s public `enter` wrapper (used by `tests/stub.rs`, `tests/services.rs`, unit tests and `examples/nrt_bench.rs`) also calls it. I kept that wrapper to avoid changing the bench and existing tests; the placement test would have to state "the run path's one caller is `exec.rs`; nothing in `src` outside test modules calls `enter::enter`". Ruling needed if the literal "one caller in src" is meant.

## New `unsafe` (contract each cites)

- `exec.rs`: `Published::new` (`unsafe fn`, contract: `this` live, not moved/dropped until the guard drops, owner takes no reference meanwhile) — called once in `NativeExec::run` (SAFETY: local, untouched by name); `Published::drop` (SAFETY: `new`'s contract); `ctx_of` / `worker_of` (place projection only); `with` (SM-5); `enter` (SM-5, `run`'s `# Safety`; `argv` is used by root items only, which only worker 0 enters); `returned` (`unsafe fn`: `argv[0]` holds the entry's result); `fatal`, `stop` (no live borrow inside `enter`).
- `run.rs`: `Tables::new`, `fill_data` (caller's contract), `sequence::run` (SM-5/SM-9 kept by `NativeWorkers`/`NativeExec`; owners is the run's table; driver under R-3), heap attach (as before).
- `worker.rs`: `Tables::new` (`unsafe fn`, image tables live `'i`); `of` (contract restated for `NativeExec`); test module `call` / `sequence::run` (test only).
- `jit.rs`: `pub unsafe fn with_driver` (R-3).
- No new `unsafe impl`. No `surface.rs` entry added (not run yet: `surface::` not checked — remaining).

## `stack.rs` under its first consumer (analysis; nothing tested beyond the two H-1 tests)

A `base` reported too low puts `stack_limit` below the real end: an overflow then faults on the guard page instead of raising the depth error; too high: a spurious depth error. Linux: glibc may report the first thread's base inside the guard gap or far below with `ulimit -s unlimited`, hence `max(queried, top - 8 MiB)`; the calling thread's 2 MiB hard margin covers a guard-gap error up to 2 MiB. Windows: the low limit is the reservation bottom with guard pages included, covered by the 2 MiB margin. macOS: the first thread's size is the link flag's. The first-thread branch has no test; in this unit `eml run --native` runs the separate seat, so the first thread is the *main* worker, which runs no code yet: nothing exercises the first-thread pair's limit for real until pinned tasks (JT-15) or JT-18's CLI thread.

## Where I wanted something `eml_sched` does not give

- `WorkerCore` has no constructor outside `sequence::run`, so the existing Miri unit tests (`entries::`) that build a `Worker` standalone can no longer do so once `Worker` owns a `WorkerCore<Standard>` (H-2's shape). Workaround inside the crate's test modules: `worker::tests::with_core` runs a one-worker `sequence::run` with a tiny `Workers` impl that takes the core and never calls `run` (closure passed through an `AtomicPtr` + monomorphised fn pointer, so no `unsafe impl`). Each `entries::` Miri test now pays one `sequence::run`. Not measured under Miri yet.
- Nothing else so far.

## Commands and results (this session)

- `cargo build --all-targets`: ok. `cargo clippy --all-targets -- -D warnings`: ok. `cargo fmt --check`: ok. `bash nix/crate-graph.sh --check`: ok.
- `cargo nextest run -p eml_nrt`: 109 passed.
- `cargo nextest run -p eml_native -p eml_nrt`: 357 run, 356 passed, 1 failed (F-2).
- `cargo nextest run -p eml_cli -p eml_test_support` (UI tests included): 304 passed, 1 skipped. `git status --porcelain | grep '\.snap'`: empty.
- `cargo nextest run -p eml_sched -E 'test(/^placement::/)'`: 35 passed. `eml_vm` `spawns::`: 1 passed.
- Miri `exec::` both models: pass (times above); mutant: see F-1.
- Not run: full nextest, `surface::`/`citations::`, timing profile, MIRI-nrt `entries::` (now heavier), ASan, TSan probe, cross lines, 2,000-times stress (no multi-threaded stand-in test exists yet).

## Remaining (not done)

Tests: `run::an_injected_driver_runs_one_merged_worker`, `run::an_injected_driver_at_two_workers_is_refused` (need `eml_io` as an `eml_native` dev-dependency, approved list in 13.5); `placement::` three tests; `end::` one per settle row (rows 4 and 6 only reachable as unit tests of `settle`), `end::a_leak_in_a_peers_heap_is_reported` (unit test of `finish` with two `Ctx` on one `Owners`), `end::fatal::an_entry_panic_reads_nothing` (capture host, assert nothing flushed); `hooks::the_frame_chain_reaches_eml_enter`; `run::a_seed_reaches_the_policy` (no observable effect of the policy with root items only — open question); TSan probe. Docs: every section of the brief's Docs line (none written). Second half: `Entry`/`Job` arms, the three stubs, the RA-16 tests.

## Deviations

- Kept `pub fn enter` in `enter.rs` (see point 5).
- `Worker.tables` is `&'t Tables<'t>` (not `*const Tables`) so `NativeWorkers` is `Sync` without a new `unsafe impl`.
- `IoDriver` re-exported `pub(crate)` from `mem.rs` (no `REEXPORTS` row).
- An exit in `Root(Main)` now returns `Halt::Stopped` (settle row 3: no end check), where the old run ran the end checks after `exit`.
- A panicked worker's `Ctx` is leaked, not dropped (F-3).

## Japanese

Code comments only, written in plain style after reading the natural-japanese `SKILL.md`; the lint was not run (stopped before the docs step).

## Processes

`pgrep -x cargo; pgrep -x cargo-nextest; pgrep -x rustc`: nothing. No background task left.
