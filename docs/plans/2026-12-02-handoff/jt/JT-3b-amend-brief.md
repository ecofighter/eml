# JT-3b: the amendment after the native gate failed

Read `/home/arakaki/Projects/eml/.git/nc-keep/jt/unit-brief-common.md` (its rules apply whole). State: branch `plan/jit-tasks`; HEAD is JT-3b's commit `Run native code on the scheduler's run sequence`, re-applied on top of `Reserve a page's block list before filling it`; nothing of this is pushed. Your changes go on top of HEAD in the working tree, staged (`git add -A`), NOT committed: the Steward amends the unpushed commit with them after review. A plan file may already be staged by the Steward (`docs/plans/2026-11-17-jit-tasks.md`): do not edit or unstage it.

Why: the native bench gate failed on this unit. Two causes were found; one is fixed by the commit below HEAD (in `eml_rt`); the other is yours (item 1). The project's Architect ruled both items below (the plan as staged: 5.3 H-1's rule on the seats and the stack; 5.3 H-6's flush rule); implement them exactly; on a soundness doubt, stop and report.

## 1. The stack query is lazy in the separate seat

Today `eml_nrt::run` calls `stack::caller()` once per run before `sequence::run`, on the calling thread. On the process's first thread glibc's `pthread_getattr_np` reads `/proc/self/maps`: about 129,000 instructions on every run, for a value that in the separate seat only places the main worker's limit, and the main worker runs code only for a pinned task (which native code cannot start yet).

The rule (H-1, verbatim): "In the merged seat the calling thread is worker 0: `eml_nrt::run` measures the calling thread's stack before it calls `sequence::run`, gives that worker its limit from the measured pair, and refuses a too-small thread. In the separate seat the calling thread is the main worker, which runs code only for a pinned task: its limit is the one under which no code runs until it opens its first item, where it measures its own thread once and takes its limit from that pair; a too-small thread is then SC-4's error at that pinned start. A run that starts no pinned task never measures."

In this commit:
- Merged seat: unchanged (measure before `sequence::run`; "too small" refuses the run).
- Separate seat: `eml_nrt::run` measures nothing at the start and passes no pair; `NativeWorkers::limit` for `Place::Main` is the placeholder limit under which no code runs (today's value for an unmeasurable thread: every safepoint goes to the cold path). The measurement at the main worker's first item is a later unit's work (the main worker opens no item in this commit: say what the main worker's `enter` does today if it were asked to open an item with the placeholder, and make sure that answer is an error and never code running under a limit that was not measured).
- Soundness to state in your report: no code can run on the main worker before a measured limit is set (which line guarantees it); the merged path is untouched.
- Tests: a test that a separate run never calls the query is not expressible without a hook (do not add one); the existing H-1 tests stay; if `run::a_merged_run_takes_its_limit_from_the_calling_thread` or the stack tests of `eml_nrt/tests/run.rs` pinned the eager query in the separate seat, adapt only what the rule changes and list it. Show by reading (and by `valgrind`-free reasoning) that `caller` has no caller on the separate path; the bench gate measures the result.
- Docs: docs/spec/native.md 「安全点」 and 「実行の始めと終わり」 say when the calling thread is measured (merged: before the run; separate: at the main worker's first item; a run without a pinned task never measures).

## 2. The run flushes its host once at every end

Today `settle` flushes through each `Ctx` it drops, and only on rows with a recorded stop and no kept driver; a run that ends with a kept driver, or with "no stop but not every worker ended cleanly", writes nothing, and what the program printed is lost. `Ctx::flush` is only `host_flush(&self.host)`: it holds no output of its own (`crates/eml_rt/src/heap/ctx/io.rs`).

The rule (H-6): "`eml_nrt::run` flushes its host once at every end of a run, through the `HostRef` it owns, after `settle` has decided the result and whatever the row (success, any stop, a kept driver, a panicked worker, 'not every worker clean'); a flush error is the run's error only on the success row. No heap and no `Ctx` is read for it."

- `settle` no longer flushes through any `Ctx` on the rows other than success; the success row's own end stays as it is where it needs the heaps (reclaim, `Engine::end`), and its flush error is still the run's error. If the success row's flush today goes through a `Ctx`, make it the same one host flush, with the error kept: one place that flushes, after `settle`.
- The host flush happens exactly once per run, on every row, and never touches a `Ctx` or a heap; a panicked worker's `Ctx` is never used (P-6 stays: the `Foreign` destructor count).
- Tests (red first): the two cases of the row "`None`, otherwise" (`stop: None` with one `driver_kept`; `stop: None` with one `ran: Err(Halt::Panicked)`) now expect exactly ONE host flush (and still the internal error, no heap reclaimed or checked, no `Foreign` destructor run); a kept-driver row with a stop: one host flush; `a_fault_row_writes_the_output_before_its_error` stays true; `end::fatal::an_entry_panic_reads_nothing` and `end::fatal::a_panicked_workers_output_is_written_by_another_flush`: adapt their flush expectations to "one host flush by the run" (rename the second if its name no longer says what happens, keeping what it pins: the buffered output is written and no `Foreign` destructor of the panicked heap runs). Show the mutants "no flush on the kept-driver row" and "the flush goes through a panicked worker's `Ctx`" (the second must be killed without executing undefined behaviour: by the placement of the call, or by a count on a stand-in).
- Docs: docs/spec/native.md's flush paragraph becomes: the run flushes its host at every end; a flush error is reported only when the run otherwise succeeded; a panicked worker's `Ctx` is never used. The table's rows say "no heap reclaimed or checked, no `Ctx` used".

## Also (three wording nits of the last review, since you edit the same paragraphs)

In docs/spec/native.md: 「誤りを返す前に」 in the flush paragraph does not fit the exit row (reword with item 2); 「worker 0がコードの中にいたか」 says "whether a worker was in code". In the test host `Buffered`, the `lock().unwrap()` inside an `extern "C"` thunk: leave it unless a poisoned lock is reachable; say which.

## Stops

A change needed outside `crates/eml_nrt`, `crates/eml_native` (tests), the docs named; any expected value or snapshot changing other than this unit's own tests; `crates/eml_sched/src` or `crates/eml_rt` changing; a soundness doubt.

## Completion

Through the wrappers, one at a time: the common list with the full `cargo nextest run --no-fail-fast`; `cargo nextest run -p eml_cli --test integration -E 'test(ui::)'` (no snapshot change); Miri on `eml_nrt`'s lib in both models (filter `entries:: census:: constants:: stack:: exec:: rows:: worker::`); ASAN-nrt, ASAN-native; TSAN-sched, TSAN-nrt; the four cross lines (`gates.md`); the 2,000-run stress of every multi-threaded test you changed. Do NOT run the bench scripts. `git add -A`; `git --no-pager diff --no-ext-diff --cached --stat | cat`.

Report to `/home/arakaki/Projects/eml/.git/nc-keep/jt/JT-3b-amend-report.md`; when written and no cargo process is left, create `/home/arakaki/Projects/eml/.git/nc-keep/jt/JT-3b-amend-report.done`.
