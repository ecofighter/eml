# JT-3b advice 2 (Fable advisor): the review's soundness findings

Read-only. Nothing in the repository, the index or the working tree was changed. No build, test or Miri ran: every claim below is from reading the staged tree at HEAD 403a6d05 (file and line given), or is marked as inferred. The Japanese sentences are drafts of the meaning; pass them through the natural-japanese skill before writing them (no space between Japanese and Latin).

## Summary of the rulings needed

- Q1: the `Control` clause cannot be a safety clause, and an exclusivity lock would not make it one. Blocker until the Architect rules on one sentence of frozen text; the code change this unit owes is the fix of Q2.
- Q2: must-fix in this commit. The shape `stop == None` with `driver_kept == true` is reachable from safe code today (not only with two runs), and the plan's H-6 table itself prescribes the wrong thing for that cell: the plan cannot be followed as written there.
- Q3: recommend (ii), restricted to stop-bit stops, lowest worker index. It needs one sentence of H-6 amended (Architect).
- Q4: the intended fix is right and sound.
- Q5: 7 is a real gap in an `unsafe fn`'s contract (text plus one `.max(1)`); 6 and 9 are nits.

## 1. Finding 1: the `Control` clause

### What I verified

1. Every write a second run makes to a shared `Control` is also a safe public method on `Control`, and the caller of a run always holds the `Arc<Control>`: `RunConfig.control` is `pub` (`crates/eml_sched/src/config.rs:193`), and `interrupt`, `terminate`, `end_run`, `clear_end`, `notice`, `take_notice`, `exit`, `begin_run`, `clear`, `set_watched`, `defer`, `take_pending`, `settle` are `pub fn` (`crates/eml_rt/src/control.rs:458-575`). One thread can call `config.control.end_run()`, `.clear_end()`, `.exit(3)` or `.begin_run()` while one run is in flight, with no second run at all. So "no other run uses `start.config.control`" does not bound what the scheduler may read from the `Control`. If any `unsafe` operation in `eml_sched` relied on the clause, the hole would be open with one run and one extra thread, and no caller-side contract or lock on runs could close it.
2. What two runs share is what R-1 lists (docs/spec/lir.md:980): the stop words, the byte count, the checked-mode page table and the end field; plus `signals` / `watched`. No pointer and no index is stored in a `Control`. `words` has `limits.workers + 1` entries fixed at `Control::new` (`control.rs:56-59`), and `n` is read from the same immutable `limits` (`sequence.rs:180`), so both runs use indices in range; `notice(k)` / `take_notice(k)` / `worker_bits(k)` index a `Vec` with bounds checks. Worker IDs live in `Owners`, which each native run makes itself (`eml_nrt/src/run.rs`, `Owners::new()`), not in the `Control`. The hooks and signs (`Signs`, stack bounds, `Phase`) are in the run's `Shell` (`sequence.rs:97-116`), not in the `Control`: one run never reads another run's signs, and never wakes a worker of another run (wakes go through `Run`, `run.rs:574`).
3. What a foreign write does to a run, all read in `eml_sched`:
   - foreign END at a loop top: `Step::Stop`, `record_bits` records nothing for END alone (`run.rs:358-363`), the loop leaves `Ok(Left::Done)` (`drive.rs`, `Step::Stop`): the run ends early with no stop, possibly before `Root(Main)` ran; `finish` then runs `end_checks` and the sweep (`sequence.rs:880-931`).
   - foreign END or stop bit at a safepoint in code: a recorded `Halt` (`drive.rs:369`): an error.
   - foreign `clear_end` between this run's `end_run` and a sleeping peer's re-read (`run.rs:419`, `park`): the peer sleeps again and the calling thread's join does not return: a hang.
   - foreign `begin_run` / `clear`: this run's exit code is erased (settle row 4, an internal error) or its stop bit is lowered.
   - foreign `exit`: `finish` skips `end_checks` (`sequence.rs:880`: `if !self.run.has_stop() && self.control.exit_code().is_none()`), so nothing is swept and a kept driver is not recorded; `Outcome` is `stop: None, exit: Some(foreign code)`. This is the one place where a `Control` value changes what the engine is told about heaps: see Q2.
