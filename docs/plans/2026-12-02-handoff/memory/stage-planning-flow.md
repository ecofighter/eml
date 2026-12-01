---
name: stage-planning-flow
description: "How each later eml stage is started - orchestrated-planning with Fable re-examining the design (hard problems, health concerns), then orchestrated-execution; full effort, thorough test changes"
metadata:
  node_type: memory
  type: feedback
  originSessionId: 7165a97b-ee85-4236-86ab-b62e82dd973b
  modified: 2026-11-28T04:13:02.947Z
---

On 2026-11-28, starting sched-core, the user said: "Let orchestrated-planning have Fable re-examine its design and refine its plan, then run it with orchestrated-execution when it's done. Don't forget to let Fable consider hard problems and health concerns. Also, don't skimp on the effort—aim for a simple, elegant design. Don't skimp on test changes, either."

Same day, before sched-core's Fable briefing: "Let Fable also validate the execution flow itself, and proceed with better steps." So Fable also reviews the orchestration itself (unit split, checkpoints, gate/CI/review cadence, test-run cadence) and the improved flow is adopted.

**Why:** the stage plans under docs/plans are design-level and stale against the tree; the user wants each refreshed by Fable before execution, with soundness/maintainability ("health") concerns and hard problems treated explicitly.

**How to apply:** for each stage (sched-core, jit-tasks, jit-repl, vm-retire): run orchestrated-planning with Fable owning the re-examination; briefings ask explicitly for hard problems, health concerns (soundness, safety, maintainability, test health), a simple elegant design, and a full test-change list by kind; Fable also validates and improves the execution flow (units, checkpoints, review/gate/CI cadence); then orchestrated-execution with the improved flow. Related: [[roadmap-2026-11-28]], [[aggressive-fable-redesign]], [[no-hacks-to-keep-tests]].
