# JT-3b: the run flushes its host once at every end

Read `/home/arakaki/Projects/eml/.git/nc-keep/jt/unit-brief-common.md` (its rules apply whole). State: branch `plan/jit-tasks`; HEAD is JT-3b's commit `Run native code on the scheduler's run sequence`, re-applied on top of three small commits (`Reserve a page's block list before filling it`, `Keep the pin path live in the runtime benches`, `Let a HostRef flush its host`); nothing is pushed. `docs/plans/2026-11-17-jit-tasks.md` may be staged by the Steward: do not edit or unstage it. Your changes go on top of HEAD, staged (`git add -A`), NOT committed.

Read: the plan's 5.3 H-6 as staged (the flush rule, the table, the tests); the earlier amendment brief `/home/arakaki/Projects/eml/.git/nc-keep/jt/JT-3b-amend-brief.md`, item 2 and the three wording nits (item 1, the lazy stack query, is already in HEAD: do not redo it); `HostRef::flush` in `crates/eml_rt/src/host.rs` (new: verified code over `host_flush`; a safe method); `crates/eml_nrt/src/run.rs` (`run`, `settle`, where `Ctx::flush` is called today).

## The rule (the project Architect's; implement it exactly)

`eml_nrt::run` flushes its host once at every end of a run, through the `HostRef` it owns (`HostRef::flush`), after `settle` has decided the result and whatever the row: success, any stop, a kept driver, a panicked worker, "no stop but not every worker ended cleanly". On the success row the flush is where the code flushes now in the order of the run's end and its error is the run's error (as the VM's is); on every other row its error is ignored (the run's own error stands). No `Ctx` is used for a flush on any row: the per-`Ctx` flushes of the committed code go. No heap is read for it. A panicked worker's `Ctx` is never used (P-6).

Caller obligations of `HostRef::flush` that the run must meet (from its Fable review): it is called after the workers have stopped (after `sequence::run` returned: every thread joined), and never from inside a `Host` method.

If the success row today needs a `Ctx::flush` at a particular point for ordering against the end checks (for example output before a leak report), keep the ORDER the output and the errors appear in exactly as it is for every existing test, but make the flush the one host flush; if you cannot keep every existing expectation with one flush, stop and report.

## Tests (red first: write or adapt the tests, show them fail on HEAD's code, then change the code)

- The two `settle` cases of the row "`None`, otherwise" (`stop: None` with one `driver_kept`; `stop: None` with one `ran: Err(Halt::Panicked)`) expect exactly ONE host flush, and still: the internal error, no heap reclaimed or checked, no `Foreign` destructor run.
- New: a kept-driver row with a recorded stop: the buffered output is written (one host flush), every `Retired` leaked, no `Foreign` destructor run.
- New: the all-panicked row: a merged run whose one worker's entry panicked after buffering output: the buffered output is written by the run's flush; no `Foreign` destructor of that heap runs; the error is `a runtime entry panicked`.
- `end::fatal::an_entry_panic_reads_nothing` and the separate-seat case `end::fatal::a_panicked_workers_output_is_written_by_another_flush`: adapt to "one host flush by the run, no `Ctx` used" (rename the second for what it now pins, keeping its assertions: the output is written, zero `Foreign` drops).
- `a_fault_row_writes_the_output_before_its_error` stays true.
- Mutants, each shown killed and none executing undefined behaviour: "no flush on the kept-driver row"; "no flush on the all-panicked row"; "two flushes on the success row"; "a flush error on a stop row replaces the run's error".
- If `settle` is a pure function over `Retired` values and the flush moves to `run`, the tests that counted flushes inside `settle` move to where the flush is observable (a stand-in run with a counting host); say what moved.

## Docs (Japanese; the common rule)

docs/spec/native.md 「実行の始めと終わり」: the flush rule is one sentence, from this `EN:` text: "The run flushes its host once at every end; a flush error is the run's error only when the run otherwise succeeded; a panicked worker's `Ctx` is never used." The table's rows say "no heap reclaimed or checked, no `Ctx` used" where they said what was flushed. The three wording nits: 「誤りを返す前に」 does not fit the exit row (it goes with the rewrite); 「worker 0がコードの中にいたか」 becomes "whether a worker was in code"; nothing for the test host's `lock().unwrap()` (a poisoned lock is not reachable). docs/spec/object-model.md 「出力のバッファ」 and docs/spec/vm.md: read their sentences on `Ctx::flush`; they describe the VM and `Ctx::flush` and stay true; add nothing there unless a sentence is false. If a docs sentence says a native run flushes through a `Ctx`, correct it.

## Stops

A change needed under `crates/eml_rt`, `crates/eml_sched/src` or `crates/eml_vm`; any expected value or snapshot changing other than this unit's own tests; a soundness doubt (for example a path on which the flush could run while a worker thread is still alive).

## Completion

Through the wrappers, one at a time: the common list with the full `cargo nextest run --no-fail-fast`; `cargo nextest run -p eml_cli --test integration -E 'test(ui::)'` (no snapshot change); Miri on `eml_nrt`'s lib in both models (filter `entries:: census:: constants:: stack:: exec:: rows:: worker::`); ASAN-nrt, ASAN-native; TSAN-sched, TSAN-nrt; the four cross lines (`/home/arakaki/Projects/eml/.git/nc-keep/jt/gates.md`); the 2,000-run stress of every multi-threaded test you changed or added. Do NOT run the bench scripts. `git add -A`; `git --no-pager diff --no-ext-diff --cached --stat | cat`.

Report to `/home/arakaki/Projects/eml/.git/nc-keep/jt/JT-3b-flush-report.md`; when written and no cargo process is left, create `/home/arakaki/Projects/eml/.git/nc-keep/jt/JT-3b-flush-report.done`.
