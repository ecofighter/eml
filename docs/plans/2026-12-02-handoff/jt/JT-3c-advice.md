# JT-3c advice on the review's soundness findings (staged on d1e1da51)

Advisor: Fable, read-only. Nothing was built or run (no cargo, Miri or sanitizer); every statement is from reading the staged tree. "Verified" means I read the lines cited; "inferred" is marked. The `# Safety` and doc sentences below are given in English as the normative draft; the Japanese text is the implementer's, written as CLAUDE.md prescribes.

Verdict: F-1 is confirmed and blocks the commit. F-2, F-3 (documentation and a recorded debt, no refusal) and the three items of F-5 are fixed in this same commit. The plan can be followed as written; H-2's text needs one added sentence (where a task or job item's `argv` lives), which is an amendment of the staged plan file, not a deviation.

## 1. F-1: one `argv` for every worker

### Confirmed (verified)

- One `Entrances` per run, one pointer in it: `run.rs:104-113` builds one `NativeWorkers { entrances, .. }`; `run.rs:223` `NativeExec::new(ctx, worker, self.entrances)` for every place; `exec.rs:123` `let entrances = unsafe { *(*this).entrances };` copies it per item, so every worker holds the same `argv` (`image.rs:230`).
- Writes on whichever worker opens the item: `exec.rs:190` (job closure), `exec.rs:228` (start closure), `exec.rs:241-243` (`argv[0..3]` of a resume). Reads: the stub or stand-in, and `exec.rs:289` (`returned`, for every item kind). The call itself: `exec.rs:132` `eml_enter(.., entrances.argv)`.
- Worker 0's root items use the same words: `exec.rs:176` (`argv.write(root)`), `exec.rs:289-292` (`worker.root = Some(result)`). Root items run only in the seat `Worker0` (`crates/eml_steps/src/plan.rs:71-74`), which is why the comment at `exec.rs:175` was true at d1e1da51 and is false now.
- No per-worker words exist: `grep argv` over `worker.rs` and `run.rs` finds none.

### Reachability

