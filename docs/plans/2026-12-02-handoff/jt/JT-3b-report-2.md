# JT-3b report 2 (completion): `Run native code on the scheduler's run sequence`, root items only

Staged on `plan/jit-tasks` over 403a6d05, not committed. The first implementer's staged work is kept and built on.

## For the Architect / Steward first

1. **No stop.** Mutants A and B both fail under both borrow models (section 3). Every expected-value change is a listed row (section 9). `crates/eml_sched/src` is unchanged since f1f843d2 except `config.rs`, and `crates/eml_vm` differs from 403a6d05 only in `tests/spawns.rs`.
2. **A finding about the new interrupt test (resolved, but it bears on docs and tests later).** In the **separate** seat, a stop raised *during* the run is schedule-dependent. The monitor wakes the main worker. Its loop can read the stop bit and record `Cause::Fault(Stopped(Interrupted))` (`<native code>`) before worker 0's safepoint records the function. My first version of `machine::fatal::an_interrupt_during_the_run_names_the_function_at_its_safepoint` used `NativeMachine::new` and failed 170 times in 2,000 runs. It now runs in the **merged** seat (`NativeMachine::with_driver` + `eml_io::TestDriver`, on a 16 MiB thread), where there is only one loop: 0 failures in 2,000. Consequence: with `eml run --native` (separate seat), a Ctrl-C inside code can be reported either as the function at its safepoint or as `<native code>`, depending on which loop records first. native.md 「VMとの違い」 item 4 now says `<native code>` also names "a stop the loop reads before it opens an item". That wording covers the main worker's loop reading the stop between its own items. The restated `signal::`/`api::` tests at JT-13/JT-17 should expect this.
3. **The guard against `WorkerCore` leaving the run:** I tightened `worker::tests::with_core` to `R: Send` (`WorkerCore` is not `Send`, so neither the core nor a `Worker` can be returned out of the factory), and it sets `Seat::Merged` explicitly. The helpers `with_entries`, `with_paps` and `with_worker` in `entries.rs`'s tests carry the same bound.
4. **Changes I made to staged decisions:**
   - `IoDriver` is now re-exported in the plan's default form (2): `mem.rs: pub use eml_rt::IoDriver;`, `lib.rs: pub use mem::IoDriver;`, plus one `REEXPORTS` row. The first implementer had `pub(crate) use` and no row.
   - `with_driver`'s `# Safety` no longer says that native code commits lent buffers unchecked. That is not true yet, since natively there are no I/O rows. lir.md R-3 does not say it either.
5. **Size:** `git diff --cached --shortstat -- 'crates/*/src/*'` gives 16 files changed, 1351 insertions(+), 405 deletions(-). My count of changed lines outside `#[cfg(test)]` modules is about +835 −340, about 1,175 in all, under the ~1,500 threshold. Of these, exec.rs is +258, run.rs +365/−181, worker.rs +75/−52, jit.rs +44, mode.rs +28/−15, rows.rs about +33/−28 (mostly test-module edits that the counter mis-attributes) and enter.rs +12/−19.

## 1. Is JT-3b whole?

Yes, for root items only, as brief 2 defines it.

Not done, because the next unit (JT-3c) owns them:
- the `Entry`/`Job` arms (they still answer `native code runs no task or job item`, and no test reaches that);
- the three stub fields and their emission;
- the RA-16 tests;
- `run::a_seed_reaches_the_policy`.

The bench scripts were not run (per the brief).

## 2. What I did on top of the staged half

- **Rulings in code:**
  - `on_worker` wraps the `Ctx` in `ManuallyDrop` at `Ctx::for_worker`, and `NativeExec::new` takes `ManuallyDrop<Ctx<M>>`.
  - `worker::of`'s `# Safety` now says the caller does not replace `tables`.
  - A panicked worker's `Ctx` is leaked by `settle` (as staged); every other worker's `Ctx` is dropped by `settle`.
  - The public `enter::enter` wrapper is deleted. The packed word is decoded by one safe function, `Fatal::entered(packed: u64) -> Result<(), Fatal>`, which `exec.rs` uses. I chose `Result` over `Option` so that every test's expected `Ok(())` / `Err(Fatal{..})` stays byte-identical (kind 3).
  - The callers now call `eml_enter`: the `rows.rs`/`entries.rs` test modules and `services.rs` inline, `nrt_bench` inline, and `tests/stub.rs` and `eml_native/tests/abi.rs` through a private `unsafe fn enter` helper in the test file that calls `eml_enter` and `Fatal::entered`.
