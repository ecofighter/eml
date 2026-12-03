- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.99.1 (58cf8f9c3 2026-10-13)
- Python: Python 3.15.2
- コミット: 7ec4d34-dirty
- 入力: スクリプトの入力は bench/scripts/gen.py が作る。大きさは表の「大きさ」の欄にある

スクリプト

| 計測 | 大きさ | eml の実時間 (s) | Python の実時間 (s) | 比 (eml / Python) | eml の最大 RSS (MB) | Python の最大 RSS (MB) |
|---|---:|---:|---:|---:|---:|---:|
| `wc` | 9000 KiB | 0.34 | 0.04 | 8.5 | 31 | 71 |
| `grep -n` | 70000 KiB | 0.26 | 0.27 | 1.0 | 14 | 11 |
| `logstat` | 6700 KiB | 0.26 | 0.14 | 1.9 | 15 | 14 |
| `logstat --whole` | 6700 KiB | 0.26 | 0.13 | 2.0 | 35 | 38 |
| `csv2jsonl` | 2900 KiB | 0.27 | 0.24 | 1.1 | 22 | 47 |
| `https-get` | 600 MiB | 0.43 | 0.63 | 0.7 | 620 | 791 |

数値計算

| 計測 | 大きさ | eml の実時間 (s) | Python の実時間 (s) | 比 (eml / Python) | eml の最大 RSS (MB) | Python の最大 RSS (MB) |
|---|---:|---:|---:|---:|---:|---:|
| nbody | 140000 | 0.37 | 0.76 | 0.5 | 14 | 10 |
| spectral-norm | 430 | 0.28 | 0.60 | 0.5 | 14 | 9 |
| mandelbrot | 480 | 0.22 | 0.36 | 0.6 | 13 | 9 |
| fannkuch-redux | 9 | 0.63 | 0.32 | 2.0 | 15 | 9 |
| sieve | 2750000 | 0.33 | 0.18 | 1.8 | 34 | 30 |
| nbody (native) | 140000 | 0.14 | 0.76 | 0.2 | 17 | 9 |
| spectral-norm (native) | 430 | 0.05 | 0.59 | 0.1 | 16 | 9 |
| mandelbrot (native) | 480 | 0.03 | 0.35 | 0.1 | 16 | 9 |
| fannkuch-redux (native) | 9 | 0.22 | 0.32 | 0.7 | 17 | 9 |
| sieve (native) | 2750000 | 0.10 | 0.18 | 0.6 | 36 | 30 |

C/Rust との比

| 計測 | 大きさ | eml の実時間 (s) | Rust の実時間 (s) | eml の空 (s) | Rust の空 (s) | 比 (eml / Rust) |
|---|---:|---:|---:|---:|---:|---:|
| `wc` | 100000 KiB | 3.74 | 0.13 | 0.00 | 0.00 | 28.8 |
| `grep -n` | 100000 KiB | 0.37 | 0.08 | 0.00 | 0.00 | 4.6 |
| `logstat` | 100000 KiB | 3.66 | 0.29 | 0.00 | 0.00 | 12.6 |
| `logstat --whole` | 100000 KiB | 3.69 | 0.33 | 0.00 | 0.00 | 11.2 |
| `csv2jsonl` | 50000 KiB | 4.28 | 0.24 | 0.00 | 0.00 | 17.8 |
