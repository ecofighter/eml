# JT-3c review 2: the fix round (staged on d1e1da51)

Reviewer: fresh, read-only. Nothing was built or run. Every statement is from reading the staged tree (index == working tree, 18 files) and the kept outputs under `.git/nc-keep/jt/JT-3c-fix/`. "Unverified" marks what only a run could settle.

Verdict: **F-1 is closed. No blocking finding.** Two should-fix findings touch soundness and are text-only at this commit: G-1 (the emitted `resume` stub is also wrong for `Resume` items, and the new docs say it is right) and G-2 (the entry-provenance clause is discharged by a citation that does not state it, and K-1 does not give `transfer_back` its second precondition). G-1 is a soundness matter, so it goes to the advisor before the wording is settled. The rest are nits.

## Answers in short

1. F-1: closed. `entrances.argv` is read in one place (`exec.rs:136`, the `Item::Root` arm). `opened`, `opened_entry`, `returned` and `eml_enter` all take the `argv` chosen there. For `Entry` and `Job` it is `addr_of_mut!(words)` of a `[0u64; ARGV_WORDS]` in `enter`'s frame (`exec.rs:134-138`), so two workers cannot share words, and a task or job item cannot reach the root's words through the engine. `enter` is not re-entered on a worker (`drive.rs:334` is the only caller; `fork::wait_join` "何も動かさず"). Root items come only from seat `Worker0` (`eml_steps/src/plan.rs:71-74`). `words` is not named after line 137, no `&` or `&mut` to it exists, and `fatal` and `stop` do not read `argv`. `std::ptr::addr_of_mut!(words)` is the same as `&raw mut words` (it expands to it; no reference is made); it is the only `addr_of_mut!` in the tree (G-8). `ARGV_WORDS = 3` covers what the arms write (3) and what the stubs read (offsets 0 and 8, `thunk.rs:234-236`). The JIT no longer sizes anything by it: the root `argv` is `results.max(1)` and `params.len().max(rets.len()).max(1)` (`jit.rs:532, 596`), which is right for a root-only `argv`. Nothing ties the stubs' offsets in `eml_native` to the private constant in `eml_nrt` except the CLIF pin and the word "3語" in three docs (G-8).
2. The two-worker test: it does put both workers inside `start` at once (each waits for the other's `inside` latch, which opens only after entry). It fails and does not hang on the old code, because the latches are keyed by `worker.core.index()` and not by the word read (kept output `red-stress.txt`: all three addresses equal, 50/50). It has no duration. It can hang, not fail, if the other worker never reaches its stand-in (G-5). The CI step is in the same form as its six neighbours (`ci.yml:433-436`), the count "7手順" and the list in testing.md:297 match the job, and testing.md:351, 360, 932 describe it accurately (kept `tsan-nrt-lib.txt`: 16 passed, the test in it; `tsan-mutant.txt`: data race on the pre-fix code).
3. F-2: K-1..K-4 discharge every unsafe call except the two rows marked in the table (G-2, G-3). The `SAFETY` comment at `sequence::run` (`run.rs:141-148`) is now true: the engine's own uses of the core are `started`/`resumed`, `here` + `cells::finish`, `schedule`, `set_end`; the only other use of the core in `eml_nrt` is `core.index()` in `services.rs:36`.
4. F-3: true that no `ResumeIo` item (nor any task or job item) can arise from compiled code: `rows::lowering` returns `None` for `is_async()` rows and `Par` (`lower/rows.rs:91-99`), and such a statement or call reaches `panic!` (`lower/function.rs:383`, `lower/call.rs:39`); the only users of `cells` outside `exec.rs` are `eml_rows` `ffi.rs`, `gui.rs`, `tls.rs`, all behind `is_async` rows or the rejected `CSubmit`/`CTake`. The docs are honest about `ResumeIo`, but not about `Resume` (G-1).
5. Checklist: failures are `returned`/`finished_task` (G-3), `NativeExec::new` (G-4, pre-existing), and the test thunks without a `# Safety` section (G-3).
6. F-4..F-6: closed as ruled (F-4's `FATAL_PANICKED` in a task or job item and the `transfer_back`/`finish` error paths stay untested, the Steward's call per the advice). The two `exit` tests assert what native.md 「実行の始めと終わり」 says (`control.exit(code)`, `Halt::Stopped`, table row `Cause::Halt` / no error / `Some(n)` -> `Finished { exit: Some(n), .. }`). The job test asserts less than its name (G-6).
7. New inconsistencies: G-1, G-7, G-8. No added line cites `docs/plans/` or names a unit or stage; the only Japanese-Latin spaces in added lines are inside the section name 「evidence の3つの物体」.

## Findings

### G-1 (should-fix; soundness: yes, latent: nothing reaches it at this commit) The emitted `resume` stub passes the wake as a raw `enum` tag in a uniform position, so it is not a correct entrance for `Resume` items either, and the new docs say it is

Where: `crates/eml_nrt/src/exec.rs:268`; `crates/eml_native/src/thunk.rs:188-190, 234-240`; `crates/eml_nrt/src/image.rs:236-239`; docs/spec/native.md:150; `crates/eml_native/tests/clif.rs` (`the_task_and_job_stubs`).

Evidence (by reading; unverified by a run):
- The engine writes the raw tag: `argv.add(1).write(Word::from_bits(wake as usize))`, with `WOKE = 0`, `CANCELLED = 1` (`eml_sched/src/cells.rs:95-97`).
- The stub loads `argv[1]` and passes it unchanged to `eml$apply$1` (CLIF pin: `v4 = load.i64 notrap aligned v2+8`, `call_indirect sig0, v1(v0, v3, v4)`).
- A closure's arguments are uniform (`tobj`): native.md:400 "値として使う関数は、捕まえた値より後ろの引数と結果がいつも一様". `enum` needs a box in a uniform position (lir.md:114), and the native box of an `enum` is the immediate word: native.md:371 "`enum`の`box`はいつも即値の語", native.md:208 "タグは`enum`の位置ではその番号、`tobj`の位置ではその即値の語", `lower/data.rs:397` `Repr::Enum => mem::make_imm(..)`.
- The VM does not have this problem because it calls the compiled `Std.Async.resume_task k w = k w` (`std/Async.em:63-64`, `eml_vm/src/vm.rs:3620-3623`), whose parameter `w` has the `enum` Repr and whose body boxes it.
- Consequence once a compiled `Resume` item exists: `Woke` arrives as the word 0, which is not an immediate, so `unbox` loads through address 0 (native.md:372 "物体なら箱の値の語をロードする"); `Cancelled` arrives as the word 1, which is `imm(0)` and unboxes to `Woke`, so a cancelled task is told it was woken. The second is exactly what `a_cancelled_task_resumed_from_the_queue_receives_cancelled` guards in the engine.
- The fix round wrote the opposite into the docs: `Stub::Resume` "`Resume`の項だけの入口で…", native.md:150 "コード生成器が作る`resume`のstubは、継続を起こしだけに適用する", `Entrances.resume` "`Resume`の項では…継続は起こしを取る". None says in which Repr `argv[1]` holds the wake. `jit.rs:757-762` discharges only `ResumeIo` by name for the wrong-call reason.

Fix: this is the same kind of debt as F-3 and a soundness matter, so the advisor settles the door's contract (the Architect's direction in 17.3, a door that calls the compiled `Std.Async.resume_task` / `resume_io`, would make the raw tag right; a stub that keeps `eml$apply$1` must box it, or the engine must write `Word::imm(wake)`). In this commit, at least: (a) `Entrances.resume`'s doc and native.md 「`Image`」 state the Repr of `argv[1]` and `argv[2]` (the raw `Wake` tag and the raw operation number, not boxed words); (b) `Stub::Resume`'s doc, the `jit.rs` `SAFETY` comment and the `clif.rs` comment say the emitted stub passes the tag unboxed and is a correct entrance of no item kind yet, discharged by unreachability like `ResumeIo`; (c) the plan's JT-7 Work and Review lines gain "how the wake reaches a `Resume` continuation" beside the `ResumeIo` line.

