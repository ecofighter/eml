# Questions before `Start jit-tasks` on the second machine (orchestrator, 2026-12-01)

Context: the planning state moved from the first machine (macOS, Apple Silicon) to this one (Linux, WSL2, x86_64, 24 cores, 31 GiB) through PR #41 (branch `handoff/jit-tasks`, `docs/plans/2026-12-02-handoff/README.md`). `.git/nc-keep/` was restored from it; `main` = f1f843d2 (the plan's `<base>`). The user approved section 11 of `jt-plan/jit-tasks-plan.md` as written (`jt-plan/JT-decisions.md`, last section) and asked that the three Fable agents (Architect, Steward, Critic) rule the stage's tasks.

Facts found on this machine (orchestrator, checked):

- F-1 PLaMo is not available: no `plamo-translate` CLI (it runs on MLX, Apple Silicon only) and no `plamo-translate` MCP server in this session. CLAUDE.md's fallback, the `natural-japanese:natural-japanese` skill, is not installed here either. CLAUDE.md requires every Japanese sentence (docs/, code comments) be drafted in English and translated by PLaMo; the plan (header, "Language") requires each unit's report to state its PLaMo calls.
- F-2 The `sc/` records of sched-core stayed on the first machine. Restored here: `sc/cp-a.md`, `sc/cp-b.md` (copies of the freezes). Missing: `sc/proto/` (the CP-A consumer prototype; JT-3b says "the prototype's eight tests are the starting point"; plan section 3 cites it), the Architect's `sc/*architect*.md` rulings, `sc-plan/other-plan-edits.md`. `sc/ja-space.sh` (K-4) was missing and was rewritten by the orchestrator as a perl heuristic (`sc/ja-space.sh [range]`, default the staged diff); it is noisy on English prose that quotes Japanese.
- F-3 No direnv: every cargo command runs through `bash .git/nc-keep/jt/dev.sh <cmd>` (`nix develop -c` with flakes enabled). It works (cargo 1.99.1, nextest 0.9.146). `awk` is absent outside the shell. Not yet checked: `.#miri`, `.#cross`, TSan/ASan lines, Verus, `gh workflow run` permissions.
- F-4 Platform-bound items: [JT-1] item 7 (macOS `-stack_size`, that `pthread_get_stacksize_np` reports it) cannot be confirmed by running here; cross clippy for macOS and Windows only through `.#cross`; the standing rule "on macOS the `eml_sched` TSan integration step runs with `--test-threads=1`" does not apply; the full-run time (about 24 min on the macOS machine) is unknown here.
- F-5 The handoff directory exists only on `handoff/jit-tasks` (PR #41, draft), never on `main`. `plan/jit-tasks` branches from `main`, so it never contains the directory; the README's "delete this handoff directory in the same branch" cannot happen there.
- F-6 Nothing in the tree has moved since the plan was written: `main` is the docs-trim merge the plan waited for (f1f843d2).

Questions:

- For the Architect: F-1 (how Japanese is written for the whole stage while PLaMo is unavailable; whether this needs the user), F-2 (whether the lost prototype or rulings change anything in direction or in the plan's decisions), F-4 (how platform-bound confirmations and gates are handled from a Linux machine), anything else in F-1..F-6 that touches direction.
- For the Steward: whether the plan stands as written for this machine; the amendments needed (with exact text) for F-1..F-6; how JT-1 is briefed and run (the brief's content beyond `briefs/sched-core-unit-brief.md` adapted to jit-tasks); the gate wrappers; what F-5 means for JT-1's Completion and the handoff branch.
