# jit-tasks handoff (2026-12-04): the end of the Architect / Steward / Critic setup

This is the entry point for whoever carries the stage on next: an orchestrator with no memory of this session, on this machine or another. Paths without a root are under `/home/arakaki/Projects/eml/.git/nc-keep/`.

## What changed, and why

- The user ended the three Fable roles at a clean break. The user's words: "一旦きりのよいところまで進めたら、3人体制を終了したいので、フォローアップして引き継ぎ文書を作ってください。今後はorchestrated-execution本来の進め方で進めます。"
- From now on the stage runs as the `ecoskills:orchestrated-execution` skill describes:
  - the main session orchestrates and keeps the log;
  - implementers and reviewers are Sonnet (standard) or Opus (hard) by tier;
  - a Fable advisor is used only on hard or soundness problems, and only after the user says yes;
  - the final branch review is a fresh Opus reviewer.
- The standing rule "the Architect's recommendation is adopted without asking the user" ended with the roles. Everything the plan's 9.6 or 9.7 lists, and every (d) or (u) amendment, is now a stop for the user.
- The break: JT-3c and the bench-script commit are pushed, CI is green, and JT-4 has not started.

## Read in this order

1. **This file.**
2. **`jt/handoff-steward.md`**: the exact state, what is owed, the live rules with how to run them, the amendments S-1..S-44, notes per remaining unit, and the traps of this machine. Its section 1 is the authoritative state.
3. **`jt/handoff-architect.md`**:
   - the direction to keep (DIR-n and RA-n with checks);
   - the 16 durable rules;
   - the doors for JT-7 and JT-8 (§18);
   - the checklists for each unit, CP-0, CP-A, CP-B and the Close;
   - the riskiest units;
   - the table replacing every plan text that assumed the roles.

   Its "State at this handoff" line was written before JT-3c's push; trust the Steward's file for the state.
4. **The plan**: `docs/plans/2026-11-17-jit-tasks.md` on `plan/jit-tasks`. It is `cmp`-equal to `jt-plan/jit-tasks-plan.md`. Section 7.1 holds the units, 7.3 the gates, 7.4 the test changes, 9 the process (read it through handoff-architect section 5), and 13 JT-1's tables plus 13.11, the displaced rows.
5. **The user's decisions**: `jt-plan/JT-decisions.md`. The rulings so far are in `jt-plan/JT-architect.md` §1..§18; it is a frozen record, and so is `direction.md`.

## State at the break

- `plan/jit-tasks` is at **d6ff5eae**, the same locally and on origin. The tree is clean and `main` is untouched (f1f843d2).
- Unit commits: **6 of 26**. They are JT-1, JT-1b, JT-2, JT-3a, JT-3b and JT-3c (7c6840eb).
- Commits outside the count:
  - the tooling commit 11a5f318;
  - the JT-1b review fix 6aac4481;
  - 20bef471, 6b0540e6 and 4b463c56, which came out of the bench gates;
  - d6ff5eae `Read a failed bench gate by attribution`.
- CI is green on every pushed commit. The last two runs are 47139912231 (JT-3c) and 47142640272 (d6ff5eae).
- B for every bench gate is **3033068c**. At JT-3c, `empty` is +32,949 instructions (+0.138 %), with no row over and no displacement carried on the native gate.
- A known flaw in the record: 7c6840eb's message has a literal `@@BENCH@@` line. It is pushed and is left as is (no force-push); d6ff5eae's message carries the missing paragraph.

## Next step

**JT-4 `Give the safepoint its limit classes`.** The plan says Opus implements it; it is a hard unit and one of the riskiest (handoff-architect section 4, item 6). Before it starts:

1. Refresh the branch `handoff/jit-tasks` from `.git/nc-keep/` if it is older than this file.
2. Ask the user the per-unit question in handoff-architect section 5: a Fable review of the staged diff, or two independent Opus reviews given the contracts.
3. Write `jt/JT-4-brief.md` with `jt/unit-brief-common.md`. Include the `unsafe fn` checklist line and the JT-4 notes of handoff-steward section 5.
4. Run the unit:
   - `jt/run-gates.sh` with the extras the plan's 7.3 names;
   - the shorter native gate, `bash jt/dev.sh bench/native-gate.sh 3033068c`, with `empty` reported;
   - the commit, the push, and CI.

CP-0 comes after JT-8. Its owed items are in handoff-steward section 2, and its checklist is in handoff-architect section 3.

## Standing constraints (from the user and the plan)

- Ask before merging or pushing `main`. No force-push, and amend only unpushed commits. Pushes of `plan/*` and `handoff/*` branches are fine.
- Commit trailer: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. The first two commits carry a Fable trailer and stay.
- Write Japanese with the `natural-japanese:natural-japanese` skill, not PLaMo, which is not available on this machine. Put no space between Japanese and Latin text; `sc/ja-space.sh` checks it.
- Run one cargo, test, Miri, sanitizer, Verus, valgrind or bench process at a time, and never two agents that build. Run `.em` programs under `timeout`. Use `command ls` and `git --no-pager diff --no-ext-diff`.
- Run cargo through `bash jt/dev.sh` (`dev-miri.sh`, `dev-cross.sh`), because there is no direnv here.
- 9.7 still stops for the user:
  - a test change of kind 1 or 2 outside 7.4;
  - a major soundness problem (ask for a Fable advisor with it);
  - more than 26 unit commits;
  - two CI rounds that leave a one-OS failure unexplained;
  - the Windows GUI check.
- The plan's section 9 still names the old roles. Handoff-architect section 5 is how to read it. One (u) amendment replacing those names is the user's to approve whenever convenient (handoff-steward section 6).