- **Tests:** see section 4.
- **Docs (Japanese):** see section 10.
- **CI:** `.github/workflows/ci.yml`'s `eml_nrt` Miri step now ends in `entries:: census:: constants:: stack:: exec::` (section 8 lists ci.yml for "the unit that changes the fact").

## 3. The Miri test and the mutants

`exec::with_then_an_entry_then_with` (`crates/eml_nrt/src/exec.rs`, `mod tests`) runs on a real `NativeExec<Checked>`, in this order:
1. `with`: the closure writes the core (`core.set_end(Word::UNIT)`).
2. A `plain` entry (`counts[0] += 1`) and a `shim` entry (`counts[1] += 1` plus heap alloc/decref). Both reach the `Worker` through `ctx.runtime` and are called with `ctx_of(this)`, the pointer `eml_enter` would receive.
3. `with` again: writes the core (`core.set_root(CellRef::decode(1))`) and calls `reclaim_if_due`.
4. A second `plain` entry.

There is no `cfg(miri)` stand-in for `eml_enter`. Each mutant was applied to `src/` by script, run, and restored exactly (`cmp` confirmed). Raw logs are in `.git/nc-keep/jt/work/3b2/miri1/`.

| Variant | Stacked Borrows (`-Zmiri-strict-provenance`) | Tree Borrows (`… -Zmiri-tree-borrows`) |
|---|---|---|
| base | pass (1 passed) | pass |
| **A** `Published::new` publishes `(&mut (*this).worker as *mut Worker<'_>).cast()` | **UB**: `trying to retag from <220387> for Unique permission at alloc87942[0x0], but that tag does not exist in the borrow stack for this location` at `worker.rs:187:14` (`&mut *worker` in `worker::of`) | **UB**: `reborrow through <214798> at alloc87890[0x10] is forbidden` at `worker.rs:187:14` |
| **B** `run` takes `this = &mut self` and writes `self.worker.counts[2] = 1` by name after `Published::new` | **UB**: `trying to retag from <220385> for Unique permission at alloc87964[0x170], but that tag does not exist in the borrow stack for this location` at `worker.rs:187:14` | **UB**: `reborrow through <214797> at alloc87912[0x170] is forbidden` at `worker.rs:187:14` |
| B with `&raw mut self` (recorded, not required) | **UB** (same SB message, `<220384>`, `0x170`) | pass |

The `eml_nrt` Miri line (`-- entries:: census:: constants:: stack:: exec::`) on the final tree, measured with `/usr/bin/env time -p`, build excluded:
- Stacked Borrows: 60 passed, 2 ignored (stack::), `user` 10.19 s, `real` 10.36 s.
- Tree Borrows: 60 passed, 2 ignored, `user` 12.68 s, `real` 12.84 s.

Both are well inside the 120 s `user` per setting. Before `with_core` the macOS numbers were 3.53 / 4.64 s, so `with_core` (one `sequence::run` per test) costs about 7 s `user` here. testing.md now states the Linux numbers.

## 4. Tests: where each lives, the red step, mutants

**Red step.** The tests for code staged before me cannot show a red step; for those I show the mutant that kills each instead (below). Two tests I wrote first did fail before the code or the test was fixed:
- `placement::eml_enter_has_one_caller` and `set_runtime_…` failed on a scan bug (word matching after `(`), which I fixed in the test.
- The interrupt test failed under stress, as described above.

