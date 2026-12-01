---
name: no-hacks-to-keep-tests
description: "Never add test-only hooks, unsafe back doors or design contortions just so planned/existing tests can run; change the tests (plan amendment) instead"
metadata:
  node_type: memory
  type: feedback
  originSessionId: 7165a97b-ee85-4236-86ab-b62e82dd973b
  modified: 2026-11-27T08:51:17.093Z
---

When a planned or existing test cannot run under the clean design, drop or move the test (amend the stage plan, kind 1/2) instead of adding a test-only feature, an unverified load, a spec exception or a constraint on how test programs must be shaped.

**Why:** on 2026-11-27, for NC-4 of native-checked, I approved a Fable-advised `testing`-feature `NativeMachine::load_unverified` + `eml_test_support::execute_unverified` + crate-graph and lir.md exceptions so five verifier-refused negative tests could run on native code. The user said: "Please stop putting in un-elegant dirty hacks for the sake of maintaining tests." CLAUDE.md already says never bend the design to keep tests.

**How to apply:** when an implementer or advisor proposes machinery whose only purpose is to make a test reachable, reject it; test the failure path at the layer that owns it (e.g. entry-level tests in eml_nrt / eml_rt) and record the test-list change in the plan. Advisors' "keeps N unchanged" is not a goal. The opposite shortcut is also wrong: right after, the user said "Please don't skimp on effort in aiming for a better, simpler, and more elegant design, even when you change the tests." So merely dropping the tests is not the answer either; first look for a redesign (often of the existing mechanism, e.g. one that removes an old back door too) that makes the hook unnecessary, and drop tests only if that is genuinely the better design. Related: [[aggressive-fable-redesign]].
