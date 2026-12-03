#!/usr/bin/env bash
# Stub: print a native.sh-shaped table; fib's native count comes from bench/fib; log each call
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
echo "$(git -C "$root" rev-parse --short HEAD)" >>"$GATE_LOG"
echo "| プログラム | VM 命令 | native 命令 |"
echo "|---|---:|---:|"
echo "| \`fib\` | 1 | $(cat "$root/bench/fib") |"
echo "| \`loop\` | 1 | 1000000 |"
