# RT-pin report: `Keep the pin path live in the runtime benches` (staged, not committed)

## First: no stop, one result outside the expectation

- No stop. `nm` shows `return_page`, `PINS`, `PINNED` (and `pin_page`) in all three bench binaries after the change.
- Outside the brief's expectation (reported, not judged): `list`, `map` and `map-reuse` rise by about +6,042,250 each, far more than the pin's one-off cost (~6,000 on the other rows). `cg_annotate --diff` of `rt_bench list` (parent against change) puts the whole difference in libc: `__memcpy_avx_unaligned_erms` +5,998,181, `_int_malloc` +60,807, `unlink_chunk` -14,547, `_int_free_create_chunk` -7,182, `_int_realloc` -6,597; no `eml_rt` or bench function changes. Inference (not verified): the pin's one-off allocations (a `Heap`, its page by `posix_memalign`, the `PINS` BTreeMap node) change glibc's heap layout so a later `realloc` (the page list's regrowth, the same copying the diagnosis's Q3 found with `reserve`) no longer grows in place and copies. Whoever decides may want the pin placed or shaped differently; I did not change it.

## API used and its contract

`eml_rt::Heap::<Fast>::pin(&self, w: Word) -> Result<Option<PagePin>, HeapError>` (public, `unsafe`; `PagePin` is re-exported from `eml_rt`). Contract (`# Safety`): `w` is an immediate or points to a live object of this heap or an attached frozen block. Met: `w` is fresh from `heap.alloc_unboxed(1024, 0, false)` in a heap the function owns (1024 words > `MAX_SMALL_WORDS` = 128, so it is on a large-object page; `.expect("a large array is pinned")` asserts that `pin` returned `Some`). Then `heap.decref(w)` (`unsafe`; contract: `w` live, the caller owns one reference: met) frees the object while it is pinned, so `release_large -> return_page` sees `PINNED != 0` and parks the page; `drop(pin)` unpins and deallocates it; the heap drops at the end of the function. One function `pin_one_page` per program (the two `eml_rt` examples cannot share a module without a new example target or `pub` item; `nrt_bench` is in another crate), called in `main` after reading the case and before the match. No `black_box`, no attribute, no `cfg`, no dead branch.

## `nm -C` (built as `bench/rt.sh` builds: `cargo build --release -p eml_rt -p eml_nrt --example rt_bench --example rt_extern_bench --example nrt_bench`), grep `return_page|alloc::PINNED|alloc::PINS|pin_page`

- Parent 403a6d05 (scratch clone, own `CARGO_TARGET_DIR`): rt_bench, rt_extern_bench, nrt_bench: no lines.
- Change:
  - rt_bench: `t eml_rt::alloc::return_page`, `b eml_rt::alloc::PINS`, `b eml_rt::alloc::PINNED`, `T eml_rt::alloc::pin_page`
  - rt_extern_bench: the same four
  - nrt_bench: the same four
- Extra check, rt_extern_bench at the change: `objdump -d` finds 2 `call <eml_rt::alloc::return_page>` and 4 references to `PINNED`.

## Measured table (one cachegrind count each, `valgrind --tool=cachegrind --cache-sim=no --branch-sim=no`, `I refs`; parent from `/tmp/.../scratchpad/p` with its own target dir, change from the repository's `target/`; the paths differ, which the diagnosis says moves counts by tens to hundreds)

| row | parent 403a6d05 | change | diff |
|---|---:|---:|---:|
| empty (rt_bench) | 417805 | 424565 | +6760 |
| list | 1281207985 | 1287250249 | +6042264 |
| map | 1856207333 | 1862249583 | +6042250 |
| map-reuse | 736207352 | 742249598 | +6042246 |
| box-list | 4356337368 | 4356333896 | -3472 |
| dup | 280422339 | 280428174 | +5835 |
| string-eq | 88069508 | 88075595 | +6087 |
| concat-copy | 1139427598 | 1157433420 | +18005822 |
| show-string | 3340726451 | 3342532127 | +1805676 |
| show-string-dense | 8291126113 | 8292931853 | +1805740 |
| enter (nrt_bench) | 360423460 | 360436468 | +13008 |

