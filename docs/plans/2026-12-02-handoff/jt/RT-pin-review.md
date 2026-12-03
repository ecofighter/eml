# Review: `Keep the pin path live in the runtime benches` (staged on 20bef471)

Verdict: NOT ready to commit as staged. The code is sound and correctly placed. Four small fixes in docs/implementation/benchmarks.md are needed (F1 to F4, all doc-only). F5 to F7 are optional.

## Findings

### F1. Medium. Soundness: no. benchmarks.md 「命令の数の測り方」 (line 115) now contradicts the new finding
- What: line 115 says 「callgrindも同じ数を出すが、呼び出しのグラフを読むものがないので使わない」. The new finding says 「`release_large`の1回の呼び出しを、cachegrindは35命令、callgrindは32命令と数える」. diagnosis.md also has the two tools disagree on the whole-row difference: callgrind totals differ by 1,500,071 (15 per iteration), cachegrind totals by 1,800,077 (18 per iteration). RT-pin-report-2 step 4 has totals that differ by about 1,070 on one binary (callgrind 3,479,701,837, cachegrind 3,479,702,909). So with this change, an existing sentence is plainly false.
- Fix: in that sentence say that callgrind's count is close to cachegrind's but can differ per function, and cite 「計測のプログラムのページの留め」. Or soften the finding's wording. Either way, the doc must not say both things.

### F2. Medium. Soundness: no. The finding's one-code-generation-unit number is wider than the measurement
- Where: finding, first numbers bullet: 「`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`では、差は全体で58命令だった」.
- Evidence: diagnosis.md: "`concat-copy` is 1,138,427,450 (P) against 1,138,427,508 (A), a difference of +58. `show-string` is ... (+35). `list` ... (-289,593)". So 58 is `concat-copy` only. 「全体で」 reads as "the whole difference". The finding also leaves out the fact that explains the number: with one unit, both commits fold the test away (`return_page=0 PINNED=0`).
- Fix: 「1つのコード生成単位では、どちらのコミットでも確かめが消え、`concat-copy`の差は58命令、`show-string`の差は35命令だった」.