**Placement** (`crates/eml_native/tests/placement.rs`, where `eml_nrt`'s source scans and `the_stack_limit_is_set_once` already live; they use its `outside_tests` scanner):

| Test | What it checks | Killed by (all four applied together, each failed) |
|---|---|---|
| `the_exec_file_takes_no_reference_to_the_owner` | `exec.rs` outside tests has no `&mut*this`, `&*this`, `&mut(*this))`, `&(*this))`, `this.as_mut(`, `this.as_ref(`; positive control `&raw mut(*this).` | `with` body = `let owner = unsafe { &mut *this }; f(&mut owner.worker.core, &mut owner.ctx)` |
| `eml_enter_has_one_caller` | `eml_enter(` minus `fn eml_enter(` is exactly `[("exec.rs", 1)]` over `eml_nrt/src` outside test modules | a second call to `eml_enter` in `enter.rs` |
| `set_runtime_has_one_setter_and_one_clearing_site` | `set_runtime(` occurs only in `exec.rs`, twice, one of them `set_runtime(std::ptr::null_mut())` | an extra `ctx.set_runtime(null_mut())` in `run.rs` |
| `the_run_path_starts_no_thread` | no `thread::Builder`, `thread::scope`, `thread::spawn` or `clear_end` in `eml_nrt/src` outside test modules; positive controls: `clear_end` in `eml_sched/src/sequence.rs`, and `stack.rs`'s test module visibly contains `thread::Builder` before skipping | `std::thread::scope(\|_\| {})` in `run::run` |

**H-1** (through `NativeMachine::with_driver`, in the new `crates/eml_native/tests/run.rs`, module `run::`; `eml_native` gains the `eml_io` dev-dependency):
- `run::an_injected_driver_runs_one_merged_worker`: on a 16 MiB thread the run prints `1\n` with `exit None` and `workers 0`. On a 2 MiB thread the `with_driver` machine refuses with `internal error: the calling thread's stack is too small for main-thread tasks in <native code>`, while `NativeMachine::new` (separate seat) on the same thread runs. Killed by the mutant `seated` always `Seat::Separate`.
- `run::an_injected_driver_at_two_workers_is_refused` (sets `Limits.workers = 2`): `internal error: an injected driver runs one worker in <native code>`. Killed by the mutant "`run` drops the driver".
- The staged `run::a_merged_run_takes_its_limit_from_the_calling_thread` and `stack::a_small_calling_thread_refuses_a_merged_run` are kept.

**H-6** (all mutants applied one at a time by `.git/nc-keep/jt/work/3b2/mutants.py`; logs in `work/3b2/mut/`; every one killed):

| Row | Test (location) | Mutant that kills it |
|---|---|---|
| 1 none → Ok, end check on every heap | `end::a_run_without_a_stop_checks_its_heaps` (`eml_nrt/tests/end.rs`, separate seat, leak in worker 0's heap → Leak) | e9: `Engine::end` over the calling worker's heap only |
| 2 Halt + error → Err, no check | `end::fatal::the_halting_workers_error_is_the_runs` (abort without exit, plus a leak under census; under `fatal::` by section 6's wording) | e5: run `finish` first |
| 3 Halt + no error + exit → Ok(exit), no check | `end::an_exit_ends_the_run_without_a_check` (calls `eml_x_Exit` with 3 after leaking) | e4: run `finish` on exit |
| 4 Halt + no error + no exit → internal | `run::end::a_halt_without_an_error_is_internal` (**unit test in `src/run.rs`**, reachable only inside `settle`) | e6: answer `Ok` |
| 5 Fault(f) → f at `<native code>` | `end::a_stop_of_the_scheduler_names_native_code` (interrupt before the run) | e7: treat a fault as success |
| 6 driver_kept → leak every Retired | `run::end::fatal::a_kept_driver_leaks_every_heap` (**unit test in `src/run.rs`**, `Foreign` drop counter stays 0; under `fatal::` because LSan would report the leak) | e8: ignore `kept` |
| P-5 | `run::end::a_leak_in_a_peers_heap_is_reported` (**unit test in `src/run.rs`**, two `Ctx::for_worker` on one `Owners`, leak in the Main worker's heap, Fast and Checked) | e3: `Engine::end` over the first heap only |
| P-6 | `end::fatal::an_entry_panic_reads_nothing` (`Foreign` left in the heap, a shim that panics, a counting `Host`: flushes 0, drops 0) | e1 "`settle` drops the panicked `Ctx`" (drops 1); e2 "the panic path flushes" (flushes 1) |

**Hooks.** `hooks::the_frame_chain_reaches_eml_enter` is in the new `crates/eml_nrt/tests/hooks.rs`. Its naked thunk passes its frame pointer to Rust, under `eml_nrt::run` in both seats. It asserts:
- `ctx.jmp != 0`;
- `jmp < fp <= jmp + size_of::<JmpBuf>()` (the record is `eml_enter`'s own, just above its buffer or inside it on AArch64);
- the record holds a non-zero return address.

It does **not** check that the return address lies inside `NativeExec::enter` (01's wording). That function is generic and may be inlined into `drive`, so no robust range exists. I found no code mutant that breaks only the stub's record without breaking every stub test.

**Interrupt.** `machine::fatal::an_interrupt_during_the_run_names_the_function_at_its_safepoint` is written (`crates/eml_native/tests/machine.rs`), with no new hook or `pub` item:
- The test's `StdHost` writes to an `Interrupting` `Write` that calls `config.control.interrupt()` on its write; `Buffering::Line` flushes at `println`'s newline.
- The next function-entry safepoint (`f`) stops the run with ``interrupted in `f` `` and output `1\n`.
- It runs in the merged seat via `with_driver` (finding 2).
- Kind-2 row 9c is applied: `a_stop_bit_stops_at_the_next_entry` is renamed `a_stop_bit_set_before_the_run_stops_it_before_any_code` and expects ``interrupted in `<native code>` ``.

**`eml_nrt/tests/run.rs`.** The two stack tests are as staged (7.4.1): separate seat for the started worker, plus `a_merged_run_…` for the calling thread's margins. The others run merged on a 64 MiB `sized` thread.

**Stress (T-7).** Each command ran 2,000 times as a shell loop over the built test binary (one process per iteration):
- `eml_nrt` integration, `end:: hooks:: run::a_merged_run_… run::the_stack_limit_is_three…` (8 tests each run): 0 failures, 4.8 s.
- `eml_native` integration, `run:: machine::fatal::an_interrupt… machine::fatal::a_stop_bit…`: 0 failures, 10.0 s (after the merged-seat fix; 170 failures before).

## 5. H-2's five points, with the code (`crates/eml_nrt/src/exec.rs`, final line numbers)

1. **One raw pointer.**
   - `NativeExec::run` (l.47) takes `self` by value and makes `this = &raw mut self` (l.51); it passes only `this` to the loop's callback.
   - Every access goes through `ctx_of(this)` (l.87, `&raw mut (*this).ctx` cast; `ManuallyDrop` is `repr(transparent)`) or `worker_of(this)` (l.93, `&raw mut (*this).worker`).
   - The setter is `Published::new` (l.70–74): `(*ctx).set_runtime((&raw mut (*this).worker).cast())`.
   - The clearing site is `Published::drop` (l.79–83): `set_runtime(null_mut())`. It runs when `run(this)` returns or unwinds.
   - Entries reach the `Worker` only through `worker::of(ctx)` (`worker.rs`), from `ctx.runtime`.
2. **No reference to the owner while published.**
   - `run` does not name `self` between `Published::new` and the guard's drop. The block at l.52–56 holds only `this` and the guard. The destructure `let NativeExec { ctx, worker, .. } = self` follows the drop.
   - There is no `&mut NativeExec` and no `Box`. `entrances` is read by value through the raw place `*(*this).entrances` (l.113).
   - `NativeWorkers::on_worker` (`run.rs`) moves the `NativeExec` into `run` and touches only the returned triple afterwards.
3. **`with` and `enter`.**
   - `with` (l.102–109) makes `(&mut (*worker_of(this)).core, &mut *ctx_of(this))`, two disjoint field places; both end when `f` returns.
   - `enter` (l.111–153) holds nothing across `eml_enter` (l.135). Its references are made only after it returns: `returned` (l.140, ending with the block), `fatal` (l.213, where the `worker` borrow ends before `stop` re-derives), and `stop` (l.238, statement-scoped).
4. **No containment.** `Worker` (`worker.rs`) has `core, tables, root, exit, panic, error, counts` and no `Ctx`. `Ctx` holds only the raw `runtime` pointer.
5. **Placement.** The four placement tests above.

**SM-5.** `with` keeps no state. After `Halt::Panicked`, `fatal` writes only `Worker.error` and reads nothing from the `Ctx`. The guard's `set_runtime(null)` is the one `Ctx` write. `on_worker` then reads no stats from a panicked `Ctx` (`run.rs`, `match ran { Err(Halt::Panicked) => RunStats::default(), .. }`).

## 6. P-3 to P-6

- **P-3 (nothing fallible in `on_worker` outside `run`).**
  - `run::run` measures `stack::caller()`, builds `Tables::new(image)` and `fill_data` (region and slots) **before** `sequence::run`.
  - `on_worker` does only `Ctx::for_worker` (which panics only when `k > workers`, impossible by construction), `set_stack_limit`, `attach`, `take_core` (a `None` is answered with a `Retired` carrying an internal error, not a panic), `Worker::new` and `M::stats`.
  - The `Ctx` is in `ManuallyDrop` from creation, so an unwind there leaks it (SM-9).
- **P-4 (constants and slots before any code).** `fill_data` runs before `sequence::run`. Every factory attaches `region` before calling `run`. The start barrier holds every loop until every `Ctx` exists.
- **P-5 (end checks see every heap).** `finish` reclaims every retired heap (the calling place last), flushes and checks each, then makes one `M::end(&mut ctxs, census)` call over all of them. `Fast` sums census; `Checked` runs `check_invariants` per heap, one `Owners::check(&heaps)`, and summed `leaks`. Pinned by `run::end::a_leak_in_a_peers_heap_is_reported` and `end::a_run_without_a_stop_checks_its_heaps`.
- **P-6 (a panicked heap is never read or dropped).**
  - In `exec::fatal`, `FATAL_PANICKED` returns before any `Ctx` access.
  - `on_worker` skips stats.
  - `settle`'s final loop drops only `!kept && r.ran != Err(Halt::Panicked)`, and it runs after `sequence::run` returned (every thread joined).
  - `settle` never reaches `finish` for a panicked run: a panic is `Cause::Halt` with an error.
  - Pinned by `end::fatal::an_entry_panic_reads_nothing`.

## 7. What bounds a frame against the guard page (for the Fable reviewer)

- **Native frames.** `crates/eml_native/src/abi.rs:29-30`, `abi::isa`, sets `enable_probestack=true` and `probestack_strategy=inline` for all code, adapters, helpers and thunks. Any frame larger than a page (Cranelift's default `probestack_size_log2` = 12) touches each page in order, so it cannot step over a guard page; an overflow faults on the guard page (a defined crash), not a silent write.
  - Every LIR function starts with the entry safepoint. It compares SP after its own frame is built with `stack_limit = real`, which has at least 3 MiB below it on started threads and 4 MiB on the calling thread.
  - The largest frames native code emits are documented in native.md 「安全点」: one `eml$apply$m` frame is about `24·m` bytes, ≤ about 1.5 MB at m = 65535. The `n < m` arm checks SP before nesting. Tail calls replace frames.
  - An ordinary function's frame grows with its spills and outgoing stack arguments. No hard cap exists, but a frame over the margin faults on the guard page through the probes rather than corrupting memory.
- **Runtime entries (Rust).**
  - rustc emits inline stack probes (`probe-stack=inline-asm`) for frames over a page on x86_64 and aarch64 Linux/macOS, and `__chkstk` on Windows MSVC. I found no workspace setting that disables them (no `probe-stack` or `force-frame-pointers` in `.cargo`, `Cargo.toml` or `rust-toolchain.toml`).
  - An entry runs at most one eml frame below `real` and lands inside the margin above `hard` (`hard` itself has 1 or 2 MiB below it).
  - A Rust overflow there hits the guard page. std's guard-page handler reports it for threads std started and for the main thread; the process aborts.
- **Stacks.**
  - Started worker threads come from `eml_sched`'s `thread::Builder` with `stack_size(Options.stack)` (1 GiB, glibc's guard page below).
  - The calling thread's `base` comes from `stack::caller`.

**A wrong `caller()` pair per OS.** A reported `base` that is too low puts `stack_limit` below the real end: an overflow then faults on the guard page instead of raising the depth error. One that is too high causes a spurious depth error.
- **Linux:** glibc reports the first thread's base from the rlimit. It can lie inside the kernel's guard gap (default 256 pages = 1 MiB), which the 2 MiB `CALLER_HARD_MARGIN` covers. With `ulimit -s unlimited` it is far below, hence `base = max(queried, top − 8 MiB)`.
- **Windows:** `GetCurrentThreadStackLimits` reports the low limit as the reservation's bottom, guard pages included; the 2 MiB margin covers that.
- **macOS:** the first thread's size is the link flag's (`-stack_size`, added at JT-18).

**The first-thread branch.** `stack::caller`'s `gettid() == getpid()` branch is exercised for real by every `eml run --native`: `cli::` tests such as `cli.rs:1905-1927` run the `eml` binary, where `execute_on` runs the separate seat on the process's first thread. But in this unit the measured pair only sets the **main worker's** `stack_limit`, and the main worker runs no code. So nothing yet depends on the branch's result. It first matters with pinned tasks (JT-15) or JT-18's calling thread.

## 8. Every new `unsafe` and its contract

- **`exec.rs`:**
  - `Published::new` (`unsafe fn`): `this` is live, does not move or drop until the guard drops, and the owner takes no reference meanwhile. Its call (l.54) cites "`this` is the local above; this frame does not touch it by name until `run` returns".
  - `Published::drop` block (`new`'s contract).
  - The `ctx_of`/`worker_of` blocks are place projections only.
  - `with` cites `Exec::with` (SM-5): disjoint field places, borrows end when `f` returns.
  - `enter`'s blocks cite `Exec::enter`/`run`'s `# Safety`:
    - the `entrances` read;
    - the `root` take;
    - the `argv` write (only worker 0 runs root items);
    - `eml_enter` (`run`'s contract);
    - `returned` (`unsafe fn`: `argv[0]` holds the entry's result);
    - the `flush` after Exit;
    - `fatal`/`stop` (no live borrow).
- **`run.rs`:** `Tables::new`, `fill_data` (`run`'s `# Safety`), `sequence::run` (SM-5/SM-9 kept by `NativeWorkers`/`NativeExec`; owners is the run's table; driver under R-3), and the heap `attach` (does not change the words the `Ctx` holds). Test module `end`: `heap_mut().alloc_data`/`alloc_foreign` (the reference is dropped with or leaked with the heap).
- **`worker.rs`:**
  - `Tables::new` (`unsafe fn`: the image tables live `'i` and are unchanged) and its 3 blocks.
  - The `as_slice` blocks in `function`/`pap`/`error_at`/`raise_effects` (`Tables::new`'s contract).
  - `of` (`unsafe fn`), now also: the caller does not replace `tables`.
  - Test module: `call` (`unsafe fn`: `body` points to a live `Option<F>`) and `sequence::run` in `with_core` (the factory never calls `run`, no `cells` use).
- **`services.rs`:** the `worker::of(ctx).core.index()` block for `take_notice` (the caller's contract; the borrow ends in the statement).
- **`jit.rs`:** `pub unsafe fn NativeMachine::with_driver`, `# Safety`: R-3 whole.
- **`enter.rs`:** the `unsafe fn enter` wrapper is removed. `Fatal::entered` is safe, and `surface.rs` needs no entry for it since it names no runtime memory.
- **Tests:**
  - private `unsafe fn enter` helpers in `eml_nrt/tests/stub.rs` and `eml_native/tests/abi.rs` (`# Safety`: as `eml_enter`);
  - direct `eml_enter` blocks in the `rows.rs`/`entries.rs` test modules, `services.rs` and `nrt_bench`;
  - stand-in thunks in `end.rs`/`hooks.rs` (naked asm per ABI in `hooks.rs`);
  - `with_driver` calls in `machine.rs`/`run.rs` (R-3: `TestDriver`).
- **No new `unsafe impl`.** No `surface.rs` entry is added; `surface::` passes. `trust.rs`'s lists have `exec.rs` in `FILES` and `UNSAFE_FILES` (staged by the first implementer; unchanged by me).

## 9. Expected values changed, by 7.4 row

- **Row 2:** `eml_vm/tests/spawns.rs` loses the `eml_cli/src/lib.rs` `Masked::new` row (staged).
- **Row 3:** `eml_nrt/tests/run.rs`. Only harness changes: `sized`, `run_seated` and `separate()`. Every expected value is unchanged, including the run-end errors.
- **Row 4/5:** the `placement.rs` lists gained the four tests; `trust.rs` gained `exec.rs`. The `eml_sched/tests/placement.rs` rules that read `eml_nrt` are unchanged and pass.
- **Row 9b:** `the_stack_limit_is_set_once` still expects `run.rs`, unchanged.
- **Row 9c:** the rename and `<native code>` (above).
- **Row 14:** none needed.
- **Kind 3:** the tests calling the deleted `enter` (stub, abi, services, the rows/entries test modules) and `nrt_bench`, with byte-identical expectations; `eml_native/tests/common/native.rs` uses the separate seat and the new `driver` argument.

No snapshot changed: `git status --porcelain | grep '\.snap'` prints nothing.

## 10. Docs written (Japanese, under the natural-japanese skill)

The skill's `SKILL.md` was read in full with the Bash tool (no `Skill` tool here). I drafted each paragraph in English from the brief's and the plan's `EN:` texts, then wrote the Japanese from the draft.

Lint (`ja-lint.sh`) on the added doc lines:
- `low_lexical_diversity_ttr`: kept (the documents' terms are deliberately uniform).
- `wago_nominalization` 「知らせ」: kept (it is runtime.md's own word for `Notice`).

Lint on the added code comments:
- `repeated_sentence_lead` ×5: informational, kept (the leads are the documents' own terms).
- 「知らせ」 ×3 and 「確かめ」 ×1 (`終わりの確かめ`): kept (both are the documents' vocabulary; runtime.md uses `runの終わりの確かめ`).

`ja-space.sh` prints one line: `docs/implementation/architecture.md`, the `eml_sched` row of the fenced crate table. The hit is the column-alignment spaces of that code block; my only edit to that line deleted the clause 「まだどのエンジンも動かさない」. I judge the hit false. I fixed one real hit (`runは census` in `end.rs`).

Sections:
- **native.md:**
  - 「`eml_enter`」: `Fatal::entered`; the pointer rule's five points and "what they protect".
  - 「`eml_fatal`」: `Fatal::entered`.
  - 「`Image`」: slots and region before `sequence::run`, attached by every factory, the start barrier; `root_result` is read by the run; `Options { census, stack }`.
  - 「実行の始めと終わり」 rewritten: the run on the sequence, the seat, too small, the factory, root items, the flush rule, the settle table, `driver_kept`, the success checks, the brief's leak paragraph, `Finished`'s fields from `Outcome.counts`, the worker struct.
  - 「安全点」: the started vs calling-thread margins, `stack::caller` per OS, "on Linux the first thread's range is at most 8 MiB below the stack pointer at the run's start, whatever the limit", NOTICE of its own worker's word.
  - 「VMとの違い」: item 4 gains "a stop the loop reads before it opens an item"; new item 5 with the three consequences.
- **runtime.md:** 「範囲」's sentence that no engine runs the scheduler (now false) is replaced; 「workerのループ」 gains the H-8 `EN:` paragraph.
- **lir.md:** R-3 names `NativeMachine::with_driver` (and its summary sentence at the end of 「エンジンの約束」); R-12 loses the `masked` sentence. R-5 is unchanged (still true).
- **architecture.md:**
  - The crate table loses the false clause.
  - 「CLI と lib API」: the native `execute_on`'s seat and the caller's stack requirement (Rust's default suffices in the separate seat; `with_driver` needs > 4 MiB; `execute_native` uses 16 MiB).
  - 「`eml_nrt`の内部」: lib re-exports `Seat`; `enter.rs`; `run.rs`/`exec.rs`/`worker.rs`; the placement rules; `exec.rs` in the unsafe list.
- **testing.md:** the Miri line and count with `stack::` `exec::`; the budget sentence with this machine's numbers; the `with_core` helper; the `exec::` test and its two mutants; `run::end`; `tests/end.rs`, `hooks.rs`; the TSan probe result; `tests/main.rs`'s module list; `run.rs`'s seats.
- object-model.md, vm.md and the CLAUDE.md files are not edited (no sentence was made false).

## 11. Commands and results (all through the wrappers, one at a time)

| Gate | Result |
|---|---|
| G1 `cargo build` | ok |
| G2-full `cargo nextest run --no-fail-fast` | **5623 tests run: 5623 passed (1 slow, the existing `rows::every_inline_row_agrees_with_its_shared_function`), 45 skipped**, 29.4 s, exit 0 |
| Re-run after the last test-only and doc edits, `-p eml_nrt -p eml_native -p eml_vm -p eml_cli -p eml_test_support` | 1331 passed, 2 skipped |
| G3a clippy `--all-targets -D warnings` | clean (final tree) |
| G3b fmt `--check` | clean |
| G4 `nix/crate-graph.sh --check` | ok |
| G5 `surface:: \| citations::` | 8 passed (final tree) |
| UI `test(ui::)` | 55 passed; no snapshot change |
| G6 `.snap` | nothing |
| G7 timing `-j 1` | `-p eml_nrt` (lib + integration) 118 passed; `-p eml_native --test integration` 252 passed, 1 skipped; no SLOW/TIMEOUT |
| Miri `eml_nrt` lib line, both models | pass (section 3) |
| ASAN-nrt (`-- --skip fatal::`) | lib 70 passed, integration 19 passed, exit 0 |
| ASAN-native | integration 229 passed (1 ignored), 5 passed, exit 0 |
| TSAN-sched | 254 passed, exit 0 |
| TSAN-nrt (the probe) | 35 passed including all 8 `fatal::` tests (`end::fatal::*`, `run::fatal::*`, `services::fatal::*`, `stub::fatal::*`), no TSan report, exit 0 |
| X-win, X-linux, X-arm, X-mac | exit 0 each |
| K1 | `crates/eml_vm/tests/spawns.rs` only |
| K2a | empty |
| K2b | only `stack.rs:97`, `:131` (the `#[cfg(test)]` module) |
| K2c | empty |
| K3 | `config.rs` only |
| K4 (`ja-space.sh`) | the one dismissed line in section 10 |

TSan's result is now in testing.md: the table's rows run under TSan. At this commit only one worker runs code, so no test yet takes the N-worker `eml_fatal` stop path.

**Lines no local run covered:**
- `hooks.rs`'s Win64 (`mov r9, rbp`) and AArch64 (`mov x3, x29`) thunks, and the `with_driver` / stack paths on macOS and Windows: cross clippy type-checks them, but naked asm is only assembled at codegen.
- `stack::caller`'s macOS/Windows branches (from JT-3a).
- The CI Miri step's new filter.

## 12. Where I wanted something `eml_sched` does not give

- `WorkerCore` has no constructor outside `sequence::run`, which is why `with_core` exists (unchanged from report 1).
- In the separate seat, nothing lets a test make the engine's safepoint record win over the main worker's loop. That is by design (first recorded stop wins), so the test uses the merged seat.

## 13. Cached name-status

```
M .github/workflows/ci.yml
M Cargo.lock
M crates/eml_cli/src/lib.rs
M crates/eml_native/Cargo.toml
M crates/eml_native/src/jit.rs
M crates/eml_native/src/lib.rs
M crates/eml_native/src/mem.rs
M crates/eml_native/tests/abi.rs
M crates/eml_native/tests/common/native.rs
M crates/eml_native/tests/machine.rs
M crates/eml_native/tests/main.rs
M crates/eml_native/tests/placement.rs
A crates/eml_native/tests/run.rs
M crates/eml_nrt/examples/nrt_bench.rs
M crates/eml_nrt/src/enter.rs
M crates/eml_nrt/src/entries.rs
A crates/eml_nrt/src/exec.rs
M crates/eml_nrt/src/image.rs
M crates/eml_nrt/src/lib.rs
M crates/eml_nrt/src/mode.rs
M crates/eml_nrt/src/rows.rs
M crates/eml_nrt/src/run.rs
M crates/eml_nrt/src/services.rs
M crates/eml_nrt/src/stack.rs
M crates/eml_nrt/src/trust.rs
M crates/eml_nrt/src/worker.rs
A crates/eml_nrt/tests/end.rs
A crates/eml_nrt/tests/hooks.rs
M crates/eml_nrt/tests/main.rs
M crates/eml_nrt/tests/run.rs
M crates/eml_nrt/tests/services.rs
M crates/eml_nrt/tests/stub.rs
M crates/eml_vm/tests/spawns.rs
M docs/implementation/architecture.md
M docs/implementation/testing.md
M docs/plans/2026-11-17-jit-tasks.md   (the Steward's, staged before me, not edited)
M docs/spec/lir.md
M docs/spec/native.md
M docs/spec/runtime.md
M nix/crate-graph.sh
```

## 14. Deviations

- The decoder is `Fatal::entered(u64) -> Result<(), Fatal>`, not `Option` (to keep expected values byte-identical).
- `IoDriver` is re-exported as `pub` in the plan's form (2), with one `REEXPORTS` row.
- The interrupt test runs on the merged seat.
- The test files `crates/eml_native/tests/run.rs`, `crates/eml_nrt/tests/end.rs` and `hooks.rs` are new (5.4 maps `src/` files only).
- `ci.yml`'s Miri filter is updated.

## 15. Open questions

- Should the restated Ctrl-C/interrupt tests at JT-13/JT-17 run merged (single loop) when they assert a function name? (Finding 2.)
- `hooks::` cannot pin "the return address is inside `NativeExec::enter`" robustly; is the buffer-adjacency check enough for S-10 at this stage?

## 16. Processes

`pgrep -x cargo; pgrep -x cargo-nextest; pgrep -x rustc` prints nothing. No background task is left.
