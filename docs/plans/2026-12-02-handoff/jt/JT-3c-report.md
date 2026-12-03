# JT-3c report: `Enter task and job items`

Implementer: Opus. Tree: main working tree, branch `plan/jit-tasks`, HEAD d1e1da51. Work is staged (`git add -A`), not committed.

## First: the two brief changes, and items for the Architect / Steward

Brief changes received from the orchestrator mid-unit (applied):
1. ADD (applied): in `crates/eml_nrt/src/exec.rs`, `ctx_of`, `worker_of`, `fatal`, `stop` are now `unsafe fn` with `# Safety`; every call site is in an `unsafe` block with a `// SAFETY:` naming what it relies on. No control flow or order changed. The rule was applied to every function this unit adds (list in "Functions classified unsafe" below). No placement scan needed a pattern change (all scans pass unmodified).
2. REMOVE (applied): no `Script` test of a foreign END / exit code in `crates/eml_sched/tests`; nothing under `crates/eml_sched` changed.

For the Steward / Architect:
- F-1 (expected value outside 7.4.2's named rows; kind 2, needs a ruling or a plan line): `crates/eml_native/tests/machine.rs` `machine::symbols_cover_adapters_and_helpers` — its expected `helpers` list gains `eml$stub$job`, `eml$stub$resume`, `eml$stub$start`. Cause: the machine now defines the three stubs at every `load` and lists them in `NativeMachine::symbols()` (the symbol table for profilers / stack walkers; the test's own comment says later helpers add their names there). CLAUDE.md forbids bending the design to keep a test, so I kept the stubs in `symbols()` and changed the list. If the Steward prefers no change here, the revert is to delete the `self.symbols.push(..)` in the stub loop of `NativeMachine::load` (the test then passes unchanged) — but then `symbols()` would not cover every function the machine defines.
- Q-1 (open design point for JT-7/JT-12, not settled here): the `resume` stub applies the continuation in `argv[0]` to the wake in `argv[1]` (`eml$apply$1`) and does not read `argv[2]`. `enter` still writes the operation number into `argv[2]` for `ResumeIo` (as the plan's door spec says). The VM's `Std.Async.resume_io k w op = k (w, op)` builds a pair; how a native `ResumeIo` continuation receives `op` (pair built by the stub, or a two-argument continuation) is for the unit that lowers the I/O waits (JT-12). Nothing reaches `ResumeIo` natively now.
- Q-2 (limit class): the plan's "class `Task`" / "class `Stops`" for the new arms has no mechanism at this commit (`limits.rs` and `limits::set` are JT-4's). `Current.kind` (`Running::{Root(_), Task(cell), Job}`) is the fact JT-4 can read at an item's open; nothing sets a class here.
- Q-3 (argv contract): `run`'s `# Safety` now says `argv` points at least 1 word, and at least `ARGV_WORDS` (3) in a run that resumes a task (only the resume arm writes `argv[1..3]`). I chose the conditional form so the existing stand-in tests that pass a 1-word `argv` stay inside the contract; `NativeMachine` always passes at least `ARGV_WORDS`. If the Architect prefers a flat "at least 3 words", the existing 1-word test arrays need a mechanical follow-up.
- Note: the stubs add three small functions to every machine's module, compiled in the program's one `finalize_definitions` (no second finalize). The `empty` bench row (K-6) was not measured (bench scripts not run, per brief).

## Is the unit whole

Yes, except the H-6 `Script` tests (removed by the brief change). Size: `git diff --cached --shortstat -- 'crates/*/src/*'`: `7 files changed, 1230 insertions(+), 79 deletions(-)`; outside test modules: about +401 / -79 (exec.rs +210/-57, thunk.rs +89/-4, jit.rs +57/-12, worker.rs +26, image.rs +12/-2, run.rs +7/-4). Whole staged diff: 16 files, +1374 / -91.

## Red step

The tests were written against the arms; the red step was shown by running them with the two arms replaced by the previous refusal (`Item::Entry(_) | Item::Job(_) => return Err(internal("native code runs no task or job item"))` in `opened`, i.e. the behaviour at d1e1da51): `cargo nextest run -p eml_nrt --lib -E 'test(/tasks::/)'` -> 10 of 10 FAIL (each asserting a successful run, a wake, an order, or the specific internal error). With the arms restored: 10 of 10 PASS. (The seed test, the Miri unit test, the 2-worker test and the flush/leak test were added after; the flush/leak test and seed test were checked red by their mutants, below.) Honest note: the arms were drafted before the tests and the red run used the refusal as the pre-implementation code.

