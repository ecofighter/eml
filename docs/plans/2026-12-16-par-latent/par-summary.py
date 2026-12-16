#!/usr/bin/env python3
"""par-wall.shの出力から、L4-L7を判定する。使い方: par-summary.py par.txt

L4: どの巡でも、candのN = 2、4、8の実行の分が、同じ巡のcandのN = 1の1.5倍以下。
L5: どの巡でも、candの実行の分が、N = 2でbaseの0.50倍以下、N = 4と8で0.25倍以下。
L6: どの巡でも、candのN = 4と8の自発的な文脈切り替えの中央値が1,000以下。
L7: pfib 30のN = 4と8で、巡ごとの比 cand / base の中央値が0.80以下。L7は出すだけで、PARの合否に入れない。N = 2は
比を出すだけである。"""
import re, statistics, sys
from collections import defaultdict

rows = defaultdict(dict)
load = None
for line in open(sys.argv[1]):
    if line.startswith("LOAD start") and load is None:
        load = float(re.search(r"load average: ([0-9.]+)", line).group(1))
    m = re.match(r"(\S+) N=(\d+) round=(\d+) cond=(\S+) whole_ms=\S+ load_ms=\S+ run_ms=(\S+) cpu_ms=\S+ nvcsw=(\S+)", line)
    if m:
        label, n, r, c, run, csw = m.groups()
        rows[(label, int(n))].setdefault(int(r), {})[c] = (float(run), float(csw))
ok = True


def judge(text, value, line):
    global ok
    good = value <= line
    ok &= good
    print(f"  {text}: {value:.3f} line {line} {'PASS' if good else 'FAIL'}")


one = rows[("par_flat", 1)]
print("L4: cand at N / cand at N=1, per round")
for n in (2, 4, 8):
    for r, c in sorted(rows[("par_flat", n)].items()):
        judge(f"N={n} round={r}", c["cand"][0] / one[r]["cand"][0], 1.5)
print("L5: cand / base, per round")
for n, line in [(2, 0.50), (4, 0.25), (8, 0.25)]:
    for r, c in sorted(rows[("par_flat", n)].items()):
        judge(f"N={n} round={r}", c["cand"][0] / c["base"][0], line)
print("L6: cand nvcsw, per round")
for n in (4, 8):
    for r, c in sorted(rows[("par_flat", n)].items()):
        judge(f"N={n} round={r} (base {c['base'][1]:.0f})", c["cand"][1], 1000)
print("L7: pfib 30, median over rounds of cand / base")
for n in (2, 4, 8):
    ratio = statistics.median(c["cand"][0] / c["base"][0] for c in rows[("pfib30", n)].values())
    mark = "" if n == 2 else (" line 0.8 met" if ratio <= 0.80 else " line 0.8 NOT met")
    print(f"  N={n} (reported): {ratio:.3f}{mark}")
for r, c in sorted(one.items()):
    print(f"(reported) par_flat N=1 round={r}: cand / base {c['cand'][0] / c['base'][0]:.3f}")
quiet = load is not None and load < 1.0
print(f"LOAD start {load} {'ok' if quiet else 'HIGH: repeat the whole run'}")
print("PAR", "PASS" if ok and quiet else "FAIL")
