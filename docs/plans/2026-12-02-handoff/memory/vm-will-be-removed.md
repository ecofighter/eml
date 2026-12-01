---
name: vm-will-be-removed
description: "The user plans to remove the VM engine (eml_vm); native code becomes the only engine, so designs and tests should target native and not invest in VM-only mechanisms"
metadata:
  node_type: memory
  type: project
  originSessionId: 7165a97b-ee85-4236-86ab-b62e82dd973b
  modified: 2026-11-27T09:02:18.599Z
---

On 2026-11-27, during NC-4 of native-checked, the user said: "Keep in mind that the VM engine will be removed going forward."

**Why:** native code is to become eml's only engine. VM-vs-native comparison tests and VM-only hooks (e.g. eml_vm's `testing` feature and `load_unverified`) are transitional.

**How to apply:** when designing loads, checks, tests or docs, choose the shape native code keeps alone. Negative tests should stand on native code by themselves; VM agreement is at most a transitional extra. Prefer designs where deleting eml_vm removes code without leaving orphans. The user added the same day: "I'll accelerate the VM's removal if necessary, and be willing to work longer while tests don't pass for now." So the stage order and keeping every test green at each step are not constraints on choosing the better design. Restated later that day while reworking the crate hierarchy: "I'll forgive it if we need to speed up the VM's removal." The user also asked to "be proactive in redesigning the roadmap" for a polished, simple design: roadmap redesign is in scope whenever it yields a cleaner path. Related: [[no-hacks-to-keep-tests]].
