- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.99.1 (58cf8f9c3 2026-10-13)
- valgrind: valgrind-3.27.1
- コミット: 7ec4d34-dirty

| 計測 | 命令の数 (Ir) | 実時間 (s) |
|---|---:|---:|
| `empty` | 417489 | 0.00 |
| `list` | 1281213173 | 0.07 |
| `box-list` | 4356337010 | 0.13 |
| `dup` | 280422023 | 0.00 |
| `free` | 1890421840 | 0.08 |
| `map` | 1856212507 | 0.08 |
| `map-reuse` | 736212522 | 0.04 |
| `append` | 242695485 | 0.01 |
| `perform` | 530425317 | 0.01 |
| `perform-deep` | 810432127 | 0.03 |
| `handle` | 680424680 | 0.02 |
| `yield` | 770424176 | 0.03 |
| `mask` | 4050428396 | 0.12 |
| `poll` | 1100422545 | 0.03 |

extern の計測 (rt_extern_bench)

| 計測 | 命令の数 (Ir) | 実時間 (s) |
|---|---:|---:|
| `string-eq` | 88069736 | 0.00 |
| `string-eq-early` | 300727207 | 0.01 |
| `compare` | 88498054 | 0.00 |
| `concat-copy` | 1139427709 | 0.04 |
| `show-int` | 2180424936 | 0.08 |
| `show-int-long` | 4950424946 | 0.17 |
| `show-string` | 3340726440 | 0.12 |
| `show-string-dense` | 8291126166 | 0.38 |
| `println-block` | 126482189 | 0.01 |
| `println-line` | 260425714 | 0.08 |
| `read-all` | 330233392 | 0.03 |
| `read-all-unsized` | 310901049 | 0.03 |
| `find-byte-1mib` | 1454913631 | 0.04 |
| `find-byte-1mib-position` | 5255993649 | 0.20 |
| `find-bytes-1mib` | 418425960 | 0.01 |
| `find-bytes-1mib-windows` | 3479702881 | 0.17 |
| `find-byte` | 1080425125 | 0.02 |
| `find-byte-swar` | 1140425135 | 0.03 |
| `find-sub` | 2250426575 | 0.07 |
| `find-sub-contains` | 1740426542 | 0.06 |
| `slice-short` | 2100425151 | 0.08 |
| `slice-short-box` | 1100425143 | 0.03 |
| `read-all-bytes` | 1489098874 | 0.37 |
| `read-all-bytes-std` | 60024342 | 0.20 |
| `read-line-bytes-64mib` | 635626898 | 0.06 |
| `read-line-bytes-64mib-std` | 564008312 | 0.06 |
| `stdout-write-line-10m` | 1890825803 | 0.13 |

ネイティブの実行系のエントリ (nrt_bench)

| 計測 | 命令の数 (Ir) | 実時間 (s) |
|---|---:|---:|
| `enter` | 360423831 | 0.02 |
| `entry-plain` | 800423884 | 0.07 |
| `entry-shim` | 800423880 | 0.07 |

eml / 参照の比 (1 MiB の2組は目標が2倍、続く4組は予算の行、最後の組は記録だけの行。docs/implementation/benchmarks.md)

| eml の計測 | 参照の計測 | 命令の数の比 | 実時間の比 |
|---|---|---:|---:|
| `find-byte-1mib` | `find-byte-1mib-position` | 0.28 | 0.20 |
| `find-bytes-1mib` | `find-bytes-1mib-windows` | 0.12 | 0.06 |
| `find-byte` | `find-byte-swar` | 0.95 | 0.67 |
| `find-sub` | `find-sub-contains` | 1.29 | 1.17 |
| `slice-short` | `slice-short-box` | 1.91 | 2.67 |
| `read-all-bytes` | `read-all-bytes-std` | 24.81 | 1.85 |
| `read-line-bytes-64mib` | `read-line-bytes-64mib-std` | 1.13 | 1.00 |
