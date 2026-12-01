---
name: fable-architect-steward
description: "User-adopted protocol (2026-11-28) of two Fable roles - a program-wide Architect (long-term direction, aggressive redesign, durable direction.md) and a per-stage Steward (plan, unit reviews, amendments) - and how they interact"
metadata:
  node_type: memory
  type: feedback
  originSessionId: 7165a97b-ee85-4236-86ab-b62e82dd973b
  modified: 2026-11-28T04:27:04.451Z
---

On 2026-11-28 the user asked: "How about having the Fable advisor—which handles the long-term direction and aggressive redesign—and the Fable agent—which oversees the execution of each plan—interact to drive thorough, simple, and elegant design, refactoring, and redesign?" and adopted this protocol:

- **Architect** (one for the program): owns the roadmap, crate hierarchy, cross-stage conformance criteria; proposes aggressive redesigns. Its state is the durable file `.git/nc-keep/direction.md` in the eml repo, so a fresh Architect is relaunched from that file rather than resuming a long transcript.
- **Steward** (one per stage): writes/refreshes the stage plan, reviews every unit, runs mid-stage re-examinations, decides plan amendments within the direction.
- Interaction: (1) stage start: Architect writes a direction brief -> Steward drafts the plan -> Architect reviews for direction and elegance -> Steward revises -> fresh Sonnet adversarial review; (2) during execution the Steward escalates direction-touching findings to the Architect, who rules or proposes a redesign; (3) at each checkpoint and at Close the Architect does a direction check and may open refactor/redesign units. Disagreements between them, and any change to a user decision, go to the user.

Same day the user added a third role: "How about a plan where we proceed with three people, including a Fable agent to critically examine it further?" -> **Critic** (Fable, launched fresh each time so it is not anchored): adversarially examines the Architect's direction and direction briefs, the Steward's plan (in place of the Sonnet adversarial review), each checkpoint, and the whole branch at Close. Architect and Steward answer each critique (accept / reject with reasons); unresolved disagreements go to the user.

**Why:** the user wants thorough, simple, elegant design with redesign and refactoring driven continuously, not only at stage starts.

**How to apply:** from sched-core on, for every stage up to vm-retire. Related: [[stage-planning-flow]], [[aggressive-fable-redesign]], [[fable-final-review]].