Related, not checked further: the VM's start entry is `Std.Async.start_task f`, which installs the `Async` handler, while the `start` stub applies `f` to `()` directly. That is the plan's H-2 shape and depends on what closure the native start row will pass; it should be on the same JT-7 Review line.

### G-2 (should-fix; soundness: yes, contract wording) The entry's provenance is required by `opened`, discharged by a citation that does not state it, not implied by K-1, and broken literally by three tests in the same file

Where: `crates/eml_nrt/src/exec.rs:139-142` (`enter`), `:181-182` (`opened`), `:230-231` (`opened_entry`), `:249-252` (`transfer_back`), tests at `:1373`, `:1552`, `:1579`; `crates/eml_nrt/src/run.rs:73-77` (K-1).

Evidence:
- `opened`'s `# Safety`: "`item`が`Entry`なら、ループが`WorkerCore::schedule`で`cells`の`Runnable`から作ったもの". The `transfer_back` comment relies on it: "`word`は`cells`が置いた閉包で…裏返すrc -1の物体を指す参照は、この閉包の中にしかない".
- `enter` discharges it with "SM-5と`sequence::run`の`# Safety`により、ループは`item`をその項のIDの下で開き、`Entry`も`Job`もループが作るか取ったものである". Neither text says so. SM-5 is the `Exec` implementer's promise; `sequence::run`'s `# Safety` is the caller's promise. That the loop opens an item under its ID and that `schedule` turns a `cells` `Runnable` into an `Entry` is in docs/spec/runtime.md 「workerのループ」 ("タスクのエントリはタスクのID (`Entry.worker`) の下で…", "`WorkerCore::schedule`は、`cells`の`Runnable`を`Entry`にする") and in `job.rs`'s docs.
- `WorkerCore::schedule` is a safe function and takes any `Runnable`. What a thunk may pass is K-1: the word "obeys C2 … under the ID the item runs under". C2 is "a live object, the caller holds one reference". That does not give `Heap::transfer_back` its second precondition ("裏返す rc -1 の物体を指す参照は、呼ぶ側が持つ値の中にしかない", `eml_rt/src/heap/transfer.rs:906-907`): a thunk can drop the `Runnable::Start` that `Registry::start` returned and schedule its own for the same placed cell, with a shared object to which it keeps a second reference; it meets K-1 as written and the engine flips the count under the other reference.
- The file's own tests schedule hand-built `Runnable`s (`ResumeIo { .., op: 42 }` at 1373, `Start` at 1552, `Resume` at 1579) under `run_stands`, whose `# Safety` says the stand-ins keep K-1..K-4. They are harmless (immediates; `started`/`resumed` refuse two of them before any heap operation), but they are not "`cells`の`Runnable`から作ったもの".

