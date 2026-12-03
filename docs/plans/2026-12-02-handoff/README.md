# Handoff to another machine (2026-12-02)

> **Update 2026-12-04: start from `jt/handoff.md`.** jit-tasks is under way on `plan/jit-tasks` (6 of 26 unit commits, up to JT-3c, d6ff5eae). The Architect / Steward / Critic setup described below ended at that break by the user's decision; the stage now runs as plain orchestrated-execution. `jt/handoff.md` names the files to read (`jt/handoff-steward.md`, `jt/handoff-architect.md`). Everything of `.git/nc-keep/` is copied here except raw logs over 1 MB (`jt/JT-2-probe-entry-none.txt`, `jt/JT-3c-gates/STRESS.txt`, `jt/JT-3c-fix/stress.txt`, `jt/work/p2/matrix-raw.txt`) and `*.done` markers. To restore: `cp -R docs/plans/2026-12-02-handoff/. .git/nc-keep/` minus this README and `memory/`.

This directory carries the working state that lived only in `.git/nc-keep/` and in the local Claude Code memory of the first machine. It is not a stage plan: delete it (in its own commit) once `Start jit-tasks` has committed the plan and the next session has restored what it needs. Paths inside the copied files are absolute paths of the first machine (`/Users/arakaki/Projects/eml/...`); read `.git/nc-keep/` there as this directory, or restore it as below.

## Where things stand

