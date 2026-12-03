# Pin variants: where `pin_one_page` sits, with and without the `blocks_in` reservation

Facts only. Linux x86_64 (WSL2), valgrind-3.27.1, rustc 1.99.1 (58cf8f9c3 2026-10-13), all through `.git/nc-keep/jt/dev.sh`.

## Variants and how they were built

- **P** = 403a6d05 as committed (scratch clone `x`).
- **A** = P + the staged change (`git -C /home/arakaki/Projects/eml diff --cached > pin.patch`, `git apply`; pin call before the `match`).
- **B** = P + the same `pin_one_page` function, its call moved to the end of `main`: in `rt_bench` and `rt_extern_bench` after the `match` (last statement of `main`), in `nrt_bench` after `println!("{x}")`. No case calls `exit`/`abort` (`grep -n "exit\|abort"` on the three files: no hits), so every case returns before the pin runs. In `rt_bench` every case owns its `Heap` and drops it inside the case function (e.g. `list()`, `rt_bench.rs:79-86`), so in B the measured heap is dropped before the pin starts. The docs part of the staged patch was not applied in B (code only).
- **R** = `rtres-local` (20bef471) as committed (scratch clone `r`; only change vs P: one `out.reserve((limit - FIRST_BLOCK) / block_bytes);` in `Pages::blocks_in`, `crates/eml_rt/src/alloc.rs`).
- **C** = R + `pin.patch` (A on top of R).
- **D** = R + the B patch.
- Clones `x` and `r` have equal path lengths; each has its own `CARGO_TARGET_DIR` (`tx`, `tr`). Variants in one clone were built in turn in the same target dir and the three binaries copied out after each build; all 18 binaries have distinct md5 sums.
- Build: `cargo build --release -p eml_rt -p eml_nrt --example rt_bench --example rt_extern_bench --example nrt_bench` (as `bench/rt.sh`).
- Count: one count per row and variant, `bench_count` from `bench/measure.sh` sourced unchanged (`valgrind --tool=cachegrind --cache-sim=no --branch-sim=no ...`, `I refs`). Driver looped row by row, variants P A B R C D interleaved, one valgrind at a time, nothing else running (06:10:59-06:19:44 JST).
- Row set: all 14 `rt_bench` rows, the 18 `rt_extern_bench` rows that are gated, and the 3 `nrt_bench` rows. Not measured: `println-*`, `read-*`, `stdout-*` (not gated).

## `nm -C` (grep `return_page|PINNED|PINS`)

- P: no lines in `rt_bench`, `rt_extern_bench`, `nrt_bench`.
- A and B (identical addresses between A and B):
  - rt_bench: `000000000001c130 t eml_rt::alloc::return_page`, `0000000000079a60 b eml_rt::alloc::PINS`, `0000000000079a80 b eml_rt::alloc::PINNED`
  - rt_extern_bench: `000000000001ed00 t ...return_page`, `000000000008aa60 b ...PINS`, `000000000008aa80 b ...PINNED`
  - nrt_bench: `000000000001c680 t ...return_page`, `0000000000075a60 b ...PINS`, `0000000000075a80 b ...PINNED`
- R (no pin patch): all three present: rt_bench `000000000001bd90 t return_page`, `0000000000076a60 B PINS`, `0000000000076a80 B PINNED`; rt_extern_bench `1ed70 t`, `86a60 B`, `86a80 B`; nrt_bench `1add0 t`, `70a60 B`, `70a80 B`.
- C and D (identical addresses between C and D): rt_bench `1e210 t return_page`, `79a60 B PINS`, `79a80 B PINNED`; rt_extern_bench `211f0 t`, `8ba60 B`, `8ba80 B`; nrt_bench `1e760 t`, `75a60 B`, `75a80 B`.

## Counts and differences (cachegrind `I refs`)

"gated" = read by `bench/rt-gate.sh` (docs/implementation/benchmarks.md:180).

