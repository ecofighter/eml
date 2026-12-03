# JT-3b fix round: report

Staged on `plan/jit-tasks` over 403a6d05, not committed (41 staged files: the unit's 40 plus `crates/eml_sched/src/sequence.rs`). The plan file is untouched (`cmp plan: same`).

## For the Architect / Steward first

- **No stop.** No soundness doubt arose; `crates/eml_sched/src` changes by the one doc comment; no expected value or snapshot outside this unit's tests changed (G6: 0 `.snap`); the separate-seat interrupt tests pass 2,000 of 2,000.
- **A bug that a mutant exposed in my first version of fix 3 (fixed, with its own red step).** My first `settle` took the halting worker's error out of `Retired` before it searched for the lowest worker on the same stop. So for `Cause::Halt` by worker 0 with worker 1 also stopped on the same bit, it reported worker 1's error. The mutant "highest-numbered worker wins" survived the Halt test, which showed the gap. The final code reads the halting worker's error by reference and searches over every worker, the halting one included. A third case in `run::end::a_halt_on_a_stop_bit_names_the_lowest_worker_in_code` (halt by worker 0) fails on that first version (`left: … "g"`, `right: … "f"`; run D below).
- **One reading of H-6 I had to choose (no code ambiguity left, but say so).** The flush rule says "on every row but success, `settle` flushes each `Ctx` it is about to drop". The new row "`None`, otherwise" says "no heap reclaimed, flushed or checked", and its prescribed test (`stop: None` with one panicked worker, two workers) asserts that nothing was flushed. Those two cannot both hold for the non-panicked worker's `Ctx` in that row. I followed the specific row and the test: that row flushes nothing. It still drops the non-panicked `Ctx`s; the advisor said this is sound. native.md says so in one sentence: 「止まりがなく、きれいに終わらなかったrunは、どの`Ctx`も書き出さない。」 The brief's sentence "every worker's output is flushed at the end of a run, except …" is written with that sentence after it.

## Per fix: what changed where

1. **`Control` sentence.** `crates/eml_sched/src/sequence.rs` (`run`'s doc only): the clause leaves `# Safety` and becomes a paragraph before it. docs/spec/runtime.md 「runの手順」: one sentence at the end of the first paragraph. `crates/eml_nrt/src/run.rs`: `run`'s doc (outside `# Safety`) and the `SAFETY` comment at `sequence::run`. No test pins the old text (`grep` for the clause finds nothing).
2. **Success row.** `settle` (`crates/eml_nrt/src/run.rs`): `clean = !kept && every ran == Ok(())`; `None if clean => finish`, `None => Err(Internal("a run ended with no stop but not every worker ended cleanly"))`. Nothing is reclaimed, flushed or checked. The final loop leaks every `Ctx` if a driver was kept, else the panicked workers' `Ctx`s, and drops the others.
3. **Naming.** `settle`, with two new helpers: `stop_bit(&RuntimeError) -> Option<Stop>` (Interrupted, Terminated, MemoryLimit; `Stopped(s)` or `Extern(Fault::Stopped(s))`) and `lowest(stop, retired, n)` (the lowest `slot` among workers whose `Retired.error` has that stop; the main worker is slot N, so last). It covers both shapes: `Cause::Fault(f)` (fall back to `<native code>`) and `Cause::Halt` whose worker's error is a stop-bit stop. It reads only `Retired.error`. `machine::fatal::an_interrupt_during_the_run_names_the_function_at_its_safepoint` now runs on `NativeMachine::new` (separate seat). The host is a constructor argument there, so no hook is needed, and the `with_driver`/16 MiB thread is gone.
4. **Flush.** `settle`: on the rows with a stop and no kept driver, each `Ctx` that is dropped (not a panicked one) is flushed before the error is returned, and a flush error is ignored. The success row flushes inside `finish`, as before.
5. **Seat per run.** `crates/eml_native/src/jit.rs`: `NativeMachine::enter` sets `self.config.seat` on every run from `self.driver.take()` (`Some` gives Merged, `None` gives Separate), in one place. The constructor no longer sets it (renamed `seated` to `make`). `with_driver`'s doc says later runs are separate.
6. **Thread sizing.** `crates/eml_native/tests/run.rs`: the small calling thread is `SMALL = 1 MiB` (const with the glibc ×4 comment). The machine still loads on that thread; it passed 2,000 of 2,000.
7. **`argv`.** `eml_nrt::run`'s `# Safety` now says `argv` points at at least one readable, initialised word whatever the result count. `exec.rs` `returned`'s `# Safety` states what its `decref` needs. `jit.rs`: `vec![0u64; results.max(1)]` and `….max(rets.len()).max(1)`, and the `SAFETY` comment at `enter` says "少なくとも1語".
8. **Nits.**
   - 6: `on_worker` has `debug_assert!(ran == Err(Halt::Panicked) || detached(&ctx), "the context is still entered")` before `Retired`. `enter::detached` keeps its `pub` (it now has a production caller again; it was `pub` at HEAD with the same caller).
   - 8: `unsafe impl Sync for Image`'s `SAFETY` is rewritten: the calling thread writes the slots once per run before any worker thread starts, and starting a thread publishes them.
   - 10: `placement::the_exec_file_takes_no_reference_to_the_owner` also refuses `&mut*(this)`, `&*(this)`, `&mut*{this}`, `&*{this}`, `as_mut(`, `as_ref(`, `=this;`, `=this,`, `=this as`. The new `placement::enter_holds_no_reference_across_eml_enter` checks that the text of `exec.rs` (outside tests) from `unsafe fn enter(` to the first `eml_enter(` has no `&`.
   - 11: `with_core`'s doc says `R: Send` refuses returning the core and does not refuse writing it out through a capture; dropping it inside `f` is the tests' convention.
   - 12: `TOO_SMALL` and `CALLER_LEAST` are `pub(crate)`. runtime.md 「今は根の項にだけ入る」 becomes 「根の項にだけ入る」. testing.md 「今は…まだどのテストも通らない」 becomes 「…道を通るテストはない」. The Miri filter note is unchanged (it is right).
9. **Docs.** docs/spec/native.md 「実行の始めと終わり」: the caller's promise on `argv`; step 2 (the seat per run); the table as amended (7 rows incl. "なし。それ以外", with the place note on rows 3 and 6); the naming sentence; the `driver_kept` sentence; the flush paragraph. 「安全点」 (stop-bit naming) and 「VMとの違い」 item 4 (`<native code>` for a stop-bit stop only when no worker was in code). docs/spec/runtime.md and docs/implementation/testing.md as above. `crates/eml_nrt/tests/end.rs`: the row numbers in comments follow the new table (comments only).

## Red steps (on the staged code, before the fix)

- `cargo nextest run -p eml_nrt --lib -E 'test(/^run::end::/)'`: 8 run, 3 passed, 5 failed: `a_stop_bit_stop_names_the_lowest_worker_in_code` (got `<native code>`), `a_halt_on_a_stop_bit_names_the_lowest_worker_in_code` (got worker 1's `g`), `fatal::no_stop_with_a_kept_driver_reads_no_heap` (got `Leak([("Foreign", 2)])`), `fatal::no_stop_with_a_panicked_worker_reads_no_heap` (got `Leak([("Foreign", 1)])`), `a_fault_row_writes_the_output_before_its_error` (output `[]`). The last also aborted: a poisoned mutex in the test's writer panicked again during unwinding. That is fixed in the test's `Shared` writer.
- `run::a_run_after_the_driver_is_spent_is_separate`: fails (second run `Err(TOO_SMALL)`, output `""`).
- Separate-seat interrupt, 2,000 runs each over the built binary on the staged code: `services::fatal::an_interrupt_in_a_separate_run_names_the_function` failed 207 times; `machine::fatal::an_interrupt_during_the_run_names_the_function_at_its_safepoint` (moved to `NativeMachine::new`) failed 788 times. Both failures were ``interrupted in `<native code>` ``.
- The Halt-by-worker-0 case: red against my first version (run D).

## Mutants (each built and run; nextest over `run::`, `end::`, `placement::`, `an_interrupt`)

| Mutant | Killed by |
|---|---|
| M1 success row ignores `ran` / `driver_kept` (`clean = true`) | `run::end::fatal::no_stop_with_a_kept_driver_reads_no_heap`, `…no_stop_with_a_panicked_worker_reads_no_heap` |
| M2 the first recorded error is reported as is | `run::end::a_stop_bit_stop_names_the_lowest_worker_in_code`, `…a_halt_on_a_stop_bit_names_the_lowest_worker_in_code`, `machine::fatal::an_interrupt_during_the_run…` (schedule-dependent, failed in that run) |
| M3 the highest-numbered worker wins (`max_by_key`) | `run::end::a_stop_bit_stop_names_the_lowest_worker_in_code`, `…a_halt_on_a_stop_bit…` (after the fix above; in the first version only the former) |
| M4 no flush on rows with a stop | `run::end::a_fault_row_writes_the_output_before_its_error` |
| M6 flush the panicked worker's `Ctx` too | `end::fatal::an_entry_panic_reads_nothing` |
| M5 seat set only when a driver is taken | `run::a_run_after_the_driver_is_spent_is_separate`, `run::an_injected_driver_runs_one_merged_worker` |
| staged seat (fixed at construction) | `run::a_run_after_the_driver_is_spent_is_separate` (red step) |
| P1 `let _alias = this;` in `with` | `placement::the_exec_file_takes_no_reference_to_the_owner` |
| P2 `let _seen = &entrances;` before `eml_enter` | `placement::enter_holds_no_reference_across_eml_enter` |
| P3 `&mut *(this)` in `stop` | `placement::the_exec_file_takes_no_reference_to_the_owner` |
| D first version of the Halt arm | `run::end::a_halt_on_a_stop_bit_names_the_lowest_worker_in_code` |

None of the kills is a hang. Raw outputs: `.git/nc-keep/jt/work/mut{A,B,C,D}.txt`.

## The interrupt tests and 2,000 runs (final build, shell loop, one process per run, `.git/nc-keep/jt/work/stress.sh`)

- `services::fatal::an_interrupt_in_a_separate_run_names_the_function` (`eml_nrt`): this is the stand-in in the **separate seat** (`Seat::Separate`). Worker 0's thunk sets a flag and spins on `eml_nrt_safepoint`. A scoped thread waits for the flag and raises `interrupt()`, and gives up if the run has already ended. Result: **0 failures in 2,000**.
- `machine::fatal::an_interrupt_during_the_run_names_the_function_at_its_safepoint` (`eml_native`): on **`NativeMachine::new`**, the seat `eml run --native` has. **0 failures in 2,000**.
- `run::a_run_after_the_driver_is_spent_is_separate` and `run::an_injected_driver_runs_one_merged_worker`: 0 failures in 2,000 × 2.

## `crates/eml_sched/src` diff (cached vs HEAD, `-U0`): comment lines only

```
+/// このrunが動く間に、ほかのrunかほかのスレッドが`start.config.control`を使うことはありうる (docs/spec/lir.mdの
+/// 「エンジンの約束」のR-1)。そのときは止まり、終了コード、END、`NOTICE`が狂い、runは早く終わるか、違う誤りで止まるか、
+/// 終わらないことがある。`Control`をそう使わせないのは呼ぶ側の振る舞いの務めで、安全の約束には入らない。スケジューラの
+/// どの`unsafe`の操作も、`Control`から読んだ値では守っていない。
+///
-/// 貸す`Ctx`の表も含む。このrunが動く間、ほかのrunは`start.config.control`を使わない。`start.driver`は、渡されたなら、
+/// 貸す`Ctx`の表も含む。`start.driver`は、渡されたなら、
```

## Changed or new `unsafe` contract texts

- `eml_nrt::run::run` `# Safety`, added: 「`entrances.argv`は引数と結果の場所を持ち、エントリの結果の数によらず、少なくとも1語の、読めて初期化された場所を指す。」
- `exec::returned` `# Safety`, now: 「`entrances.argv[0]`は読めて初期化された語で、エントリの結果を持つ。`main`の結果を根の`Task`として持つときを除き、`entrances.result_rc`が真なら、その語は`decref`の`# Safety`を満たす。つまり即値か、`ctx`のヒープか付けた塊の生きている物体を指す数える語で、runがその参照を1つ持つ (`run`の約束)。」
- `sequence::run` `# Safety`: the `Control` clause removed (the paragraph above).
- `SAFETY` at `sequence::run` in `eml_nrt::run`, added: 「`config.control`は、その間にほかのrunかスレッドが使うことがある (R-1)。このrunは、`Control`から読んだ値でどの`unsafe`の操作も守らず、ヒープを読むか落とすかは、`settle`が`Retired.ran`と`driver_kept`だけで決める」.
- `unsafe impl Sync for Image` `SAFETY`: rewritten as in nit 8.
- `SAFETY` at `NativeMachine::enter`: 「`argv`はその関数の引数と結果ごとにslotを持ち、少なくとも1語で、引数を入れてある」.
- No new `unsafe` block in production code. Test code: `services.rs` `spin_on_the_safepoint` (the thunk reads `argv[1]` as `&AtomicBool`; the test passes the address of a live local); `run.rs` `end` tests' `leave_a_foreign` (`SAFETY: 物体の参照は捨て、ヒープとともに残す`).

## Commands and results (all through the wrappers, one at a time; raw in `.git/nc-keep/jt/JT-3b-fix-gates/`, summary `JT-3b-fix-gates.out`)

- G1 `cargo build`: rc 0.
- G2 `cargo nextest run --no-fail-fast`: **5631 tests run: 5631 passed (1 slow), 45 skipped**.
- G3a clippy `--all-targets -D warnings`: rc 0. G3b `cargo fmt --check`: rc 0. G4 `nix/crate-graph.sh --check`: rc 0.
- G5 `surface::` | `citations::`: 8 passed.
- G6 `.snap`: 0.
- G7 `--profile timing -j 1 -p eml_nrt -p eml_native`: 383 passed, 1 skipped.
- UI `cargo nextest run -p eml_cli --test integration -E 'test(ui::)'`: 55 passed; no snapshot change.
- Miri `eml_nrt --lib -- entries:: census:: constants:: stack:: exec:: rows:: worker::` (the `with_core` users are `entries`, `exec`, `rows`, `worker`): strict provenance 60 passed, 2 ignored (user 10.4 s); tree borrows 60 passed, 2 ignored (user 13.3 s).
- ASAN-nrt: 19 passed. ASAN-native: 231 passed, 1 ignored.
- TSAN-sched: 254 passed. TSAN-nrt: 36 passed (it includes the new separate-seat interrupt test).
- Cross clippy: x86_64-pc-windows-msvc, x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu, aarch64-apple-darwin: rc 0 each.
- K2a 0, K2b 2 (the `stack.rs` test lines), K2c 0. K3 vs f1f843d2: `config.rs`, `sequence.rs` (the latter is this round's doc comment). `crates/eml_vm` vs HEAD: only `tests/spawns.rs` (the unit's), untouched in this round.
- `ja-space.sh`: one line, `docs/implementation/architecture.md` (the crate-tree code block, a line not touched in this round and outside any paragraph I edited).
- Benches: not run (as instructed).

## Japanese (written under the natural-japanese skill, loaded by reading `SKILL.md` in full; lint `ja-lint.sh` on the extracted new lines)

The lint gave 3 items. `low_lexical_diversity_ttr` and `repeated_sentence_lead` are info only (the document's terms kept). `wago_nominalization` 「終わりの確かめ」 is kept: it is native.md's own term (「終わりの確かめをする」 in the table). From the paragraph check, I changed 「数えを1つ足す」 to 「数を1つ増やす」.

- EN "While this run is in flight another run or another thread may use `start.config.control` (R-1). The stops, the exit code, END and NOTICE then go wrong: the run may end early, stop with the wrong error, or not end. This is a behavioural duty of the caller, not part of the safety contract: no `unsafe` operation of the scheduler is guarded by a value read from the `Control`." gives sequence.rs: the paragraph quoted in the diff above.
- EN (runtime.md, one sentence) "If another run or thread uses the run's `Control` during the run, the stops, the exit code, END and NOTICE go wrong; avoiding that is the caller's behavioural duty and not part of `sequence::run`'s safety contract, since no `unsafe` operation of the scheduler is guarded by a value read from the `Control` (R-1)." gives 「runの間にほかのrunかスレッドがrunの`Control`を使うと、止まり、終了コード、END、`NOTICE`が狂うが、それを避けるのは呼ぶ側の振る舞いの務めで、スケジューラのどの`unsafe`の操作も`Control`から読んだ値では守らないので、`sequence::run`の安全の約束には入らない ([LIR](lir.md)の「エンジンの約束」のR-1)。」
- EN (eml_nrt) "`config.control` may be used by another run or thread meanwhile (R-1): this run guards no `unsafe` operation by a value read from the `Control`, and `settle` decides whether a heap is read or dropped from `Retired.ran` and `driver_kept` only." gives the `SAFETY` text above.
- EN (native.md) "The first recorded stop decides which stop ends the run: an error another worker records later is not reported, and an error recorded earlier wins over a later `exit`. One exception changes the place only: when that stop is a stop-bit stop (interrupted, terminated, the memory limit), the error of the lowest-numbered worker that halted in code on the same stop (the main worker last) is reported, and `<native code>` is named when none did. Both shapes of the first record count. Since the bit is raised on every worker's word at once, which loop or worker records first depends on the schedule, but the reported error does not. The run reads only each worker's error for this, no heap." gives 「最初に記録した止まりが、runを終える止まりを決める。ほかのworkerが後で記録した誤りは報告せず、先に記録した誤りは後の`exit`に勝つ。例外が1つあり、それは場所だけを変える。その止まりが止めるビットの止まり (割り込み、終了の求め、確保量の上限) なら、同じ止まりでコードの中で止まったworkerのうち番号のいちばん小さいもの (メインのworkerは最後) の誤りを報告し、そういうworkerがなければ`<native code>`を名指す。最初の記録が`Cause::Fault(RunFault::Stopped(s))`のときも、止めたworkerの誤りが`Stopped(s)`かその`Extern`の形である`Cause::Halt`のときも同じである。止めるビットはどのworkerの語にも同時に立つので、どのループかworkerが先に記録するかはスケジュールで決まるが、報告する誤りはそれによらない。このためにrunが読むのは各workerの誤りだけで、ヒープは読まない。」
- EN (flush) "Every worker's output is flushed at the end of a run, except a worker whose entry panicked and every worker of a run whose driver kept operations. On the rows with a stop, the run's end flushes each `Ctx` it drops before it returns the error, ignoring a flush error. The success row flushes in its end checks. A run with no stop that did not end cleanly flushes no `Ctx`." gives 「どのworkerの出力も、runの終わりに書き出す。ただし、エントリがpanicしたworkerと、driverが保留を残したrunのどのworkerも書き出さない。止まりのある行では、runの終わりは、落とす`Ctx`をどれも誤りを返す前に書き出し、書き出しの誤りは捨てる。成功の行は、終わりの確かめの中で書き出す。止まりがなく、きれいに終わらなかったrunは、どの`Ctx`も書き出さない。」
- EN (driver_kept) "…the result is the table's row, decided without reading any heap, and the run leaks every `Ctx`. Whether a heap is read or dropped is decided from `Retired.ran` and `driver_kept` alone, never from `Outcome.stop` or `Outcome.exit` alone." gives 「結果はヒープを読まずに決めた表の行のとおりで、runはすべての`Ctx`を漏らす (…)。ヒープを読むか落とすかは、`Retired.ran`と`driver_kept`だけで決め、`Outcome.stop`や`Outcome.exit`だけからは決めない。」
- EN (step 2) "`NativeMachine` chooses the seat per run from the driver that run takes, and does not use the seat of the config passed in. A run that takes no driver is in the separate seat …. The next run, which takes the driver passed to `with_driver`, is in the merged seat …. That machine's later runs are separate, on the config's clock." gives 「`NativeMachine`は、runごとに、そのrunが持っていくdriverで席を決め、渡された設定の席は使わない。driverを持っていかないrunは分かれた席で、… `NativeMachine::with_driver`に渡したdriverを持っていく次のrunは合わせた席で、… そのマシンのその後のrunは、設定の時計で分かれた席で流れる。」
- EN (安全点) "For a stop-bit stop, even if another worker's loop recorded the same stop first, the run's error names the function of the lowest-numbered worker that stopped in code." gives 「止めるビットの止まりでは、ほかのworkerのループが同じ止まりを先に記録していても、runの誤りは、コードの中で止まったworkerのうち番号のいちばん小さいものの関数を名指す (「実行の始めと終わり」)。」
- EN (VMとの違い 4) "…a stop-bit stop that no worker met in code…" gives 「どのworkerもコードの中で当たらなかった止めるビットの止まり」.
- EN (settle doc) "Decides the run's result from `outcome` (the table). The first recorded stop decides; for a stop-bit stop, the lowest-numbered worker that met the same stop in code names the place. Whether a heap is read or dropped is decided from `Retired.ran` and `driver_kept` alone: if a driver kept operations every `Ctx` is leaked, else a panicked worker's `Ctx` is leaked and the rest are dropped; on the rows with a stop they are flushed before they are dropped." gives the doc of `settle` in `run.rs`.
- EN (`lowest`) "The error of the lowest-numbered worker (the main worker last) that stopped in code on stop-bit stop `stop`. Since stop bits are raised on every worker's word at once, which loop or worker records first depends on the schedule; choosing by number does not. Reads only `Retired.error`, no heap." gives the doc of `lowest`.
- EN (with_core) "The core is not `Send`, so `R: Send` refuses returning the core as the result. It does not refuse writing the core out through a capture; dropping the core and the worker struct inside `f` is the convention of the tests that use it." gives 「核は`Send`でないので、`R: Send`は核を結果として返すことを断る。`f`が捕らえた場所に核を書き出すことは断らず、核とそれを持つworkerの構造体を`f`の中で落とすのは、使うテストの決まりである。」
- Other new comments (tests, `detached` assertion, `Image` `SAFETY`, `returned`, seat choice) were drafted in English the same way; their texts are in the diff.

## Cached name-status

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
M crates/eml_sched/src/sequence.rs
M crates/eml_vm/tests/spawns.rs
M docs/implementation/architecture.md
M docs/implementation/testing.md
M docs/plans/2026-11-17-jit-tasks.md
M docs/spec/lir.md
M docs/spec/native.md
M docs/spec/runtime.md
M nix/crate-graph.sh
```

Files this round touched: `crates/eml_sched/src/sequence.rs`, `crates/eml_nrt/src/{run,exec,image,worker}.rs`, `crates/eml_nrt/tests/{end,services}.rs`, `crates/eml_native/src/jit.rs`, `crates/eml_native/tests/{machine,placement,run}.rs`, `docs/spec/{native,runtime}.md`, `docs/implementation/testing.md`.

## Tests added or renamed (this round)

New: `run::end::a_stop_bit_stop_names_the_lowest_worker_in_code`, `run::end::a_halt_on_a_stop_bit_names_the_lowest_worker_in_code`, `run::end::a_fault_row_writes_the_output_before_its_error`, `run::end::fatal::no_stop_with_a_kept_driver_reads_no_heap`, `run::end::fatal::no_stop_with_a_panicked_worker_reads_no_heap` (all `eml_nrt --lib`); `services::fatal::an_interrupt_in_a_separate_run_names_the_function` (`eml_nrt` integration); `run::a_run_after_the_driver_is_spent_is_separate`, `placement::enter_holds_no_reference_across_eml_enter` (`eml_native` integration). Changed (this unit's own): `run::end::fatal::a_kept_driver_leaks_every_heap` (a per-test drop counter in place of a static), `run::an_injected_driver_runs_one_merged_worker` (1 MiB), `machine::fatal::an_interrupt_during_the_run_names_the_function_at_its_safepoint` (separate seat), `placement::the_exec_file_takes_no_reference_to_the_owner` (more patterns). No expected value outside this unit's tests changed.

## Lines no local run covered

None new for macOS or Windows: the changed code is target-independent and the four cross clippy lines pass. `cargo test --workspace -q` (one process, finding 5's setting) was not run; the 1 MiB sizing removes the cause by construction.

## Deviations

- The flush of the "`None`, otherwise" row (see "first" above).
- `NativeMachine::seated` renamed to `make` (it no longer chooses a seat).
- The Miri filter adds `rows:: worker::` (the `with_core` users) to the brief's list; the count is the same 60 (the `run::end` settle tests are not in the filter).

## Open questions

- Should the settle tests in `run::end` join the Miri filter? They run `alloc_foreign` and drop heaps on one thread only; I left the filter as the brief named it.

## Processes

No cargo, nextest, rustc, Miri or test binary left (`pgrep -x cargo; pgrep -x cargo-nextest; pgrep -x rustc` empty). I stopped my waiting loops: several used `pgrep -f` on a pattern in their own command line and would never end, and I killed them by PID.
