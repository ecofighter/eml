# JT-3c review: `Enter task and job items` (staged on d1e1da51)

Reviewer: fresh, read-only. Nothing was run (no cargo, Miri, sanitizer or test): every finding below is from reading the staged tree and the diff. Where a claim of the implementer's report could only be settled by a run, it is marked "not re-run".

Verdict: **not ready to commit.** One blocking soundness finding (F-1: the run's one `argv` is read and written by every worker), two should-fix soundness findings in the written contracts (F-2, F-3), and test and doc gaps.

## Findings

### F-1 (blocking; soundness: yes) One `argv` for the whole run is now used by every worker

Where: `crates/eml_nrt/src/exec.rs` `enter`, `opened` (`Item::Job` arm), `opened_entry`, `returned`; `crates/eml_nrt/src/run.rs` `NativeWorkers::on_worker`; `crates/eml_nrt/src/image.rs` `Entrances.argv`.

What: `Entrances` is one value per run and `on_worker` gives the same `&Entrances` to every worker's `NativeExec` (`run.rs`: `let exec = NativeExec::new(ctx, worker, self.entrances);`). `enter` copies it (`let entrances = unsafe { *(*this).entrances };`), so every worker gets the same `argv` pointer. At d1e1da51 only worker 0 touched it; the comment that justified this is still in the code and is now false:

```
// SAFETY: `argv`は根の項の引数と結果の場所で、根の項はworker 0だけが動かす
unsafe { argv.write(root) };
```

With this diff, any worker that owns a task or takes a job writes and reads the same words: `opened_entry` (`argv.write(word)`, `argv.add(1).write(..)`, `argv.add(2).write(op)`), `opened` (`argv.write(job.g.into_word())`), the stub or stand-in (loads `argv[0]`, `argv[1]`, stores `argv[0]`), `eml_enter(.., entrances.argv)`, and `returned` (`entrances.argv.cast::<Word>().read()`, for every item kind). Nothing orders one worker's use against another's. The plan (5.3 H-2, "Entrances") does not speak of it; I found no per-worker `argv` anywhere (`grep argv crates/eml_nrt/src/run.rs`).

Evidence that the staged tree already races, in `exec::tasks::a_closure_placed_on_another_worker_is_moved_back` (2 workers):
- worker 0: `main` stand-in calls `spawn_on(.., 1)` -> `Registry::start` posts `Place` to worker 1 and returns; then `enter` runs `returned`, which reads `argv[0]` and stores it as the root's `Task` (`Running::Root(Root::Main) if entrances.root_result.is_some() => worker.root = Some(result)`).
- worker 1: takes the notice, `opened_entry` locks the registry (`started`), `transfer_back`, then `argv.write(word)`.
- The last synchronisation from worker 0 to worker 1 before worker 1's write is worker 0's release of the registry lock inside `spawn_on`; worker 0's read in `returned` comes after it. The read and the write are unordered: a data race in Rust code (UB), and when the write lands first worker 0 keeps the closure word of worker 1's task as its root `Task`. The test cannot see it: `root_result` is `result_unit`, which ignores the word, and `result_rc` is false.
- Why the implementer's TSan line passed (my reading, not re-run): worker 1 usually wakes after worker 0 has taken and released the registry lock again in its loop, which gives an accidental happens-before. The 2,000 stress runs were not under TSan and the test's assertions do not depend on the word.

Consequence: `run`'s `# Safety` can be met by a caller and still reach a data race, so the `unsafe fn` contract is insufficient at this commit. From the first compiled task on two workers the stub of one worker can load the other worker's closure, continuation or wake: a word of another task's ID applied under the wrong ID, a reference consumed twice. It also breaks DIR-10 literally (a word visible to another thread that is not `Marked`), and `eml_enter`'s `# Safety` (`argv`はその引数と結果の語の数だけ読み書きできる).

Fix (for the Architect to choose, soundness is not the implementer's to settle): task and job items use words that belong to the worker, for example a `[u64; ARGV_WORDS]` local of `enter` passed to `eml_enter` as a raw pointer (no reference is held across the call, H-2 point 3 is kept), or a field of `Worker`; `entrances.argv` stays the root items' place and worker 0's only. That also removes the conditional length contract (F-6 a) and `ARGV_WORDS` from the public contract of `run`. Add a 2-worker stand-in test in which both workers run task items at once behind latches and each checks the words it was given, and put the 2-worker `exec::tasks::` tests in the TSan line.

### F-2 (should-fix; soundness: yes) The `SAFETY` comment at `sequence::run` is false after this diff, and `run`'s `# Safety` does not carry SM-5 / SM-7 to its caller

Where: `crates/eml_nrt/src/run.rs` `run`.

What: unchanged by the diff and no longer true:

```
// SAFETY: `NativeWorkers`と`NativeExec`はSM-5とSM-9を守り、エンジンは`WorkerCore`を通して`cells`に何も渡さない。
```

The engine now calls `Registry::started` / `resumed`, `cells::finish` with `core.here()`, `WorkerCore::schedule` and `WorkerCore::set_end`. `sequence::run`'s `# Safety` asks, for exactly these, that the words obey C2, the `Ctx` C1, the registry C3, and that the end a `Done::Join` item sets "satisfies `Heap::share`'s `# Safety` and reaches no object `Ctx::heap_mut`'s `# Safety` excludes from `share`". `run`'s `# Safety` gained only: `job`が`argv[0]`に置く結果は、仕事のIDの物体か即値で、その参照を1つ持つ, and `start`と`resume`は...終わり方を`Current`に預けて戻る. It says nothing of the share clause for the job's result, nor what a deposited `Outcome::Value` word must be (one reference, already shared to the task's ID by the depositing row, which is what the taker's `transfer_back(_, task ID)` relies on). The comment at `set_end` and `returned`'s `# Safety` ("`run`の約束により") point at a promise `run` does not make.

Consequence: the chain `sequence::run` -> `run` -> its caller has a hole for the two new arms; a stand-in that meets `run`'s text can hand the loop an end that `fork::send_back` may not `share`. P-8 asks for the citation in the `SAFETY` comment; the citation is there, the obligation behind it is not.

Fix: rewrite the `SAFETY` comment at `sequence::run` to name what the engine now passes and why each clause holds; add to `run`'s `# Safety` the share clause for the `job` result (citing object-model.md 「evidence の3つの物体」 for compiled code) and the clause for a deposited outcome.

### F-3 (should-fix; soundness: yes, latent: nothing reaches it at this commit) The emitted `resume` stub is presented as the entrance of `ResumeIo` items but would misapply their continuation

Where: `crates/eml_native/src/thunk.rs` `Stub::Resume`; `crates/eml_nrt/src/image.rs` `Entrances.resume`, `ARGV_WORDS`; docs/spec/native.md 「`Image`」; `exec.rs` `opened_entry` (`EntryKind::ResumeIo`).

What: the stub applies `argv[0]` to `argv[1]` with `eml$apply$1` and never reads `argv[2]` (pin `clif::the_task_and_job_stubs`). The VM's entry for the same item is `resume_io k w op = k (w, op)` (`std/Async.em:356`): the continuation takes a pair. Applied to a bare wake immediate, that continuation would read fields of an immediate. `enter` routes `ResumeIo` to `entrances.resume` without distinction; image.rs and native.md say `argv[2]`は操作の番号である / `ResumeIo`の項では、`argv[2]`に操作の番号がある, which reads as if the stub served it. No test covers the `ResumeIo` arm at all (neither `resumed(.., true)` nor `argv[2]`): no stand-in pretends it works, but nothing shows the arm does what it says either.

Consequence: unreachable now (compiled code makes no task item; stand-ins supply their own thunks). It becomes memory-unsafe the day a compiled program gets a `ResumeIo` item unless that unit remembers; nothing in code or docs records the debt.

Fix: say in image.rs and native.md that the emitted `resume` stub does not deliver the operation number and that no compiled `ResumeIo` item exists; add a stand-in test of the `ResumeIo` arm's `argv` layout. Whether `enter` should refuse `ResumeIo` for the machine's stub until then is the Architect's call.

### F-4 (should-fix; soundness: no) Paths of the new arms with no test

- `exit` inside a task or a job item (`returned`'s `Ended::Exit` under `Running::Task` / `Running::Job`; for a job the end is never set and the loop does not deliver). The task asked what happens to the end on an error, an `exit` or a panic: only the recorded error has a test (`fatal::a_recorded_error_in_a_job_stops_the_run`); `FATAL_PANICKED` in a task or job item has none either.
- `ResumeIo` (F-3).
- An error from `transfer_back` and from `cells::finish` becoming the worker's error (only `started` and `resumed` refusals are tested).
- The three emitted stubs are executed by no test; only their CLIF is pinned. The brief accepts the pin; then native.md's sentence stubを呼ぶのは代役のテストだけである is misleading: the stand-in tests replace the stubs with Rust thunks and never call `eml$stub$*`.

### F-5 (nit; soundness: yes, wording of contracts) `# Safety` texts that do not cover their bodies literally

- `opened`'s `# Safety` does not state what `opened_entry` requires of the entry (made by `WorkerCore::schedule` from a `Runnable` of `cells`, holding one reference) nor that a `Job` is one the loop took; the call site says only 呼ぶ側の約束. `Entry` has public fields, so the provenance is a real precondition.
- `enter`'s comment at `opened` cites `Exec::enter`の約束 for "the loop opened `item` under its ID"; the trait's `# Safety` says only "same as `with`". The promise lives in SM-5 / SM-7 and `sequence::run`: cite those.
- `run` is `pub` and its `# Safety` names the crate-private `Current`.

### F-6 (nit; soundness: no)

a. The conditional length ("at least 1 word; `ARGV_WORDS` in a run that resumes a task") is checkable by a caller but fragile; it disappears with F-1's fix. `NativeMachine` does always allocate at least 3 (`results.max(ARGV_WORDS)`, `params.len().max(rets.len()).max(ARGV_WORDS)`).
b. image.rs: `ARGV_WORDS`'s doc says `resume`のstubが3語を読むためである; the stub reads two words, `enter` writes three.
c. `NativeMachine::clif`'s doc lists the helper names it serves and omits `eml$stub$*`.
d. testing.md names the Miri test `exec::an_entry_is_opened_and_finished_through_cells`; its path is `exec::tests::...` (the sibling sentence has the same shortening).
e. `exec::tasks::a_task_without_an_outcome_is_not_finished` ends a run with an error (deadlock) outside `fatal::`; it is a verdict, not an entry's error, and the report's ASan line ran it, so I accept it; say so in the test's comment or move it.
f. Red step: the arms were written before the tests and "red" was shown against the old refusal, under which any test of the feature fails. That shows the tests run the arms, not that each assertion bites; the mutants are the evidence, and I did not re-run them.

## A to I

**A. Pointer rule.** Checked `exec.rs` whole against H-2 points 1 to 5. Every access is through `ctx_of(this)` / `worker_of(this)`; `set_runtime` only in `Published::new` and its `Drop`; no `&mut *this` / `&*this`. Live across `eml_enter` in `enter`: `this`, `entrances` (a `Copy` of raw pointers and `Door`s), `thunk`, `code`; `item` is moved into `opened`, whose two `&mut` end at its return (`Result<Door, RuntimeError>` borrows nothing); after the call the borrows are made anew for `returned`; `fatal` and `stop` re-derive. `Current` is `{ Running, Option<Outcome> }`, no borrow; `Worker` and `Ctx` still do not contain each other. `ctx_of`, `worker_of`, `fatal`, `stop`, `opened`, `opened_entry`, `returned`, `finished_task` are `unsafe fn` with `# Safety`; gaps in F-5. Root items against d1e1da51: same order and same results (`root.take()` unconditional as before; `result_rc` release only for root kinds); the one change is that `opened` now makes a `&mut Ctx` before the call for root items too, which ends before `eml_enter`. The grep-based placement test sees less than before because the borrows moved into a callee; by reading they end. The shared `argv` (F-1) is outside the five points and is where the rule's intent fails.

**B. Task arm.** `Start`: `registry.lock().started(cell)` (guard dropped at the end of the `let`, also on `?`), then `ctx.heap_mut().transfer_back(word, spawner)` under the task's ID, which the loop set in `open` (`switch_task((), entry.worker, 0)`); `from` is the spawner, never the fresh task ID; the word is the closure `Registry::start` shared to the task's ID, same-worker (`Runnable::Start`) or placed (`Marked::placed`). Same two steps and order as `eml_vm` `enter` (`vm.rs` 3664-3666). `started` does not report cancellation; the VM does not look either. Resume: the wake written to `argv[1]` is the one `resumed` returns; `io` is true only for `ResumeIo`; same as the VM. After the stub: `check_finished`, then `finished_task` takes `Current.outcome`, calls `cells::finish(.., 0, ..)` and `schedule`s the result after the registry is released; `here` goes only to `cells::finish`. "No outcome means parked" is the VM's rule too (`entry_finish`: `if let Some(outcome) = task.outcome.take()`); a task that neither deposits nor parks stays `Running` in both engines. `enter` shares and publishes nothing; JG-6 is the depositing row's. Differences from the VM, none a finding of this unit: the VM releases a task's leftover `evv` under its ID where native code makes a non-empty `evv` an internal error (the frozen loop asserts an empty `evv` at close); native calls `control.exit` directly although `cells::end_with_exit` says it is the only caller (already so at d1e1da51).

**C. Job arm.** Runs under `job.id` (loop's `open`); `argv[0] = job.g.into_word()`, no `transfer_back`, as the VM runs an unstarted job closure (`apply_to_unit`); `Job.site` unread; `set_end(argv[0])` after `check_finished`, once. On a recorded error or an `exit` the end is not set and the loop, on `Halt`, does not deliver: correct by reading, untested for `exit` and panic (F-4). The comment at `set_end` cites object-model.md 「evidence の3つの物体」; the promise behind it is missing from `run` (F-2). The job's `argv` is the shared one (F-1).

**D. Fatal paths, SM-5.** `eml_fatal` skips only the stub's frame and `eml_enter`'s; no guard, `Published` or half-built `Current` is live there (`Current` is written whole in `opened` before the call). `FATAL_PANICKED`: only `Worker.error` is written. `with` keeps no state; the registry guard is a temporary of one statement and `Shared::lock` tolerates poison; a stale `Current` is overwritten by the next `opened` and never read after a `Halt`. Errors of `started` / `resumed` / `transfer_back` / `cells::finish` reach `stop`. Limit class: none is set; a limit met in a task item would stop the run, the conservative class, and no compiled code reaches a task item, so running stand-in task items under the root item's limit state is sound here. The plan's "class `Task`" is unmet and must not be forgotten by the limits unit.

**E. Stubs.** Default call convention, `(i64, i64, i64)`, no result: matches `Thunk` and what `eml_enter` calls; the `transmute` has the same justification as the existing thunk's. Each loads `argv[0]`, passes `()` (immediate 1) or `argv[1]`, calls `Door.code` with the `tail` signature of `eml$apply$1`, stores the result in `argv[0]`. `eml$apply$1` always exists (`largest_apply` is at least 1) and consumes the closure and the argument once on every arm, so the reference `argv[0]` held passes to the callee. No safepoint or unwind information of their own, like the thunks. `write_results` keeps `placement::heap_stores_have_three_sites` meaning what it says: the single store in `thunk.rs` still writes only `argv`. Listing the stubs in `symbols()` is right by its purpose (その記号はプロファイラとスタックをたどる道具のため: a stub's frame is on every task item's stack). `ResumeIo`: F-3. Length contract: F-6 a.

**F. Across threads.** No `unsafe impl` added. What crosses in the 2-worker test: the closure as `Marked::placed` in `Notice::Place` (right), and the run's `argv` words (wrong: F-1). The test "a finished task waking a waiter on another worker" named in the task does not exist: `a_finished_task_wakes_its_waiter` runs at one worker; only `a_closure_placed_on_another_worker_is_moved_back` runs at two. TSan cannot see generated code, but this race is in Rust code and TSan can see it when the interleaving allows.

**G. Tests.** RA-16 tests and their mutants read as sound (`is_unique` is false for a closure left shared; `ready` then `cancel_scope` makes `resumed` return `CANCELLED`); mutants not re-run. `run::policy::a_seed_reaches_the_policy`: one worker, order of two starts against `Seeded::new(seed, 0).pick(2)` and `reorders`; deterministic, no duration, not flaky; it does pin that worker 0's first draw is that pick. `run::end::a_flush_error_wins_over_a_leak_in_a_peers_heap` reads right. The Miri test covers `opened` / `returned` / `finished_task` and their raw-pointer derivations without the stub and is under the `exec::` filter. No latch is needed (no test waits on another thread outside the scheduler); `Limits.workers` is explicit; no test hook, no `pub` for a test (`pub(crate)` under `cfg(test)`), no test policy. Gaps: F-4. Red step: F-6 f. Expected values changed outside the plan's lists: only the `symbols` list.

**H. Standing rules.** `git diff --cached --stat -- crates/eml_sched crates/eml_rt crates/eml_vm` is empty (the stat lists none of them). No `thread_local!`, no asm, no thread started. `surface.rs` needs no entry: the new fields are `Door`s, like `main`; `Door::code`, `Door::thunk`, `Entrances::argv` are listed. `SAFETY` comments that name a wrong or stale reason: F-1 (the `argv` comment), F-2.

**I. Docs.** Each changed sentence of native.md and testing.md is true of the staged tree except: stubを呼ぶのは代役のテストだけである (F-4), the `ResumeIo` wording (F-3), and everything that calls `argv` the run's while task items use it on every worker (F-1). The flush sentence, the table row (どの`Ctx`も読まず、書き出さない), the 「安全点」 sentence (checked against `eml_nrt_safepoint`: it polls the stop word before the stack limit) and testing.md's "by counts" are right. No stage or unit is named; no space between Japanese and Latin in the added lines that I saw. "まだ" in two sentences is a statement of the present and acceptable.

## Not checked

- Nothing was built or run: the gates, the mutants, the red step, the 2,000 stress runs, Miri and the sanitizer lines are the implementer's claims. F-1's race is established by reading the order of accesses, not by a TSan report.
- The cross-target lines and the bench.
- `crates/eml_sched/tests/placement.rs` rules over `eml_nrt` (not re-run; read `exec.rs` against JG-7 by hand).
- The staged plan file (out of scope by the task).
