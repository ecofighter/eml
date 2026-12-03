# JT-3b: report of the second fix round (F1 to F6)

## For the Architect or the user

Nothing. No stop: tests, comments and docs only, with no production behaviour change. `crates/eml_sched/src` is as staged: comment lines only, the one doc comment. `crates/eml_vm` has no change. Everything is staged and nothing is committed. The plan file was not touched.

## Per finding

- **F1.** In docs/spec/native.md 「実行の始めと終わり」:
  - The 書き出しの規則 sentence now says the item of a worker whose entry panicked does not flush, since it does not use that `Ctx`.
  - The paragraph after the `driver_kept` paragraph was rewritten from the EN draft below.
  - New test `end::fatal::a_panicked_workers_output_is_written_by_another_flush` (`crates/eml_nrt/tests/end.rs`). The stand-in harness could build it without a hook. A `Buffered` host holds what is written until `flush` and moves it to `written` on `flush`. The thunk `print_and_panic` runs `println`s "buffered" through its own `Ctx` (no flush), then calls `leave_a_foreign_and_panic` (one `Counted` `Foreign`, then the panicking entry). It runs in `Seat::Separate`, and the test asserts three things:
    - the run's error is `a runtime entry panicked`;
    - `written == b"buffered\n"` (the only `Ctx` left to flush is the main worker's);
    - `DROPS == 0`.
  - Mutant (applied to `src/run.rs`, run, restored, `cmp` same): `flush = stop.is_some() && !kept && retired.iter().all(|r| r.ran != Err(Halt::Panicked))`. The new test fails (`left: []`), and every other `end::` test passes.
- **F2.** Cases added in `crates/eml_nrt/src/run.rs`, module `end`:
  - `a_stop_bit_stop_names_the_lowest_worker_in_code`:
    - first stop `Fault(Interrupted)`, with worker 0 on `Terminated` (f) and worker 1 on `Interrupted` (g): reports g;
    - first stop `Fault(Terminated)`, with worker 0 on `Interrupted` and worker 1 with no error: reports the `<native code>` `Terminated`;
    - first stop `Fault(MemoryLimit)`, with worker 0 on `Interrupted` and worker 1 on `Extern(Fault::Stopped(MemoryLimit))`: reports g's `Extern` error.
  - `a_halt_on_a_stop_bit_names_the_lowest_worker_in_code`: a Halt by worker 1 on `Terminated`, with worker 0 on `Interrupted`, reports g.
  - Mutant "the `== Some(stop)` comparison dropped in `lowest`" (`.filter(|r| r.error.as_ref().and_then(stop_bit).is_some())`): applied to `src/`, run, restored (`cmp` same). Both tests FAIL:
    - `a_stop_bit_stop_names_the_lowest_worker_in_code` at its first new assert: left `Stopped(Terminated)` "f", right `Stopped(Interrupted)` "g";
    - `a_halt_on_a_stop_bit_names_the_lowest_worker_in_code` at its new assert: left `Interrupted` "f", right `Terminated` "g".
    - The other `end::` tests pass. By reading, each of the other new asserts also differs under the mutant: it picks f's other-bit error.
- **F3.** `crates/eml_nrt/tests/services.rs`:
  - A `Done<'a>(&'a AtomicBool)` guard sets `done` in `Drop`. It is bound inside the scope closure before the run, so `done` is set on every exit path, a panic included.
  - The latch pointer is passed as `(&raw const started).expose_provenance() as u64` and rebuilt with `std::ptr::with_exposed_provenance::<AtomicBool>(..)`.
  - The header's two `.md の` spaces were removed in the same edit.
- **F4.** The `with_driver` doc (`crates/eml_native/src/jit.rs`) and step 2 of native.md 「実行の始めと終わり」 now say that a refused run still takes the driver. A comment on `run::a_run_after_the_driver_is_spent_is_separate` (`crates/eml_native/tests/run.rs`) names that reliance.
- **F5.** native.md:
  - 「実行の始めと終わり」: the schedule-independence sentence now holds given the same workers stopped in code on that stop. It also names what stays schedule-dependent: which stop is first when two bits are raised together, and whether worker 0 was in code when the bit was read.
  - 「安全点」: the naming sentence keeps 「同じ止まりで」, says "the error" of that worker, and says it names `<native code>` in the `Extern` form.
- **F6.** Removed the space between a `docs/` path and `の` in the comments this unit adds:
  - `crates/eml_nrt/src/run.rs:1-2, 152, 192`;
  - `crates/eml_nrt/src/exec.rs:185, 192`;
  - `crates/eml_nrt/tests/services.rs:2-3`.

  `crates/eml_nrt/src/services.rs:22` also has `native.md の`, but that line is not in this unit's diff, so I left it.

## Commands (through the wrappers, one at a time, after `git add -A`)

- `cargo build`: exit 0.
- `cargo nextest run --no-fail-fast` (full): exit 0. 5632 tests run: 5632 passed (1 slow, `rows::every_inline_row_agrees_with_its_shared_function`, as before), 45 skipped.
- `cargo clippy --all-targets -- -D warnings`: exit 0.
- `cargo fmt --check`: exit 0, no output.
- `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`: 8 passed.
- `cargo nextest run --profile timing -j 1 -p eml_nrt`: 125 passed.
- Stress, 2,000 runs each, one process per run (`.git/nc-keep/jt/work/stress.sh` over the built integration binary), of `services::fatal::an_interrupt_in_a_separate_run_names_the_function` and the new multi-threaded `end::fatal::a_panicked_workers_output_is_written_by_another_flush`: `runs=2000 tests=2 failures=0`.
- TSAN-nrt: exit 0, 37 passed.
- ASAN-nrt: exit 0. The lib run had 73 passed and 15 filtered out; the integration run had 19 passed and 18 filtered out (the `fatal::` tests are skipped by the gate line).
- `git status --porcelain | grep '\.snap'`: no output.
- `git diff --stat -- crates` after `git add -A`: empty. `git diff --cached -U0 -- crates/eml_sched/src`: comment lines only (5 added, 1 changed).
- `ja-space.sh`: prints one line, the `eml_sched` line of docs/implementation/architecture.md. That paragraph is staged from earlier in the unit, not this round; its spaces are before ASCII parentheses (`(cells.rs)` and so on). This round edited no line in it.
- `git diff --cached --name-status`: 41 files. Against the index at the start, the per-file diff differs only in `crates/eml_native/src/jit.rs`, `crates/eml_native/tests/run.rs`, `crates/eml_nrt/src/exec.rs`, `crates/eml_nrt/src/run.rs`, `crates/eml_nrt/tests/end.rs`, `crates/eml_nrt/tests/services.rs` and `docs/spec/native.md` (checked by script).

## Japanese

I followed the natural-japanese skill: I read its SKILL.md in full, with no PLaMo. ja-lint on the comments (scratch file) reports only `low_burstiness`; I left it, since that check alone is no reason to change a sentence. On native.md the new lines get one `wago_nominalization` (L182, 「終わりの確かめ」), which I left because it is the document's existing term. The sentences, each with its English draft:

- 「エントリがpanicしたworkerの項は、その`Ctx`を使わないので書き出さない。」 EN: The item of a worker whose entry panicked does not flush, since it does not use that `Ctx`.
- 「止まりを記録したrunの終わりは、誤りを返す前に、落とす`Ctx`をどれも書き出し、書き出しの誤りは捨てる。エントリがpanicしたworkerの`Ctx`は使わない。driverが保留を残したrunと、止まりがなく、きれいに終わらなかったrunは、何も書き出さない。成功の行は、終わりの確かめの中で書き出す。書き出しはrunに1つのHostへ行き、ヒープを読まない。だから、panicしたworkerが書いてHostがまとめて持つ出力も、ほかのworkerの`Ctx`を書き出すときに書かれる。」 EN: At the end of a run with a recorded stop, the run flushes through each `Ctx` it drops before returning the error, ignoring a flush error. It never uses the `Ctx` of a worker whose entry panicked, and it flushes nothing when a driver kept operations or when the run ended with no stop but not every worker ended cleanly. A successful row flushes within the end checks. A flush goes to the run's one Host and reads no heap, so output that a panicked worker had buffered is still written when another worker's `Ctx` is flushed.
- 「…どのループかworkerが先に記録するかはスケジュールで決まる。その止まりでコードの中で止まったworkerが同じなら、報告する誤りはそれによらない。2つのビットが一緒に立ったときにどちらの止まりが先になるかと、ビットを読んだときにworker 0がコードの中にいたかは、スケジュールで決まる。」 EN: …which loop or worker records first is decided by the schedule. Given the same workers stopped in code on that stop, the reported error does not depend on it. Which stop comes first when two bits are raised together, and whether worker 0 was in code when it read the bit, are decided by the schedule.
- 「…runの誤りは、同じ止まりでコードの中で止まったworkerのうち番号のいちばん小さいものの誤りである (「実行の始めと終わり」)。その誤りは関数を名指すが、そのworkerが実行系のエントリの中でビットに当たった`Extern`の形なら、`<native code>`を名指す。」 EN: …the run's error is the error of the lowest-numbered worker that stopped in code on the same stop. That error names the function, but in the `Extern` form, where that worker met the bit inside a runtime entry, it names `<native code>`.
- 「こうして断られたrunもdriverを持っていくので、その後のrunは分かれた席で流れる。」 EN: A run refused this way still takes the driver, so the runs after it are separate.
- `with_driver`: 「driverを持っていったrunの後のrunは、そのrunが断られたとき (呼ぶスレッドが小さすぎるか、workerが2つ以上のとき) も、設定の時計で、分かれた席で流れる。」 EN: The runs after the run that took the driver run on the configured clock in the separate seat, also when that run was refused (a calling thread too small, or two or more workers).
- The test comment: 「最初のrunは呼ぶスレッドが小さいので断られるが、それでもdriverを持っていく。このテストはそれに頼る。」 EN: The first run is refused for the small calling thread but still takes the driver; this test relies on that.
- `services.rs`: 「runがpanicで抜けたときも、割り込みを待つスレッドを終わらせる。そうしなければ、失敗は終わらない`thread::scope`として現れる」 EN: Also when the run leaves by a panic, end the thread waiting to interrupt; otherwise a failure shows as a `thread::scope` that never ends.
- 「落とすときに、持っている`AtomicBool`を立てる。」 EN: When dropped, sets the `AtomicBool` it holds.
- `run.rs` tests:
  - 「割り込みと終了の求めが一緒に立っても、ほかのビットで止まったworkerは、番号が小さくても名指さない」 EN: Even when an interrupt and a termination request are raised together, a worker stopped on the other bit is not named, even with a lower number.
  - 「確保量の上限も同じである」 EN: The memory limit is the same.
  - 「ほかのビットで止まったworkerは、番号が小さくても名指さない」 EN: A worker stopped on the other bit is not named, even with a lower number.
- `end.rs`:
  - 「書いたものを`flush`まで持ち、`flush`で書いたものの列に移すhost。」 EN: A host that holds what is written until `flush` and moves it to the written list on `flush`.
  - 「1行を書き、書き出さずに、`Foreign`の物体を残してpanicするエントリを呼ぶ。」 EN: Writes one line, without flushing, then calls the entry that leaves a `Foreign` and panics.
  - SAFETY 「runの`eml_enter`の中で、作った文字列の参照は`println`に渡す」 EN: Inside the run's `eml_enter`; the reference of the string it makes goes to `println`.
  - 「分かれた席でも、panicしたworkerの`Ctx`は読まず、そのヒープの`Foreign`の破棄処理は走らない。hostはrunに1つなので、そのworkerが書いてhostがまとめて持つ出力は、メインのworkerの`Ctx`を書き出すときに書かれる」 EN: In the separate seat too, the panicked worker's `Ctx` is not read and no `Foreign` destructor of its heap runs. The host is one per run, so the output that worker wrote and the host holds is written when the main worker's `Ctx` is flushed.

## New `unsafe` blocks

There is one, in the test thunk `print_and_panic` (`end.rs`). Its SAFETY comment: inside the run's `eml_enter` (the contract of `heap_mut` and `println` the stand-ins already rely on); the string reference is handed to `println`, which takes and releases it.

## Lines no local run covered

None. Everything is Linux-runnable test, comment and doc code.

## Processes

No background task and no cargo, nextest or rustc process is left (`pgrep` prints nothing).