The large-object rows rise by 18 per iteration plus the one-off ~5,700 (as expected). Unrelated rows move by the one-off cost (+5,800 to +6,800; `box-list` -3,472; `enter` +13,008). `list`/`map`/`map-reuse`: see the first section. The parent's counts match the diagnosis's clone-a numbers exactly for `concat-copy`, `show-string`, `show-string-dense`.

## The finding (docs/implementation/benchmarks.md, appended at the end of 「所見」)

Title: 「計測のプログラムのページの留め」

English draft:
- Claim: The runtime bench programs (`rt_bench`, `rt_extern_bench`, `nrt_bench`) pin one large object's page once and release it before the measured case, so that the path that frees a large object is the same as in the shipped `eml`. In a program with no pin anywhere, the compiler may delete the pin test (the read of `PINNED` in `return_page`) from that path and call `free` directly. `eml` always has the test. Whether it is deleted depends on how the build splits code-generation units, so a row that frees a large object per iteration moved by 18 instructions per free with a change that re-split the units, though nothing on the path changed.
- Numbers: x86_64 (i7-13700K), Linux (WSL2), rustc 1.99.1, valgrind `Ir` (cachegrind); 403a6d05 against a tree that adds one reservation line to `Pages::blocks_in`, which is not on the per-iteration path.
  - `concat-copy` +18,000,123, `show-string` and `show-string-dense` +1,800,077 each, 18 per iteration in every case. The difference was in `return_page`, which remained a separate function (14), and `release_large` (+4). A probe that only adds `black_box(limit)` at the same place gives the same +18. With `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`, the difference is 58 instructions in all. The `eml` binary has `return_page` and `PINNED` at both commits.
  - For one call of `release_large` in the binary of the tree with the added line, cachegrind counts 35 instructions and callgrind 32. `bench/rt-gate.sh` counts both trees with cachegrind.
  - The `bench/rt.sh` table of 「今の数値」 was measured on a tree without the pin, so its `concat-copy`, `show-string` and `show-string-dense` are about 18 instructions per iteration below the counts of a tree with the pin.
- Grounds: the comment of `pin_one_page` in the three programs; object-model.md 「ページの留め」.

Japanese (as written):

```
### 計測のプログラムのページの留め

- 主張: `eml_rt`の計測のプログラム (`rt_bench`、`rt_extern_bench`、`nrt_bench`) は、計測の前に大きい物体のページを1回留めて外す。大きい物体を空ける道を、出荷する`eml`と同じ道にするためである。どこにも留めのないプログラムでは、コンパイラがその道から留めの確かめ (`return_page`の`PINNED`の読み) を消し、`free`を直に呼ぶことがある。`eml`はいつもこの確かめを持つ。消すかどうかはコード生成単位の分け方で決まるので、繰り返しごとに大きい物体を空ける行は、その道の上を何も変えていなくても、単位の分け方を変える変更で1回の解放あたり18命令動いた
- 数値: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)、Linux (WSL2)、rustc 1.99.1、valgrindの`Ir` (cachegrind) で、403a6d05と、繰り返しの道にない`Pages::blocks_in`に容量の確保を1行足した木を比べた
  - `concat-copy`が+18,000,123、`show-string`と`show-string-dense`がどちらも+1,800,077で、どれも繰り返しごとに18命令である。差は、別の関数として残った`return_page` (14命令) と`release_large` (+4命令) にあった。同じ所に`black_box(limit)`だけを足した試しでも、同じ+18だった。`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`では、差は全体で58命令だった。`eml`のバイナリは、どちらのコミットでも`return_page`と`PINNED`を持つ
  - 1行足した木のバイナリの`release_large`の1回の呼び出しを、cachegrindは35命令、callgrindは32命令と数える。`bench/rt-gate.sh`はどちらの木もcachegrindで数える
  - 「今の数値」の`bench/rt.sh`の表は留めのない木で測ったので、`concat-copy`、`show-string`、`show-string-dense`は、留めのある木の数より繰り返しごとに約18命令少ない
- 根拠にしている所: `crates/eml_rt/examples/rt_bench.rs`、`crates/eml_rt/examples/rt_extern_bench.rs`、`crates/eml_nrt/examples/nrt_bench.rs`の`pin_one_page`のコメント、[オブジェクトモデル](../spec/object-model.md)の「ページの留め」
```

