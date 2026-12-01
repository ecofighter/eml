# One unit of stage sched-core (the unit ID is in your prompt)

Repository /Users/arakaki/Projects/eml. Work in the main working tree on branch `plan/sched-core` (SC-1 creates it); do not switch branches or make worktrees. Before starting: `git status --short` and `git stash list` must be empty/unchanged; `ps -axo command | grep -E 'cargo|nextest|rustc' | grep -v grep` must show nothing (one cargo process on the machine at a time).

Read first: `CLAUDE.md` (and `crates/eml_rt/CLAUDE.md` if you touch eml_rt); the plan `docs/plans/2026-11-17-sched-core.md` (before SC-1 commits it: `/Users/arakaki/Projects/eml/.git/nc-keep/sc-plan/sched-core-plan.md`): sections 1-6, your unit in 7.2, 7.3, 7.4 and 7.5 rows for your unit, 8 (your unit's docs), 9.1, 10; the program direction `/Users/arakaki/Projects/eml/.git/nc-keep/direction.md` (DIR-n = the plan's SG-n).

MEMORY RULE: run any eml program under `timeout 20` (and `docs/plans`-free watchdog: `ulimit -v` is not available on macOS; keep runs small). Never two test binaries at once. Kill a stuck test binary before anything else.

Do: work test-first (write the unit's tests, show the red step, then implement). Japanese (docs/, code comments): draft in English, translate with PLaMo (`plamo-translate --to ja --form plain`, or the MCP tool), with identifiers and section names in a glossary, then review into the document's vocabulary; you MUST run PLaMo for every new Japanese sentence and report the calls; no space between Japanese and Latin characters or inline code; code comments explain why, not what, and cite docs/ sections. Never cite docs/plans from code or docs/.

Rules: implement only your unit; no test change beyond 7.4's rows for your unit (a test you add beyond the listed names is fine; name it in your report); no edit outside the files your unit names; never add a test-only hook, back door or design contortion to make a test reachable; stop and report (uncommitted) rather than guess, and stop at once on anything 9.6 (escalate to the Architect) or 9.7 lists.

Completion: run G of 7.3.1 items you are told to and your unit's completion commands; report actual outputs. Stage your changes (`git add -A`) but DO NOT COMMIT: the orchestrator re-runs the gates, has the diff reviewed, then commits.

Report: the red step, every command with its result, the PLaMo calls, the list of files changed, deviations, open questions. In Bash use `command ls` (bare `ls` hangs), `git --no-pager diff --no-ext-diff`, GNU `sed -i`. Stop every background task before finishing.
