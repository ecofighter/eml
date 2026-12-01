# SC-17 Close commits (Opus implementer)

Repository /Users/arakaki/Projects/eml, branch `plan/sched-core`, tip 8be037b7 (pushed; full nextest on it passed — record in `.git/nc-keep/sc/sc17-logs/nextest.log`; CI 46637990614). Follow `.git/nc-keep/sc/unit-brief.md` as your brief, except you make the commits yourself. Do not push. One cargo/bench process at a time; `command ls`; stop every background task before finishing.

The ruling you apply: `.git/nc-keep/sc/sc17-steward.md`, section "Close" (and its fix-diff note on Miri line one). Context: `.git/nc-keep/sc/sc17-architect.md` "Step 2", `.git/nc-keep/sc/cp-b.md`, `.git/nc-keep/sc/sc17-fix-report.md`, `.git/nc-keep/sc/sc17-critic.md`.

Commits, in order:
1. `Rebalance the scheduler's Miri lines`: move `panics::` from the first eml_sched Miri line to the second (and `end::` too if line one stays above 105 s user under tree borrows), in ci.yml, testing.md 「Miri」, the command blocks of testing.md 「よく使うコマンド」 and CLAUDE.md, and the plan's 7.3.3 rows (both plan copies; `.git/nc-keep/sc-plan/sched-core-plan.md` stays cmp-equal). Measure both lines in both settings (`/usr/bin/time -p`, user) and record them. Japanese via PLaMo; citations:: and surface::; actionlint (`nix shell nixpkgs#shellcheck -c nix run nixpkgs#actionlint -- .github/workflows/ci.yml`).
2. Re-measure `bench/rt.sh` on the clean tree at commit 1 (the last commit before Close) and put the table into docs/implementation/benchmarks.md 「今の数値」 per the Steward (the table names its commit). Keep the raw output in `.git/nc-keep/sc/sc17-logs/rt-close.txt`.
3. `Close sched-core` exactly as the Steward's "Close" section says: roadmap.md edits, status.md:166 and benchmarks.md:1040 links, the vm-retire plan's section 3 additions (exact text in the ruling), the benchmarks table from step 2, and delete `docs/plans/2026-11-17-sched-core.md` (the `2026-11-17-runtime/` appendix stays). Do not touch vm.md (it waits for the user). After it, `git grep -n 'sched-core' -- docs CLAUDE.md crates` must print only docs/plans and docs/reports lines (report what it prints). The commit message follows the Steward's list of recorded numbers with sources (N from the nextest log, Verus 55 / 1276, explorer, Miri times incl. step 1's, TSan/ASan/stress from sc17-fix-report.md, CI ids 46625414579 and 46637990614, both freezes, ledger 75 kept / 34 changed / 2 VM-only, the accepted gaps by name, bench: rt table re-measured, gate rc 0). Run `cargo test --workspace -q`, clippy all targets, fmt, citations:: and surface:: before committing.

Commit messages with `git commit -F <file>`, 72 columns, ending with:
Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_01JrSYHhd6vpn3TbtGh8gLYD

Report to `.git/nc-keep/sc/sc17-close-report.md`: SHAs, commands, results, the grep output.