Fix: (a) add one sentence to K-1: a `Runnable` passed to `WorkerCore::schedule` is one a `cells` function returned for this worker, or differs from it only in ways that keep the next sentence; in particular the closure of a `Start` for a task waiting to start is the word `Registry::start` shared to that task's ID, and no other reference to its shared objects exists. (b) `opened`'s and `opened_entry`'s clause cites K-1 for the word and runtime.md 「workerのループ」 for "the loop made it and opened it under its ID"; `enter`'s comment cites the same instead of SM-5 / `sequence::run` for those two facts (SM-5 stays for "no borrow derived from `this` is live"). (c) the three tests' `SAFETY` comments say why the hand-built `Runnable` is inside K-1.

### G-3 (nit; soundness: yes, wording; question 5) `returned` and `finished_task` rely on `worker.cur`, which their `# Safety` does not mention, and `enter`'s call site names only K-2

Where: `crates/eml_nrt/src/exec.rs:156-161, 284-292, 317, 338-342, 357-358`.

Evidence: `returned` reads `worker.cur.kind` to choose between `set_end(result)`, `cells::finish(.., cell, ..)` and the root's `decref`. With the wrong kind it would set a root's word as a job's end, or finish a cell that is not the running task's (C1: "呼ぶタスクを名指すセルの引数は、そのタスクのセルである"). Its `# Safety` says only "ループが開いた項の中にある". `finished_task` requires "`cell`は動いている項のタスクのセル" and its call site says "呼ぶ側の約束", which `returned`'s contract does not contain. `enter`'s comment at the call of `returned` names "`run`の約束とK-2" and not K-1, K-3, K-4 or the `result_rc` clause, though `returned`'s `# Safety` lists all of them.

