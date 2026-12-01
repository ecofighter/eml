---
name: no-space-around-latin-in-japanese
description: "In Japanese text, never put spaces between Japanese and Latin characters / inline code; remove them when spotted"
metadata:
  node_type: memory
  type: feedback
  originSessionId: fc70eadf-1eaf-48d3-ac87-4431c1616c01
  modified: 2026-11-05T23:48:43.245Z
---

Do not insert a space between Japanese and Latin characters or inline code in Japanese text (write `setup scriptはNixを入れ`, not `setup script は Nix を入れ`). Remove such spaces whenever you spot them in text you touch.

**Why:** The user (2026-11-06) called the spacing a bad convention; the eml docs were written with it, and PLaMo translations come out without it — don't "fix" PLaMo output by adding spaces.

**How to apply:** Applies to docs, code comments, commit text in Japanese. The rule is also in eml's CLAUDE.md. Spaces between two Latin words stay.
