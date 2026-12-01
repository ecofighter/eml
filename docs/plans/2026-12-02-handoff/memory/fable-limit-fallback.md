---
name: fable-limit-fallback
description: When the Fable usage limit is hit mid-stage, Opus continues non-Fable units and gate runs; Fable-marked units and Fable reviews wait (no Opus substitution)
metadata:
  type: feedback
---

On 2026-12-01 the user approved, for jit-tasks (Q-3 option (a), "all options as recommended"): when the Fable limit is reached mid-stage, Opus continues the units not marked Fable and all gate runs; Fable-marked units and Fable reviews wait until the limit resets.

**Why:** CLAUDE.md requires a strong advisor (Fable) for soundness questions; substituting Opus for Fable-marked review would break that rule. The same fallback was used in sched-core on 2026-11-30 and kept the work moving.

**How to apply:** on a Fable 429/limit, record it in the execution log, keep running non-Fable work (Opus implementers, gates, CI, ledger checks, drafting), stage but do not commit units that need a Fable review, and resume the Fable roles by SendMessage after the reset. Related: [[fable-architect-steward]], [[stage-planning-flow]].
