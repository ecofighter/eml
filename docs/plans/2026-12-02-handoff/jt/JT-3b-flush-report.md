# JT-3b flush: the run flushes its host once at every end (report)

## For the Architect / the user first

No stop. Two readings to confirm:

1. The worker's own flushes inside an item (`exec.rs`: `stop()` and the `Ended::Exit` arm call `(*ctx_of(this)).flush()` on the worker's thread before `Halt::Stopped`) are kept. They are not flushes at the end of the run; plan 5.3 H-6 keeps them ("After `Halt::Stopped`: the worker flushes its output") and native.md 「実行の始めと終わり」's 「書き出しの規則」 paragraph still describes them truly. "The per-`Ctx` flushes of the committed code go" is read as the flushes in `settle` and `finish`. All of those are gone.
2. native.md's one sentence says the flush error is the run's error 「成功の行でだけ」 ("only on the success row"), not "only when the run otherwise succeeded". On the success row the flush comes before the end check, as it did at HEAD, so a flush error wins over a leak report on that row. "Otherwise succeeded" would be slightly false in that case. The plan's own words ("a flush error is the run's error only on the success row") match the code.

Also: the table row now says 「`Ctx`を使わない」 (the Architect's "no `Ctx` used"). On that row `settle` still drops the `Ctx` of every worker that did not panic, as it did before; native.md's panic paragraph says so (「ほかのworkerのヒープは、すべてのスレッドをjoinした後で落とす」). "Used" means read or flushed.

## The change

- `settle(outcome, census, calling, n, host: &HostRef)`. `run` passes `&host`, the `HostRef` it owns, after `sequence::run` has returned. At that point every worker thread has joined, and the call is not inside a `Host` method. These are the caller obligations of `HostRef::flush`.
- Exactly one host flush per run, on every row, through `HostRef::flush`:
  - Success row (no stop, clean, no kept driver): inside `finish`, at the place where HEAD flushed (after every `reclaim`, before `check_finished`, the parked-fault check and `Engine::end`). `host.flush().map_err(|f| fault(f.into()))?`: the error is the run's error, as before.
  - Every other row (any stop, exit, kept driver, panicked worker, "not every worker clean"): `if !success { let _ = host.flush(); }`. It runs after `result` is decided and before the non-panicked `Ctx`s are dropped. The error is ignored.
- No `Ctx` and no heap are used for the flush. The per-`Ctx` flushes of `settle` (`ctx.flush()` per dropped `Ctx`, on stop rows only) and of `finish` (`r.ctx.flush()` per heap) are deleted. A panicked worker's `Ctx` is never touched (P-6 holds: the `Foreign` drop counts stay 0).
- No new `unsafe`. No change in `crates/eml_rt`, `crates/eml_sched/src` or `crates/eml_vm`. No `pub` item. No test hook.

## Red step (tests written first; `settle` got only the unused `_host` parameter, HEAD's behaviour otherwise)

`cargo nextest run -p eml_nrt -E 'test(/end::/)'`: 7 FAIL, 11 PASS.
- `run::end::fatal::no_stop_with_a_kept_driver_reads_no_heap`: left 0, right 1
- `run::end::fatal::no_stop_with_a_panicked_worker_reads_no_heap`: left 0, right 1
- `run::end::fatal::a_kept_driver_with_a_stop_writes_the_output`: left (0, []), right (1, "out\n")
- `run::end::the_success_row_flushes_the_host_once`: left (2, "out\n"), right (1, ...)
- `run::end::a_flush_error_is_the_runs_only_on_the_success_row`: flush count left 7, right 4
- `end::fatal::an_entry_panic_reads_nothing`: left 0, right 1
- `end::fatal::a_run_whose_every_worker_panicked_writes_its_output`: written left [], right "buffered\n"

After the change: all 129 `eml_nrt` tests pass.

## Mutants (each applied alone to `settle`; filter `end::`; all safe code, so no undefined behaviour is possible)

1. "No flush on the kept-driver row" (`if !success && !kept`): killed by `run::end::fatal::a_kept_driver_with_a_stop_writes_the_output` and `run::end::fatal::no_stop_with_a_kept_driver_reads_no_heap`.
2. "No flush on the all-panicked row" (`if !success && !retired.iter().all(|r| r.ran == Err(Halt::Panicked))`): killed by `end::fatal::a_run_whose_every_worker_panicked_writes_its_output` and `end::fatal::an_entry_panic_reads_nothing`.
3. "Two flushes on the success row" (the end flush unconditional): killed by `run::end::the_success_row_flushes_the_host_once` and `run::end::a_flush_error_is_the_runs_only_on_the_success_row`.
4. "A flush error on a stop row replaces the run's error" (`if let Err(f) = host.flush() { result = Err(fault(f.into())) }`): killed by `run::end::a_flush_error_is_the_runs_only_on_the_success_row`.

The amendment brief's other mutant ("the flush goes through a panicked worker's `Ctx`") cannot be written as before: no `Ctx` flush call remains in `settle` or `finish`.

The file was restored from a saved copy after each mutant, and `cmp` showed it identical.

## Tests

`crates/eml_nrt/src/run.rs`, module `end`:
- `settled(outcome, host)` now takes the host. The new `settled_three(outcome)` replaces the eight `settle(three(..), Census::Check, Place::Main, 2)` calls. Expectations unchanged.
- New test host `Counting`: it holds writes until `flush`, counts flushes, and with `fails` returns `the output is full`. It replaces `fatal::Flushes`.
- New `the_success_row_flushes_the_host_once`: success row gives Ok, 1 flush, "out\n" written. Success row with a leak in the peer gives `Leak([("Data",1)])`, 1 flush, "out\n" written.
- New `a_flush_error_is_the_runs_only_on_the_success_row`: success row gives `Err(fault(Extern(Output("the output is full"))))`. The Fault(Interrupted) row gives the interrupted error. The Halt row with a `DepthLimit` error gives that error. The Halt row with exit 3 gives `Ok(exit: Some(3))`. 4 flushes in all.
- `a_fault_row_writes_the_output_before_its_error`: unchanged assertions. The ctxs and `settle` now share one host, and the doc comment is reworded.
- New `fatal::a_kept_driver_with_a_stop_writes_the_output`: kept driver with `Cause::Fault(Driver(..))`. Gives that error, 1 flush, "out\n" written, 0 `Foreign` drops (every `Retired` leaked).
- `fatal::no_stop_with_a_kept_driver_reads_no_heap` and `fatal::no_stop_with_a_panicked_worker_reads_no_heap`: flushes 0 → 1. Still the internal error and 0 `Foreign` drops.
- `fatal::a_kept_driver_leaks_every_heap`: unchanged apart from the host argument.

`crates/eml_nrt/tests/end.rs` (module `end::fatal`):
- `an_entry_panic_reads_nothing` (merged): flushes 0 → 1. Error `a runtime entry panicked`, 0 drops, unchanged.
- Renamed `a_panicked_workers_output_is_written_by_another_flush` → `a_panicked_workers_output_is_written_by_the_runs_flush` (separate seat). Same assertions: "buffered\n" written, 0 drops, the error. Now also asserts 1 flush (`Buffered` counts flushes).
- New `a_run_whose_every_worker_panicked_writes_its_output` (merged, the only worker's entry panicked after buffering): error `a runtime entry panicked`, "buffered\n" written, 1 flush, 0 drops.
- `Buffered` gains a `flushes` counter. Its `lock().unwrap()` is left as is: no code panics while holding either lock, so a poisoned lock is not reachable.

Every UI test and `cli::` expectation is unchanged. No snapshot changed.

## Commands and results (all through the wrappers, one at a time)

- `D cargo build`: ok
- `D cargo nextest run --no-fail-fast` (full): exit 0, `5638 tests run: 5638 passed (1 slow), 45 skipped`, 15.3 s. The slow one is the existing `eml_native rows::every_inline_row_agrees_with_its_shared_function`.
- `D cargo clippy --all-targets -- -D warnings`: exit 0
- `D cargo fmt --check`: exit 0
- `D bash nix/crate-graph.sh --check`: exit 0
- surface/citations: `8 tests run: 8 passed`
- `git status --porcelain | grep '\.snap'`: nothing
- UI: `D cargo nextest run -p eml_cli --test integration -E 'test(ui::)'`: `55 tests run: 55 passed`, no snapshot change
- timing: `D cargo nextest run --profile timing -j 1 -p eml_nrt`: `129 passed`, 0.34 s
- Miri, filter `entries:: census:: constants:: stack:: exec:: rows:: worker::`:
  - strict-provenance: `60 passed; 2 ignored`, user 13.2 s
  - strict-provenance + tree-borrows: `60 passed; 2 ignored`, user 12.8 s
- Miri extra (`run::end::`, where the changed tests live):
  - both models with `--skip fatal::`: 7 passed, clean.
  - Without the skip: 11 passed and no undefined behaviour. Miri then reports the intended leaks of the `fatal::` tests, which leak heaps on purpose (the reason LSan jobs skip `fatal::`). Exit 1 for that reason only.
- ASAN-nrt: exit 0 (75 + 19 passed). ASAN-native: exit 0 (231 + 5 passed, 1 ignored).
- TSAN-sched: exit 0 (254 passed). TSAN-nrt: exit 0 (38 passed, `fatal::` included).
- Cross: X-win, X-linux, X-arm, X-mac: exit 0 each.
- Stress: `D cargo nextest run -p eml_nrt --test integration -E 'test(/^end::fatal::/)' --stress-count 2000` (the five tests, including the three changed or added multi-threaded run tests): `2000/2000 stress run iterations: 2000 passed`.
- `bash .git/nc-keep/sc/ja-space.sh`: no output.
- Not run: the bench scripts (as told).

## Japanese (written under the natural-japanese skill, loaded by reading SKILL.md in full; lint `ja-lint.sh` on all new sentences: one `low_burstiness` note on the collection of separate sentences, left; paragraph check: one fix, 「合流」 → 「join」 to match the docs' word)

docs/spec/native.md:
- EN: "The run flushes its host once at every end; a flush error is the run's error only on the success row; a panicked worker's `Ctx` is never used." → 「runはどの終わり方でもHostを1回だけ書き出し、書き出しの誤りは成功の行でだけrunの誤りになり、エントリがpanicしたworkerの`Ctx`は使わない。」 This replaces the whole old flush paragraph.
- Table row 2, EN "no heap reclaimed or checked, no `Ctx` used" → 「どのヒープでも解放を取り込まず、確かめず、`Ctx`を使わない」
- End-check order, EN "flushes the host once (`HostRef::flush`; its error is that fault), and on every heap `check_finished` …" → 「Hostを1回書き出し (`HostRef::flush`。誤りはそのfaultになる)、どのヒープでも`check_finished` …」
- Nit, EN "whether a worker was in code" → 「ビットを読んだときにworkerがコードの中にいたかは」. Nit 「誤りを返す前に」: gone with the rewrite.

docs/implementation/testing.md (the sentence on `an_entry_panic_reads_nothing` had become false):
- EN "checks by counts that the run flushes the host once without using that worker's `Ctx`, and runs no destructor of a `Foreign` object in its heap" → 「runがその`Ctx`を使わずにHostを1回だけ書き出し、そのヒープの`Foreign`の物体の破棄処理を走らせないことを数で確かめる」

Code comments (`run.rs`):
- `settle` doc, EN "Whatever the row, it flushes `host` once and uses neither a `Ctx` nor a heap for it. The success row flushes after reclaiming, before the end check, and its error is the run's. The other rows flush after the result is decided, before dropping the `Ctx`s, and drop the error. It is called after `sequence::run` returned, that is after every worker thread joined, and not inside a `Host` method." → 「どの行でも`host`を1回だけ書き出し、それに`Ctx`もヒープも使わない。成功の行は取り込みの後、終わりの検査の前に書き出し、その誤りがrunの誤りになる。ほかの行は結果を決めた後、`Ctx`を落とす前に書き出し、その誤りは捨てる。呼ぶのは`sequence::run`が戻った後、つまりどのworkerのスレッドもjoinした後で、`Host`のメソッドの中ではない。」
- EN "The run's error or exit code stands, so the flush error is dropped." → 「runの誤りか終了コードが残るので、書き出しの誤りは捨てる」
- `finish` doc: 「出力を書き出し」 → 「`host`を書き出し」 ("flushes `host`")

Test doc comments (EN → JA):
- "Even a run that ends on a stop the loop recorded flushes the host's held output before returning its error." → 「ループが記録した止まりで終わるrunでも、hostがまとめて持つ出力を、誤りを返す前に書き出す。」
- "A host that holds writes until `flush` and counts flushes; with `fails`, `flush` writes nothing and returns an error." → 「書いたものを`flush`まで持ち、`flush`の回数を数えるhost。`fails`なら、`flush`は何も書かずに誤りを返す。」
- "The success row flushes the host once, before the end check; the output is written even when the check reports a leak." → 「成功の行は、終わりの検査の前にhostを1回だけ書き出す。検査が漏れを報告するときも、出力は書かれる。」
- "A flush error is the run's error only on the success row; on the other rows the run's own error or exit code stands." → 「書き出しの誤りがrunの誤りになるのは、成功の行だけである。ほかの行では、run自身の誤りか終了コードが残る。」
- "A run with a kept driver ends as its stop says and leaks every heap, but writes the host's held output with one flush." → 「driverを残したworkerがあるrunは、止まりのとおりに終わってどのヒープも漏らすが、hostがまとめて持つ出力は1回の書き出しで書く。」
- Unclean rows: "… checks and drops no heap; the host is flushed once." → 「… どのヒープも確かめず、落とさない。hostは1回だけ書き出す。」 (and the panicked variant)
- `an_entry_panic_reads_nothing`: "… its `Ctx` is not used and its heap not dropped …; the run flushes the host once." → 「その`Ctx`は使わず、ヒープを落とさないので、…。runはhostを1回だけ書き出す。」
- Separate seat: "… output the worker wrote and the host holds is written when the run flushes the host once." → 「そのworkerが書いてhostがまとめて持つ出力は、runがhostを1回書き出すときに書かれる。」
- Merged all-panicked: "Even when the only worker of a merged run panics in an entry, the output it wrote … is written by the run's one flush; no `Foreign` destructor of its heap runs." → 「合わせた席でただ1つのworkerのエントリがpanicしても、…runがhostを1回書き出すときに書かれる。そのヒープの`Foreign`の破棄処理は走らない。」
- Helpers: 「分かれた席の1つのworkerのrunを、`host`の上で終える。」 ("ends a separate-seat one-worker run on `host`"); 「2つのworkerとメインのworkerのrunを、捨てるhostの上で終える。」 ("ends a run of two workers and the main worker on a discarding host"); `kept`: 「driverを残したworkerがあるrunを、`counting`の上で組む。止まりは`stop`で、どのヒープにも`Foreign`の物体を1つ残す。」
- `tests/end.rs` header: 「止まりのある行の書き出し」 → 「hostの書き出し」 ("the host's flush happens only inside `settle`")

## Files (staged; `docs/plans/2026-11-17-jit-tasks.md` is the Steward's, untouched)

```
 crates/eml_nrt/src/run.rs          | 305 +++++++++++++++++++++++++++----------
 crates/eml_nrt/tests/end.rs        |  35 +++--
 docs/implementation/testing.md     |   2 +-
 docs/plans/2026-11-17-jit-tasks.md |   6 +-   (Steward's)
 docs/spec/native.md                |   8 +-
```

## Deviations

- docs/implementation/testing.md was edited, outside the brief's named docs: its sentence on `an_entry_panic_reads_nothing` ("runが何も書き出さず") had become false.
- native.md's sentence says 「成功の行でだけ」 (see item 2 above).

## Lines no local run covered

None specific to this change: the code is platform-independent and all four cross clippy lines pass. Windows and macOS run it only in CI.

## Open questions

The two readings at the top.

## Processes

No background task or cargo, nextest or rustc process is left (`pgrep` printed nothing).
