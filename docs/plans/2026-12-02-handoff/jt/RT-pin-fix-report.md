# RT-pin fix report (F1-F7), docs/implementation/benchmarks.md only

Bench programs: their comments do not name the crate of the three programs, so no change (F5 is doc-only).

## F1. 「命令の数の測り方」 (paragraph on valgrind, ~line 117)
- EN: callgrind gives nearly the same count, but for some functions the count differs (the measured case: 「計測のプログラムのページの留め」 below). Nothing reads the call graph, so callgrind is not used.
- JA: callgrindもほぼ同じ数を出すが、関数によっては数が違う (測った例は下の「計測のプログラムのページの留め」)。呼び出しのグラフを読むものがないので、callgrindは使わない。

## F6. `rt_bench` table, row `empty` (~line 129)
- EN: Does nothing. Startup and the page pin after the measured case (about 7,000 instructions). [source: RT-pin-report-2 `empty` +6,993]
- JA: 何もしない。起動と、計測の後のページの留め (約7,000命令) の分

## F5. Finding, 主張, first sentence
- EN: The bench programs (`rt_bench` and `rt_extern_bench` in `crates/eml_rt/examples`, `nrt_bench` in `crates/eml_nrt/examples`) ...
- JA: 計測のプログラム (`crates/eml_rt/examples`の`rt_bench`と`rt_extern_bench`、`crates/eml_nrt/examples`の`nrt_bench`) は、…

## F3. Finding, 主張 (replaces 「消すかどうかはコード生成単位の分け方で決まるので、…18命令動いた。」)
- EN: In programs without a pin, rows that free a large object per iteration moved by 18 instructions per free with a change that touched nothing on that path. We infer that whether the check is deleted is decided by how the build splits code-generation units: the unit holding `PINNED`, `return_page` and `release_large` merges different functions from other modules at the two commits, and with one unit the difference disappears. Which LLVM/ThinLTO decision deletes the check is not known.
- JA: 留めのないプログラムでは、繰り返しごとに大きい物体を空ける行が、その道の上を何も変えていない変更で1回の解放あたり18命令動いた。確かめを消すかどうかは、コード生成単位の分け方で決まると推定する。`PINNED`、`return_page`、`release_large`を持つ単位は、ほかのモジュールから併せる関数が2つのコミットで違い、単位を1つにすると差が消えるためである。LLVMとThinLTOのどの判断で確かめが消えるかは分かっていない。

## F7. Finding, 数値 bullet 1
- EN: ... `return_page`, which became a separate function (14) ...
- JA: 差は、別の関数になった`return_page` (14命令) と…

## F2. Finding, 数値 bullet 1
- EN: With `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`, the check disappears at both commits, and the difference was 58 instructions for `concat-copy` and 35 for `show-string`. [diagnosis: 1,138,427,450/508; 3,336,026,085/120; return_page=0 PINNED=0]
- JA: `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`では、どちらのコミットでも確かめが消え、`concat-copy`の差は58命令、`show-string`の差は35命令だった。

## F3. Finding, 数値 bullet 2 (added after the 35/32 sentence)
- EN: At 403a6d05 both count 31. Why the two counts differ is not known.
- JA: 403a6d05ではどちらも31命令である。2つの数え方が違う理由は分かっていない。

## F4. Finding, 数値 bullet 3 (new first sentence)
- EN: Compared 20bef471 with 20bef471 plus the pin after the measured case.
- JA: 20bef471と、20bef471に計測の後で留める形を足した木を比べた。

## F4. Finding, 数値 bullet 4 (rewritten)
- EN: In a trial tree that added to 403a6d05 the form pinning before the `match` (not reproducible from a commit), `list`, `map`, `map-reuse` were about 6.04 M higher than 403a6d05. With the pin after the case too, the difference was the same, about 6.04 M. In the trial tree, `realloc` growing `Pages::blocks_in`'s list ran 3,677 times on both, and the calls that copied the contents rose from 2 to 735. The reservation of 20bef471 stops this list from regrowing, so the difference no longer appears. [pin-variants A-P +6,042,566, B-P +6,043,888; 735 and 3,677 from variant A]
- JA: 403a6d05に`match`の前で留める形を足した試しの木 (コミットからは再現できない) では、403a6d05より`list`、`map`、`map-reuse`が約604万命令多かった。計測の後に留める形でも、差は同じ約604万命令だった。試しの木では、`Pages::blocks_in`の列を伸ばす`realloc`はどちらも3,677回で、そのうち中身を写した呼び出しが2回から735回に増えていた。20bef471の容量の確保でこの列は伸び直さなくなったので、この差は今は出ない。

## Checks
- ja-space.sh: no output. citations: 4 tests run: 4 passed, 267 skipped. Staged: 4 files, 70 insertions, 5 deletions.