Fix: `returned`'s `# Safety` gains "`worker.cur` is what `opened` wrote for this item; since then only the item's entries wrote `cur.outcome`"; the call site in `returned` cites it for `cell`; `enter`'s comment names K-1, K-3, K-4 and the `result_rc` clause. Same checklist, test code: `trampoline`, `result_unit`, `records`, `nothing` are `unsafe extern "C" fn` with no `# Safety` section (their contract is `Thunk`'s type doc; one line each citing it is enough).

### G-4 (nit; soundness: yes, crate-private; pre-existing at d1e1da51; question 5) `NativeExec::new` is safe and erases the lifetime of `&Entrances`; `enter` dereferences it

Where: `crates/eml_nrt/src/exec.rs:35, 39-49, 127-129`.

Evidence: `new(.., entrances: &Entrances) -> NativeExec<'t, M>` stores `*const Entrances`; the result's type does not hold the borrow. `enter` does `unsafe { *(*this).entrances }` with the reason "`entrances`は`run`に渡したもので、runの間生きている", a fact set up by the caller of a safe function and stated in no `# Safety`. The round rewrote this comment and kept the shape.

Fix: `Entrances` is `Copy` and `enter` already copies it per item: store it by value (`entrances: Entrances`) and the unsafe dereference and its reason go away.

### G-5 (nit; soundness: no) The two latch tests hang instead of failing when the other worker never reaches its stand-in

Where: `crates/eml_nrt/src/exec.rs:1273, 1282` (`two_workers_enter_task_items_at_once`), `:1327, 1331` (`a_task_on_another_worker_leaves_the_roots_word`).

Evidence: the `Opens` guards release the peer only when a stand-in was entered. If worker 1's item stops in `opened_entry` before the stub (a regression in `started` or `transfer_back`, the very code the neighbouring tests guard), worker 0 waits on `inside[1]` / `task_written` inside an item, never polls its stop word, and the run does not end. Under nextest the test is killed after 60 s (`slow-timeout = { period = "2s", terminate-after = 30 }`); the new CI step uses `cargo test`, so it would hold the `tsan` job to its 45 minutes. `eml_sched/tests/support.rs` has the same pattern, so this is the house style, not a new defect.

Fix: none required; if wanted, say in the two tests' comments that a peer stopped before its stand-in is a hang.

### G-6 (nit; soundness: no) `an_exit_in_a_job_item_leaves_no_end` asserts less than its name and comment

Where: `crates/eml_nrt/src/exec.rs:1416-1448`.

Evidence: it asserts the exit code and that the waiter was not resumed. The fix report's own mutant "on `exit` in a job, `set_end(argv[0])` then still `Err(Ended::Exit)`" survives, so "仕事の終わりを置かずに" is not observed.

Fix: rename to what is asserted (for example `an_exit_in_a_job_item_does_not_finish_the_job`) and drop "終わりを置かずに" from the comment, or keep the name and say in the comment that the loop delivers no end after a `Halt` either way.

### G-7 (nit; soundness: no) K-3 names a mechanism that does not exist at this commit

Where: `crates/eml_nrt/src/run.rs:82-84`; `crates/eml_nrt/src/exec.rs:812-813, 975-978`; docs/spec/native.md:162.

Evidence: K-3 says the task "ランタイムのエントリで終わり方をworkerに残した" and native.md says "タスクの行が…`Current`に預けた終わり方". No such entry or row exists; `Worker.core` and `Worker.cur` are `pub(crate)`, so a caller outside the crate can meet K-3 only by parking, which it cannot do either (no way to a `Here`). The in-crate stand-ins write `worker.cur.outcome` directly (`deposit`) and `run_stands` says they keep K-3.