### F3. Medium. Soundness: no. The finding states inferences as facts and leaves out some things that are not determined
- Where: claim: 「消すかどうかはコード生成単位の分け方で決まる」. Second numbers bullet (35/32).
- Evidence: diagnosis.md "Inferences (not directly verified)" lists the dependence on the partitioning, the CGU=1 result, probe X, and the CGU contents as support. Its "Could not confirm" section has "The LLVM/ThinLTO mechanism that keeps or drops the `PINNED` folding". It also has "Why cachegrind and callgrind disagree on the same A binary" (both tools give 31 at P; callgrind's listing shows only one extra `mov`). The 所見 rule and the brief require a finding to say what is not determined. The finding does this for `memcmp` and glibc, but not for these two points.
- Fix: say that the dependence on the units is inferred from the one-unit run and the `black_box` probe, and that the LLVM mechanism was not observed. Say that why the two tools count `release_large` differently is not determined (31 for both at 403a6d05).

### F4. Low. Soundness: no. Measured trees are not named for two bullets
- Where: the bullets 「留めを足すと、`find-bytes-1mib-windows`は…」 and 「留めがあって容量の確保のない木では…」.
- Evidence: the first was measured at 20bef471 against 20bef471 plus the staged diff (RT-pin-report-2 step 4). The second was measured at 403a6d05 plus the pin (pin-variants.md, variants A and B). The 735 copying `_int_realloc` calls were counted in variant A (pin before the `match`), not in variant B (the shipped placement). For B the report gives only "memcpy 6,006,793, from 0x49166c0 (415 calls)". Neighbouring findings name their tree, for example 「8b98876 に未コミットの変更を足した木。コミットからは再現できない」.
- Fix: name the base commits. Mark the second bullet 「403a6d05に留めを足した木。コミットからは再現できない」. Say that the 735 is from the form that pinned before the case, or drop the count.

### F5. Low. Soundness: no. 「`eml_rt`の計測のプログラム (`rt_bench`、`rt_extern_bench`、`nrt_bench`)」 is wrong for one program
- `nrt_bench` is `crates/eml_nrt/examples/nrt_bench.rs`. Fix: 「ランタイムの計測のプログラム」 or 「`bench/rt.sh`の計測のプログラム」.

### F6. Low. Soundness: no. The `empty` row's description is now slightly inaccurate
- Where: the `rt_bench` table in 「命令の数の測り方」: `empty` | 何もしない。起動の分.
- Evidence: `empty` now also runs `pin_one_page`, about +7,000 (RT-pin-report-2: 417,804 -> 424,797, +1.67%). `empty` is not gated, so the effect is small. The nrt_bench rows in 「ネイティブの数値」 also gain about 14,000 each, and line 204 says the per-call numbers include the startup part. Both are negligible.
- Fix (optional): 「起動と、計測の後の留めの分」, or one clause in the finding saying that every row gains about 6,000 to 14,000 once.

### F7. Low. Soundness: no. Wording in the finding
- 「別の関数として残った`return_page`」: at 403a6d05 the function did not exist in the bench binaries (diagnosis: "`return_page` is new as a function at A"). 「残った」 suggests otherwise. Suggest 「別の関数になった」.

## What I checked (no problems found)

- Soundness of `pin_one_page` (same body in all three programs): `Heap::<Fast>::new()` makes a fresh heap with its own `Control::unbounded()`, separate from the measured heap/Ctx. `alloc_unboxed(1024, 0, false)` is over `MAX_SMALL_WORDS = 128` (alloc.rs:68), so it lands on a large page and `pin` returns `Some`.
  - `Heap::pin`'s `# Safety` (heap/mod.rs ~4386): 「`w`は即値か、このヒープか付けた塊の生きている物体を指す」. This holds, and the SAFETY comment states it.
  - `decref`'s `# Safety` (heap/mod.rs ~2843): the caller holds a reference; the object is on this heap; rc is positive and the owner is the current worker. This holds.
  - Freeing while pinned: `release_large` does `swap_remove`s the page from `Pages::list`, then `dealloc_page` -> `return_page`, which sees `PINNED != 0` and parks the page. `drop(pin)` -> `unpin` deallocs it exactly once. When the heap drops at the end of the function, the page is no longer in the list, so there is no double free and no leak.
  - The second SAFETY comment states the contract (holds one reference) plus the parking behaviour. That is accurate.
- Reached on every case: no `exit` or `abort` in the three files (grep). Every case function returns; the `loop`s in `read_line_bytes` `break`. The call is the last statement of `main` (in nrt_bench after `println!("{x}")`). Only the unknown-case `panic!` arms skip it. There is no `black_box`, attribute or `cfg` around the call.
- Placement and output: the pin prints nothing. Every printed line, including nrt_bench's `{x}`, comes before it. In nrt_bench the measured `ctx` now drops after the pin, by which time `PINNED` is back to 0. No effect on output or results beyond the one-off count.
- Numbers against the sources: +18,000,123 and +1,800,077 (diagnosis R-P and pin-variants R-P); 14 and +4 split; probe X +18,000,060 ("same +18"); 35 against 32; `find-bytes-1mib-windows` +6,764,543 = +0.1944% and `memcmp` calls 104,856,100 on both sides (report-2 step 4); `list`/`map`/`map-reuse` about 6.04 M (pin-variants A-P +6,042,566, B-P +6,043,888); `find-byte` +1 per iteration with the call before the `match` (pin-variants A-P +10,005,973 = 1 per iteration over 1e7). All match.
- 「今の数値」 statement: the rt.sh table (commit 7ec4d34) has `concat-copy` 1,139,427,709, `show-string` 3,340,726,440, `show-string-dense` 8,291,126,166 and `find-bytes-1mib-windows` 3,479,702,881. These are the folded, unpinned values of 403a6d05 (diagnosis/pin-variants P: 1,139,427,598 / ...). So 「留めのある木の数より…約18命令…約676万命令少ない」 is correct in direction and size.
- The finding edits no table and no number. The diff of benchmarks.md is 11 added lines at the end.
- Scope: `git diff --stat 20bef471 -- 'crates/*/src'` is empty. The staged diff has 4 files (3 examples and benchmarks.md). No tests or snapshots changed.
- Citations: the comments cite 「(docs/implementation/benchmarks.mdの「計測のプログラムのページの留め」)」. citations.rs (`citations()`) takes the path back to the `(`, needs it to start with `docs/`, and the heading exists at benchmarks.md:1144. The finding's `[オブジェクトモデル](../spec/object-model.md)の「ページの留め」` resolves to object-model.md:266. There are no spaces between Japanese and Latin text in the added lines, and no stage or unit names.
- Not run: cargo, valgrind, nm (as instructed). The gates and `nm` results come from the implementer's report and are unverified by me.

## Review of the fixes

Verdict: ready to commit. F1 to F7 are fixed as asked, every number checks against the measurement files, no table number changed, and the bench code is unchanged. Two Low notes below, both optional.

Checked:
- F1: line 117 now reads 「callgrindもほぼ同じ数を出すが、関数によっては数が違う (測った例は下の「計測のプログラムのページの留め」)」. It no longer contradicts 35/32.
- F2: 「どちらのコミットでも確かめが消え、`concat-copy`の差は58命令、`show-string`の差は35命令」. This matches diagnosis.md:26 (1,138,427,450/508 = +58; 3,336,026,085/120 = +35; `return_page=0 PINNED=0`).
- F3: 「…で決まると推定する」 plus its support (the CGU contents differ, one unit removes the difference). 「LLVMとThinLTOのどの判断で確かめが消えるかは分かっていない」 matches diagnosis "Could not confirm". 「403a6d05ではどちらも31命令である。2つの数え方が違う理由は分かっていない」 matches diagnosis.md:92.
- F4: the `find-bytes` bullet names 20bef471 against 20bef471 plus the pin (report-2 step 4: +6,764,543; `memcmp` calls 104,856,100 on both sides; 約676万 and +0.19% are correct). The `list`/`map`/`map-reuse` bullet names a trial tree on 403a6d05 (not reproducible) with the pin before the `match`: 約604万 (A-P +6,042,566). It says the same for the after-case form (B-P +6,043,888). `realloc` 3,677, and copying calls 2 against 735, are from variant A (pin-variants.md:136-138).
- F5: the crates are named correctly. F6: `empty` description, 約7,000 (report-2: +6,993). F7: 「別の関数になった」.
- Tables: the only table line in the diff is the `empty` description (line 129). No number in any table changed (rt table `empty` 417489 at line 313 is untouched). The diff adds no Japanese/Latin spaces and names no stage or unit.
- Code: the staged examples still end `main` with `pin_one_page()`. The body is identical in all three files and matches what this review checked in its first round.

Low notes (optional):
- N1. Line 129 now says `empty` includes the about 7,000 of the pin, but the 「今の数値」 `bench/rt.sh` table (`empty` 417489, line 313) was measured without it. The finding's last bullet names only the large-free rows and `find-bytes-1mib-windows` as lower than a pinned tree. In fact every row of that table is about 6,000 to 7,000 lower (pin-variants B-P: +5,9xx to +6,5xx on each row). This is not false as written, only incomplete. It goes away when the table is next replaced.
- N2. 「`eml`はいつもこの確かめを持つ」 generalizes from two commits (diagnosis.md lists it under Inferences: "PINNED is live ... at both commits"). The reason is sound, because `eml` has live callers of the pin. 「どちらのコミットでも」 is already stated in the numbers bullet, so this is acceptable.
