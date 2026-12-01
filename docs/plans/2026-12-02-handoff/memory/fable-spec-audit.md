---
name: fable-spec-audit
description: "Fable agents may verify the spec docs (docs/spec, stage plans, appendices) and propose changes to them without asking first"
metadata:
  node_type: memory
  type: feedback
  originSessionId: 9a4ece47-5921-40b7-a8da-24f376f840db
  modified: 2026-11-14T06:08:47.735Z
---

Fable agents are allowed to verify the specification documents (docs/spec, the stage plan and its appendices under docs/plans) and to propose changes to them. Launching such a Fable audit needs no separate go-ahead from the user.

**Why:** the user said so on 2026-11-14 during jit-effects execution, after an R2 review found the plan prescribed safe signatures that broke docs/spec/object-model.md 「核の操作」; they asked for a Fable agent to audit the spec and propose fixes.

**How to apply:** when a soundness or consistency problem suggests the spec or plan may be wrong elsewhere, launch a read-only Fable audit that returns findings with exact old -> new text. The proposed changes that alter an approved decision or contract still go to the user for approval ([[guideline-challenges-go-to-fable]]); mechanical corrections can be applied. Related: [[aggressive-fable-redesign]].