No number or table of benchmarks.md was edited. The `rt.sh` table's `concat-copy` (1139427709) matches the parent's count, consistent with the last bullet.

Code comment (identical in the three programs), English drafts:
- doc: "Pin one large object's page once and release it before the case runs. Without a pin anywhere in the program, the compiler deletes the pin test from the path that frees a large object, and the bench measures a free that `eml` never executes (benchmarks.md 「計測のプログラムのページの留め」)." -> `計測の前に、大きい物体のページを1回留めて外す。プログラムのどこにも留めがないと、コンパイラは大きい物体を空ける道から留めの確かめを消し、計測は`eml`が実行しない解放を測る (docs/implementation/benchmarks.mdの「計測のプログラムのページの留め」)。`
- "A length above the 128-word small-object limit puts it on a large object's page." -> `小さい物体の上限の128語を超える長さにして、大きい物体のページに置く`
- SAFETY (pin): "w is a live object allocated in this heap." -> `wはこのヒープで確保した生きている物体である。`
- SAFETY (decref): "We hold w's one reference. While pinned the page is parked, and it goes back to the OS when the pin drops." -> `wの参照を1つ持っている。留めている間にページは取り置かれ、留めを落とすときにOSに返る。`

Japanese written under the natural-japanese skill (SKILL.md read in full with Read; no PLaMo). Lint (`ja-lint.sh`): the finding 0 detections; the comment 2: `low_burstiness` (kept: short text, the skill says not to change sentences for it alone) and `wago_nominalization` 「確かめ」 (kept: the document's own vocabulary, e.g. 「持ち主の確かめ」 in 「局所の解放の費用とコード生成単位」). Paragraph check of the finding: no paragraph needed a change; one phrase fixed (a doubled 「同じバイナリで」).

## Gates (through `.git/nc-keep/jt/dev.sh`, one process at a time)

- `cargo build`: Finished, exit 0.
- `cargo build --release -p eml_rt -p eml_nrt --example rt_bench --example rt_extern_bench --example nrt_bench`: Finished, exit 0.
- `cargo nextest run -p eml_rt -p eml_nrt`: 1049 tests run: 1049 passed, 1 skipped.
- `cargo clippy --all-targets -- -D warnings`: exit 0.
- `cargo fmt --check`: exit 0.
- `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`: 8 passed, 263 skipped.
- `git --no-pager diff --no-ext-diff --stat -- 'crates/*/src'`: empty.
- `git status --porcelain | grep '\.snap'`: empty.
- after `git add -A`, `bash .git/nc-keep/sc/ja-space.sh`: no output, exit 0.
- `git --no-pager diff --no-ext-diff --cached --stat`:
  - crates/eml_nrt/examples/nrt_bench.rs | 19 +-
  - crates/eml_rt/examples/rt_bench.rs | 17 +
  - crates/eml_rt/examples/rt_extern_bench.rs | 21 +-
  - docs/implementation/benchmarks.md | 9 +
  - 4 files changed, 63 insertions(+), 3 deletions(-)
- `bench/rt-gate.sh` not run (per the brief).

## Other

- No new `unsafe` in any `src/`; the two `unsafe` calls per program are in the bench programs with `// SAFETY:` comments naming `pin`'s and `decref`'s `# Safety` clauses.
- Scratch: parent clone and target under `/tmp/claude-1000/-home-arakaki-Projects-eml/913032c8-a80f-45d1-966d-511a679c5944/scratchpad/` (`p`, `pt`), counts in `p.txt` / `c.txt`, cachegrind outs `lp.out` / `lc.out`. The repository's tree was not checked out to another commit.
- Not committed. No cargo, rustc or valgrind process left; a wait loop of mine that matched itself in `pgrep -f` was killed.
