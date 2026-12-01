# SC-17 fix commits (Opus implementer)

Repository /Users/arakaki/Projects/eml, branch `plan/sched-core`, tip f69f3a77 (pushed). Follow `.git/nc-keep/sc/unit-brief.md` as your brief, except that you make the commits yourself, one per item below, in order. Do not push.

First: check `git status -sb` shows `plan/sched-core` (not detached) and a clean tree, and no cargo/bench process runs. Then copy `.git/nc-keep/sc-plan/sched-core-plan.md` over `docs/plans/2026-11-17-sched-core.md` (the Steward amended only the nc-keep copy while the tree was detached) and check with `git diff --no-ext-diff --stat` that only the Steward's amendments appear; that plan change goes into commit 1. Keep the two copies `cmp`-equal after every commit.

Rulings to apply:
- The Architect: `.git/nc-keep/sc/sc17-architect.md` (B-1: `WorkerCore::own_driver` becomes `pub unsafe fn`, with the exact texts given: the `# Safety` in core.rs, runtime.md line ~141, removing the `surface.rs` entry, lir.md R-7 sentence, the SM-7 trust row, plan 5.5 and 5.6 (edit both plan copies), and the `cp-b.md` freeze record (`.git/nc-keep/sc/cp-b.md`, not in git)). The 16 test call sites gain `unsafe` blocks with `// SAFETY:` comments; no expected value changes.
- The Steward: `.git/nc-keep/sc/sc17-steward.md`, section "SC-17 Critic" (six instructions).
- The Critic's findings for context: `.git/nc-keep/sc/sc17-critic.md`.

Commits, in order:
0. `Make own_driver an unsafe fn` (the Architect's; first, before the Steward's three). Gates: G (7.3.1), `surface::`, `citations::`, `trust::`, `placement::`, and the eml_sched Miri lines (both), TSan (`--test-threads=1`), ASan once.
1. `Pin the watched word, the end's take and the adoption across workers` (S-2, S-3, S-4, N-1; with the plan amendment). Each with its mutation, recorded.
2. `Open the remaining test latches at Leave` (S-7, N-5).
3. `Name what the explorer leaves out` (S-1, comments for N-4 and N-8, N-2, N-6 report; the mirrors of the new `other-plan-edits.md` items into the jit-tasks plan and, if it exists, the sched-proofs plan; you may edit those plans for the mirror only).

Per commit: `cargo test -p eml_sched -q`, clippy `-p eml_sched --all-targets -- -D warnings`, `cargo fmt --check`; Japanese through PLaMo; K-5. At the end once: `cargo test --workspace -q`, `cargo clippy --all-targets -- -D warnings`, the Windows cross clippy (G item 9), and the stress line at 2000 (`cargo nextest run -p eml_sched -E 'test(/^(workers|claims|root|end|panics|hooks|seat|gates|par|owners|io|clock|signals|pool|policy)::/)' --stress-count 2000`).

Commit messages with `git commit -F <file>`, 72 columns, ending with:
Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_01JrSYHhd6vpn3TbtGh8gLYD

Report to `.git/nc-keep/sc/sc17-fix-report.md`: SHAs, commands and results, mutations, N-6's reading, deviations. Stop every background task before finishing.
