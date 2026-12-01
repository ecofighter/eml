---
name: guideline-challenges-go-to-fable
description: "When planning finds a flaw in a long-term guideline, bring it to the user; the user decides whether to have a Fable advisor redesign or validate it"
metadata:
  node_type: memory
  type: feedback
  originSessionId: d6465e49-86e0-42de-9029-81062c9d34f6
  modified: 2026-11-05T06:51:37.503Z
---

When a planner finds that a fixed long-term guideline is wrong or self-contradictory, or proposes amending it, bring it to the user with the evidence and the planner's proposal. Do not decide on your own whether to consult Fable, and do not approve the patch yourself. Offer "have a Fable advisor redesign / validate it" as one of the options. The user decides.

**Why:** the user said on 2026-11-05 「Fableに尋ねるかどうかは私が判断する」. In the ffi-c / ffi-blocking planning the user chose a Fable redesign for two guideline bugs and a Fable validation for one amendment. Those choices were theirs to make, not a standing rule.

**How to apply:** in orchestrated-planning and orchestrated-execution, raise guideline challenges to the user (AskUserQuestion) with options such as: accept the proposal / Fable redesign / Fable validation, then act on the answer.
