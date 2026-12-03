#!/usr/bin/env bash
# Run native-gate.sh's compare on saved native.sh outputs: gate-compare.sh DIR N ROWS
set -euo pipefail
src="$(sed '/^main "\$@"$/,$d' /home/arakaki/Projects/eml/bench/native-gate.sh)"
eval "$src"
compare "$1" "$2" "${3:-}"
