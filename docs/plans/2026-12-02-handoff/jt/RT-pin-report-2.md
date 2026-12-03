# RT-pin rework report: `Keep the pin path live in the runtime benches` (staged, NOT committed)

## Stops / for the Architect

None. No stop: `nm -C` shows `return_page`, `PINS`, `PINNED` in all three bench binaries.

## Where the pin sits

The same `pin_one_page` function (unchanged body: `Heap::<Fast>::new()`, `alloc_unboxed(1024, 0, false)`, `unsafe { heap.pin(w) }`, `unsafe { heap.decref(w) }`, `drop(pin)`) is now called once at the end of `main`:
- `crates/eml_rt/examples/rt_bench.rs`: last statement of `main`, after the `match`.
- `crates/eml_rt/examples/rt_extern_bench.rs`: last statement of `main`, after the `match`.
- `crates/eml_nrt/examples/nrt_bench.rs`: last statement of `main`, after `println!("{x}")`.
No case calls `exit`/`abort`; every measured case returns to `main`, so the call is reached on every case. The only path that skips it is the `_ =>` / `other =>` arm (an unknown case name), which panics before; it is not a measured case. This is variant D of `RT-reserve-bench/pin-variants.md`.

Comment (identical in the three programs), English draft:
"Pin one large object's page once and release it, after the measured case. Without a pin anywhere in the program, the compiler may delete the pin test from the path that frees a large object, and the bench then measures a free that `eml` never executes. Called before the case, it changed the case's loop by one instruction per iteration, so it is called after the case (docs/implementation/benchmarks.md 「計測のプログラムのページの留め」)."
Japanese:
```
/// 計測の後に、大きい物体のページを1回留めて外す。プログラムのどこにも留めがないと、コンパイラは大きい物体を
/// 空ける道から留めの確かめを消すことがあり、計測は`eml`が実行しない解放を測る。計測の前に呼ぶと計測のループが
/// 繰り返しごとに1命令変わったので、計測の後に呼ぶ
/// (docs/implementation/benchmarks.mdの「計測のプログラムのページの留め」)。
```
The two `// SAFETY:` comments and the size comment are unchanged from the first implementer's version. No `black_box`, no dead branch, no attribute, no `cfg`.

## `nm -C` (built as `bench/rt.sh`: `cargo build --release -p eml_rt -p eml_nrt --example rt_bench --example rt_extern_bench --example nrt_bench`)

Repository `target/release/examples/` (the change):
- rt_bench: `000000000001e210 t eml_rt::alloc::return_page`, `0000000000079a60 B eml_rt::alloc::PINS`, `0000000000079a80 B eml_rt::alloc::PINNED`
- rt_extern_bench: `00000000000211f0 t ...return_page`, `000000000008ba60 B ...PINS`, `000000000008ba80 B ...PINNED`
- nrt_bench: `000000000001e760 t ...return_page`, `0000000000075a60 B ...PINS`, `0000000000075a80 B ...PINNED`
(scratch change clone: same addresses, plus `T eml_rt::alloc::pin_page` in each.)
Scratch parent clone at 20bef471: rt_bench `1bd90 t return_page`, `76a60 B PINS`, `76a80 B PINNED`; rt_extern_bench `1ed70`, `86a60`, `86a80`; nrt_bench `1add0`, `70a60`, `70a80` (no `pin_page`).

## Step 4: callgrind, `rt_extern_bench find-bytes-1mib-windows`

Two scratch clones `<scratchpad>/rp2/pa` (20bef471) and `<scratchpad>/rp2/pc` (20bef471 + `git diff --cached` applied), equal path lengths, own target dirs `rp2/ta`, `rp2/tc`, built through `dev.sh bash -c 'cd <clone> && CARGO_TARGET_DIR=... cargo build --release -p eml_rt -p eml_nrt --example rt_bench --example rt_extern_bench --example nrt_bench'`. `valgrind --tool=callgrind`, `callgrind_annotate --inclusive=yes --tree=caller`.