- `main` = f1f843d2, pushed, CI green on b93a0080 (sched-core merged) and on the docs-trim branch before its merge.
- **sched-core**: closed (07743df6) and merged. Its frozen `eml_sched` API: `cp-a.md`, `cp-b.md` (section "Freeze", incl. the SC-17 paragraph: `WorkerCore::own_driver` is `unsafe fn`).
- **docs-trim wave 2**: merged into `main` (testing.md and architecture.md frozen sections, roadmap.md, CLAUDE.md 45 K -> 21 K). Design, report and reviews in `docs-trim/`. Wave 3 (object-model.md, native.md, stdlib.md, core-ir.md, lir.md, one Fable reviewer per document) is next in the design's order and is not started.
- **jit-tasks**: the executable plan is ready but not started: `jt-plan/jit-tasks-plan.md` (revision 2 plus the Critic's R-1..R-3; 22 units JT-1..JT-22, CP-0 after JT-8, CP-A after JT-15, CP-B after JT-17, Close at JT-22; 14 Fable-marked units). The plan's Critic re-check (`jt-plan/JT-plan-critic.md`, last section) says: ready for `Start jit-tasks` once the user approves section 11.
- **Waiting for the user**: approval of section 11 of `jt-plan/jit-tasks-plan.md` ("Decisions the user approves with the plan", seven items: the restated D-10 (b) root split with the handle as a value; native code does not collect inside a running task, a fifth item of native.md 「VMとの違い」; Q-2's refinements; Q-3's refinements; the test changes of 7.4 and the K1 table; JT-2 Fable-reviewed, JT-3 two commits, user stop over 25 unit commits; the seed budget natively).
- User decisions already taken: `jt-plan/JT-decisions.md` (Q-1 (a) one stage, Q-2 (d) plus the macOS `-stack_size` flag, Q-3 (a) Fable-limit fallback).
- The program: stages to VM removal, in order (UJ-21): sched-core (done), jit-tasks, jit-repl, sched-proofs, vm-retire, then ir-origins, native-prof, par-direct, native-aot, native-inline. Program-wide direction: `direction.md` (DIR-n, RA-n, the Architect's log). Program log: `execution-log.md`.

## Restoring on the new machine

1. `git fetch && git checkout main && git pull`; this branch is `handoff/jit-tasks`.
2. Recreate `.git/nc-keep/` from this directory: `mkdir -p .git/nc-keep && cp -R docs/plans/2026-12-02-handoff/{direction.md,execution-log.md,cp-a.md,cp-b.md,jt-plan,docs-trim,briefs} .git/nc-keep/` (the briefs and plan cite `.git/nc-keep/jt-plan/...`, `.git/nc-keep/direction.md`, `.git/nc-keep/sc/...`; the `sc/` records of sched-core other than the freezes stay on the first machine and are not needed).
3. Restore the Claude Code memory: copy `memory/*.md` into the new machine's project memory directory (`~/.claude/projects/<the project's mangled path>/memory/`). They hold the user's standing rules below.
4. The Fable agents of the first session (Architect, Steward, Critic) cannot be resumed: start fresh ones, each given its files (below).

## The three-person team (Architect, Steward, Critic)

Adopted by the user on 2026-11-28 (memory `fable-architect-steward.md`), used for every stage up to vm-retire. All three are Fable agents; the orchestrator (an Opus session) launches them, carries messages between them, runs the implementers (Opus, `ecoskills:implementer`) and the gates, and keeps the log. Only the user decides changes to user decisions, merges and pushes to `main`.

- **Architect** (one for the program). Owns the long-term direction and the crate hierarchy; proposes aggressive redesigns when they are more elegant (pre-authorized, memory `aggressive-fable-redesign.md`); rules on soundness questions and on anything that touches direction. State: `direction.md` (it appends rulings and a log there), so a fresh Architect starts from that file. For jit-tasks its rulings are in `jt-plan/JT-architect.md`.
  - Launch a fresh one with: "You are the Architect of the eml program. Read `direction.md` (yours), CLAUDE.md, and the stage plan; rule on <question>; append to `jt-plan/JT-architect.md` and update `direction.md`'s log."
- **Steward** (one per stage). Writes and refreshes the stage plan (for jit-tasks it wrote `JT-reexam.md` and `jit-tasks-plan.md`), reviews every unit's staged diff or rules on the reviewer's findings, amends the plan within the direction, runs mid-stage re-examinations, and escalates direction-touching findings to the Architect (plan 9.6) and user-facing ones to the user (9.7).
  - Launch a fresh one with: "You are the Steward of stage jit-tasks. Read `jt-plan/jit-tasks-plan.md` (yours), its inputs in `jt-plan/`, `direction.md`, CLAUDE.md."
- **Critic** (fresh each time, never resumed, so it is not anchored). Adversarially examines the Architect's direction briefs, the Steward's plan (in place of a Sonnet review), each checkpoint, and the whole branch at Close. Output: findings by severity (blocking / should-fix / nit) with where, what, consequence, fix, and a verdict. Architect and Steward answer each finding (accept / modify / reject with reasons); unresolved disagreements go to the user.

### The flow of a stage (memory `stage-planning-flow.md`)

1. **Re-examination** (Steward-to-be, Fable): the design-level plan against the tree (drift, hard problems with options, health concerns, a simpler design, the full test-change list by kind 1/2/3, the execution flow itself, questions for the user). Brief: `jt-plan/JT-reexam-brief.md`; result `JT-reexam.md`.
2. **Critic** on the re-examination (`JT-critic.md`), **Architect** rules on its open points (`JT-architect.md`), Steward revises.
3. **User questions** with a recommended option each (here Q-1..Q-3, `JT-decisions.md`).
4. **Executable plan** (Steward, modelled on the sched-core plan, `git show 8be037b7:docs/plans/2026-11-17-sched-core.md`): goals, guidelines, hard problems with decisions, units with Work / Tests / Docs / Gates / Review lines, gates (7.3), test changes by kind (7.4), review cadence, checkpoints, flow (section 9), escalations, user decisions (section 11).
5. **Critic** on the plan (`JT-plan-critic.md`), Architect rules on what the Critic raised, Steward revises, Critic re-checks narrowly. Then the user approves section 11.
6. **Start**: the plan is committed as the stage's first commit on `plan/<stage>` (here JT-1 also commits the section 12 edits to other plans and the [JT-1] deliverables of 10.1).
7. **Units** (orchestrated-execution), one commit each: the orchestrator writes a brief from `briefs/sched-core-unit-brief.md` (adapt the stage, unit IDs and paths); an Opus implementer works test-first, stages but does not commit; the orchestrator re-runs the gates; the unit's reviewer (the plan names it: Opus then Steward, or a Fable review for Fable-marked units) reviews the staged diff; the Steward judges findings; fixes; commit via `git commit -F`; log a row.
8. **Checkpoints** (fixes, Critic, fixes, full gate and CI, then the Architect's direction check on that tip; the Architect may open refactor units). The Close adds the bench table, the roadmap edits and deletes the plan file.

### Fable limit

When Fable's usage limit is reached (memory `fable-limit-fallback.md`, plan 9.3 once section 11 is approved): Opus continues units not marked Fable and all gate runs; a non-Fable unit may be committed locally on its Opus review with the Steward's ruling owed (at most two outstanding, not pushed); only the next unit in order runs; Fable-marked units, Fable reviews and checkpoints wait; no Opus substitution for a Fable role.

## Briefs so far (`briefs/`)

- `sched-core-unit-brief.md`: the per-unit implementer brief (stage gates, test-first, PLaMo, stage-don't-commit, report).
- `sc17-fix-brief.md`, `sc17-close-brief.md`: briefs where the implementer commits itself (review fixes; a Close).
- `wave2-brief.md`, `wave2-review-brief.md`: docs-trim implementer and reviewer briefs (wave 3 reuses them with its documents and a Fable reviewer per document).
- `jt-plan/JT-reexam-brief.md`: the Fable re-examination brief for a stage.

## Next steps

1. The user approves section 11 of `jt-plan/jit-tasks-plan.md` (or amends it).
2. `Start jit-tasks`: branch `plan/jit-tasks` from `main`; JT-1 replaces `docs/plans/2026-11-17-jit-tasks.md` with `jit-tasks-plan.md` (keep the `.git/nc-keep/jt-plan/` copy `cmp`-equal), commits section 12's edits and the 10.1 deliverables (13 items; two may go back to the Architect: whether the VM's run entry alone changes for the root split, and whether today's passes emit LIR the new atomic window rule rejects). Delete this handoff directory in the same branch.
3. Units JT-2 onward per the plan's section 9.
4. docs-trim wave 3 whenever it does not collide with jit-tasks' sections.

## Standing rules (from memory and the session)

- Ask before merging or pushing `main`; pushes of `plan/*`, `docs/*`, `handoff/*` branches are fine; no force-push; amend only unpushed commits.
- Commits via `git commit -F <file>`, wrapped at 72, ending with the session's attribution trailers.
- One cargo / test / Miri / sanitizer / Verus / bench process on the machine at a time; tests read `docs/`, so no doc edits during a full run; `bench/rt-gate.sh` detaches the tree while it runs.
- Run `.em` programs under `timeout` and watch memory (memory `cap-eml-memory-in-probes.md`).
- Japanese through PLaMo (`form: plain`, glossary, history); no spaces between Japanese and Latin text.
- `command ls` (bare `ls` is eza and can hang), GNU sed, `git diff --no-ext-diff` (difftastic is the default diff).
- No test-only hacks; no duration decides a test outcome; test changes only through the plan (kinds 1, 2, 3).
- Design for native code; the VM will be removed (memory `vm-will-be-removed.md`).
- Soundness gaps are fixed in the stage that finds them, decided by Fable (memories `fix-soundness-now.md`, `fable-final-review.md`).
- On macOS the `eml_sched` TSan integration step runs with `--test-threads=1`.
