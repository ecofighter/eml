---
name: aggressive-fable-redesign
description: In jit-stage refreshes the user pre-authorizes a Fable redesign of an existing design whenever revising it would be more elegant
metadata:
  node_type: memory
  type: feedback
  originSessionId: 9a4ece47-5921-40b7-a8da-24f376f840db
  modified: 2026-11-14T03:23:20.860Z
---

When refreshing a jit-stage plan, if revising any existing design (any part of the overall design, not only the one in focus: e.g. jit-effects 2026-11-14 "regardless of Evidence Passing"; the extern boundary and crate graph in jit-externs, 2026-11-13) is needed to make the overall design more elegant, have a Fable planner redesign it proactively; no separate ask is needed for launching that redesign.

**Why:** the user repeatedly asked for aggressive, elegance-first redesigns delegated to Fable (jit-externs U-A, U-D; jit-effects 2026-11-14), consistent with CLAUDE.md "concise, refined implementation first".

**How to apply:** in orchestrated-planning, when the dossier shows the existing design is awkward, assign the redesign to Fable in Phase 3. The resulting amendments of fixed guidelines still go to the user for approval as in [[guideline-challenges-go-to-fable]].