| row | gated | P | A | B | R | C | D | A-P | B-P | R-P | C-R | D-R |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `list` | yes | 1,281,207,939 | 1,287,250,505 | 1,287,251,827 | 1,279,893,831 | 1,279,827,867 | 1,279,828,130 | +6,042,566 | +6,043,888 | -1,314,108 | -65,964 | -65,701 |
| `map` | yes | 1,856,207,273 | 1,862,249,839 | 1,862,251,161 | 1,854,893,165 | 1,854,827,201 | 1,854,827,464 | +6,042,566 | +6,043,888 | -1,314,108 | -65,964 | -65,701 |
| `map-reuse` | yes | 736,207,288 | 742,249,854 | 742,251,176 | 734,893,180 | 734,827,216 | 734,827,479 | +6,042,566 | +6,043,888 | -1,314,108 | -65,964 | -65,701 |
| `box-list` | yes | 4,356,337,322 | 4,356,334,208 | 4,356,347,887 | 4,356,337,334 | 4,356,334,271 | 4,356,347,950 | -3,114 | +10,565 | +12 | -3,063 | +10,616 |
| `dup` | yes | 280,422,279 | 280,428,430 | 280,428,603 | 280,422,384 | 280,428,547 | 280,428,720 | +6,151 | +6,324 | +105 | +6,163 | +6,336 |
| `empty` | no | 417,745 | 424,821 | 424,821 | 417,757 | 424,884 | 424,884 | +7,076 | +7,076 | +12 | +7,127 | +7,127 |
| `free` | yes | 1,890,422,096 | 1,890,428,247 | 1,890,428,420 | 1,890,422,201 | 1,890,428,364 | 1,890,428,537 | +6,151 | +6,324 | +105 | +6,163 | +6,336 |
| `append` | yes | 242,695,741 | 242,702,270 | 242,701,988 | 242,696,374 | 242,702,555 | 242,702,273 | +6,529 | +6,247 | +633 | +6,181 | +5,899 |
| `perform` | yes | 530,425,568 | 530,431,537 | 530,431,710 | 530,425,719 | 530,431,682 | 530,431,855 | +5,969 | +6,142 | +151 | +5,963 | +6,136 |
| `perform-deep` | yes | 810,432,378 | 810,437,973 | 810,438,941 | 810,430,381 | 810,436,478 | 810,436,968 | +5,595 | +6,563 | -1,997 | +6,097 | +6,587 |
| `handle` | yes | 680,424,931 | 680,430,900 | 680,431,073 | 680,425,082 | 680,431,045 | 680,431,218 | +5,969 | +6,142 | +151 | +5,963 | +6,136 |
| `yield` | yes | 770,424,427 | 770,430,374 | 770,430,551 | 770,424,532 | 770,430,491 | 770,430,668 | +5,947 | +6,124 | +105 | +5,959 | +6,136 |
| `mask` | yes | 4,050,428,647 | 4,050,434,571 | 4,050,435,225 | 4,050,427,724 | 4,050,433,687 | 4,050,433,860 | +5,924 | +6,578 | -923 | +5,963 | +6,136 |
| `poll` | yes | 1,100,422,796 | 1,100,428,880 | 1,100,429,353 | 1,100,422,855 | 1,100,428,969 | 1,100,429,442 | +6,084 | +6,557 | +59 | +6,114 | +6,587 |
| `concat-copy` | yes | 1,139,428,021 | 1,157,433,737 | 1,157,434,173 | 1,157,428,144 | 1,157,433,799 | 1,157,434,275 | +18,005,716 | +18,006,152 | +18,000,123 | +5,655 | +6,131 |
| `show-string` | yes | 3,340,726,752 | 3,342,532,444 | 3,342,532,875 | 3,342,526,829 | 3,342,532,478 | 3,342,532,949 | +1,805,692 | +1,806,123 | +1,800,077 | +5,649 | +6,120 |
| `show-string-dense` | yes | 8,291,126,478 | 8,292,932,170 | 8,292,932,601 | 8,292,926,555 | 8,292,932,204 | 8,292,932,675 | +1,805,692 | +1,806,123 | +1,800,077 | +5,649 | +6,120 |
| `string-eq` | yes | 88,070,048 | 88,075,848 | 88,076,220 | 88,070,143 | 88,076,113 | 88,076,041 | +5,800 | +6,172 | +95 | +5,970 | +5,898 |
| `string-eq-early` | yes | 300,727,503 | 300,733,316 | 300,733,655 | 300,727,598 | 300,733,345 | 300,733,729 | +5,813 | +6,152 | +95 | +5,747 | +6,131 |
| `compare` | yes | 88,498,303 | 88,504,412 | 88,504,473 | 88,498,398 | 88,504,496 | 88,504,552 | +6,109 | +6,170 | +95 | +6,098 | +6,154 |
| `show-int` | yes | 2,180,425,185 | 2,180,431,160 | 2,180,431,328 | 2,180,425,290 | 2,180,431,272 | 2,180,431,358 | +5,975 | +6,143 | +105 | +5,982 | +6,068 |
| `show-int-long` | yes | 4,950,425,258 | 4,950,431,233 | 4,950,431,401 | 4,950,425,363 | 4,950,431,345 | 4,950,431,431 | +5,975 | +6,143 | +105 | +5,982 | +6,068 |
| `find-byte-1mib` | yes | 1,454,913,943 | 1,454,919,995 | 1,454,920,059 | 1,454,914,020 | 1,454,920,079 | 1,454,920,138 | +6,052 | +6,116 | +77 | +6,059 | +6,118 |
| `find-byte-1mib-position` | yes | 5,255,993,915 | 5,255,999,967 | 5,256,000,031 | 5,255,993,992 | 5,256,000,051 | 5,256,000,110 | +6,052 | +6,116 | +77 | +6,059 | +6,118 |
| `find-bytes-1mib` | yes | 418,426,272 | 418,432,342 | 418,432,406 | 418,426,395 | 418,432,454 | 418,432,513 | +6,070 | +6,134 | +123 | +6,059 | +6,118 |
| `find-bytes-1mib-windows` | yes | 3,479,703,147 | 3,486,467,617 | 3,486,467,681 | 3,479,703,270 | 3,486,467,729 | 3,486,467,788 | +6,764,470 | +6,764,534 | +123 | +6,764,459 | +6,764,518 |
| `find-byte` | yes | 1,080,425,437 | 1,090,431,410 | 1,080,431,580 | 1,080,425,542 | 1,090,431,522 | 1,080,431,610 | +10,005,973 | +6,143 | +105 | +10,005,980 | +6,068 |
| `find-byte-swar` | yes | 1,140,425,447 | 1,140,431,422 | 1,140,431,590 | 1,140,425,552 | 1,140,431,534 | 1,140,431,620 | +5,975 | +6,143 | +105 | +5,982 | +6,068 |
| `find-sub` | yes | 2,250,426,824 | 2,250,432,817 | 2,250,432,908 | 2,250,426,975 | 2,250,432,957 | 2,250,433,043 | +5,993 | +6,084 | +151 | +5,982 | +6,068 |
| `find-sub-contains` | yes | 1,740,426,854 | 1,740,432,847 | 1,740,432,938 | 1,740,427,005 | 1,740,432,987 | 1,740,433,073 | +5,993 | +6,084 | +151 | +5,982 | +6,068 |
| `slice-short` | yes | 2,100,425,463 | 2,100,431,438 | 2,100,431,606 | 2,100,425,568 | 2,100,431,550 | 2,100,431,636 | +5,975 | +6,143 | +105 | +5,982 | +6,068 |
| `slice-short-box` | yes | 1,100,425,455 | 1,100,431,430 | 1,100,431,598 | 1,100,425,560 | 1,100,431,542 | 1,100,431,628 | +5,975 | +6,143 | +105 | +5,982 | +6,068 |
| `enter` | no | 360,424,106 | 360,436,743 | 360,438,336 | 360,424,165 | 360,436,832 | 360,438,425 | +12,637 | +14,230 | +59 | +12,667 | +14,260 |
| `entry-plain` | no | 800,424,159 | 800,436,796 | 800,438,389 | 800,424,218 | 800,436,885 | 800,438,478 | +12,637 | +14,230 | +59 | +12,667 | +14,260 |
| `entry-shim` | no | 800,424,155 | 800,436,792 | 800,438,385 | 800,424,214 | 800,436,881 | 800,438,474 | +12,637 | +14,230 | +59 | +12,667 | +14,260 |