| | 20bef471 | change | diff |
|---|---:|---:|---:|
| callgrind total (`Collected`) | 3,479,701,837 | 3,486,466,370 | +6,764,533 |
| `__memcmp_avx2_movbe` calls | 104,856,100 | 104,856,100 | 0 |
| `__memcmp_avx2_movbe` inclusive (= self) | 2,313,182,700 | 2,319,941,100 | +6,758,400 |
| caller `rt_extern_bench::main` calls | 1 | 1 | 0 |
| `rt_extern_bench::main` inclusive | 3,479,285,044 | 3,486,049,211 | +6,764,167 |
| `rt_extern_bench::main` self | 1,153,419,819 | 1,153,419,893 | +74 |
| cachegrind total (`I refs`, `bench_count`) | 3,479,702,909 | 3,486,467,452 | +6,764,543 |

(The memcmp's only caller is `rt_extern_bench::main`, into which the case is inlined.) Numbers reported, not judged.

## Step 5: single cachegrind counts, change against 20bef471

`bench_count` sourced unchanged from `bench/measure.sh` (`valgrind --tool=cachegrind --cache-sim=no --branch-sim=no`, `I refs`), one count each, binaries from the two scratch clones above, sides interleaved row by row, one valgrind at a time.

| row | 20bef471 | change | diff | % |
|---|---:|---:|---:|---:|
| `concat-copy` | 1,157,427,620 | 1,157,433,688 | +6,068 | +0.0005% |
| `show-string` | 3,342,526,427 | 3,342,532,407 | +5,980 | +0.0002% |
| `show-string-dense` | 8,292,926,161 | 8,292,932,141 | +5,980 | +0.0001% |
| `list` | 1,279,893,730 | 1,279,828,029 | -65,701 | -0.0051% |
| `map` | 1,854,893,078 | 1,854,827,377 | -65,701 | -0.0035% |
| `map-reuse` | 734,893,093 | 734,827,392 | -65,701 | -0.0089% |
| `find-byte` | 1,080,425,134 | 1,080,431,227 | +6,093 | +0.0006% |
| `find-bytes-1mib-windows` | 3,479,702,909 | 3,486,467,452 | +6,764,543 | +0.1944% |
| `box-list` | 4,356,337,423 | 4,356,347,591 | +10,168 | +0.0002% |
| `dup` | 280,422,297 | 280,428,633 | +6,336 | +0.0023% |
| `string-eq` | 88,069,506 | 88,075,621 | +6,115 | +0.0069% |
| `empty` | 417,804 | 424,797 | +6,993 | +1.6738% |
| `enter` (nrt_bench) | 360,423,495 | 360,437,853 | +14,358 | +0.0040% |

Compare with variant D-R of pin-variants.md: same signs and sizes (e.g. `list` -65,701 identical, `find-bytes-1mib-windows` +6,764,518 there).

## The finding (docs/implementation/benchmarks.md 「所見」, 「計測のプログラムのページの留め」, rewritten in place; nothing else in the file changed)

English draft:
- Claim: The runtime bench programs (`rt_bench`, `rt_extern_bench`, `nrt_bench`) pin one large object's page once and release it, after the measured case, so that the path that frees a large object is the one the shipped `eml` has. Without a pin in the program, the compiler may delete the pin test (the read of `PINNED` in `return_page`) from that path and call `free` directly. `eml` always has this test. Whether it is deleted depends on how the build splits code-generation units, so a row that frees a large object per iteration moved by 18 instructions per free with a change that touched nothing on that path. The pin call is placed after the case because placed before the `match` it added one instruction per iteration to `find-byte`'s loop.
- Numbers: x86_64 (i7-13700K), Linux (WSL2), rustc 1.99.1, valgrind `Ir` (cachegrind).
  - In programs without a pin, 403a6d05 against 20bef471, which adds one reservation line to `Pages::blocks_in`, not on the per-iteration path: `concat-copy` +18,000,123, `show-string` and `show-string-dense` +1,800,077 each, 18 per iteration in all. The difference was in `return_page`, which remained a separate function (14), and `release_large` (+4). A probe adding only `black_box(limit)` at the same place gave the same +18. With `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1` the difference was 58 instructions in all. The `eml` binary has the test at both commits, with `return_page` a separate function.
  - For one call of `release_large` in 20bef471's binary, cachegrind counts 35 instructions and callgrind 32. `bench/rt-gate.sh` counts both trees it compares with cachegrind.
  - Adding the pin raises `find-bytes-1mib-windows` by about 6.76 M instructions (+0.19%). All of it is in libc's `memcmp`, called 104,856,100 times on both sides. The cause is not known.
  - In a tree with the pin and without the reservation, `list`, `map`, `map-reuse` were about 6.04 M higher: the same number of `realloc` calls growing `Pages::blocks_in`'s list, of which the ones that copied the contents rose from 2 to 735. The reservation stops that list from regrowing, so this difference no longer appears. Why glibc copied in one binary and not the other is not known.
  - The `bench/rt.sh` table of 「今の数値」 was measured on a tree without the pin, so against a tree with the pin it is lower by about 18 instructions per iteration for `concat-copy`, `show-string`, `show-string-dense`, and by about 6.76 M for `find-bytes-1mib-windows`.
- Grounds: the comment of `pin_one_page` in the three programs; object-model.md 「ページの留め」.

Japanese (as written):
```
### 計測のプログラムのページの留め

- 主張: `eml_rt`の計測のプログラム (`rt_bench`、`rt_extern_bench`、`nrt_bench`) は、計測の後に大きい物体のページを1回留めて外す。大きい物体を空ける道を、出荷する`eml`と同じ道にするためである。プログラムに留めがないと、コンパイラがその道から留めの確かめ (`return_page`の`PINNED`の読み) を消し、`free`を直に呼ぶことがある。`eml`はいつもこの確かめを持つ。消すかどうかはコード生成単位の分け方で決まるので、繰り返しごとに大きい物体を空ける行は、その道の上を何も変えていない変更で1回の解放あたり18命令動いた。留める呼び出しを計測の後に置くのは、`match`の前に置くと`find-byte`のループが繰り返しごとに1命令増えたためである
- 数値: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)、Linux (WSL2)、rustc 1.99.1、valgrindの`Ir` (cachegrind) で測った
  - 留めのないプログラムで、403a6d05と、繰り返しの道にない`Pages::blocks_in`に容量の確保を1行足した20bef471を比べた。`concat-copy`が+18,000,123、`show-string`と`show-string-dense`がどちらも+1,800,077で、どれも繰り返しごとに18命令である。差は、別の関数として残った`return_page` (14命令) と`release_large` (+4命令) にあった。同じ所に`black_box(limit)`だけを足した試しでも、同じ+18だった。`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`では、差は全体で58命令だった。`eml`のバイナリは、どちらのコミットでも確かめを持ち、`return_page`は別の関数である
  - 20bef471のバイナリの`release_large`の1回の呼び出しを、cachegrindは35命令、callgrindは32命令と数える。`bench/rt-gate.sh`は比べる両方の木をcachegrindで数える
  - 留めを足すと、`find-bytes-1mib-windows`は約676万命令 (+0.19%) 増える。増えた分はすべてlibcの`memcmp`にあり、`memcmp`を呼ぶ回数はどちらも104,856,100回で同じである。原因は分かっていない
  - 留めがあって容量の確保のない木では、`list`、`map`、`map-reuse`が約604万命令多かった。`Pages::blocks_in`の列を伸ばす`realloc`の回数は同じで、そのうち中身を写した呼び出しが2回から735回に増えていた。容量の確保でこの列は伸び直さなくなったので、この差は今は出ない。glibcが片方のバイナリでだけ写した理由は分かっていない
  - 「今の数値」の`bench/rt.sh`の表は留めのない木で測った。そのため留めのある木の数より、`concat-copy`、`show-string`、`show-string-dense`は繰り返しごとに約18命令、`find-bytes-1mib-windows`は約676万命令少ない
- 根拠にしている所: `crates/eml_rt/examples/rt_bench.rs`、`crates/eml_rt/examples/rt_extern_bench.rs`、`crates/eml_nrt/examples/nrt_bench.rs`の`pin_one_page`のコメント、[オブジェクトモデル](../spec/object-model.md)の「ページの留め」
```

Notes on sources: "18 per iteration", 14/+4, black_box probe, CGU=1 58, `eml` out of line, 35/32 are from `RT-reserve-bench/diagnosis.md`; "find-byte +1 per iteration before the match", `list`/`map`/`map-reuse` +6.04 M, 735 vs 2 copying reallocs are from `pin-variants.md` (variants A/B against P); the memcmp call count and +6.76 M are from step 4 above. The +0.19 % is 6,764,543 / 3,479,702,909. No number or table of benchmarks.md was edited; the diff of the file is 11 added lines at the end (the finding replaces the first implementer's, which was never committed).

Japanese written under the natural-japanese skill (SKILL.md read in full with Read; no PLaMo). `ja-lint.sh docs/implementation/benchmarks.md`: no detection on the finding's lines (the 7 detections are document-wide reference ones on other lines: `repeated_sentence_lead` x6, `low_lexical_diversity_ttr`). The comment (scratch `.git/nc-keep/jt/work/pin-comment-2.md`): 1 detection, `wago_nominalization` 「確かめ」, kept: the document's own vocabulary (「持ち主の確かめ」 in 「局所の解放の費用とコード生成単位」, and the finding itself). Paragraph check: nothing found to change.

## Gates (through `.git/nc-keep/jt/dev.sh`, one process at a time)

- `cargo build`: Finished, exit 0.
- `cargo build --release -p eml_rt -p eml_nrt --example rt_bench --example rt_extern_bench --example nrt_bench`: Finished, exit 0.
- `cargo nextest run -p eml_rt -p eml_nrt`: 1049 tests run: 1049 passed, 1 skipped.
- `cargo clippy --all-targets -- -D warnings`: exit 0.
- `cargo fmt --check`: exit 0, no output.
- `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`: 8 passed, 263 skipped.
- `git --no-pager diff --no-ext-diff --stat 20bef471 -- 'crates/*/src'`: empty.
- `git status --porcelain | grep '\.snap'`: empty.
- after `git add -A`, `bash .git/nc-keep/sc/ja-space.sh`: no output, exit 0.
- `git --no-pager diff --no-ext-diff --cached --stat`:
  - crates/eml_nrt/examples/nrt_bench.rs | 20 +-
  - crates/eml_rt/examples/rt_bench.rs | 18 +
  - crates/eml_rt/examples/rt_extern_bench.rs | 22 +-
  - docs/implementation/benchmarks.md | 11 +
  - 4 files changed, 68 insertions(+), 3 deletions(-)
- `bench/rt-gate.sh`: not run (per the brief).

## Other

- No file under any `src/` changed; no new `unsafe` (the two `unsafe` calls per program are unchanged from the staged version).
- Scratch clones `<scratchpad>/rp2/{pa,pc,ta,tc}` removed after measuring (counts kept in `/tmp/claude-1000/-home-arakaki-Projects-eml/913032c8-a80f-45d1-966d-511a679c5944/scratchpad/rp2-counts.txt`). The repository's tree was never checked out to another commit.
- Not committed. `pgrep -x cargo; pgrep -x rustc; pgrep -x valgrind` print nothing; no background task left.
