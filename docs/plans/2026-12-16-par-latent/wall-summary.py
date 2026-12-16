#!/usr/bin/env python3
"""wall-u1.shの出力から、U1の実時間の線を判定する。使い方: wall-summary.py wall.txt

行ごとの値は、巡ごとの実行の分の比 cand / base の、巡の中央値である。呼び出しだけの5つの行は、その5つの平均が
+6.0%以下。確保の多い4つの行は、どれも+3.0%以下。bas2 / baseは床として出すだけで、判定しない。"""
import re, statistics, sys
from collections import defaultdict

CALLS = ["fib38", "tak", "ack", "evenodd", "fib3"]
ALLOCS = ["rbtree_long", "std_map_long", "list_long", "orders_long"]
rows = defaultdict(dict)
load = None
for line in open(sys.argv[1]):
    if line.startswith("LOAD start") and load is None:
        load = float(re.search(r"load average: ([0-9.]+)", line).group(1))
    m = re.match(r"(\S+) N=1 round=(\d+) cond=(\S+) whole_ms=\S+ load_ms=\S+ run_ms=(\S+)", line)
    if m:
        rows[m.group(1)].setdefault(int(m.group(2)), {})[m.group(3)] = float(m.group(4))


def change(label, cond):
    per = [c[cond] / c["base"] - 1 for _, c in sorted(rows[label].items())]
    return 100 * statistics.median(per), " ".join(f"{100 * p:+.2f}" for p in per)


ok = True
calls = []
for label in CALLS + ALLOCS:
    if label not in rows:
        print(f"MISSING {label}")
        ok = False
        continue
    c, per = change(label, "cand")
    f, _ = change(label, "bas2")
    line = ""
    if label in ALLOCS:
        good = c <= 3.0
        ok &= good
        line = f" line +3.00% {'PASS' if good else 'FAIL'}"
    else:
        calls.append(c)
    print(f"{label}: cand {c:+.2f}% (rounds {per}); bas2 {f:+.2f}%{line}")
if len(calls) == len(CALLS):
    mean = statistics.mean(calls)
    good = mean <= 6.0
    ok &= good
    print(f"mean of the five call-only rows: {mean:+.2f}% line +6.00% {'PASS' if good else 'FAIL'}")
quiet = load is not None and load < 1.0
print(f"LOAD start {load} {'ok' if quiet else 'HIGH: repeat the whole run'}")
print("WALL", "PASS" if ok and quiet else "FAIL")
