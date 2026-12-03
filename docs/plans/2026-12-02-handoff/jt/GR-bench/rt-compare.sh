#!/usr/bin/env bash
# Run rt-gate.sh's compare on saved rt.sh outputs: rt-compare.sh DIR N ALLOW BOUND DISPLACED
set -euo pipefail
src="$(sed '/^main "\$@"$/,$d' /home/arakaki/Projects/eml/bench/rt-gate.sh)"
eval "$src"
compare "$1" "$2" "${3:-}" "${4:-0.1}" "${5:-}"