| row | A-P % | B-P % | R-P % | C-R % | D-R % |
|---|---:|---:|---:|---:|---:|
| `list` | +0.4716% | +0.4717% | -0.1026% | -0.0052% | -0.0051% |
| `map` | +0.3255% | +0.3256% | -0.0708% | -0.0036% | -0.0035% |
| `map-reuse` | +0.8208% | +0.8209% | -0.1785% | -0.0090% | -0.0089% |
| `box-list` | -0.0001% | +0.0002% | +0.0000% | -0.0001% | +0.0002% |
| `dup` | +0.0022% | +0.0023% | +0.0000% | +0.0022% | +0.0023% |
| `empty` | +1.6939% | +1.6939% | +0.0029% | +1.7060% | +1.7060% |
| `free` | +0.0003% | +0.0003% | +0.0000% | +0.0003% | +0.0003% |
| `append` | +0.0027% | +0.0026% | +0.0003% | +0.0025% | +0.0024% |
| `perform` | +0.0011% | +0.0012% | +0.0000% | +0.0011% | +0.0012% |
| `perform-deep` | +0.0007% | +0.0008% | -0.0002% | +0.0008% | +0.0008% |
| `handle` | +0.0009% | +0.0009% | +0.0000% | +0.0009% | +0.0009% |
| `yield` | +0.0008% | +0.0008% | +0.0000% | +0.0008% | +0.0008% |
| `mask` | +0.0001% | +0.0002% | -0.0000% | +0.0001% | +0.0002% |
| `poll` | +0.0006% | +0.0006% | +0.0000% | +0.0006% | +0.0006% |
| `concat-copy` | +1.5802% | +1.5803% | +1.5798% | +0.0005% | +0.0005% |
| `show-string` | +0.0541% | +0.0541% | +0.0539% | +0.0002% | +0.0002% |
| `show-string-dense` | +0.0218% | +0.0218% | +0.0217% | +0.0001% | +0.0001% |
| `string-eq` | +0.0066% | +0.0070% | +0.0001% | +0.0068% | +0.0067% |
| `string-eq-early` | +0.0019% | +0.0020% | +0.0000% | +0.0019% | +0.0020% |
| `compare` | +0.0069% | +0.0070% | +0.0001% | +0.0069% | +0.0070% |
| `show-int` | +0.0003% | +0.0003% | +0.0000% | +0.0003% | +0.0003% |
| `show-int-long` | +0.0001% | +0.0001% | +0.0000% | +0.0001% | +0.0001% |
| `find-byte-1mib` | +0.0004% | +0.0004% | +0.0000% | +0.0004% | +0.0004% |
| `find-byte-1mib-position` | +0.0001% | +0.0001% | +0.0000% | +0.0001% | +0.0001% |
| `find-bytes-1mib` | +0.0015% | +0.0015% | +0.0000% | +0.0014% | +0.0015% |
| `find-bytes-1mib-windows` | +0.1944% | +0.1944% | +0.0000% | +0.1944% | +0.1944% |
| `find-byte` | +0.9261% | +0.0006% | +0.0000% | +0.9261% | +0.0006% |
| `find-byte-swar` | +0.0005% | +0.0005% | +0.0000% | +0.0005% | +0.0005% |
| `find-sub` | +0.0003% | +0.0003% | +0.0000% | +0.0003% | +0.0003% |
| `find-sub-contains` | +0.0003% | +0.0003% | +0.0000% | +0.0003% | +0.0003% |
| `slice-short` | +0.0003% | +0.0003% | +0.0000% | +0.0003% | +0.0003% |
| `slice-short-box` | +0.0005% | +0.0006% | +0.0000% | +0.0005% | +0.0006% |
| `enter` | +0.0035% | +0.0039% | +0.0000% | +0.0035% | +0.0040% |
| `entry-plain` | +0.0016% | +0.0018% | +0.0000% | +0.0016% | +0.0018% |
| `entry-shim` | +0.0016% | +0.0018% | +0.0000% | +0.0016% | +0.0018% |

