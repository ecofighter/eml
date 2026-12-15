"""1つのworkerの`pfib 30`を、親と変更の2つのバイナリで交互に21回ずつ3巡流し、巡ごとの中央値を比べる
(docs/implementation/testing.mdの「`eml_steps`の検証」)。リポジトリの根で流す。使い方: forkpath.py 親 変更"""
import subprocess, time, statistics, sys
bins = {"base": sys.argv[1], "cand": sys.argv[2]}
for r in range(1, 4):
    t = {k: [] for k in bins}
    for _ in range(21):
        for k, b in bins.items():
            s = time.perf_counter()
            subprocess.run(["timeout", "20", "taskset", "-c", "0-7", b, "run", "--workers", "1", "bench/pfib.em", "30"], stdout=subprocess.DEVNULL, check=True)
            t[k].append((time.perf_counter() - s) * 1000)
    mb, mc = statistics.median(t["base"]), statistics.median(t["cand"])
    print(f"round {r}: base {mb:.1f} ms cand {mc:.1f} ms change {100*(mc/mb-1):+.2f}%", flush=True)
