#!/usr/bin/env python3
"""gate.shの出力から段par-lingerのゲートの判定を出す。使い方: summary.py raw.txt

G1の線 (計画とともに承認した線の修正による): 平らなループの実行の分が、どの巡でも、baseとcand0の両方に対して、
N = 2で60%以上、N = 4と8で95%以上減る。自発的な文脈切り替えは、N = 2、4、8のどの巡でも、baseとcand0の両方に
対して95%以上減る。"""
import re, statistics, sys
from collections import defaultdict

rows = defaultdict(dict)  # (ラベル, N) -> 巡 -> 条件 -> (全体, 実行の分, CPU, nvcsw)
for line in open(sys.argv[1]):
    m = re.match(r"(\S+) N=(\d+) round=(\d+) cond=(\S+) whole_ms=(\S+) load_ms=(\S+) run_ms=(\S+) cpu_ms=(\S+) nvcsw=(\S+)", line)
    if m:
        label, n, r, c, whole, _, run, cpu, csw = m.groups()
        rows[(label, int(n))].setdefault(int(r), {})[c] = (float(whole), float(run), float(cpu), float(csw))

ok = True
print("G1: m5_flat run part, cand / base and cand / cand0 per round")
for n, line in [(2, 0.40), (4, 0.05), (8, 0.05)]:
    for r, c in sorted(rows[("M5", n)].items()):
        vb, v0 = c["cand"][1] / c["base"][1], c["cand"][1] / c["cand0"][1]
        good = vb <= line and v0 <= line
        ok &= good
        print(f"  N={n} round={r} cand={c['cand'][1]:.1f} base={c['base'][1]:.1f} cand0={c['cand0'][1]:.1f} "
              f"vs base {vb:.3f} vs cand0 {v0:.3f} line {line} {'PASS' if good else 'FAIL'}")
print("G1: m5_flat voluntary context switches, cand / base and cand / cand0 per round")
for n in (2, 4, 8):
    for r, c in sorted(rows[("M5", n)].items()):
        vb, v0 = c["cand"][3] / c["base"][3], c["cand"][3] / c["cand0"][3]
        good = vb <= 0.05 and v0 <= 0.05
        ok &= good
        print(f"  N={n} round={r} cand={c['cand'][3]:.0f} base={c['base'][3]:.0f} cand0={c['cand0'][3]:.0f} "
              f"vs base {vb:.4f} vs cand0 {v0:.4f} line 0.05 {'PASS' if good else 'FAIL'}")
print("G1 (reported): m5_flat N=1, cand / base")
for r, c in sorted(rows[("M5", 1)].items()):
    print(f"  N=1 round={r} run cand={c['cand'][1]:.1f} base={c['base'][1]:.1f} ratio {c['cand'][1] / c['base'][1]:.3f}")
g2 = [k for k in rows if k[0].startswith("G2:")]
print("G2: per row, floor = median over rounds of |base2 - base| / base; allowance = max(5%, 2 x floor)")
for k in sorted(g2):
    for i, what in [(0, "wall"), (2, "cpu")]:
        floor = statistics.median(abs(c["base2"][i] - c["base"][i]) / c["base"][i] for c in rows[k].values())
        allow = max(0.05, 2 * floor)
        ratio = statistics.median(c["cand"][i] / c["base"][i] for c in rows[k].values())
        layout = statistics.median(c["cand0"][i] / c["base"][i] for c in rows[k].values())
        good = ratio <= 1 + allow
        ok &= good
        print(f"  {k[0][3:]} {what}: cand/base {ratio:.3f} (cand0/base {layout:.3f}; floor {floor:.3f}, allowance {allow:.3f}) "
              f"{'PASS' if good else 'FAIL'}")
print("G3 (reported): cand/base CPU and wall, median over rounds")
for k in sorted(x for x in rows if x[0].startswith("G3:")):
    cpu = statistics.median(c["cand"][2] / c["base"][2] for c in rows[k].values())
    wall = statistics.median(c["cand"][0] / c["base"][0] for c in rows[k].values())
    flag = " ABOVE 10% CPU" if cpu > 1.10 else ""
    print(f"  {k[0][3:]} N={k[1]} cpu {cpu:.3f} wall {wall:.3f}{flag}")
for line in open(sys.argv[1]):
    if line.startswith("LOAD "):
        print(line.rstrip())
print("GATE", "PASS" if ok else "FAIL")
