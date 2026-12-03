#!/usr/bin/env bash
# Run native-gate.sh's compare on saved native.sh outputs: native-compare.sh DIR N ROWS DISPLACED
set -euo pipefail
src="$(sed '/^main "\$@"$/,$d' /home/arakaki/Projects/eml/bench/native-gate.sh)"
eval "$src"
compare "$1" "$2" "${3:-}" "${4:-}"
