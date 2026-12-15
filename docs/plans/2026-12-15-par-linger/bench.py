#!/usr/bin/env python3
"""条件を交互にして、子のプロセスの実時間、CPU時間、自発的な文脈切り替えを測る。

使い方: bench.py [--timeout 秒] ラベル N 巡 回 LOADONLY(0|1) ファイル [引数...] -- 名前=バイナリ ...
巡と条件ごとに、全体の中央値 (ms)、LOADONLYが1なら`--load-only`の中央値と実行の分 (全体 - ロード)、CPU時間の中央値
(子の`ru_utime + ru_stime`。和は正確で、userとsysの分け方だけが刻みに従う)、`ru_nvcsw`の中央値、生の値を出す。
"""
import os, statistics, subprocess, sys, time


def one(timeout, binary, n, file, args, load_only):
    cmd = ["timeout", str(timeout), binary, "run", "--workers", str(n)]
    if load_only:
        cmd.append("--load-only")
    cmd += [file] + args
    t0 = time.perf_counter()
    p = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    _, status, ru = os.wait4(p.pid, 0)
    t1 = time.perf_counter()
    if status != 0:
        print(f"FAIL {cmd} status={status}", file=sys.stderr, flush=True)
    return (t1 - t0) * 1000.0, (ru.ru_utime + ru.ru_stime) * 1000.0, ru.ru_nvcsw


def main():
    argv = sys.argv[1:]
    timeout = 120
    if argv[:1] == ["--timeout"]:
        timeout, argv = int(argv[1]), argv[2:]
    sep = argv.index("--")
    label, n, rounds, runs, lo, file, *args = argv[:sep]
    n, rounds, runs, lo = int(n), int(rounds), int(runs), int(lo)
    conds = [c.split("=", 1) for c in argv[sep + 1:]]
    for r in range(1, rounds + 1):
        whole = {name: [] for name, _ in conds}
        load = {name: [] for name, _ in conds}
        for _ in range(runs):
            for name, b in conds:
                whole[name].append(one(timeout, b, n, file, args, False))
        if lo:
            for _ in range(runs):
                for name, b in conds:
                    load[name].append(one(timeout, b, n, file, args, True)[0])
        for name, _ in conds:
            w = [x[0] for x in whole[name]]
            cpu = [x[1] for x in whole[name]]
            csw = [x[2] for x in whole[name]]
            mw = statistics.median(w)
            ml = statistics.median(load[name]) if lo else float("nan")
            print(
                f"{label} N={n} round={r} cond={name} whole_ms={mw:.1f} load_ms={ml:.1f} run_ms={mw - ml:.1f} "
                f"cpu_ms={statistics.median(cpu):.1f} nvcsw={statistics.median(csw):.0f} "
                f"walls={[round(x, 1) for x in w]} cpus={[round(x, 1) for x in cpu]}",
                flush=True,
            )


if __name__ == "__main__":
    main()
