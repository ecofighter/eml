---
name: ls-is-eza-can-hang
description: "In this machine's shells `ls` is aliased to eza, which hung for 51 min in an agent's Bash call; use `command ls` or /bin/ls in scripts and briefs"
metadata:
  node_type: memory
  type: reference
  originSessionId: 7165a97b-ee85-4236-86ab-b62e82dd973b
  modified: 2026-11-21T15:42:31.106Z
---

The user's zsh aliases `ls` to `eza`. On 2026-11-21 an agent's Bash call ended with `ls`, and the eza process hung for 51 minutes. The shell stayed alive and the user noticed it as a frozen process.

**How to apply:** in Bash calls and in agent briefs, list files with `command ls` (or `/bin/ls`, or `find -maxdepth 1`). When the user reports a frozen process, check `ps` for old `eza` children of zsh, along with cargo and eml processes. Related: [[cap-eml-memory-in-probes]].