4. `grep -rn 'ほかのrun' crates/eml_sched/src docs/spec/runtime.md .git/nc-keep/sc/cp-a.md .git/nc-keep/sc/cp-b.md`: the clause appears only at `sequence.rs:169`. No `SAFETY` comment in `eml_sched`, no SM-n row of runtime.md and neither freeze record cites it.
5. Engine side (`eml_nrt`, staged): `NativeMachine::run` returns only `Finished` and discards `argv`; `call` reads results as `I64` / `F64` bits (`eml_native/src/jit.rs:499-502, 573-582`). So "the run succeeded but `main` never ran" (the early END above) reads nothing as a pointer. `returned` (the only reader of `argv[0]` as a `Word`) runs only after the entry really returned (`eml_nrt/src/exec.rs:166-200`).

### What I inferred, not verified

- I found no path to undefined behaviour inside `eml_sched` from a foreign `Control` write: only an early end, a wrong stop, a wrong exit code or a hang. I did not read `cells.rs` (10,083 lines) in full: the one state that only a foreign END can produce and that reaches `unsafe` code is `cells::sweep_all` on a run whose loops left early with no stop (tasks still suspended, worker 0's ready queue not empty; `last_pass` counts `ready` only for `k != 0`, `sequence.rs` callback). The sweep's own `SAFETY` comment argues from "every thread is joined, no driver kept, the loop returned `Ok`, no stop", not from "the root finished", which suggests it is general, but that is the item the owner of `eml_sched` should confirm when the text is restated. At this unit the native engine has no tasks and no `par` (refused when compiling), so an early-ended native run has no cells to sweep.

### Pre-existing or new

The exposure is pre-existing and documented: HEAD's `eml_nrt::run::run` called `control.begin_run()` on the shared `Control` and built its `Ctx` on it (`git show HEAD:crates/eml_nrt/src/run.rs`), and the VM does the same through its own run code (`eml_vm/src/lib.rs:520, 670, 993`; it does not call `sequence::run`). R-1 was written for exactly that. What is new in this unit is only that a production caller now owes the sentence at `sequence.rs:169` as an `unsafe` precondition. The VM never owed it. The VM also shows the authors knew the coexistence of an exit code with a kept driver: `eml_vm/src/lib.rs:1486` (`if kept_pending && ctx.heap().control().exit_code().is_some()`).

### Options

- (a) exclusive use by construction: rejected. It does not make the dangerous states unreachable (point 1), a registry in `eml_nrt` would not see the VM's runs on the same `Control`, a lock that all engines pass would have to live in `eml_rt` or the frozen `eml_sched`, and it would make R-1's listed case an error where the spec says it is merely wrong behaviour.
- (b) pass the clause up: impossible. `NativeMachine::run`, `eml_native::execute` and `eml_cli`'s `execute_on` are safe, and R-1 says engines may not rely on it.
- (c) restate the clause as behavioural: recommended. It is a text change to a frozen item, so it is the Architect's ruling, not the executor's. It changes no API.
- If the Architect instead holds that the clause is load-bearing, then `eml_sched` has a hole reachable with one run through the safe `Control` methods, which is a larger escalation than this unit; (a) would not be the fix for that either.

### Recommended course

1. Escalate to the Architect now (this is a blocker for the commit in my judgment: an `unsafe` call may not be committed with a precondition its `SAFETY` comment is silent on and that safe callers can break; but the ruling is one sentence). Ask for `sequence.rs:169` to read, in place of 「このrunが動く間、ほかのrunは`start.config.control`を使わない。」, outside the list of safety clauses:

   > English: "While this run is in flight another run or another thread may use `start.config.control` (docs/spec/lir.md R-1). The stops, the exit code, END and NOTICE then go wrong: the run may end early, stop with the wrong error, or not end. This is a behavioural duty of the caller, not part of the safety contract: no `unsafe` operation of the scheduler is guarded by a value read from the `Control`."
   >
   > Draft: 「このrunが動く間に、ほかのrunやほかのスレッドが`start.config.control`を使ってもよい (docs/spec/lir.mdの「エンジンの約束」のR-1)。そのときは止まり、終了コード、END、`NOTICE`が狂い、runは早く終わるか、違う誤りで止まるか、終わらないことがある。これは呼ぶ側の振る舞いの務めで、安全の約束ではない。スケジューラのどの`unsafe`の操作も、`Control`から読んだ値で守られていない。」

   with the confirmation of `cells::sweep_all` named above as the condition of the ruling. Whether that sentence lands in the Architect's own commit before this unit or inside it is the Architect's choice (the unit's rule "`crates/eml_sched/src` untouched" would otherwise be broken by the executor).
2. In this unit: apply the Q2 fix, so that `eml_nrt` takes no heap decision from `Outcome.stop` or `Outcome.exit` alone.
3. In this unit: extend the `SAFETY` comment at the call (`crates/eml_nrt/src/run.rs:107-109`) and `run`'s doc (not its `# Safety`: it is not a precondition):

   > English: "`config.control` may be used by another run or thread meanwhile (R-1): this run guards no `unsafe` operation by a value read from the `Control`, and `settle` decides whether a heap is read or dropped from `Retired.ran` and `driver_kept` only."
   >
   > Draft: 「`config.control`は、その間にほかのrunやスレッドが使いうる (R-1)。このrunは、`Control`から読んだ値でどの`unsafe`の操作も守らない。ヒープを読むか落とすかは、`settle`が`Retired.ran`と`driver_kept`だけで決める。」

4. No concurrent two-machine test: its outcome is schedule-dependent and one schedule is a hang (point 3). The `end::` stand-in cases of Q2 are the tests.

What a safe caller can do today: run two machines on one `Control`, or call the `Control`'s methods during a run; it gets wrong stops, a wrong exit code, an early end or a hang, and, through finding 2, a `finish` over heaps that the scheduler said must not be read. After the fix: the same wrong behaviour (R-1), and no heap read or dropped against `ran` / `driver_kept`.

## 2. Finding 2: `settle`'s success row

### Does `Outcome` promise "a halted worker or a kept driver always has a stop"? No.

- `driver_kept` with `stop == None` is reachable. `Shell::finish` runs `end_checks` (the only place a kept driver becomes a stop, `sequence.rs:895-903`) only when `!has_stop && exit_code().is_none()` (`sequence.rs:880`). With an exit code in the `Control` and no recorded stop, `Outcome` is `{ stop: None, exit: Some(_), driver_kept: true }`. Within one native run an exit code implies a recorded `Halt` (`exec.rs:191` then `drive.rs:369`), so one run alone does not produce it; but a safe caller produces it with `config.control.exit(n)` from another thread, or with a second machine's `exit` (Q1 point 3). Verified by reading; whether native code of this unit can make a driver keep operations I did not check (later units' I/O rows can).
- `ran == Err(Halt::Panicked)` with `stop == None`: only if `Run::record` itself unwound on a peer (callback's `recorded` stage, `sequence.rs:565-575`; `arrive`, `:776-781`). The scheduler says so as its own internal argument (`sequence.rs:581-586`: 「記録そのものが巻き戻らない限り…それは起こらない」), and the public text says the opposite of a promise: `Workers::Retired`'s doc (`eml_sched/src/exec.rs:136-137`) and `Outcome`'s doc (`sequence.rs:74-76`). The duty on `driver_kept` (`exec.rs:131-133`, `sequence.rs:46-50`) is unconditional: it does not say "when a stop is recorded".
- The plan's H-6 table has the same defect: its last row says "any `driver_kept`: as above, and every `Retired` leaked", and "as above" for row 1 is "`Ctx::reclaim` on every retired heap, `Engine::end` over every heap". That contradicts the `Workers` duty (drop, recover and check no heap). The staged code follows the plan; the plan is what is wrong.

### Recommended course

The reviewer's fix is right. In `settle` (`crates/eml_nrt/src/run.rs:252-256`):

- `let clean = !kept && retired.iter().all(|r| r.ran == Ok(()));`
- `None if clean => finish(..)`;
- `None => Err(internal("a run ended with no stop but not every worker ended cleanly"))`, with no reclaim, flush, check or stats beyond the `Retired.stats` already taken.
- The loop at the end stays as it is and is then correct for every row: with `kept`, leak every `Ctx`; otherwise leak the `Ctx` of each `ran == Err(Halt::Panicked)` and drop the rest. Dropping the others is sound: a non-panicked heap is between operations (SM-5), every thread is joined, and the staged code already does exactly this on rows 2 to 5. A `ran == Err(Halt::Stopped)` under `stop == None` (unreachable: `drive.rs:369` records it) is dropped like row 2's heaps.
- I do not recommend keeping the exit code in the new row (the VM does, `eml_vm/src/lib.rs:1486`): under `stop == None` the code may be another run's, and one row is simpler. If the Architect wants it, it is `Ok(finished(&retired, exit, counts))`, which reads no heap.

Plan amendment (H-6 table; the Architect approves it, it is not the executor's to work around):

| `Outcome.stop` | ... | Result |
|---|---|---|
| `None`, no `driver_kept`, every `Retired.ran == Ok(())` | | `Ok(Finished)`: as now |
| `None`, otherwise | | `Err(Internal("a run ended with no stop but not every worker ended cleanly"))`; no heap reclaimed, flushed or checked |
| any `driver_kept` | | the row's result, taken without reading any heap, and every `Retired` leaked |

docs/spec/native.md 「実行の始めと終わり」 gets the same row in the same commit. Tests: `end::` gains two stand-in cases on `settle` directly (as rows 4 and 6 already are, in `run::end`): `stop: None` with one `driver_kept`, and `stop: None` with one `ran: Err(Halt::Panicked)`; each asserts the internal error, that nothing was flushed and that no `Foreign` destructor ran (the P-6 probe).

## 3. Finding 4: which worker names an interrupt

### Evidence

- The VM is deterministic about who names a stop-bit stop: such errors are "quiet" (`eml_vm/src/workers.rs:1092-1105`: `Stopped(Interrupted | Terminated | MemoryLimit | Ended)` and their `Extern` forms), workers 1..N-1 write nothing to the fatal field, and worker 0 reads the bit in its own word and reports it (`workers.rs:742-758`, `settle` at `:781-791`). So in the VM an interrupt is always named by worker 0, where worker 0 was.
- In the scheduler a stop bit is raised on every word at once and is not lowered during the run (`control.rs:441-450`), and both readers rank the bits the same way (`control.rs:809-823`, `eml_sched/src/run.rs:869-881`: INTERRUPT, TERMINATE, MEMORY, END). So after a loop recorded `Cause::Fault(Stopped(s))` and END went up, a worker still in code reads `s`, not `Ended`, at its next safepoint and halts with `Stopped(s)` in its function. Each halting worker keeps its own error whatever was recorded first (`eml_nrt/src/run.rs`, `on_worker`: `let error = worker.error.take()`).

### Analysis of (ii)

- Expressible: yes, but not without touching H-6's sentence. "An error another worker records later is not reported" is literally contradicted if the reported `RuntimeError` is another worker's. The honest reading is that the first recorded stop still decides which stop ends the run, and only the place comes from another worker. One sentence of H-6 and of native.md:167 must change; that is the Architect's.
- Deterministic: only if it applies to both shapes of the first record and picks by index. If it is applied only to the `Cause::Fault(Stopped(s))` row, two workers both in code still race for `Cause::Halt` and the message names whichever recorded first. So the rule should be: let `s` be the stop of the first record when it is a stop-bit stop (`Cause::Fault(Stopped(s))`, or `Cause::Halt` whose worker's error is `Stopped(s)` or `Extern(Stopped(s))`, with `s` one of `Interrupted`, `Terminated`, `MemoryLimit`); report the error of the lowest-numbered worker (the main worker last) whose error is that same stop; if no worker has one, `Stopped(s)` named `<native code>`. This is the VM's rule ("worker 0 names it") whenever worker 0 was in code.
- What remains schedule-dependent, inherently: two different stop bits raised together (the first record picks `s`); and a worker that returns from its item before its next safepoint (then nothing was running there, and `<native code>` is the true answer).
- What it loses: for `MemoryLimit`, the place is no longer "some worker that saw the bit first"; that was a race, not the allocating worker, and the VM does not give it either. `Stopped(Ended)` errors of the other workers are never chosen (not the same `s`). Nothing else.
- It reads only `Retired.error`, no heap, so it is compatible with Q2's rows and with `driver_kept`.

### Recommendation

(ii) as stated above. (i) makes every later restated signal test accept two messages, in the seat users get. Text:

- H-6's sentence becomes: "The first recorded stop decides which stop ends the run: an error another worker records later is not reported, and an error recorded earlier wins over a later `exit`. One exception names the place only: when that stop is a stop-bit stop (interrupted, terminated, the memory limit), the reported error is that of the lowest-numbered worker that halted in code on the same stop, and `<native code>` when none did."
- Table: row 2 and row 5 gain "for a stop-bit stop, the place as the sentence below says".
- native.md:167 the same sentence (draft: 「最初に記録した止まりが、runを終える止まりを決める。…ただし、それが止めるビットの止まり (`interrupted`、`terminated`、メモリの上限) のときは、同じ止まりでコードの中で止まったworkerのうち番号のいちばん小さいものの誤りを報告し、そういうworkerがなければ`<native code>`を名指す。」); item 4 of 「VMとの違い」 (native.md:471) then says that `<native code>` names a stop-bit stop only when no worker was in code.
- Tests: one separate-seat run with a stand-in that spins on the safepoint until the bit, expecting exactly ``interrupted in `f` ``; one `run::end` case on `settle` with `Cause::Fault(Stopped(Interrupted))` from the main worker and errors on workers 1 and 0, expecting worker 0's.

## 4. Finding 3: the seat of a `with_driver` machine

The intended fix is right and sound. Choose the seat in `NativeMachine::enter` from the driver that run takes (`self.driver.take()`, `jit.rs:701`): a clone of the config with `seat = Merged` if `Some`, `Separate` if `None`; `seated` stops setting it. Still one place, and H-1's sentence is already per run ("a run with an injected driver").

- `with_driver`'s `# Safety` (`jit.rs:272-275`) is only R-3 about the driver; nothing in it depends on the seat of later runs. Its doc already says "the next run".
- The merged seat's stack assumption is checked per run inside `eml_nrt::run::run` (`stack::caller()` and `TOO_SMALL` before anything starts), so a later separate run needs nothing from the machine's construction. `sequence::run` refuses an injected driver unless `n == 1 && merged` (`sequence.rs:196-199`) and drops the driver under `catch`, so a `with_driver` machine with `Limits.workers > 1` has its first run refused and its later runs separate: consistent.
- Override the seat on every run, not only when a driver is present: `RunConfig::default()` has `seat: Seat::Merged` (`config.rs:228`), so a config left as the caller passed it would run merged with no driver.
- A run that fails in `prepare` before `enter` leaves the driver for the next run, which matches "the next run".
- native.md 「実行の始めと終わり」 step 2: say that the runs after the one that took the driver are separate runs on the config's clock. Add the `run::` case (second run of a `with_driver` machine is separate: it succeeds on a small calling thread, or reports N workers).

## 5. Nits 6, 7, 9

- 7 is a real gap, in the contract of an `unsafe fn`, though safe code cannot reach it. `returned` reads `entrances.argv` as a `Word` on every normal return (`exec.rs:195`), and `run`'s `# Safety` says only that `argv` "has the places of the arguments and the result". `NativeMachine::run` passes `vec![0u64; results]` (`jit.rs:501`); `results >= 1` holds for a `Trusted::new` program because the verifier rejects a function with no result (`eml_lir/src/verify.rs:498`), so the dangling pointer of an empty `Vec` is reachable only through `Trusted::unverified` (P6) or a stand-in. Fix both ends: `run`'s `# Safety` gains "`entrances.argv` points at one readable, initialised word at least, whatever the entry's result count" (draft: 「`entrances.argv`は、エントリの結果の数によらず、少なくとも1語の、読めて初期化された場所を指す」), `returned`'s `# Safety` gains what its `decref` needs ("with `result_rc`, `argv[0]` is a counted word the run owns"), and `jit.rs:501` and `:565` allocate `.max(1)` words so the machine keeps the clause without leaning on the verifier.
- 6 is a nit. After the move only `reclaim`, `flush`, the end checks and `Drop` touch the `Ctx`, none of which reads `jmp` or `runtime` (T18: `eml_rt` never dereferences them, docs/spec/object-model.md:1470), and `Published::drop` nulls `runtime` on every path. Restore `debug_assert!(detached(&ctx))` in `on_worker` for `ran != Err(Halt::Panicked)` before `Retired` is built: it is the one statement of T18's condition at the place where a `Ctx` first crosses threads, and it gives `enter::detached` a production caller again.
- 9 is not a soundness matter: lost buffered output and one leaked `Arc`. `Host::flush` is on the host (`eml_rt/src/host.rs:1035`) and `run` owns a `HostRef`, so `settle` can flush the host itself on the `Cause::Fault` rows without reading any `Ctx`. Do not do it on the panicked or kept rows in this unit: P-6's test uses "nothing is flushed" as its probe. Otherwise state in native.md that only halting items flush. Either is the Architect's; neither blocks.