## What the two arms do (file and item)

- Task item: `crates/eml_nrt/src/exec.rs` `opened` -> `opened_entry`: `Start`: `Registry::started(cell)` under one short lock, then `ctx.heap_mut().transfer_back(word, spawner)` under the task's ID (the loop already switched), `argv[0] = closure`, door `entrances.start`; `Resume`/`ResumeIo`: `Registry::resumed(cell, wake, io)`, `argv = [k, returned wake, op or ()]`, door `entrances.resume`. After `eml_enter`: `returned` -> exit path as for roots; `check_finished`; `finished_task`: take `Current.outcome`; if `Some`, `cells::finish(core.shared(), &here, ctx, cell, outcome, 0, &mut out)` then `core.schedule(run)` for each; if `None` the task parked and is not finished.
- Job item: `opened`: `argv[0] = job.g.into_word()` (no transfer back: the closure is marked to `job.id`, the item runs under `job.id`), door `entrances.job`, `Job.site` not read. After `eml_enter`: exit path; `check_finished`; `worker.core.set_end(argv[0])` (SAFETY comment cites docs/spec/object-model.md 「evidence の3つの物体」).
- `Current` (`crates/eml_nrt/src/worker.rs`): `{ kind: Running, outcome: Option<cells::Outcome> }`, `Running::{Root(Root), Task(CellRef), Job}`; `Worker.cur`. `opened` writes it at every item's open; `returned` dispatches on `cur.kind`.
- Fatal outcomes: unchanged path (`fatal` / `stop`), as for roots: `FATAL_PANICKED` -> `Halt::Panicked`, nothing read from the `Ctx`; else error into `Worker.error`, flush, `Halt::Stopped`. An error from `started` / `resumed` / `transfer_back` / `cells::finish` becomes the worker's error through `stop` (Halt::Stopped).
- Stubs (`crates/eml_native/src/thunk.rs` `Stub`, `define_stub`; `jit.rs` `NativeMachine::load` / `enter`, `Stubs`): each stub is a default-call-convention function of type `Thunk` `(ctx, apply, argv)`: loads `argv[0]`, the argument (`()` immediate for start and job, `argv[1]` for resume), `call_indirect` the tail-convention `eml$apply$1` passed as `Door.code`, stores the result to `argv[0]`. Defined once per machine, in the same module and the same `finalize_definitions` as the program. The result writes go through one helper `write_results` (shared with `define_thunk`), so `placement::heap_stores_have_three_sites` holds unchanged.

## H-2's points 1 to 5 for the new arms (with the code that holds each)

