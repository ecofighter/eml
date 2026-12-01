# jit-tasks log (one row per step)

| When | Step | What |
|---|---|---|
| 2026-12-02 | start | amendment set applied; JT-1 part 1 started on plan/jit-tasks from f1f843d2 |

## Baseline (JT-1)

Tree: `plan/jit-tasks` at f1f843d2 with JT-1's staged changes (parts 1 to 3: the two pins in `crates/eml_native/tests/{placement, rc}.rs` and the docs/plans edits), i.e. after the test additions. Machine: this machine (Linux, WSL2, x86_64, 24 cores). All through `dev.sh` / `dev-miri.sh`, one cargo process at a time. Raw output: `work/p3/{full, timing, miri-sp, miri-sp2, miri-tb}.log`.

| What | Result |
|---|---|
| `cargo nextest run --no-fail-fast` (the stage's reference full run) | exit 0; `Summary [ 15.674s] 5593 tests run: 5593 passed (1 slow), 45 skipped`; wall 53.1 s (`time`, warm build; 2026-12-02 00:59:22 to 01:00:16 +09:00). The slow one: `eml_native::integration rows::every_inline_row_agrees_with_its_shared_function` (>2 s under the parallel run; 1 s rule is measured at `-j 1`, below) |
| `cargo nextest run --profile timing -j 1 --no-fail-fast` (whole workspace) | exit 0; `Summary [ 72.894s] 5593 tests run: 5593 passed, 45 skipped`; wall 73.2 s (01:00:39 to 01:01:53 +09:00); failures: none; no test terminated by the profile's 2 s limit. Slowest: `eml_cli ui::run_native_checked` 2.604 s, `ui::run` 2.312 s, `ui::run_native` 2.094 s (directory tests: 1 s per file, 5 s in all), then `repl::transcripts` 0.701 s, `eml_core_ir lowering::every_program_lowers_to_the_same_text` 0.604 s |
| `integration__ui__run_native.snap` | `accepted 492`, `skipped 5`, `rejected 148` (`async row 123`, `par 25`), `unlowered 27` (`AsyncJobCell`, `ChanToCell`, `TlsPushTls`, `TlsPushEof`, `TlsPullTls`, `TlsWritePlain`, `TlsReadPlain`, `TlsStatus`, `TlsErrorMessage`, `TlsSendCloseNotify`, `TlsLineReady`, `TlsTakeLine`, `GuiCloseUi`, `GuiBeginWindowRaw`, `GuiBeginGridRaw`, `GuiEndRaw`, `GuiNextCellRaw`, `GuiCreateRaw`, `GuiAddItemRaw`, `GuiSetTextRaw`, `GuiSetIntRaw`, `GuiCloseWindowRaw`, `GuiOpenWindowsRaw`, `GuiFlushRaw`, `GuiPollRaw`, `GuiEventIntRaw`, `GuiEventTextRaw`) |
| `integration__ui__run_fail_native.snap` | `accepted 47`, `checked only 0`, `skipped 2`, `rejected 35` (`async row 34`, `par 1`) |
| Miri `cargo miri test -p eml_nrt --lib -- entries:: census:: constants::`, `MIRIFLAGS=-Zmiri-strict-provenance` | 59 passed, 6 filtered out; `user` 9.307 s (real 9.440 s) on a warm build; the first run, which compiled, took `user` 45.342 s |
| the same, `MIRIFLAGS="-Zmiri-strict-provenance -Zmiri-tree-borrows"` | 59 passed, 6 filtered out; `user` 12.075 s (real 12.256 s) |
| bench tables | JT-1b's; nothing of `bench/` run here |
| 2026-12-02 | JT-1 | committed 7ec4d345 `Start jit-tasks`; pushed; CI run 46693891755 dispatched; PR #41 closed unmerged (branch kept); full run here: 5593 passed / 45 skipped, about 53 s wall; timing -j 1: 73 s, no failure |
| 2026-12-02 | probe | ASAN-nrt, TSAN-sched, X-win, X-linux, X-arm, V-steps all exit 0 on this machine (jt/probe-gates.md) |
| 2026-12-02 | JT-1b | committed 3033068c `Measure instructions with valgrind on Linux`; dry run of rt-gate (225 s, rc 0) and native-gate (747 s, rc 0) with the commit on both sides; pushed; CI run 46713497677 dispatched. **B for the bench gates = 3033068c.** native gate: about 40 min a unit, about 14.1 h over the stage |