Fix: one clause in `run_stands`' `# Safety` or `deposit`'s doc: the stand-ins leave the end where the rows will, in place of a runtime entry.

### G-8 (nit; soundness: no) Small inconsistencies

- `.github/workflows/ci.yml:394-395`: the comment paragraph was edited (line 393) and its next two lines still have spaces between Japanese and Latin ("driver のプール", "ThreadSanitizer の下で", "testing.md の「ThreadSanitizer」").
- `crates/eml_nrt/src/exec.rs:733`: "runの5つの入口の代役" over a struct of four fields (the fifth, `result`, is passed separately).
- "3語" is written as a literal in `run.rs:94`, native.md:150 and :160 while the constant is private to `exec.rs`; nothing but the CLIF pin ties the stubs' offsets to it. A `const _: () = assert!(ARGV_WORDS == 3);` beside the constant, or a unit test, would make a change show up.
- `crates/eml_nrt/src/run.rs:146`: one comment line runs far past the others (two sentences were joined to the old line).
- `addr_of_mut!` (`exec.rs:137`) is the only use of the macro in the workspace; every other place writes `&raw mut`. It is equivalent, and it is spelled this way only because `placement::enter_holds_no_reference_across_eml_enter` rejects any `&` in `enter` before `eml_enter`. Acceptable as the report's deviation 1; the comment at `exec.rs:132-133` already says why.

## Question 3: the discharge table, row by row

File is `crates/eml_nrt/src/exec.rs` unless named. "Site" is what the `SAFETY` comment at the call says.

