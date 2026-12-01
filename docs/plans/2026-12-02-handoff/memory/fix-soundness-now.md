---
name: fix-soundness-now
description: "soundness/safety gaps found mid-stage are fixed in the current stage via Fable, not deferred to later stages"
metadata:
  node_type: memory
  type: feedback
  originSessionId: 9a4ece47-5921-40b7-a8da-24f376f840db
  modified: 2026-11-14T10:42:15.632Z
---

When an audit or review turns up safety/soundness gaps (including "notes for later stages" or "accepted risk"), have a Fable advisor revisit the design and specs and fix them thoroughly in the current stage instead of deferring them.

**Why:** the user said (2026-11-14, jit-effects): "have Fable revisit the design and specs for other safety and soundness parts instead of leaving them for later, and fix them thoroughly."

**How to apply:** route open soundness questions to Fable ([[aggressive-fable-redesign]], [[fable-spec-audit]]); schedule every finding as plan amendments or new units in the running stage; only defer with evidence that it can't be fixed here.
