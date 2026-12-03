---
name: orchestrated-execution-after-trio
description: "From 2026-12-04, eml stages run as plain orchestrated-execution (no Fable trio); jit-tasks handoff at .git/nc-keep/jt/handoff.md"
metadata:
  type: feedback
---

On 2026-12-04 the user ended the Architect/Steward/Critic setup ([[fable-architect-steward]]) at jit-tasks' break, after JT-3c was pushed (d6ff5eae). They said: "今後はorchestrated-execution本来の進め方で進めます。"

**Why:** the user wants the plain skill flow from here on.

**How to apply:**
- The main session orchestrates the stage itself, as the `ecoskills:orchestrated-execution` skill describes.
- Implementers and reviewers are Sonnet or Opus, by tier.
- A Fable advisor is used only on hard or soundness problems, and only after the user says yes.
- Every 9.6 or 9.7 item, and every (d) or (u) plan amendment, goes to the user.
- For each risky unit (JT-4, 7, 8, 11-14, 16), ask the user whether to have a Fable review of the staged diff. If the answer is no, run two independent Opus reviews instead, each given the contracts.
- Start from `.git/nc-keep/jt/handoff.md`. A backup copy is on the branch `handoff/jit-tasks`, under `docs/plans/2026-12-02-handoff/`.