A-P: gated rows other than the three large-free rows above +0.1%: [('list', 0.4716303900455303), ('map', 0.32553293416602186), ('map-reuse', 0.8207696525818691), ('find-bytes-1mib-windows', 0.19439790448308608), ('find-byte', 0.9261141636745822)]
B-P: gated rows other than the three large-free rows above +0.1%: [('list', 0.4717335739206655), ('map', 0.32560415466058784), ('map-reuse', 0.8209492215730415), ('find-bytes-1mib-windows', 0.19439974372043753)]
R-P: gated rows other than the three large-free rows above +0.1%: none
C-R: gated rows other than the three large-free rows above +0.1%: [('find-bytes-1mib-windows', 0.19439758149263112), ('find-byte', 0.9261147215640335)]
D-R: gated rows other than the three large-free rows above +0.1%: [('find-bytes-1mib-windows', 0.19439927703950458)]

(The last five lines above list, per comparison, the gated rows other than `concat-copy`, `show-string`, `show-string-dense` whose difference exceeds +0.1 %.)

### Within +0.1 % of the reference? (gated rows other than the three large-free rows)

- A vs P: no. Over: `list` +0.4716 %, `map` +0.3255 %, `map-reuse` +0.8208 %, `find-bytes-1mib-windows` +0.1944 %, `find-byte` +0.9261 %.
- B vs P: no. Over: `list` +0.4717 %, `map` +0.3256 %, `map-reuse` +0.8209 %, `find-bytes-1mib-windows` +0.1944 %.
- C vs R: no. Over: `find-bytes-1mib-windows` +0.1944 %, `find-byte` +0.9261 %. (`list`/`map`/`map-reuse` -65,964 each.)
- D vs R: no. Over: `find-bytes-1mib-windows` +0.1944 %. (`list`/`map`/`map-reuse` -65,701 each.)
- R vs P: yes (largest gated non-large-free difference +633, `append`; `list`/`map`/`map-reuse` -1,314,108).

