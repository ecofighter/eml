---
name: japanese-via-natural-japanese
description: "On the Linux machine, write Japanese with the natural-japanese skill instead of PLaMo (user, 2026-12-01)"
metadata:
  node_type: memory
  type: feedback
  originSessionId: 913032c8-a80f-45d1-966d-511a679c5944
  modified: 2026-12-01T14:13:55.581Z
---

On this Linux/WSL2 machine, write every Japanese sentence (docs/, code comments) by invoking the `natural-japanese:natural-japanese` skill and following its rules; do not use PLaMo. Still no space between Japanese and Latin text ([[no-space-around-latin-in-japanese]]).

**Why:** PLaMo's CLI runs on MLX (Apple Silicon only) and no PLaMo MCP server is present here; the user installed the natural-japanese plugin and said "Write Japanese with the natural-japanese skill, without plamo."

**How to apply:** Implementer briefs say to use the skill (the agent needs the Skill tool, e.g. `general-purpose`), and unit reports state the skill was used in place of PLaMo calls.