- (a) The staged tests: yes, `exec::tasks::a_closure_placed_on_another_worker_is_moved_back` (`exec.rs:927`, 2 workers). Worker 0's `main` stand-in posts `Place` under the registry lock inside `spawn_on` (`exec.rs:855-859`), returns, and `returned` reads `argv[0]` (`exec.rs:289`) with no synchronisation after that lock release. Worker 1 takes the notice, takes the registry lock in `started` (`exec.rs:221`), then writes `argv[0]` (`exec.rs:228`). The only ordering edge is worker 0's release before worker 1's acquire, and both the read and the write lie after it on their own threads: unordered. I agree with the reviewer's reading, including why TSan can pass by accident (an incidental later lock hand-over in worker 0's loop).
- (b) A compiled program at this commit: no. Inferred from `jit.rs:757` ("stubを呼ぶ項は、まだ下ろしたコードからは生まれない") and plan 5.3 H-2 ("compiled code first reaches them at JT-7 (start, resume) and JT-8 (job)"); I did not re-read the rejected-forms list.
- (c) A caller of `unsafe fn run` who meets its `# Safety` as written: yes. Nothing in `run.rs:61-77` forbids a stand-in from starting a task on another worker (`Registry::start` with another owner is exactly what a task row does), and the staged test is such a caller. So the contract is insufficient: this is a soundness defect of a public `unsafe fn`, not only of a test.

### What goes wrong, exactly

1. A data race on plain `u64`s in Rust code (`ptr::write` on one thread, `ptr::read` on another, no happens-before): undefined behaviour by itself.
2. A result word taken by the wrong item: when worker 1's write lands first, worker 0 stores worker 1's closure word as the root's `Task` (`exec.rs:293`) and later passes it to `root_result` (`exec.rs:176`). The staged test cannot see it (`result_unit` ignores the word, `result_rc` is false). With compiled code this is a word of another task's ID used under the wrong ID.
3. A stub loading another worker's words: two workers inside task items at once interleave `argv[0..3]` writes and the stub's loads, so one continuation is applied twice and another never, or a job's `set_end` (`exec.rs:316`) gets another item's word.
4. It breaks `eml_enter`'s `# Safety` ("`argv`はその引数と結果の語の数だけ読み書きできる": not while another thread writes it) and DIR-10 (a counted word visible to another thread that is not `Marked`).

### The fix: compare

| | H-2 points 1 to 5 | aliasing | fatal path | contract on `run`'s caller |
|---|---|---|---|---|
| (i) `[u64; ARGV_WORDS]` local of `enter`, raw pointer to it for task and job items; `entrances.argv` for root items | kept: a raw pointer to `enter`'s own local is not derived from `this` and is not a reference | clean: disjoint from `Ctx`, `Worker` and `NativeExec` | valid, see below | shrinks: `argv` is root-only, at least 1 word |
| (ii) field of `Worker`, reached through `worker_of(this)` | point 4's intent broken | not clean: every entry makes `&mut Worker` from `ctx.runtime` (`worker::of`), and the stand-in `trampoline` holds `&mut Worker` (`exec.rs:681-686`) while the body reads `argv` through a raw pointer into that same struct, then uses `worker` again (`deposit`): undefined behaviour under Stacked Borrows | valid | same as (i) |
| (iii) one `argv` per worker allocated by the factory | kept | clean | valid | more plumbing (a third thing `on_worker` owns and `NativeExec` carries) for no gain over (i) |

Recommendation: **(i)**. (ii) is rejected on aliasing grounds; a third field of `NativeExec` beside `ctx` and `worker` would be alias-clean but only gives the words a run-long life they do not need.

Why (i) is valid across `eml_enter`, verified:
- `eml_enter` stores only the callee-saved registers, `prev` and `ctx` in its `JmpBuf` and passes `argv` on in a register (`arch/x86_64_sysv.rs:59-83`); it caches `argv` nowhere. The emitted thunks and stubs read and write only the `argv` value they received (`thunk.rs:105-119`, `write_results` at `thunk.rs:138-142`). Nothing reads `argv` from the `Ctx` or from `Entrances` by address: `Worker`/`Current` have no such field, and the only other `argv` in the runtime is the unrelated frame-local argument array of `eml_nrt_pap`.
- The fatal path: `longjmp` restores `rsp` to the innermost `eml_enter`'s buffer and returns from that `eml_enter` (`arch/x86_64_sysv.rs:95-108`), that is into `enter`, whose frame was never cut. The local is live. After a fatal return nobody reads `argv`: `fatal` (`exec.rs:359-382`) and `stop` (`exec.rs:389-396`) touch only `Worker.error` and the `Ctx`. After `enter` returns nothing holds the pointer.
- Stacked/Tree Borrows: take the pointer once with `&raw mut words` and never name `words` again in `enter`; `opened`'s and `returned`'s `&mut Ctx` / `&mut Worker` do not cover it.

Shape (the implementer's to write):
- `enter`: `let mut words = [0u64; ARGV_WORDS]; let argv = match item { Item::Root(_) => entrances.argv, _ => (&raw mut words).cast::<u64>() };` then `opened(this, entrances, item, argv)`, `eml_enter(.., argv)`, `returned(ctx, worker, &entrances, argv)`. `opened_entry` already takes `argv` as a parameter. No function reads `entrances.argv` except this one `match`.
- `ARGV_WORDS` becomes a private constant of `exec.rs` (not `pub`, out of `image.rs`, out of `jit.rs`: `jit.rs:532` and `:596` return to `results.max(1)` and `params.len().max(rets.len()).max(1)`; the comment at `jit.rs:531` and the clause at `jit.rs:755-756` go). This also settles F-6 a and b.
- The Miri test `exec::tests::an_entry_is_opened_and_finished_through_cells` passes its own local words to `opened` and `returned` instead of reading `entrances.argv` (`exec.rs:602-610`).

Should root items move to the worker's words too, so that `Entrances` has no `argv`? **No.** The root `argv` has a caller-chosen length (`NativeMachine::call`: `params.len().max(rets.len())`, `jit.rs:596`) and the caller reads the results from it after the run (`jit.rs:605-613`); `run`'s join of every worker thread orders that read. It stays the caller's memory, used on worker 0's thread only, inside root items only.

`run`'s `# Safety`, replacing the sentences from "`entrances.argv`は引数と結果の場所を持ち" to "少なくとも`ARGV_WORDS`語を指す" (`run.rs:73-74`):

> "`entrances.argv` is the place of the root items' arguments and results: it holds a slot for each argument and each result of `main` (and one word for `root_result`'s argument and result), and, whatever the number of results, points to at least one readable, initialised word. The run reads and writes it only on worker 0's thread and only while a root item runs; no other thread touches it during the call. The `argv` a task item or a job item is called with is not `entrances.argv`: it is `ARGV_WORDS` words of the worker's own that live for that one call, and `start`, `resume` and `job` keep no pointer to it after they return or are cut."

The conditional clause ("at least `ARGV_WORDS` in a run that resumes a task") disappears, and so does every public mention of `ARGV_WORDS` (the quoted sentence may say "three words" in `Entrances`' doc instead of naming the private constant).

Also change: the comment at `exec.rs:175` becomes true again as written; `opened`'s `# Safety` (see 4); `Entrances`' doc (`image.rs:224-226`: "`main` and `argv` are the root items' `eml_enter` arguments; a task or job item gets words of the worker's own"); native.md 「`Image`」 (line 150) and 「実行の始めと終わり」 (lines 155, 160-163) wherever `argv` is called the run's for task and job items; plan 5.3 H-2 gains one sentence in the `Entrances` bullet: "`Entrances.argv` is the root items' only; a task or job item is entered with words in `enter`'s own frame."

### Tests

Where the tests run today (verified):
- `exec::tasks::` are lib tests under `#[cfg(all(test, not(miri)))]` (`exec.rs:629`): never under Miri.
- CI's `tsan` job has six steps and none names `eml_nrt` (`.github/workflows/ci.yml:408-431`; testing.md:297). testing.md:360 records a by-hand TSan run of `-p eml_nrt --test integration`, which builds only `tests/` and runs no lib test. So the new 2-worker test is in **no** TSan line; it runs under ASan (`-p eml_nrt -- --skip fatal::`, ci.yml:384-387, lib and integration) and in the ordinary runs only.
- They must stay lib tests: they use the crate-private `Worker` and `Current`, and H-2 says "`exec::` tests are unit tests in `eml_nrt/src` (`--lib`); nothing becomes `pub` for a test".

What to add in this commit:
1. `exec::tasks::two_workers_enter_task_items_at_once` (2 workers): `main` starts task A on worker 0 and task B on worker 1 with distinct immediate closures. The `start` stand-in records `(worker index, argv address, argv[0])`, waits on a `std::sync::Barrier::new(2)` (both workers are now inside a task item), writes its own marker to `argv[0]`, `argv[1]`, `argv[2]`, waits on a second barrier, reads the three words back and records them, then deposits. Assertions: each item read its own closure; each read back its own markers; the two `argv` addresses differ from each other and from the run's `argv` (recorded in `main`). The address assertions fail deterministically on the staged tree, without a sanitizer; the barriers make TSan see the overlap on every run. A barrier is a latch, not a duration (JG-10).
2. The root's word: in the same test or in `a_closure_placed_on_another_worker_is_moved_back`, `main` leaves a distinctive immediate as the root's `Task` and a recording `root_result` stand-in asserts it receives that word (today `result_unit` hides the corruption).
3. One assertion in `a_job_item_leaves_its_result_as_the_end` that the job's `argv` is not the run's `argv`.
4. A seventh step in CI's `tsan` job and in testing.md (「ThreadSanitizer」, the list at line 297, 「よく使うコマンド」 line 932, 「`eml_nrt`の検証」 line 360): `cargo test -Zbuild-std --target x86_64-unknown-linux-gnu -p eml_nrt --lib -- exec::tasks::`. TSan does not see generated code, but everything on this path is Rust (the stand-ins, `opened`, `returned`). The sentence at testing.md:360 "コードを動かすのは1つのworkerだけなので" is no longer true and is rewritten. If the implementer finds `exec::tasks::fatal::` does not pass under TSan, the step adds `--skip fatal::` and says so; I did not run it.

## 2. F-2: the written contract

Confirmed (verified): `run.rs:120` still says the engine passes nothing to `cells` through the `WorkerCore`; `sequence::run`'s `# Safety` (`crates/eml_sched/src/sequence.rs:167-176`) and SM-5 / SM-7 (docs/spec/runtime.md:312, 314) ask the caller of `sequence::run` for C1, C2, C3 and the `share` clause of a `Done::Join` end; `run`'s `# Safety` passes none of it on, yet `exec.rs:262-263` and the comment at `exec.rs:314-315` cite "`run`の約束".

Add to `run`'s `# Safety` (after the sentence on `start`, `resume`, `job`; replacing "`start`と`resume`は、タスクが終わるなら、その終わり方を`Current`に預けて戻る。`job`が`argv[0]`に置く結果は、仕事のIDの物体か即値で、その参照を1つ持つ。"):

> K-1. "Every thunk of `entrances`, and everything it calls, uses the run's `cells` functions and its worker's `WorkerCore` only as docs/spec/runtime.md 「信頼の一覧」 SM-7 says: on the thread it was called on, with the `Ctx` it received and the core of the worker behind that `Ctx`'s `runtime`; every word it passes to a `cells` function, or places with `WorkerCore::schedule`, obeys C2 of `eml_sched::cells` on that `Ctx` under the ID the item runs under; the `Ctx` obeys C1; a `Here` goes only to `cells` functions; the run's registry is moved only as C3 allows."
>
> K-2. "`start` takes the one reference of the closure in `argv[0]`, which is a local value of the task's ID; `resume` takes the one reference of the continuation in `argv[0]`; `job` takes the one reference of the job's closure in `argv[0]`. Each leaves `argv[0]` initialised."
>
> K-3. "When `start` or `resume` returns, the task has either parked through `cells` or left its end with the worker by a runtime entry (docs/spec/native.md 「実行の始めと終わり」). A value left as the end is the word a `finish_ok` row leaves: it obeys C2 of `cells::finish` under the task's ID, and the task hands over its one reference."
>
> K-4. "The word `job` leaves in `argv[0]` is the job's end: an immediate or a live object of the job's ID on that `Ctx`, with one reference that the run takes. It satisfies `Heap::share`'s `# Safety` on that `Ctx` and reaches no object that `Ctx::heap_mut`'s `# Safety` keeps from `share` (docs/spec/runtime.md SM-5). For compiled code this is docs/spec/object-model.md 「evidence の3つの物体」: a value reaches only retired evidence."

K-3 is worded without the crate-private `Current` (F-5). I did not verify what a `finish_ok` value must be beyond `cells::Outcome::Value`'s doc (`cells.rs:172-174`, "`finish_ok` が預けた語そのもの … ランタイムは写さず中身を見ない") and C2; the reviewer's stronger reading ("already shared to the task's ID by the depositing row") is the depositing row's duty under JG-6 and belongs in the task rows' unit, not in `enter`.

Which clause discharges each call in the new arms:

| Call | Discharged by |
|---|---|
| `Registry::started(cell)`, `resumed(cell, wake, io)` (`exec.rs:221, 231, 233`; safe functions, C3's "safe functions only in invariant-keeping ways") | the engine: `cell`, `wake`, `op` come from the `Entry` the loop handed to `enter` (SM-5; `opened_entry`'s `# Safety`), once per item; that the registry was only moved lawfully before: K-1 |
| `heap_mut().transfer_back(word, spawner)` (`exec.rs:226`) | the engine for the `Ctx` (this worker's, under the task's ID the loop set) and for `spawner` (returned by `started`); K-1 for the word (C2: whoever called `Registry::start` or `schedule` passed a lawful closure with one reference) |
| the writes to `argv` (`exec.rs:176, 190, 228, 241-243`) | the engine alone after F-1's fix for task and job items (its own local); the root-`argv` sentence for `exec.rs:176` |
| `eml_enter` (`exec.rs:132`) | the existing clauses plus K-2 |
| `cells::finish(.., outcome, ..)` (`exec.rs:345`) | C1: the engine (this worker's `Ctx` and `Here`, still under the task's ID); C2 for `outcome`: K-3; C3: K-1 |
| `core.here()` (`exec.rs:340`) | the engine: passed only to `cells::finish` (SM-7) |
| `core.schedule(run)` (`exec.rs:349`) | the engine: `run` is what `cells::finish` returned |
| `core.set_end(result)` (`exec.rs:316`) | K-4 (both halves: one reference under the job's ID, and the `share` clause); once per item and before `Ok`: the engine |
| `decref(result)` of a root item (`exec.rs:297`) | unchanged (`result_rc` clause) |

The `SAFETY` comment at `run.rs:120-123`, first sentence replaced by:

> "`NativeWorkers` and `NativeExec` keep SM-5 and SM-9. Through the `WorkerCore` the engine does four things (SM-7): `Registry::started` and `resumed` on the entry the loop handed to `enter`; `cells::finish` with this worker's `Ctx` and `Here` and the end the task left (C1 by the engine, C2 by the caller's promise about that end); `schedule` of what `finish` returned; `set_end` of a job's result, which by the caller's promise holds one reference under the job's ID and may be shared (SM-5). Everything else that reaches `cells` or the core runs inside the caller's thunks and is the caller's promise."

`returned`'s `# Safety` (`exec.rs:258-263`) then cites real clauses; reword "仕事の項の結果は、`run`の約束により…" to name both halves of K-4, and the comment at `exec.rs:314-315` to cite `run`'s K-4 first and object-model.md as the reason compiled code meets it. `run_stands`' `# Safety` (`exec.rs:737-739`) should name K-1 to K-4 rather than "タスクの行の規則".

## 3. F-3: `ResumeIo`

Confirmed (verified): the emitted `resume` stub loads `argv[0]` and `argv[1]` and never `argv[2]` (`thunk.rs:111-116`); `std/Async.em:355-356` has `resume_io k w op = k (w, op)`; `enter` sends both kinds to `entrances.resume` (`exec.rs:231-245`). Not reachable now (as 1 (b)).

Recommendation: **(c), made precise: keep `enter` as it is, state the truth in code and docs, record the debt in the plan, and add the stand-in test.** Not (a), not (b).

- Why not (a): `enter` cannot tell the machine's stub from a stand-in. A stand-in `resume` that reads `argv[2]` is a correct entrance for `ResumeIo` items, and H-2's shape (`resume`: `argv[0]` continuation, `argv[1]` wake, `argv[2]` op) is exactly that contract. A refusal in `enter` would make the engine's arm untestable, contradict H-2, and have to be removed by the very unit that needs the arm. The defect is in one supplier of the `Door` (the code generator's stub), not in the engine.
- Why not (b) now: a stub that builds the pair must allocate, so it needs a runtime entry, the entry's fault path and a safepoint story for a frame that has none today (`thunk.rs`: no unwind or safepoint information). And it is not clearly the right design: the VM does not build the pair in the runtime either, it calls the compiled `Std.Async.resume_io` ("extern は組を作らないので、継続に渡す組はここで作る", `std/Async.em:353`), so the natural native form is a stub that calls that compiled function. Deciding this without a consumer breaks JG-11.
- Soundness of (c): `run`'s contract puts the burden on whoever supplies the `Door`; `NativeMachine` discharges it by unreachability (`jit.rs:757`), which is true for `ResumeIo` as for the other two. What is missing is that the discharge is stated for the wrong reason and nothing ties the debt to the unit that ends the unreachability.

Exact changes:
- `image.rs`, `Entrances.resume` doc: "The stub that resumes a waiting task. `argv[0]` is the continuation and `argv[1]` the wake. In a `ResumeIo` item `argv[2]` is the operation number and the continuation takes the pair of the wake and the operation, as `Std.Async.resume_io` builds it; in a `Resume` item `argv[2]` is `()` and the continuation takes the wake."
- `thunk.rs`, `Stub::Resume` doc: "Applies the continuation in `argv[0]` to the wake in `argv[1]`. It does not read `argv[2]`: it is the entrance of `Resume` items only and is not a correct entrance of a `ResumeIo` item, whose continuation takes a pair."
- `jit.rs:757`, the `SAFETY` comment: after "stubを呼ぶ項は、まだ下ろしたコードからは生まれない" add "in particular no `ResumeIo` item, for which the `resume` stub would not be a valid call".
- native.md 「`Image`」: replace "`ResumeIo`の項では、`argv[2]`に操作の番号がある" by the `Entrances.resume` sentence above plus: "The stub the code generator emits applies the continuation to the wake alone; compiled code makes no `ResumeIo` item (「断る形」)." And F-4's point: "stubを呼ぶのは代役のテストだけである" becomes "nothing calls the emitted stubs; the stand-in tests put Rust functions in their place".
- The plan (staged file), in the unit that lowers `AsyncParkIo` (JT-7 by the plan's P1 table, line 1581): one Work line, "the `resume` entrance delivers the operation number to a `ResumeIo` continuation as `Std.Async.resume_io` does (`k (w, op)`); until then the emitted stub ignores `argv[2]`", and its Review line gets the check. This is the record; docs name no unit.
- Test: `exec::tasks::a_task_resumed_from_an_operation_receives_its_number`, a stand-in that reaches `EntryKind::ResumeIo` and asserts `argv[0..3]` and that `resumed(.., true)` was used. If no `cells` path makes a `ResumeIo` runnable without a driver at this commit, schedule a hand-built `Runnable` as `fatal::a_task_that_resumes_without_waiting_stops_the_run` does and say so in the test's comment; I did not check which is available.
- `clif::the_task_and_job_stubs` (`crates/eml_native/tests/clif.rs:4866-4872`): its comment says the `resume` stub's argument is the wake; add that it ignores `argv[2]`, so the pin changes visibly when the debt is paid.

## 4. F-5 and the rest that must be true in this commit

Must fix (contract wording, all three of F-5):
- `opened`'s `# Safety` (`exec.rs:159-162`) gains `opened_entry`'s clause and the job's: "If `item` is an `Entry`, the loop made it with `WorkerCore::schedule` from a `Runnable` of `cells` and it holds one reference of its word; if it is a `Job`, it is one the loop took, holding one reference of its closure. `argv` is `entrances.argv` for a root item and otherwise points to `ARGV_WORDS` writable words that no other thread reaches." `Entry`'s fields are public, so the provenance is a real precondition; the call site at `exec.rs:183` then cites it.
- `enter`'s comments (`exec.rs:122, 124, 127, 134`) cite "`Exec::enter`の約束" for facts the trait's `# Safety` does not state. Cite SM-5 (the loop opened `item` under its ID; nothing derived from `this` is live) and `sequence::run`'s `# Safety` instead. The comment at `exec.rs:131` ("`run`の約束") stays and names which clauses (the `Door`s, K-2).
- `run` is `pub` and names the crate-private `Current` (`run.rs:72`): gone with K-3's wording.

Must fix because F-1's fix makes them false otherwise: F-6 a and b (`ARGV_WORDS`' visibility and doc), the `argv` sentences of native.md and `Entrances`' doc, the comment at `jit.rs:531`.

Should fix here, cheap and in the files already touched: F-6 c (`NativeMachine::clif`'s doc), F-6 d (the Miri test's path in testing.md), F-6 e (a comment on `a_task_without_an_outcome_is_not_finished`).

F-4, tests: of its list I would require in this commit the `ResumeIo` arm (above) and `exit` inside a task item and inside a job item (`returned`'s `Ended::Exit` under `Running::Task` / `Running::Job`: for a job the end is never set, and the loop must not deliver one). The others (`FATAL_PANICKED` in a task or job item, errors of `transfer_back` and `cells::finish`) are the Steward's call; none changes a contract.

Not a finding of this unit but must not be lost (review D): the limit class `Task` of H-2's "`enter` by item" is unset; a sentence in the plan's limits unit should say so if it does not already.

## What I did not do

No build, test, Miri or sanitizer run; the race is established by the order of accesses. I did not re-read the rejected-forms list (1 (b), 3) nor `cells::finish`'s body (K-3's exact Repr). I did not check that a `ResumeIo` runnable can be produced by a stand-in without a driver.