### The three large-free rows per iteration (`concat-copy` 1,000,000 iterations, `rt_extern_bench.rs:148`; `show-string*` 100,000, `:172`)

- A-P: `concat-copy` +18,005,716 = 18 x 1,000,000 + 5,716; `show-string`/`-dense` +1,805,692 = 18 x 100,000 + 5,692. Remainders match the one-off on other rows of the same binary (`string-eq` +5,800, `compare` +6,109).
- B-P: +18,006,152 and +1,806,123: 18 per iteration + 6,152 / 6,123 (`string-eq` B-P +6,172).
- R-P: +18,000,123 and +1,800,077: 18 per iteration + 123 / 77, with no pin call in R.
- C-R: +5,655 and +5,649: 0 per iteration; only the one-off (`string-eq` C-R +5,970).
- D-R: +6,131 and +6,120: 0 per iteration (`string-eq` D-R +5,898).

## Where `list`'s +6 M under A comes from (callgrind)

Command: `valgrind --tool=callgrind --callgrind-out-file=... bins/{P,A,B,R}/rt_bench list`; `callgrind_annotate --tree=caller --threshold=100`. Totals: P 1,281,205,379, A 1,287,244,997, B 1,287,247,420, R 1,279,889,433.

- A: `__memcpy_avx_unaligned_erms` 5,999,485 inclusive; its caller is the libc-internal address `0x49166c0` (5,999,124, 782 calls), which is called by `_int_realloc` 735x (5,999,524). `_int_realloc` <- `realloc` (3,677 calls) <- `RawVecInner::finish_grow` (3,676 calls) <- `RawVec<*mut eml_rt::meta::Header>::grow_one` (7,406,921 inclusive, 4,049 calls into finish_grow) <- `Pages::blocks_in` (4,038 calls, 7,500,946 inclusive) <- `<Heap<Fast> as Drop>::drop` (369 calls of blocks_in).
- P: same chain, same call counts (`realloc` 3,677, `finish_grow` 3,676, `grow_one` from `blocks_in` 4,037), but `_int_realloc` reaches the memcpy stub only 2x; `grow_one` from `blocks_in` costs 1,454,052 inclusive (A: 7,500,946). P's memcpy total is 1,290.
- B: same as A: memcpy 6,006,793, from `0x49166c0` (415 calls), `blocks_in -> grow_one` 7,503,516 inclusive, `realloc` 3,677.
- R: `blocks_in` does not appear as a caller of `grow_one` (only `fresh_page` 8x and `Control::new` 1x); memcpy total 1,290, as in P.
- So the +6 M memcpy is the push-by-push regrowth of the `Vec<*mut Header>` in `Pages::blocks_in` during `Heap::drop`: the same number of `realloc` calls, of which far more copy (735 in A against 2 in P).
- About the guess "the pin's allocations before the case change glibc's layout": in B no pin code runs before the measured `Heap` is dropped, and B shows the same +6,043,888 on `list`/`map`/`map-reuse`. The pin's allocations before the case are therefore not needed for the effect.
- Allocation calls differ between P and B in where `free` is called from during the drop: P `free` <- `Heap::drop` 368x and `Pages::drop` 369x; B `free` <- `Heap::drop` 369x and `eml_rt::alloc::return_page` 369x (plus the pin's own calls).

## Other rows that moved (not asked, found in the run)

- `find-byte` (gated, 10,000,000 iterations, `LINE_ROUNDS`, `rt_extern_bench.rs:328`): A-P and C-R +10,005,973 / +10,005,980; B-P, D-R only +6,143 / +6,068. `cg_annotate --diff` (cachegrind, P vs A): +10,000,072 in `rt_extern_bench::main` (the case is inlined into `main`), i.e. 1 instruction per iteration. P vs B: no change in `main` (+74); the rest is the one-off spread over allocator and pin functions.
- `find-bytes-1mib-windows` (gated): +6,764,470 in A-P, B-P, C-R, D-R alike. `cg_annotate --diff`: +6,758,400 in libc `__memcmp_avx2_movbe` for both A and B; no other function. This row uses std `windows().position(|x| x == needle)` (`rt_extern_bench.rs:310-315`).

## Inferences (not verified)

- R already has `return_page`/`PINNED`/`PINS` without the pin and +18 per large free vs P; C/D add no per-iteration cost over R. So on top of the reservation commit the pin changes only the one-off on the large-free rows.
- Since the memcpy effect on `list`/`map`/`map-reuse` appears in B too, its trigger is in the compiled code of the drop path (e.g. which frees happen through `return_page`, or their order relative to the `blocks_in` reallocs), not in allocations made before the case. Not checked further.
- The `memcmp` gain in `find-bytes-1mib-windows` may depend on the alignment of the needle (a static) or haystack, which the binary change moves. Not checked.

## Could not determine

- Why glibc's `realloc` copies in A/B and not in P (layout of chunks next to the `Vec` at each regrowth); no malloc trace was taken.
- Why the call placement changes `rt_extern_bench::main`'s `find-byte` loop by 1 instruction per iteration in A/C but not B/D (no disassembly compared).
- The cause of the `__memcmp_avx2_movbe` +6.76 M.
- Run-to-run noise was not re-measured here (one count each); the diagnosis (`diagnosis.md`) reports at most 36 instructions per row between two P runs from the same driver. P's `list` here is 1,281,207,939 (author's 1,281,207,985); A-P on `list` is +6,042,566 (author's +6,042,264).