| Line | Call | Discharged by | Site says the same? |
|---|---|---|---|
| 129 | `*(*this).entrances` | SM-5 for `this`; liveness: `run` borrows `entrances` for the whole call and `NativeWorkers` holds it | Yes, but the liveness fact is set up through the safe `NativeExec::new` (G-4) |
| 142 | `opened(this, entrances, item, argv)` | `this`: SM-5. Item opened under its ID, made or taken by the loop: runtime.md 「workerのループ」. Entry made from a `cells` `Runnable`: nothing as written (G-2). `argv`: the engine (line 135-138) | No: cites SM-5 and `sequence::run`'s `# Safety` for facts they do not state (G-2) |
| 145, 170 | `stop(this, error)` | SM-5 (pointer, thread, no live borrow); not after `Halt::Panicked`: the engine | Yes |
| 151 | `eml_enter(ctx, thunk, code, argv)` | `run`'s `Door` clauses (mode, valid call, no unwinding) and K-2; `argv`: root clause of `run` or the engine's local | Yes |
| 154 | `fatal(this, code)` | SM-5; the entry returned | Yes |
| 158-161 | `&mut *ctx_of(this)`, `&mut *worker_of(this)`, `returned(..)` | SM-5 for the borrows; `argv[0]` initialised: root clause / K-2; job result: K-4; deposited end: K-3; `cells` and core: K-1; root result: `result_rc` clause; `worker.cur`: `opened` wrote it (not in `returned`'s `# Safety`, G-3) | Partly: names only "`run`の約束とK-2" (G-3) |
| 166 | `(*ctx_of(this)).flush()` | SM-5; `Halt::Stopped`, not `Panicked` | Yes ("上と同じ") |
| 191 | the two borrows in `opened` | `opened`'s clause 1 | Yes |
| 199 | `argv.write(root)` | `run`'s root-`argv` sentence (worker 0's thread, root items only, at least one word) | Yes |
| 208 | `opened_entry(ctx, worker, argv, &entrances, entry)` | `opened`'s entry clause and `argv` clause | Yes (names both) |
| 215 | `argv.write(job.g.into_word())` | the engine's local (`opened`'s `argv` clause); the job's one reference: `opened`'s job clause, runtime.md 「仕事の一覧」 | Yes |
| 246, 257, 259 | `Registry::started` / `resumed` (safe; C3) | the engine: `cell`, `wake`, `op` from the loop's entry, once per item; the registry moved lawfully before: K-1 | No `SAFETY` needed; the comment at 245 is about the lock only. Accurate |
| 252 | `ctx.heap_mut().transfer_back(word, spawner)` | `Ctx` under the task's ID: runtime.md 「workerのループ」; `spawner`: returned by `started`; the word live with one reference: K-1 (C2); "references to the flipped objects only inside this value": only if the entry is `Registry::start`'s, which K-1 does not say (G-2) | Says "`word`は`cells`が置いた閉包" and K-1; true for lawful callers, not derivable from K-1 as written (G-2) |
| 254, 266-269 | `argv.write(..)` x4 | the engine's local, `ARGV_WORDS` = 3 | Yes |
| 308-311 | `yield_finish`, `evv_set` | unchanged from d1e1da51: in the middle of an abort | Yes |
| 319 | `argv.read()` | root: `run`'s root clause; task/job: K-2 (and the local is zero-initialised in any case) | "呼ぶ側の約束": yes, by `returned`'s `# Safety` |
| 327 | `heap_mut().decref(result)` | `result_rc` clause of `run` (unchanged) | Yes |
| 341 | `finished_task(ctx, worker, cell)` | K-1, K-3; `cell` is the running task's: `worker.cur` written by `opened` (G-3) | "呼ぶ側の約束": the clause for `cell` is missing from `returned` (G-3) |
| 347 | `core.set_end(result)` (safe; SM-5, SM-7) | K-4, both halves; once per item and before `Ok`: the engine | Yes (K-4 first, object-model.md as the reason for compiled code) |
| 371 | `core.here()` | the engine: passed only to `cells::finish` (SM-7) | Yes |
| 376 | `cells::finish(shared, &here, ctx, cell, outcome, 0, &mut out)` | C1: the engine (this worker's `Ctx` and `Here`, under the task's ID, not yielding after `check_finished`); C2: K-3; C3: K-1 | Yes |
| 380 | `core.schedule(run)` (safe) | the engine: `run` is what `finish` returned | No `SAFETY` needed |
| 392, 404, 412 | in `fatal` | `fatal`'s `# Safety` | Yes |
| 422-425 | in `stop` | `stop`'s `# Safety` | Yes |
| `run.rs` 122, 124 | `Tables::new`, `fill_data` | `run`'s image clauses (unchanged) | Yes |
| `run.rs` 149 | `sequence::run(&workers, start)` | SM-5/SM-9: `NativeWorkers`, `NativeExec`; SM-7: the four engine uses (C1 the engine, C2 by K-3, `share` by K-4), everything else K-1; `owners`, driver R-3, `Control` R-1 unchanged | Yes; the comment is true. It does not name C3 for `finish` separately (it falls under its last K-1 sentence) |
| `jit.rs` 398-400 | `transmute::<*const u8, Thunk>` | `define_stub`'s signature (default convention, three `i64`, no result), module finalized | Yes |
| `jit.rs` 746-762 | `run_in::<..>` | K-1..K-4 and the stub clauses by unreachability (`lower::program` panics on task rows and `Par`) | Yes for what it names; silent on the `Resume` Repr (G-1) |

## Not checked

- Nothing was built or run: the gates, the mutants, Miri, the sanitizer lines and the stress runs are the round's claims; I read the kept outputs for the red step and the two TSan lines only.
- G-1 is from the specs and the code generator's box rule; I did not execute a compiled continuation through the stub (nothing can at this commit).
- Whether every `is_async()` row list is complete against `std/` (I read the lowering's rule and the three `eml_rows` files that use `cells`, not each row).
- `eml_enter`'s other ABI files (AAPCS64, Win64) for "passes `argv` on and stores it nowhere"; I read the SysV doc and the advisor's citation only.
- The cross-target lines, the bench, `nix/crate-graph.sh`, `surface.rs`.
- The staged plan file beyond confirming the H-2 sentence, the JT-7 Review line, the TSan row and the checklist line are present.
- Whether the `tsan` job's 45 minutes still hold with a seventh `-Zbuild-std` build of another crate.