1. One raw pointer: every access in `opened`, `opened_entry`, `returned`, `finished_task`, `fatal`, `stop` goes through `ctx_of(this)` / `worker_of(this)` (field places via `&raw mut (*this).ctx|worker`), `this` being the `*mut NativeExec` `Exec::enter` received. `ctx.runtime` is still set only by `Published::new` and cleared only by its `Drop` (`placement::set_runtime_has_one_setter_and_one_clearing_site` green).
2. No reference to the owner while published: no `&mut *this` / `&*this` anywhere in exec.rs outside tests (`placement::the_exec_file_takes_no_reference_to_the_owner` green, scan unchanged). The test modules are `#[cfg(test)]` / `#[cfg(all(test, not(miri)))]`, stripped by the scan.
3. Nothing held across `eml_enter`: in `enter`, the only things alive across the call are `entrances: Entrances` (a `Copy` value: raw pointers and `Door`s) and `thunk`, `code`, `this` (raw). `opened` creates `(&mut *ctx_of(this), &mut *worker_of(this))` and they end when it returns `Ok(door)` / `Err(error)` (the `Door` is `Copy`, borrows nothing). After the call, new borrows are made in one block for `returned` and end with it. `placement::enter_holds_no_reference_across_eml_enter` (no `&` in enter's text before `eml_enter(`) green unchanged — the registry calls live in `opened_entry`, defined after `enter`.
4. `Worker` and `Ctx` do not contain each other: unchanged; `Current` is a field of `Worker` and holds no `Ctx` (only a `CellRef` and an `Outcome`, whose `Value(Word)` is a word, not a borrow).
5. Placement: `eml_enter` still has one caller (exec.rs, `placement::eml_enter_has_one_caller` green); `set_runtime` 2 sites; no `&mut *this` / `&*this`.

Locals live across `eml_enter` in `enter`: `this` (raw), `entrances` (Copy value), `door`'s `thunk`, `code` (raw). Borrows re-derived after it: `ctx`, `worker` in the `returned` block; `fatal`/`stop` re-derive their own.

## What `enter` does to `Current` and the registry on each outcome (SM-5)

- `Current` is plain data in `Worker`; on a fatal (`FATAL_RECORDED` / `FATAL_FAULT`), on `Halt::Panicked`, and on an unwind out of `enter` it is left as it was (kind of the item, possibly an `Outcome` not handed to `cells::finish`). It is never read after a `Halt` (the next `opened` overwrites it; `Halt` ends the worker's loop anyway). After `Halt::Panicked` nothing reads the `Ctx`; the `Outcome` (if any) is dropped with the `Worker` on the worker's thread, which touches no heap (`Outcome::Value(Word)` has no `Drop` that touches the heap; `cells::Outcome` is a plain enum).
- The registry is held only inside one expression each: `registry.lock().started(cell)` (temporary guard dropped at the end of the `let`), `registry.lock().resumed(..)` (inside the tuple expression, dropped at the end of the `let`), and inside `cells::finish` (its own scoped lock, released before `discards.run`). No core method is called while a guard lives (`core.schedule` runs after `cells::finish` returns). On an unwind (e.g. a debug rank assertion), the guard drops during unwinding; `Shared::lock` tolerates poison. `with` keeps no state, so it stays callable (SM-5).

## Each `cells` / registry call: contract clause and why the precondition holds

- `Registry::started(cell)` (safe method of `Registry`): no `Ctx`; called on this worker's thread, under the task's ID (the loop's `open` switched to `entry.worker`), lock taken through `core.shared().lock()` while no other scheduler lock is held (enter is called by the loop between items). The cell comes from the `Entry` the loop made from a `Runnable` (`WorkerCore::schedule`).
- `Heap::transfer_back(word, spawner)`: SAFETY cites the caller's contract (`opened_entry`'s `# Safety`) and C2: `word` is the closure that `Registry::start` shared to the task's ID (SM-6), the item holds its one reference, objects reached are live; references to rc -1 objects exist only inside the closure. Runs on this worker's thread, this worker's `Ctx`, under the task's ID. Same call shape as the VM (`crates/eml_vm/src/vm.rs` `enter`).
- `Registry::resumed(cell, wake, io)`: as `started`; `io` is true for `ResumeIo`. Its returned wake is what reaches the stub.
- `cells::finish(shared, &here, ctx, cell, outcome, 0, &mut out)`: SAFETY names C1 (this worker's thread and its `Ctx`; `here` from this worker's core; heap's current worker is the task's ID), C2 (the outcome's word was deposited by a task row with one reference), C3 (the registry is this run's, moved only by `cells` and callers keeping C1 to C4). JG-7: `here` goes only to `cells::finish` (`core.here()` in its own block); the registry lock is taken and released inside `finish`; `core.schedule` (no registry) is called after. JG-6: `enter` itself does no `share`, `Registry::start` or publish; `cells::finish` routes wake-ups of continuations already held by the registry (same as the VM's `entry_finish`, which calls `cells::finish` without a `reclaim_if_due`); the loop's `close` does `reclaim_if_due` before it delivers a job's end.
- `WorkerCore::set_end(result)`: safe; SAFETY-style comment cites docs/spec/object-model.md 「evidence の3つの物体」 for why the end of a `Done::Join` item is a value the loop may `share`.
- Test-only calls (stand-ins, in `exec::tasks`): `Registry::start` after `ctx.reclaim_if_due()` (JG-6), `ready`, `park`, `cancel_scope`, `take_job`, `fork::fork_cell` — each on the item's own `Ctx` and core, under the item's ID, with immediates or objects the stand-in allocated.

## What crosses a thread in the stand-in tests

Only `exec::tasks::a_closure_placed_on_another_worker_is_moved_back` places a task on worker 1: the closure (an object of worker 0's heap) crosses inside `cells` as the `Marked` word that `Registry::start` shared and `Post::place` sent; worker 1's engine moves it back with `transfer_back` under the task's ID. The test asserts `is_unique == Ok(true)` on worker 1 and a clean census at the end. Every other test runs one worker (plus the idle main worker in the separate seat); the shared test state (`Mutex`es of recorded values) is test-only.

## New `unsafe` (blocks, fns, impls)

Non-test code:
- exec.rs: `unsafe fn ctx_of`, `unsafe fn worker_of` (now unsafe; field place only), `unsafe fn fatal`, `unsafe fn stop` (now unsafe), new `unsafe fn opened`, `unsafe fn opened_entry`, `unsafe fn finished_task`; `returned` was already `unsafe fn` (doc extended). Blocks: in `Published::new` (two), `enter` (`opened`, `stop` x2, `eml_enter`, `fatal`, `returned` block), `opened` (the two borrows; `argv.write` x2), `opened_entry` (`transfer_back`, `argv.write` x2/x3), `returned` (`argv.read`, `decref`), `finished_task` (`core.here()`, `cells::finish`), `fatal` (borrow, `take_fault`, `stop`), `stop` (borrows). Each has a `// SAFETY:` naming the `Exec::enter` contract, the function's `# Safety`, C1 to C3, or SM-7.
- jit.rs: one block, `transmute::<*const u8, Thunk>(stub address)` (same justification as the existing thunk transmute); the `enter` SAFETY comment extended for the stubs and `ARGV_WORDS`.
- No new `unsafe impl`.
Test code: `trampoline`, `result_unit`, `records` (`unsafe extern "C"`), `run_stands`, `run_doors`, `open_root`, `spawn`, `spawn_on` (`unsafe fn` with `# Safety`), and their call sites; the test shim `eml_t_record` via `crate::entries!`.

Functions classified `unsafe fn` by the rule (body's `unsafe` relies on a parameter or caller state): `ctx_of`, `worker_of`, `fatal`, `stop`, `opened`, `opened_entry`, `returned`, `finished_task`; tests: `run_stands`, `run_doors`, `open_root`, `spawn`, `spawn_on`. Kept safe: `cell_fault`, `fault`, `internal` (no unsafe), `define_stub` (builds CLIF only), test `deposit`, `current`, `Stand::door` (no unsafe).

`surface.rs` / `trust.rs`: no edits needed (surface and citations green; new pub items `image::ARGV_WORDS`, `thunk::Stub`, `thunk::define_stub` name no runtime memory; `Entrances`' new fields are `Door`s, whose fields are already listed as `Address`).

## How the three stubs are pinned

`crates/eml_native/tests/clif.rs` `clif::the_task_and_job_stubs` (new): inline CLIF snapshots of `eml$stub$start`, `eml$stub$resume`, `eml$stub$job` for a trivial program (each: `load argv[0]`, arg `iconst 1` (the `()` immediate) or `load argv+8`, `call_indirect` with the tail signature `(i64,i64,i64)->i64`, `store` to `argv`, `return`). Cranelift's verifier also runs on them in debug builds (every test that loads a program compiles them). `machine::symbols_cover_adapters_and_helpers` (F-1) shows they are defined with non-overlapping, non-empty ranges. No compiled program reaches them: task rows, `par` and blocking C are still refused when compiling.

## Tests and mutants (RA-16 and per duty)

New tests (`crates/eml_nrt/src/exec.rs` module `tasks`, `#[cfg(all(test, not(miri)))]`; stand-in stubs are Rust closures behind `Door.code`, the trampoline catches a stand-in's panic and the run helper fails on it; every run is separate-seat, `Limits.workers` set explicitly, census `Check`):
- `exec::tasks::a_started_closure_is_not_left_shared` (RA-16) — mutant "drop the `transfer_back`": FAILS (`is_unique` is `Ok(false)`). Also killed by `exec::tests::an_entry_is_opened_and_finished_through_cells` and `exec::tasks::a_closure_placed_on_another_worker_is_moved_back`.
- `exec::tasks::a_cancelled_task_resumed_from_the_queue_receives_cancelled` (RA-16) — mutant "deliver the entry's wake instead of the one `resumed` returns": FAILS (gets `WOKE`, expects `CANCELLED`).
- `exec::tasks::a_resumed_task_receives_its_wake` (resume with a wake).
- `exec::tasks::a_finished_task_wakes_its_waiter` — mutant "do not `schedule` what `cells::finish` wakes": FAILS (deadlock error instead of the resume).
- `exec::tasks::a_job_item_leaves_its_result_as_the_end` — mutant "drop `set_end`": FAILS (loop's "a job item returns without its end").
- `exec::tasks::a_task_without_an_outcome_is_not_finished` (a parked task is not finished; the verdict ends the run with deadlock).
- `exec::tasks::a_closure_placed_on_another_worker_is_moved_back` (2 workers).
- Fatal forms: `exec::tasks::fatal::a_recorded_error_in_a_task_stops_the_run`, `...::a_recorded_error_in_a_job_stops_the_run` (stub cut through `eml_fatal` by a test `shim` that records), `...::a_task_that_starts_twice_stops_the_run` (`started` refuses), `...::a_task_that_resumes_without_waiting_stops_the_run` (`resumed` refuses).
- Further mutants: "no `cells::finish` call" -> 7 tests fail; "no `Registry::started`" -> all 10 of the first set fail; "no `Registry::resumed`" -> 5 fail. No kill is hang-only.
- `run::policy::a_seed_reaches_the_policy` (`crates/eml_nrt/src/run.rs`, module `policy`): seeds 0..8, worker 0 takes the two ready tasks in the order of `Seeded::new(seed, 0).pick(2)` (worker 0's first draw; the root item draws no budget), `Finished.reorders` equals that pick; both orders occur among the seeds. Mutants "policy ignores `sched`" and "policy index + 1": both FAIL.
- Miri unit test `exec::tests::an_entry_is_opened_and_finished_through_cells` (under the `exec::` filter): on a real `NativeExec` from `with_core`, `with` opens a root scope and places a task (`Registry::start`) and switches to its ID; `opened` runs `started` and `transfer_back`; in place of the stub the test checks `is_unique`, releases the closure and deposits an outcome through `ctx_of`/`worker_of`; `returned` runs `cells::finish`; `with` switches back and sees the scope closed. Covers the `cells` duties and the raw-pointer derivations of `opened` / `returned` / `finished_task` under both borrow models.
- `run::end::a_flush_error_wins_over_a_leak_in_a_peers_heap` (settle): failing host + leak in the main worker's heap on the success row -> the output error, one flush. Mutant "report the flush error after the end checks" (flush in place, `?` after `M::end`): FAILS (Leak returned).
- `exec::with_then_an_entry_then_with` unchanged (only its `Entrances` literal and `argv` size follow).
- Test names: the plan's `tasks::...` and `run::a_seed_reaches_the_policy` are `exec::tasks::...` and `run::policy::a_seed_reaches_the_policy` (lib tests must sit in a module; a `tasks::` filter matches them).

## H-6 `Script` tests

Not written (removed by the brief change; done at the checkpoint).

## Expected values changed (7.4.2)

- Row 4 (`eml_native/tests/placement.rs` lists): none changed (the store-site count is kept by the `write_results` helper).
- Row 5 (`eml_sched/tests/placement.rs`): none changed.
- Row 14 (`surface.rs`): none changed.
- Outside the rows: `machine::symbols_cover_adapters_and_helpers` (F-1).
- Mechanical (kind 3, values unchanged): every `Entrances` literal gains `start`, `resume`, `job` (stack.rs, exec.rs tests, tests/end.rs, hooks.rs, run.rs x2, services.rs, eml_native tests/common/native.rs).
- No snapshot file and no `.snap.new` / `.pending-snap` left; the only inline snapshot added is the new `clif::the_task_and_job_stubs`.

## Commands and results (all through the wrappers; raw outputs in `.git/nc-keep/jt/JT-3c-gates/`)

- G1 `cargo build`: exit 0.
- G2-full `cargo nextest run --no-fail-fast`: exit 0, `5653 tests run: 5653 passed (1 slow), 45 skipped` (slow: `eml_native rows::every_inline_row_agrees_with_its_shared_function`, pre-existing, in the parallel run).
- G3a `cargo clippy --all-targets -- -D warnings`: exit 0. G3b `cargo fmt --check`: exit 0.
- G4 `bash nix/crate-graph.sh --check`: exit 0.
- G5 surface + citations: exit 0, 8 passed.
- G6 `git status --porcelain | grep '\.snap'`: no output.
- G7 timing `-j 1`: `-p eml_nrt --lib` 105 passed (new tests 0.002 to 0.004 s each); `-p eml_native --test integration` 255 passed, 1 skipped (`clif::the_task_and_job_stubs` 0.016 s).
- UI `cargo nextest run -p eml_cli --test integration -E 'test(ui::)'`: 55 passed, no snapshot change.
- Miri `-p eml_nrt --lib -- entries:: census:: constants:: stack:: exec:: rows:: worker::`: stacked borrows 61 passed, 2 ignored, user 12.7 s; tree borrows 61 passed, 2 ignored, user 12.9 s (both include the two `exec::tests::` tests).
- ASAN-nrt (`--skip fatal::`): exit 0 (lib 85 passed, integration 19 passed). ASAN-native: exit 0 (232 + 5 passed). ASAN-sched: exit 0 (254 + 99 passed).
- TSAN-sched: exit 0, 254 passed. TSAN-nrt (`--test integration`): exit 0, 38 passed. Extra local line, TSan on `-p eml_nrt --lib -- exec::tasks:: run::policy::`: exit 0, 12 passed (including the four `fatal::`).
- Cross clippy (X-win, X-linux, X-arm, X-mac lines of gates.md): all exit 0.
- Stress: `cargo nextest run -p eml_nrt --lib -E 'test(/exec::tasks::/) | test(/run::policy::/)' --stress-count 2000 -j 1`: `2000/2000 stress run iterations: 2000 passed` (each iteration runs all 12 tests; 68 s).
- Standing: `grep -rn 'strand\|Stacks\|CreateFiber\|thread_local!' crates/eml_nrt/src crates/eml_native/src` empty; `grep -rn 'rows::call\|#\[used\]' crates/eml_nrt/src` empty; `git diff --stat d1e1da51 -- crates/eml_sched/src crates/eml_rt crates/eml_vm` empty; `placement::the_run_path_starts_no_thread` green (K2b: only stack.rs's test module lines).
- K4 `ja-space.sh`: no output.

Lines no local run covered: none of the changed code is per-OS. Windows / macOS code paths were type-checked by the cross lines only; `thunk.rs`'s stubs run on every target CI tests (each program load compiles them), and `eml_enter` with the stand-ins ran only on x86_64 Linux here.

## Wanted from `eml_sched` and not given

Nothing blocking. Notes: (a) no way to open an `Item::Entry` without the loop, so the Miri unit test builds the `Entry` from a `Runnable::Start` and switches the ID itself through `with` (public fields and `Ctx::switch_task`; nothing added); (b) `WorkerCore::root()` is `pub(crate)`, so the Miri test keeps the scope it opened.

## Japanese

Written under the natural-japanese skill (no Skill tool here: read `/home/arakaki/.claude/plugins/cache/natural-japanese/natural-japanese/2.0.0/skills/natural-japanese/SKILL.md` in full before writing). Lint (`ja-lint.sh` on `.git/nc-keep/jt/work/JT-3c-ja.md`, all added doc lines and comments): only informational items (repeated sentence leads 「タスクの」「閉包」, low TTR/MTLD) — kept: they are the documents' fixed terms. Main sentences with drafts:
- native.md 「`Image`」: EN "`start`, `resume` and `job` are the stubs for task and job items: `start` applies the task's closure in `argv[0]` to `()`, `resume` applies the continuation in `argv[0]` to the wake in `argv[1]`; for `ResumeIo` items `argv[2]` holds the operation number; `job` applies the job's closure in `argv[0]` to `()` and writes the result to `argv[0]`. In a run that resumes a task, `argv` has at least `ARGV_WORDS` (3) words. `NativeMachine` defines the three stubs once per machine in the program's module; each is a function of type `Thunk` whose `code` is that module's `eml$apply$1`." -> 「`start`、`resume`、`job`は、タスクの項と仕事の項に入るstubである。`start`は`argv[0]`のタスクの閉包を`()`に適用し、`resume`は`argv[0]`の継続を`argv[1]`の起こしに適用する。`ResumeIo`の項では、`argv[2]`に操作の番号がある。…」
- native.md step 4: EN "`NativeExec::enter` opens an item by its kind and calls one entrance. … A task item is opened with `cells`: for `EntryKind::Start`, `enter` calls `Registry::started` and, under the task's ID, moves the closure back from the ID it returns before calling `start`; for a resume it calls `Registry::resumed` and passes the wake it returns to `resume`; for a cancelled task that differs from the item's wake. A job item passes the job's closure to `job`; `Job.site` is not read. Compiled code makes no task or job item yet, because the code generator refuses task rows and `par` when compiling; only the stand-in tests call the stubs." and the new bullet EN "A task item hands the outcome a task row deposited in the worker struct's `Current` to `cells::finish` and queues the tasks it wakes with `WorkerCore::schedule`. A task item that returns without depositing anything parked and is not finished. A job item puts the result in `argv[0]` as the job's end with `WorkerCore::set_end`."
- native.md step 2: EN "…since the code generator refuses task rows when compiling, so compiled code makes no task." 
- Pointer rule 3: EN "The `cells` calls that open a task item happen before `eml_enter`, and `cells::finish` and `WorkerCore::set_end` after it, each through borrows made separately."
- Flush (D1): EN "A run that called `sequence::run` flushes its host once at every end … When the calling thread is too small in the merged seat, or the constants cannot be built, the run is refused before `sequence::run`; that run ran nothing and flushes nothing." Table row 2 (D2): EN "no heap reclaimed or checked; no `Ctx` read or flushed" -> 「どのヒープでも解放を取り込まず、確かめず、どの`Ctx`も読まず、書き出さない」.
- 「安全点」 (D3): EN "every safepoint branches to the cold code and stops the run; the service reads the stop word first, so a pending stop is reported as that stop, and otherwise the error is the depth limit."
- Worker struct: EN "`Current` holds the item's kind, a task item's cell, and the outcome a task row deposited; `enter` writes it when it opens an item and takes the outcome after the entry returns."
- testing.md (D5): EN "checks by counts that the run flushes the host once and runs no destructor of a `Foreign` object in that heap" (the `Ctx` clause removed; native.md keeps it). New testing.md bullet: the Miri unit test, the `exec::tasks` module, the two RA-16 mutants, the seed test (EN as in the bullet's own content).
- 「誤りを返す前に」: no longer present in native.md (gone with JT-3b's rewrite). 「workerがコードの中にいたか」: already reads 「workerが」 (generic); left as is.
- Code comments: SAFETY and doc comments in exec.rs, worker.rs, image.rs, run.rs, thunk.rs, jit.rs, each drafted in English first (e.g. `opened_entry`'s transfer_back comment, EN "The closure is the reference the starting task shared to this task's ID with `Registry::start`; only this item holds it. Before running it, move it back to a local value of the current ID, that is this task's ID").

## Files changed (staged name-status)

```
M	crates/eml_native/src/jit.rs
M	crates/eml_native/src/thunk.rs
M	crates/eml_native/tests/clif.rs
M	crates/eml_native/tests/common/native.rs
M	crates/eml_native/tests/machine.rs
M	crates/eml_nrt/src/exec.rs
M	crates/eml_nrt/src/image.rs
M	crates/eml_nrt/src/run.rs
M	crates/eml_nrt/src/stack.rs
M	crates/eml_nrt/src/worker.rs
M	crates/eml_nrt/tests/end.rs
M	crates/eml_nrt/tests/hooks.rs
M	crates/eml_nrt/tests/run.rs
M	crates/eml_nrt/tests/services.rs
M	docs/implementation/testing.md
M	docs/spec/native.md
```

## Deviations

- Test paths `exec::tasks::...`, `run::policy::a_seed_reaches_the_policy` (module placement; see above).
- F-1 (symbols list), Q-3 (conditional argv contract).
- Red step shown against the refusal rather than before writing the arms.
- No limit class set (Q-2).

## Open questions

Q-1 (resume stub and `argv[2]`), Q-2 (limit class until JT-4), Q-3 (argv contract form), F-1 (symbols list ruling).

## Processes

No cargo, nextest, rustc, Miri or sanitizer process of this unit is left (`pgrep -x cargo; pgrep -x cargo-nextest; pgrep -x rustc` print nothing). My waiting loop was stopped. An older shell loop not started by this unit (pid 1277649, waiting for `JT-3a-report.md`, from an earlier session) is still present; I did not touch it.
