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
| 2026-12-02 | tooling | committed and pushed `Check macOS code from Linux` (11a5f318); plan amendments S-26..S-29 staged for JT-2's commit; JT-2 implementer started |
| 2026-12-02 | fix | `Fix the stated budgets and sizes against the present tables (JT-1b review)` 6aac4481 pushed; S-30 applied; JT-2 implementer restarted |
| 2026-12-02 | JT-2 | committed 5a5cbee4 `Split the root entry at its wait` (three Fable passes, no soundness finding); pushed; CI run 46772803572 dispatched; unit commits 3 of 26 |
| 2026-12-02 | JT-3a | committed 403a6d05 `Prepare the native run for the scheduler`; pushed; CI dispatched; JT-2 CI 46772803572 success; unit commits 4 of 26 |
| 2026-12-02 | CI | JT-3a run 46777687701: success on every job, incl. test (macos-15), test (windows-2025), asan (aarch64-apple-darwin): the macOS and Windows arms of stack.rs ran in CI. JT-3b may be committed on top |
| 2026-12-02 | decision | the user (relayed by the coordinator; JT-decisions.md): what would go to the user (9.7 stops, kind 2 outside the list, plan decisions) is decided by the recommended option of the Architect after a thorough examination; still stop and return for a merge or push of main, a force-push, anything outside the stage, a soundness finding (Fable advisor first). The shorter native gate the Architect recommends is approved in advance |
| 2026-12-03 | JT-3b | pushed d1e1da51 with 20bef471, 6b0540e6, 4b463c56 before it; CI run 47002531764; native gate passed (empty +37,859 against B); unit commits 5 of 26 |
| JT-3c | committed locally a8ec6254 (not pushed) after two fix rounds, three Fable reviews, two Fable advisors; all gates green; the native gate FAILS on work: empty +642,849 (+2.69 %), 32 rows over, Cranelift compiling the three stubs per load. STOP: jt/JT-3c-question-2.md (recommended: emit no stub at this commit). Handoff written: jt/handoff-steward.md |
| JT-3c | PUSHED 7c6840eb (Architect 18, option A: no stub emitted, doors Option<Door>; four Fable reviews, no open finding); gates green; native gate passes, empty +32,949; CI 47139912231 success. d6ff5eae `Read a failed bench gate by attribution` pushed, CI 47142640272 dispatched. Unit commits 6 of 26. Clean break: JT-4 not started; jt/handoff-steward.md |
