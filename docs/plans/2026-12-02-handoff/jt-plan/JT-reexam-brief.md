# jit-tasks: Fable re-examination brief (the stage's Steward-to-be)

You are the Steward-to-be of the next stage, **jit-tasks** (native code runs every program, fast and checked, at N workers, on `eml_sched`'s scheduler). This is the first phase of its planning: a re-examination of the design-level plan against the tree as sched-core left it. Read only; write only under `/Users/arakaki/Projects/eml/.git/nc-keep/jt-plan/`. No cargo/test processes (another agent may run one; if you must, at most one narrow `cargo test` after checking `ps` shows none).

Repository /Users/arakaki/Projects/eml, branch `plan/sched-core`, tip 07743df6 `Close sched-core` (not yet merged into main; jit-tasks' base is this commit). The repo's default diff is difftastic: always `--no-ext-diff`. `command ls`.

## Read
- The stage plan `docs/plans/2026-11-17-jit-tasks.md` (design-level; its §1-§6, with the section 5 items and the carries sched-core appended, JT-1..JT-14) and the shared appendix `docs/plans/2026-11-17-runtime/` (00 decisions win; 01 §11 is the design; 02 the ledger).
- What sched-core built: `docs/spec/runtime.md` (the scheduler's rules), `docs/implementation/architecture.md` 「`eml_sched`の内部」 and 「公開の面と`unsafe`」, `docs/implementation/testing.md` 「`eml_sched`のテスト」, the code in `crates/eml_sched/src` (frozen API: `.git/nc-keep/sc/cp-a.md` and `.git/nc-keep/sc/cp-b.md`, "## Freeze", incl. the SC-17 paragraph: `own_driver` is `unsafe fn`), and the consumer prototype `.git/nc-keep/sc/proto/` (report.md and patch).
- What sched-core handed on: `.git/nc-keep/sc-plan/other-plan-edits.md` (items applied to jit-tasks), section 12 of the deleted sched-core plan (`git show 8be037b7:docs/plans/2026-11-17-sched-core.md`), `.git/nc-keep/direction.md` (DIR, RA items for jit-tasks), the Architect's rulings `.git/nc-keep/sc/*architect*.md` (pool/pin: SC-14, CP-B, SC-17).
- The native engine today: `crates/eml_nrt`, `crates/eml_native` (status in `docs/implementation/status.md`, `docs/spec/native.md`), the VM pieces jit-tasks restates (`crates/eml_vm/tests`), and the roadmap `docs/future/roadmap.md`.
- Repo rules: `CLAUDE.md`; memory of how stages are run: re-examine with Fable, hard problems and health concerns explicit, a simple elegant design, a full test-change list by kind (1, 2, 3), and Fable also validates and improves the execution flow (unit split, checkpoints, review/gate/CI cadence, test-run cadence).

## Deliver `JT-reexam.md`
1. Drift: every premise of the plan and of 01 §11 that the tree no longer matches (file:line), especially against sched-core's frozen API and its rules (`Exec`/`Workers`/`Start`, `own_driver` unsafe, `pool::submit` with `PagePin`, `Hook`/`Policy`, the seats, the monitor, the counter table).
2. Hard problems: what is genuinely difficult (stacks and the worker, the loop entry from native code, `par` fork/join natively, task rows over `cells`, blocking C with pins, the fatal path and panics across frames, the main worker's `Park`, limits at the safepoint, `Std.Atomic` lowering) — each with the options and your recommendation.
3. Health concerns: soundness (`unsafe` boundaries native code reaches, the surface list, safety contracts the entries must keep), maintainability, test health (flaky shapes, durations, hang-instead-of-fail latches learned in sched-core).
4. A simple, elegant design where the plan is complicated: propose redesigns where they are clearly better (pre-authorized when more elegant; say what changes and why).
5. The test-change list by kind (1 pass/fail, 2 expected values, 3 mechanical), per file, including the VM tests restated natively (K2) and the native UI snapshots.
6. The execution flow: units (commit-sized, ordered), checkpoints, who reviews what (Fable Architect/Steward/Critic, Opus), gates per unit and at checkpoints, CI and full-run cadence, the lessons from sched-core (e.g. one cargo process, docs read by tests, latches, Miri budgets, rate limits).
7. Questions only the user can decide (with a recommended option each).

Keep it decision-ready for an implementation-plan author; cite file:line; mark what you verified [V] vs inferred.
