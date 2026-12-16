#!/usr/bin/env python3
"""ir-rows.shの出力から、段par-latentの命令の数の線を判定する。使い方: ir-summary.py u1|u2|u3 raw.txt

u1 (条件base、cand): bench/のどの行もプロセス全体が+4.5%以下、逐次の行の全体の差の中央値が+2.0%以下、
fib 38の実行の分が+7.5%以下、pfib 30と1,000,000回の平らなループの実行の分が+1.0%以下。
u2 (条件u1、cand): `par`でないbench/の行はプロセス全体が+0.5%以下、pfib 30とpfib_cos 30の実行の分が+5.0%以下。
`par`の行のほかの差は出すだけである。
u3 (条件base、u1、cand、あればu2): L1、L2、L3、L8はbaseに対する実行の分の比、L11とL12はu1に対する実行の分の差。"""
import re, statistics, sys

PAR = {"par_map", "par_map_unboxed", "par_reduce", "par_tabulate_float", "par_tabulate_int", "par_tree", "pfib",
       "pfib_coarse", "par_flat", "pfib_cos"}
EXTRA = {"fib38", "pfib30", "par_flat1m", "pfib_cos30"}
mode, raw = sys.argv[1], sys.argv[2]
d = {}
for line in open(raw):
    m = re.match(r"(\S+) (\S+) N=1 whole=(\d*) load=(\d*) run=(-?\d+)$", line.strip())
    if m:
        d.setdefault(m.group(1), {})[m.group(2)] = (int(m.group(3) or 0), int(m.group(4) or 0), int(m.group(5)))
ok = True


def get(row, cond):
    global ok
    v = d.get(row, {}).get(cond)
    if not v or v[0] == 0 or v[1] == 0:
        print(f"MISSING {row} {cond}")
        ok = False
        return None
    return v


def pct(a, b):
    return 100 * (a / b - 1)


def judge(name, value, line, unit="%"):
    global ok
    good = value <= line
    ok &= good
    print(f"  {name}: {value:+.2f}{unit} line {line:+.2f}{unit} {'PASS' if good else 'FAIL'}")


bench = sorted(r for r in d if r not in EXTRA)
if mode == "u1":
    seq = []
    print("U1: whole Ir per bench row, cand against base (line +4.5%)")
    for r in bench:
        b, c = get(r, "base"), get(r, "cand")
        if not (b and c):
            continue
        w = pct(c[0], b[0])
        if r not in PAR:
            seq.append(w)
        judge(f"{r} whole (run {pct(c[2], b[2]):+.2f}%)", w, 4.5)
    print(f"U1: median of the {len(seq)} sequential rows' whole Ir")
    judge("median", statistics.median(seq), 2.0)
    for r, line in [("fib38", 7.5), ("pfib30", 1.0), ("par_flat1m", 1.0)]:
        b, c = get(r, "base"), get(r, "cand")
        if b and c:
            judge(f"{r} run Ir", pct(c[2], b[2]), line)
elif mode == "u2":
    print("U2: whole Ir per sequential bench row, cand against u1 (line +0.5%)")
    for r in bench:
        if r in PAR:
            continue
        u, c = get(r, "u1"), get(r, "cand")
        if u and c:
            judge(f"{r} whole", pct(c[0], u[0]), 0.5)
    print("U2: run Ir of the all-promoted path, cand against u1 (line +5.0%)")
    for r in ["pfib30", "pfib_cos30"]:
        u, c = get(r, "u1"), get(r, "cand")
        if u and c:
            judge(f"{r} run Ir", pct(c[2], u[2]), 5.0)
    print("U2 (reported): par rows, cand against u1")
    for r in sorted((set(bench) & PAR) | {"par_flat1m"}):
        u, c = d.get(r, {}).get("u1"), d.get(r, {}).get("cand")
        if u and c and u[0] and u[2]:
            print(f"  {r} whole {pct(c[0], u[0]):+.2f}% run {pct(c[2], u[2]):+.2f}%")
elif mode == "u3":
    print("U3: run Ir, cand against base (L1, L2, L3, L8)")
    for name, r, line in [("L1", "pfib30", -25.0), ("L2", "pfib", -25.0), ("L3", "par_flat1m", -35.0),
                          ("L8", "par_tree", -20.0)]:
        b, c = get(r, "base"), get(r, "cand")
        if b and c:
            judge(f"{name} {r}", pct(c[2], b[2]), line)
    print("U3: run Ir, cand against u1 (L11, line +5.0%)")
    u, c = get("pfib_cos30", "u1"), get("pfib_cos30", "cand")
    if u and c:
        judge("L11 pfib_cos30", pct(c[2], u[2]), 5.0)
    print("U3: run Ir, cand against u1 (L12, line +0.5%)")
    for r in ["par_map", "par_reduce", "par_tabulate_float", "par_tabulate_int", "par_map_unboxed"]:
        u, c = get(r, "u1"), get(r, "cand")
        if u and c:
            judge(f"L12 {r}", pct(c[2], u[2]), 0.5)
    u, c = d.get("par_flat1m", {}).get("u2"), d.get("par_flat1m", {}).get("cand")
    if u and c:
        judge("latent path par_flat1m run Ir against u2", pct(c[2], u[2]), 0.5)
    print("U3 (reported): whole Ir, cand against u1, rows above +0.5%")
    for r in bench:
        u, c = d.get(r, {}).get("u1"), d.get(r, {}).get("cand")
        if u and c and u[0] and pct(c[0], u[0]) > 0.5:
            print(f"  {r} whole {pct(c[0], u[0]):+.2f}% run {pct(c[2], u[2]):+.2f}%")
else:
    sys.exit("使い方: ir-summary.py u1|u2|u3 raw.txt")
print("IR", "PASS" if ok else "FAIL")
