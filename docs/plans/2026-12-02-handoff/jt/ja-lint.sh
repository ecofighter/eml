#!/usr/bin/env bash
# natural-japanese の lint を uv で動かす (sudachipy を含む)。Usage: bash ja-lint.sh <file.md> [--json]
exec nix --extra-experimental-features 'nix-command flakes' shell nixpkgs#uv -c uv run /home/arakaki/.claude/plugins/cache/natural-japanese/natural-japanese/2.0.0/skills/natural-japanese/scripts/lint.py "$@"
