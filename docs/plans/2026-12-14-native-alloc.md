# Stage native-alloc: measure the inline allocation and unique free, and close without implementation

- Created: 2026-12-14
- Base: `main` @ `605cd419`
- Status: planned with orchestrated-planning. S0 (Opus) prototyped and measured the form, and its result was reviewed and revised. S1 (Fable) verified that result and designed the close; that design was reviewed and revised twice and takes in the user's answers (section 5).
- Source: the roadmap item `native-alloc` (`docs/future/roadmap.md:36`). The item is measure-first: if the run part of `logstat` and of the alloc-heavy `bench/run.sh` rows does not fall by ≥10% in both instructions and wall time, the stage closes without implementation and records why in 「その後の項目」.
- The user's reading of the line: every row on its own, in both instructions and wall time.
- Outcome decided at planning: **the line is missed, and the stage closes without implementation.** `tree`, `std_map` and `upsert` cannot reach 10% in instructions even if the replaced entries cost nothing.
- Executed with `orchestrated-execution`: two units, `Start native-alloc` (U0) and `Close native-alloc` (U1), then a merge.
- Appendix: [`2026-12-14-native-alloc/`](2026-12-14-native-alloc/). It holds two files, `proto.diff` (the measured prototype against `605cd419`) and `scaled.diff` (the scaled wall-time workloads, `-p0` against six `bench/*.em` files). Both are deleted at Close together with this file.

Tags: [V] means verified by measurement or reading, and says how. [I] means inferred.

Conventions:
- The plan is in English. The doc text in section 2 is final Japanese, plain style, with no space between Japanese and Latin text or inline code. The executor applies it verbatim and corrects only a defect that a gate finds.
- No stage name, date or plan ID enters `docs/` outside `docs/plans/`. Docs never cite `docs/plans/`.
- Scratch files go under `/home/arakaki/.cache/eml-tmp/na/`. The raw data the U1 review reads is in `/home/arakaki/.cache/eml-tmp/na/s0/`: `out/ir-1.txt`, `out/ir-2.txt`, `out/ir-3.txt`, `out/wall-1.jsonl`, `out/wall-2.jsonl` and `cgb-*.cg`. Keep it until that review is done.
- `$DEV` is `/home/arakaki/.cache/eml-tmp/alloc-rc/dev`. It runs a command inside `nix develop` with flakes enabled, from a directory that holds `flake.nix`.
- Use `command ls`, not `ls`.

## 1. Verdict: the line is missed

**S0's verdict is sound (S1, verified): the line is missed, and the stage closes without implementation.** The miss does not depend on wall time, on the prototype's quality, or on how the roadmap's form is read.

### What S1 checked

| Check | Result |
|---|---|
| Ir table against raw `s0/out/ir-3.txt` (recomputed with `tab.py`) | Every cell of S0 §1 and §5 matches [V] |
| Wall table against `wall-1.jsonl`, `wall-2.jsonl` (recomputed with `walltab.py`) | Matches [V] |
| Entry shares, recomputed with `cgcalls.py` on `cgb-*.cg` | `logstat` 16.35%, `list` 27.02%, `tree` 6.10%, `rbtree` 11.91%, `std_map` 2.14%, `upsert` 1.18%, `records` 0 calls [V] |
| Independent re-measurement of the three failing rows (cachegrind, `s0/bin/eml-base` and `eml-proto`, `EML_PROTO=afr`) | ΔIr of the run part: `tree` −5.00%, `std_map` −2.07%, `upsert` −0.95% [V]. My absolute counts are 0.1–0.3% below S0's for both binaries, so my shell differed from S0's in some condition I did not find. Use S0's absolute figures; mine confirm only the deltas |
| S0's own repeatability | Base run part over S0's three passes (`ir-1/2/3.txt`): `std_map` 46,059,439 / 46,044,463 / 46,044,757, `tree` 27,440,650 / 27,439,747 / 27,440,513. Spread ≤0.03% [V] |
| The two entries are the whole set the form replaces | `con` and closures both allocate through `eml_rt_alloc_data` (docs/spec/native.md:965, :983); no `eml_rt_pap` cost appears among the runtime functions of the three failing rows [V, callgrind listing] |
| `S0-proto.diff` applies to 605cd419 | `git apply --check` passes [V] |
| No code changed since the tables' commit | `git diff --stat 29425935 HEAD -- crates std bench Cargo.toml .cargo nix tests` is empty [V] |

### Is there a reading that flips a row?

No. I bounded the widest reading: every `Data` allocation and every free at zero cost, including the frees the roadmap puts out of scope (the runtime's chain free). From base callgrind, inclusive Ir over the base run part [V]:

| Row | In-form ceiling (the two entries) | Widest ceiling (plus `eml_rt_decref_slow`, which includes `free_chain`/`drain_from`/`free_box` and string frees, plus `eml_rt_con_at`) |
|---|---:|---:|
| `tree` | 6.10% | 10.78% (1,673,861 + 1,282,816 of 27,439,747) |
| `std_map` | 2.14% | 6.29% (869,301 + 116,058 + 1,718,399 + 190,356 of 46,044,463) |
| `upsert` | 1.18% | 3.90% (689,301 + 58,058 + 1,718,399 of 63,254,281) |

- `std_map` and `upsert` fail on Ir under every reading, at zero inline cost. This alone settles the verdict under the user's reading (every row, both metrics).
- `tree` fails under the roadmap's form (ceiling 6.1%, about 7% with S0's 1-point allowance for call setup). It reaches 10.8% only if the end-of-program drop of the whole tree also costs nothing. That is the out-of-scope "大きさの決まらない物体のインラインの解放", and the traversal itself cannot cost zero [I].
- What dominates `std_map` and `upsert` is string work (`StrCompare` 8.75M, `StrConcat` 4.9M, `IntShow` 3.0M on `std_map`), which the roadmap puts out of scope [V].

### Weaknesses of S0 that do not change the verdict

- **Wall time was measured only on scaled, warm-heap copies.** docs/implementation/benchmarks.md (「`bench/run.sh`」) itself says the rows' wall time (≤0.03 s) cannot be compared. So the wall half of the line is not measurable on the rows as the docs define them. The wall cells, including the passes of `logstat` and `list`, describe the scaled copies.
- **The call counts differ slightly from the roadmap's** (198,677/158,489 against 198,680/158,475). Not investigated; immaterial.

## 2. The close's doc changes

All new Japanese below is in the plain style with no space between Japanese and Latin text. Run it through the project's translation/style step (CLAUDE.md) only as a check; the numbers and identifiers are fixed.

Item name used everywhere below (call it **N**):
`決まった形の物体の確保と一意な道での解放を、生成したコードで展開すること`

Heading of the new finding (call it **H**): `確保と解放をインラインで展開する試作`

### 2.1 docs/future/roadmap.md

**(a) 「段の列」: delete the whole `native-alloc` bullet (line 36).** `par-lockfree` stays as the only bullet.

**(b) 「その後の項目」→「ネイティブ化」: replace the item 「一意な道で箱をインラインで空けること」 (lines 607-609, three lines) with the new item below.** The inline-free item is merged, not kept: its 見直す条件 has fired, and the new item covers the same three sites.

The new item is qualitative: it holds no measured figure and cites the finding (docs/README.md:87; 進め方's rule that the decisive facts of a deferral go to the Close message). It keeps the shape, the open design points, the page-return ordering and the scope. It drops the stage's gate, its expectations, the process instruction about the advisor (CLAUDE.md already requires it for soundness work), and the "約2.5倍" estimate.

Before (delete):
```
- 一意な道で箱をインラインで空けること: クロージャのエントリ`c<k>`、PAPのアダプタ`eml$pap$<r>`、`release`は、ただ1つの持ち主が持つ箱を`eml_rt_free_block`の呼び出し1つで空ける ([ネイティブの実行系](../spec/native.md)の「データ」「関数の値」)
  - 後に回した理由: インラインで空けると、インラインの割り当てと同じく、`eml_heap`の確保器の事実が生成したコードに入る。どちらも`eml_heap`がその事実を外へ出してから行う。
  - 見直す条件: `native-alloc`の設計が試作を測るとき。
```

After (insert in the same place):
```
- 決まった形の物体の確保と一意な道での解放を、生成したコードで展開すること: 今は、`con`とクロージャが`eml_rt_alloc_data`の呼び出し1つで確保し、`release`の一意な道、クロージャのエントリ`c<k>`、PAPのアダプタ`eml$pap$<r>`が、ただ1つの持ち主が持つ箱を`eml_rt_free_block`の呼び出し1つで空ける ([ネイティブの実行系](../spec/native.md)の「データ」「関数の値」)。展開する形は次のとおりである。ブロックが1語刻みの級 (ブロックの語が2から16で、形からコンパイルの時に分かる) に入る`con`とクロージャは、その級の空きリストからインラインで取り出し、どのフィールドも1回だけ書く。`release`の一意な道、クロージャのエントリ、PAPのアダプタは、ページの`sink`をヒープ自身のものと比べてから、箱をインラインで空きリストに戻す。ほかの大きさ、空のリスト、検査モードは、今のエントリを呼ぶ。空のリストのエントリは、一度にまとめて補充する。新しいブロックを切り出してばかりのプログラムは、補充がないと今より遅くなる。設計で決める論点は次のとおりである。インラインの手順が写す、検証した`eml_heap`の関数と、そのゴーストの遷移 (`alloc_data`ではない。`alloc_data`は作っている途中の物体を片付け、フィールドを埋め、残りを0にする)。確保器のどの事実を`layout`の定数と`ctx`のずれにし、信頼の一覧のどの行にするか (大きさの級、空きリストの先頭のずれ、つなぎの語、`Free`の印)。取り出しから最後のフィールドを書くまでの間に、呼び出しも安全点も置かない決まり。検査モードがインラインの道を通らないときのテストの仕方 (検証した関数との差分のテスト、ASan)。組んだアプリのobjectと実行系のライブラリが、定数で一致すること。項目「小さい物体のページをOSに返すことと、級をまたいで使い回すこと」は、その項目が求めるとおり、同じ設計で先に決め、インラインの形はその掃除ができるように残す。範囲の外は、大きさの決まらない物体のインラインの解放、文字列と配列のインラインの確保、`ctx`をレジスタに置くこと、安全点の形である。設計: [ネイティブ化の設計](native.md)の「展開と最適化の前提」、[オブジェクトモデル](../spec/object-model.md)の「確保と解放」、[ネイティブの実行系](../spec/native.md)の「検査モード」
  - 後に回した理由: 展開の効きは、2つのエントリが実行の分の命令に占める割合で決まる。割合が1割に満たない行は、展開の費用が0でも実行の分が1割減らず、`bench/run.sh`の確保の多い行の半分以上がそれに当たる ([計測の基準](../implementation/benchmarks.md)の「確保と解放をインラインで展開する試作」)。展開は読み込みの分の命令も増やす。この効きと引き換えに、`eml_heap`の確保器の事実が生成したコードに入り、検証した関数を通らない確保と解放の道が増える。
  - 見直す条件: セルフホストのコンパイラ (その部品を含む) の実行の分で、2つのエントリが命令の1割を超えるとき。見直すときは確保だけの形から測る。解放の展開が足す効きは、確保の展開より小さい。
```

Why this 見直す条件 does not already hold: it names a program that does not exist yet [I, from the roadmap's 最終の目標], not the rows already measured (`logstat` and `list` are above the share today). "1割" is a threshold, not a measured figure. "半分以上" is 4 of the 6 rows (`tree`, `std_map`, `upsert`, `records`) [V].

**(c) The page-return item (line 314): only the last sentence of its 見直す条件 changes.** The stage name becomes the item name (進め方 step 5). The ordering constraint stays, because inline code would fix the free-list facts the sweep needs.

Before:
```
`native-alloc`の設計で、ほかの論点より先に決める。
```
After:
```
項目「決まった形の物体の確保と一意な道での解放を、生成したコードで展開すること」を段にするときは、その設計で、ほかの論点より先にこの項目を決める。
```

**(d) 「その後の項目」→「処理系」: a new item, inserted directly after the item 「解放の連鎖に上限を置くこと」 (after its 見直す条件 line, roadmap.md:241).** The docs' term for the chain is 「解放の連鎖」.

Insert:
```
- 実行系の中の解放の連鎖の費用: 最後の参照を手放した構造は、実行系の`eml_rt_decref_slow`が、`drain_from`と`free_box`で子をたどりながら1ブロックずつ空ける ([オブジェクトモデル](../spec/object-model.md)の「核の操作」)。大きな構造を作って捨てるプログラムでは、これが実行の分の命令の目立つ割合を占める。`bench/run.sh`の`list`では1割を超え、`logstat`と`tree`ではそれに満たない ([計測の基準](../implementation/benchmarks.md)の「確保と解放をインラインで展開する試作」)。減らす形の候補は2つある。`eml_heap`の中で1ブロックあたりの道を短くすることと、形の分かる物体の連鎖をコンパイラが生成したコードでたどることである。
  - 後に回した理由: 測ってあるのは割合だけで、それは減らせる分の上限である。連鎖は、子を読んで参照を数え直す仕事そのものなので、そのうちどれだけを除けるかは分かっていない。`eml_heap`の中の道は、`bench/heap.sh`の行ですでに詰めてある ([計測の基準](../implementation/benchmarks.md)の「`decref`が一意な物体を空ける道」「局所の解放の費用とコード生成単位」)。
  - 見直す条件: 形の分かるリストを空けるループを、生成したコードが出す形で書いた試作で、1ブロックあたりの命令の下限を測ったとき。今の1ブロックあたりの命令との差が、行ごとに減らせる上限を決める。
```

Why this form (a 見直す条件 that is a measurement not yet made) and not "a candidate for the next stage": a stage in 「段の列」 needs a line, and by the new 進め方 bullet (e) a line needs each row's ceiling. The share is known and is already above 1割 on `list`, so a share-based condition would be met at once and would say nothing. What is missing is the floor of the per-block cost, which turns the share into a real ceiling. Until that small measurement exists, no line can be written, so the item cannot honestly be a stage. The form has a precedent in the roadmap ("見直す条件: 偏りを測ったとき。", roadmap.md:302) [V]. The item holds no figure; the per-block figures go into the finding (2.3 (c)).

**(e) 「進め方」: a new bullet, inserted directly after the bullet that begins `- 「決めたこと」は方針で` (roadmap.md:15).**

Insert:
```
- 設計を試作から始める段は、試作の前に門を確かめる。門に入れる行ごとに、その形が除く費用が、変える前のビルドで実行の分に占める割合を測る。その割合が、その行で減らせる上限である。門には、上限が門の値に届く行だけを入れる。門の物差しは、計測のスクリプトが比べられるものだけにする。`bench/run.sh`の行の実時間は比べられないので、門にしない ([計測の基準](../implementation/benchmarks.md)の「`bench/run.sh`」)。
```

**Check of `par-lockfree`'s line (roadmap.md:37) against (e): it conforms; no change.**
- Ceiling from the base build: the line already states it. The form removes the lock; a throwaway build without it cuts the run part of `pfib 30` (N = 1, cutoff 2) from 111.3 ms to 88.0 ms, 20.9%, and the text calls this "減らせる時間の上限". The ceiling (20.9%) reaches the line's value (10%) [V, roadmap.md:37].
- Rows: one program, and it is the one whose ceiling was checked.
- Measure: the run part's wall time of `pfib 30`, which 「`par`の計測」 measures (alternating runs, medians, unit 1 ms; the run part is about 0.11 s, so 10% is about 11 ms) [V, benchmarks.md:690-692]. It is not a `bench/run.sh` row's wall time.
- Optional wording only, not proposed for this Close: the gate sentence ("減る分が実行の分の10%に届かなければ") does not repeat the program's name; the two sentences before it fix it.

### 2.2 docs/future/native.md, line 10

Before:
```
[ロードマップ](roadmap.md)の`native-alloc`の段と、`wc`のループに残る命令の項目
```
After:
```
[ロードマップ](roadmap.md)の「ネイティブ化」の、確保と解放を生成したコードで展開する項目と、`wc`のループに残る命令の項目
```

### 2.3 docs/implementation/benchmarks.md

**(a) Line 1211 (「Rustの実装との比の主な原因」, 主張).**

Before:
```
確保と解放のエントリの費用は、[ロードマップ](../future/roadmap.md)の段`native-alloc`が扱う。
```
After:
```
確保と解放のエントリの費用と、それを生成したコードで展開したときの効きは、下の「確保と解放をインラインで展開する試作」にある。
```

**(b) Line 1245 (same finding, 根拠にしている所).**

Before:
```
[ロードマップ](../future/roadmap.md)の`native-alloc`と、「処理系」の`++`の連なりをまとめる項目の見直す条件
```
After:
```
[ロードマップ](../future/roadmap.md)の「ネイティブ化」の、確保と解放を生成したコードで展開する項目と、「処理系」の`++`の連なりをまとめる項目の見直す条件
```

**(c) A new finding, appended at the end of 「所見」 (after 「計測のプログラムのページの留め」).**

What of S0's method belongs here: the prototype's shape, the Ir method by reference to 「命令の数の測り方」, the entry shares and how they are computed, the variants, the load-part growth, the refill cost, the frees left outside the form, and the wall method in brief with its warm-heap caveat. What does not: the scripts, the build commands, the review history, and the per-shortcut bias table.

The finding says `試作のコードはリポジトリの木にない` and not the docs' usual "コミットからは再現できない", because the two diffs are in the Start commit's tree.

```
### 確保と解放をインラインで展開する試作

- 主張: `con`とクロージャの確保と、一意な道での解放を生成したコードで展開しても、実行の分の命令が10%以上減るのは、2つのエントリ (`eml_rt_alloc_data`と`eml_rt_free_block`) が実行の分の命令の1割を超えて占める行だけである。`logstat`、`list`、`rbtree`がそれに当たる。`tree`、`std_map`、`upsert`は、展開の費用が0でも10%に届かない。`records`は速いモードでどちらのエントリも呼ばない。展開した道の1回あたりの命令は見積もり (確保が約10、解放が約8) に近く、効きを決めるのはエントリが占める割合である。解放の展開が足す効きは小さい。読み込みの分の増加は、`rbtree`では主に解放の展開から、`logstat`、`std_map`、`upsert`では主に確保の展開から来る
- 数値: 機種、OS、rustc、valgrindは「今の数値」の`bench/run.sh`の表と同じである。605cd419と、それに試作を足した木を、同じパスで作ったreleaseの`eml`で比べた。試作のコードはリポジトリの木にない
  - 試作の形: 速いモードで、ブロックが2語から16語の`con`とクロージャは、`ctx`から決まったずれにある級の空きリストの先頭を読む。空でなければ、つなぎの語を先頭に書き戻してヘッダを書く。空なら今のエントリを呼び、エントリは確保の後で、その級の今のページの残りを空きリストに移す (補充)。`release`の一意な道、クロージャのエントリ、PAPのアダプタは、ページの`sink`をヒープのものと比べ、同じなら`Free`の印とつなぎの語を書いて箱を先頭に置き、違えば今のエントリを呼ぶ。級は形から決める。検査モード、ほかの確保のエントリ (数、文字列、PAP)、実行系の中の解放 (`drain_from`と`free_box`) は変えない。生成した機械語では、確保の速い道が約10命令 (`list`の`range`)、解放の速い道が約12命令 (`rbtree`の`release`) だった。workerは1つなので、`sink`の比べはいつも同じになる
  - 実行の分の命令: 「命令の数の測り方」のとおりに測った。`logstat`は`bench/scripts/access-1000k.log`を標準入力に渡す。エントリの割合は、605cd419のcallgrindで、エントリがそこから呼ぶものを含めた命令を、実行の分で割った値である。エントリの欄は、呼び出しの回数と、1回あたりの命令である

    | 行 | 605cd419 | 試作 | 差 | エントリの割合 | `eml_rt_alloc_data` | `eml_rt_free_block` |
    |---|---:|---:|---:|---:|---:|---:|
    | `logstat` | 149,273,043 | 126,978,195 | -14.94% | 16.35% | 198,677回、99.7 | 158,489回、29.0 |
    | `list` | 40,054,266 | 30,270,930 | -24.43% | 27.02% | 100,000回、108.2 | 0回 |
    | `tree` | 27,439,747 | 26,072,191 | -4.98% | 6.10% | 14,898回、112.4 | 0回 |
    | `rbtree` | 27,862,271 | 24,841,410 | -10.84% | 11.91% | 24,496回、118.3 | 14,499回、29.0 |
    | `std_map` | 46,044,463 | 45,013,042 | -2.24% | 2.14% | 8,000回、108.7 | 4,002回、29.0 |
    | `upsert` | 63,254,281 | 62,655,410 | -0.95% | 1.18% | 6,000回、114.9 | 2,002回、29.0 |
    | `records` | 7,689,362 | 7,690,717 | +0.02% | 0% | 0回 | 0回 |
  - 形の変種: 実行の分の命令の、605cd419との差 (%) である。補充のない2つは、補充を外して作ったバイナリで測った

    | 変種 | `logstat` | `list` | `tree` | `rbtree` | `std_map` | `upsert` | `records` |
    |---|---:|---:|---:|---:|---:|---:|---:|
    | 確保、解放、補充 (上の表) | -14.94 | -24.43 | -4.98 | -10.84 | -2.24 | -0.95 | +0.02 |
    | 確保と補充 | -12.75 | -24.43 | -4.99 | -9.51 | -1.92 | -0.89 | +0.01 |
    | 確保と解放 (補充なし) | -14.99 | +1.34 | +0.72 | -6.59 | -0.48 | -0.06 | +0.22 |
    | 解放だけ | -1.92 | -0.07 | -0.02 | -0.94 | -0.37 | -0.13 | +0.18 |
  - 読み込みの分: `--load-only`の命令の、605cd419との差 (%) である。`tree`と`list`は、どの変種でも+1.6%以下である。確保、解放、補充の形のプロセス全体の命令は、`rbtree`で+11.2%、`std_map`で+4.3%、`upsert`で+2.0%になる。`eml build`のアプリはこの分を実行の時に払わない

    | 変種 | `logstat` | `rbtree` | `std_map` | `upsert` |
    |---|---:|---:|---:|---:|
    | 確保、解放、補充 | +7.3 | +20.8 | +6.6 | +4.4 |
    | 確保と補充 | +5.6 | +3.3 | +5.6 | +3.6 |
    | 解放だけ | +1.8 | +17.3 | +1.1 | +0.8 |
  - 補充の費用: 試作に残る`eml_rt_alloc_data`の呼び出しは、`list`で37回、735,843命令 (605cd419の実行の分の1.84%。補充するブロック1つあたり約7命令)、`tree`で8回、121,389命令 (0.44%)、`rbtree`で7回、87,030命令 (0.31%) である。補充の費用が0でも、差はこの分しか増えない
  - 展開の外に残る解放: 実行系の中の解放 (`eml_rt_decref_slow`と、そこから呼ぶ`drain_from`、`free_box`) は、605cd419の実行の分のうち、`list`で7,700,517命令 (19.2%)、`logstat`で13,703,343命令 (9.2%)、`tree`で1,282,816命令 (4.7%) である。`list`では、空ける100,001個のブロック1つあたり、`drain_from`が54.0命令、`free_box`が23.0命令である。`Data`の確保とすべての解放 (文字列の解放を含む) と`eml_rt_con_at`の費用を0と置いても、減るのは`tree`で10.8%、`std_map`で6.3%、`upsert`で3.9%までである。`std_map`と`upsert`の実行の分は、文字列の比べ (`StrCompare`)、連結、`show`が多くを占める
  - 実時間: `bench/run.sh`の行は実時間では比べられない (「`bench/run.sh`」)。そこで、各行の`main`の仕事を種を変えて繰り返すプログラムを作り、実行の分を約0.3秒にして測った。`logstat`は`gen.py`の`log 40000`の入力 (40,960,012バイト) を渡した。1つのCPUに留め、2つのバイナリのプロセス全体と`--load-only`を交互に31回ずつ走らせ、実行の分を、プロセス全体の中央値から`--load-only`の中央値を引いた値にした。差の2つの値は、別のCPUに留めた2回の計測である。繰り返すプログラムの実行の分の命令の差は、元の行の差と1.2ポイント以内で合う。2回目からの繰り返しは空きリストにブロックがある状態で走るので、新しいページを切り出す元の行 (`list`、`tree`) のページフォールトと、初めて触れるメモリの費用は、この値に入らない。下の値は繰り返すプログラムのもので、元の行の実時間は測っていない

    | 行 | 繰り返し | 605cd419 (秒) | 試作 (秒) | 差 |
    |---|---:|---:|---:|---:|
    | `logstat` | 入力を40倍 | 0.3097 | 0.2562 | -17.3%、-17.1% |
    | `list` | 100 | 0.3076 | 0.2588 | -15.9%、-14.2% |
    | `tree` | 130 | 0.3069 | 0.2799 | -8.8%、-8.5% |
    | `rbtree` | 160 | 0.3105 | 0.2838 | -8.6%、-8.1% |
    | `std_map` | 90 | 0.3244 | 0.3212 | -1.0%、-1.4% |
    | `upsert` | 80 | 0.3151 | 0.3069 | -2.6%、-2.9% |
    | `records` | 1000 | 0.2634 | 0.2635 | +0.0%、+0.3% |
- 根拠にしている所: [ロードマップ](../future/roadmap.md)の「ネイティブ化」の、確保と解放を生成したコードで展開する項目の後に回した理由と見直す条件、「処理系」の、実行系の中の解放の連鎖の費用の項目、上の「Rustの実装との比の主な原因」
```

All figures are from S0's raw files, recomputed by me [V]; the 19.2% / 9.2% / 4.7% shares, the 10.8% / 6.3% / 3.9% ceilings, the load table (from `tab.py` on `ir-3.txt`) and the per-block figures (`cgb-list.cg`: `drain_from` self 5,399,998 and `free_box` 2,300,023 over 100,001 calls) likewise [V]. The environment sentence: the machine and kernel match (`lscpu`, the session's OS line) [V]; rustc and valgrind are inferred from the shared dev shell [I], and gate G5 checks both.

### 2.4 Files that do not change

- docs/implementation/status.md, docs/implementation/architecture.md, docs/overview.md, docs/README.md, both CLAUDE.md files, docs/spec/**: no mention of the stage and no rule changed [V: `grep -rn native-alloc` over the repository finds only roadmap.md:36, :314, :609, benchmarks.md:1211, :1245, native.md:10]. docs/README.md's 「内容」 column lists only 「所見」, not single findings [V].
- 「今の数値」 tables: no remeasurement (section 4).

## 3. The prototype and its record (appendix and method)

### 3.1 Proposals

- **No new stage.** The allocation-only form fails the line exactly as the full form does; its place is N's 見直す条件. The load-part growth and the refill are properties of the form, recorded in the finding.
- **Chain-free cost: a roadmap item, by the user's decision** (2.1 (d)).
- **Prototype gates: a 進め方 bullet, by the user's decision** (2.1 (e)). It comes from two observations on this stage's line. Its row set included rows whose ceiling was below the line before any prototype (`tree`, `std_map`, `upsert`, `records`). And it asked for wall time on `bench/run.sh` rows, which benchmarks.md says cannot be compared. `par-lockfree`'s line has neither problem (2.1, the check after (e)).

### 3.2 The prototype's shortcuts (S0's record)

The prototype is `proto.diff`. Its environment switch `EML_PROTO` selects the variants: `a` is allocation, `f` is free, `r` is refill, and the default is `afr`. Setting `EML_PROTO_NOREFILL=1` at build time removes the refill.

| Shortcut | Bias against a sound form |
|---|---|
| The free-list heads and the heap's sink are read at Rust-layout offsets (`offset_of!` through `Ctx`→`Heap`→`Core`→`Pages`→`classes`/`sink`). This works in-process only: it is not ABI-stable, and AOT would break. | Neutral if the sound form gives them a fixed `ctx` offset (one load, as here). Optimistic by one load per operation if it reaches them through a pointer in `Native` [I]. |
| The free uses the static class from the shape, not `PageHeader.class`. `Pages::free` reads it from the page. The basis is `eml_rt_con_at`'s rule that a reused box is in the class of the shape (crates/eml_runtime/src/heap.rs:400) [R]. | Optimistic by about 2–3 Ir per free if the sound form must read the page class [I]. |
| rc and meta are written as one 8-byte store. | Optimistic by about 1 Ir per allocation if the sound form keeps two 4-byte stores [I]. |
| One worker (`EML_WORKERS=1`, as `bench/run.sh` fixes it). The sink comparison always matched, so the inline free never took the cold path. | Matches the bench rows' conditions. Optimistic for multi-worker programs whose frees cross workers: there the cold path costs today's entry plus about 5 Ir of check [I]. |
| No finalizer check (`Data` never has one). No ghost state, nothing verified. In fast mode `settle()` is a no-op. `pop_free` updates only the class head and ghost state, so the pop skips no other runtime accounting [R]. | Neutral [R]. |
| The refill is an unverified loop over the rest of the page (about 7 Ir per block). | Pessimistic by at most the refill cost in the finding's 「補充の費用」 bullet (section 2.3 (c)) [M]. |
| JIT (`eml run`) only. In an AOT app each entry call costs 4 Ir more (benchmarks.md). | The AOT gain would be slightly larger: about +0.5 points on `logstat`, <0.1 points on `tree`/`std_map`/`upsert` [I]. |


### 3.3 The wall-time method (record of what was run)

This is a record, not a runnable recipe. It was run with the scratch paths that `$S0`, `$W`, `$DEV` and `$ROOT` stand for, and it has not been re-run with the placeholders. Only the two diffs are committed. The scripts are given inline, and the helper scripts it lists but does not show (`ir-all.sh`, `ir-scaled.sh`, `tab.py`, `walltab.py`, `cg.sh`, `cgcalls.py`) are loops and table printers over the shown ones; they are not kept.

#### Overview
- The bench rows run in ≤0.03 s, which this machine cannot time reliably.
- Instead, each row gets a scaled copy whose run part takes about 0.3 s, timed with a high-resolution clock over alternating base/proto pairs:
  - For `list`, `tree`, `rbtree`, `std_map`, `upsert` and `records`:
    - the original `main` body becomes `work k`, with the seed offset by `k` (`list`: `range k (k+99999)`);
    - a tail-recursive `reps K` sums `work` K times;
    - the program prints the sum once.
  - For `logstat`, the same `main.em` runs on a 41 MB log.

#### Reproducing it

```sh
S0=$S0          # scripts, scaled programs, outputs
W=$W        # one worktree path for all three builds (the build path changes Ir)
DEV=$DEV  # runs a command in `nix develop` (valgrind, GNU time, awk)
mkdir -p $S0/bin $S0/data $S0/out

# 1. binaries
git -C $ROOT worktree add $W -b na-proto 605cd419
cd $W && $DEV cargo build --release -p eml_cli && cp target/release/eml $S0/bin/eml-base
git -C $W apply $ROOT/docs/plans/2026-12-14-native-alloc/proto.diff
cd $W && $DEV cargo build --release -p eml_cli && cp target/release/eml $S0/bin/eml-proto
cd $W && EML_PROTO_NOREFILL=1 $DEV cargo build --release -p eml_cli && cp target/release/eml $S0/bin/eml-proto-norefill
git -C $ROOT worktree remove --force $W && git -C $ROOT branch -D na-proto

# 2. scaled programs: copy the six rows and apply the patch below (saved as $S0/wall/scaled.diff)
mkdir -p $S0/wall && cd $S0/wall
for r in list tree rbtree std_map upsert records; do cp $ROOT/bench/$r.em .; done
git apply -p0 scaled.diff

# 3. the 40 MB logstat input (gen.py is deterministic; the same generator scripts.sh uses)
python3 -I $ROOT/bench/scripts/gen.py log 40000 $S0/data/access-40000k.log

# 4. wall time: two replicates on different CPUs, each inside one memory-capped scope
systemd-run --user --scope -q -p MemoryMax=8G timeout 3000 $S0/wall-all.sh 31 > $S0/out/wall-1.jsonl
systemd-run --user --scope -q -p MemoryMax=8G --setenv=WALL_CPU=6 timeout 3000 $S0/wall-all.sh 31 > $S0/out/wall-2.jsonl
python3 $S0/walltab.py $S0/out/wall-1.jsonl

# 5. Ir: original rows with all variants, then the representativeness check on the scaled programs
cd $ROOT   # any directory holding flake.nix
$DEV $S0/ir-all.sh > $S0/out/ir.txt && python3 $S0/tab.py $S0/out/ir.txt
$DEV $S0/ir-scaled.sh > $S0/out/ir-scaled.txt && python3 $S0/tab.py $S0/out/ir-scaled.txt
```

#### Files

All files are under $S0/:

| File | What it does |
|---|---|
| `wall/scaled.diff` | The patch below, -p0 against the six `bench/*.em` files |
| `wall.py` | The timing harness (inlined below) |
| `wall-all.sh` | Runs `wall.py` for `logstat` on the 40 MB input, then for each scaled program (inlined below) |
| `walltab.py` | Prints a JSON line as a table row |
| `ir.sh` | One cachegrind count (inlined below) |
| `ir-all.sh` | Calls `ir.sh` for the rows × variants: `base` on eml-base; `afr`/`ar`/`r` on eml-proto; `af`/`f` on eml-proto-norefill; with `EML_PROTO=<variant>` |
| `ir-scaled.sh` | Calls `ir.sh` for `logstat40` and the scaled programs, base vs afr |
| `tab.py` | Prints Δ% of run, load and whole against base |
| `cg.sh` | callgrind of one run |
| `cgcalls.py` | Sums self Ir, call counts and inclusive Ir per function from a callgrind file |

`scaled.diff`:
```diff
--- list.em
+++ list.em
@@ -16,7 +16,13 @@
   | Nil -> acc
   | Cons x rest -> foldl f (f acc x) rest
 
+work : Int -> <Panic> Int
+work k =
+  let doubled = map (fn x -> x * 2) (range k (k + 99999))
+  foldl (fn acc x -> acc + x) 0 doubled
+
+reps : Int -> Int -> <Panic> Int
+reps k acc = if k == 0 then acc else reps (k - 1) (acc + work k)
+
 main : Unit -> <IO, Panic> Unit
-main () =
-  let doubled = map (fn x -> x * 2) (range 1 100000)
-  println (show (foldl (fn acc x -> acc + x) 0 doubled))
+main () = println (show (reps 100 0))
--- tree.em
+++ tree.em
@@ -27,7 +27,13 @@
   | Leaf -> acc
   | Node l v r -> fold f (f (fold f acc l) v) r
 
+work : Int -> <Panic> Int
+work k =
+  let t = build 15000 (42 + k) Leaf
+  size t + fold (fn acc x -> acc + x) 0 t
+
+reps : Int -> Int -> <Panic> Int
+reps k acc = if k == 0 then acc else reps (k - 1) (acc + work k)
+
 main : Unit -> <IO, Panic> Unit
-main () =
-  let t = build 15000 42 Leaf
-  println (show (size t) ++ " " ++ show (fold (fn acc x -> acc + x) 0 t))
+main () = println (show (reps 130 0))
--- rbtree.em
+++ rbtree.em
@@ -40,5 +40,8 @@
   | Leaf -> 0
   | Node _ l _ r -> count l + 1 + count r
 
+reps : Int -> Int -> <Panic> Int
+reps k acc = if k == 0 then acc else reps (k - 1) (acc + count (build 10000 (42 + k) Leaf))
+
 main : Unit -> <IO, Panic> Unit
-main () = println (show (count (build 10000 42 Leaf)))
+main () = println (show (reps 160 0))
--- std_map.em
+++ std_map.em
@@ -17,8 +17,14 @@
     let key = "k" ++ show ((next / 65536) % 2000)
     count_keys (n - 1) next (Map.upsert key increment m)
 
-main : Unit -> <IO, Panic> Unit
-main () =
-  let counts = count_keys 20000 42 Map.empty
+work : Int -> <Panic> Int
+work k =
+  let counts = count_keys 20000 (42 + k) Map.empty
   let by_count = List.sort_by (fn (_, a) (_, b) -> compare b a) (Map.to_list counts)
-  println "\{List.length by_count} \{match by_count with | (k, v) :: _ -> "\{k} \{v}" | Nil -> ""}"
+  List.length by_count + (match by_count with | (_, v) :: _ -> v | Nil -> 0)
+
+reps : Int -> Int -> <Panic> Int
+reps k acc = if k == 0 then acc else reps (k - 1) (acc + work k)
+
+main : Unit -> <IO, Panic> Unit
+main () = println (show (reps 90 0))
--- upsert.em
+++ upsert.em
@@ -89,8 +89,14 @@
     let key = "k" ++ show ((next / 65536) % 2000)
     count_keys (n - 1) next (upsert key increment tree)
 
-main : Unit -> <IO, Panic> Unit
-main () =
-  let tree = count_keys 20000 42 Leaf
+work : Int -> <Panic> Int
+work k =
+  let tree = count_keys 20000 (42 + k) Leaf
   let by_count = sort_by (fn (_, a) (_, b) -> a > b) (entries tree)
-  println "\{List.length by_count} \{match by_count with | (k, v) :: _ -> "\{k} \{v}" | Nil -> ""}"
+  List.length by_count + (match by_count with | (_, v) :: _ -> v | Nil -> 0)
+
+reps : Int -> Int -> <Panic> Int
+reps k acc = if k == 0 then acc else reps (k - 1) (acc + work k)
+
+main : Unit -> <IO, Panic> Unit
+main () = println (show (reps 80 0))
--- records.em
+++ records.em
@@ -11,7 +11,13 @@
   let next = (seed * 1103515245 + 12345) % 2147483648
   go (n - 1) next (update st (next % 1000))
 
+work : Int -> <Panic> Int
+work k =
+  let st = go 100000 (7 + k) (Stats { count = 0, total = 0, max = 0, last = 0 })
+  st.total + st.max
+
+reps : Int -> Int -> <Panic> Int
+reps k acc = if k == 0 then acc else reps (k - 1) (acc + work k)
+
 main : Unit -> <IO, Panic> Unit
-main () =
-  let st = go 100000 7 (Stats { count = 0, total = 0, max = 0, last = 0 })
-  println "\{st.count} \{st.total} \{st.max} \{st.last}"
+main () = println (show (reps 1000 0))
```

`wall.py`:
```python
# wall.py PAIRS ROW FILE [STDIN]: alternating base/proto wall times (perf_counter) of `eml run FILE` and
# `eml run --load-only FILE`; prints per-variant medians, IQR and min/max, and run part = median(whole) - median(load).
# Run the whole script inside one memory-capped scope; it starts one eml process at a time.
import os, subprocess, sys, time, statistics, json
pairs = int(sys.argv[1]); row = sys.argv[2]; path = sys.argv[3]; stdin = sys.argv[4] if len(sys.argv) > 4 else None
s0 = '$S0'
bins = {'base': f'{s0}/bin/eml-base', 'proto': os.environ.get('WALL_PROTO', f'{s0}/bin/eml-proto')}
env = dict(os.environ, EML_WORKERS='1', EML_PROTO=os.environ.get('EML_PROTO', 'afr'))
env.pop('EML_GUI', None)
def once(v, load):
    args = [bins[v], 'run'] + (['--load-only'] if load else []) + [path]
    fin = open(stdin, 'rb') if (stdin and not load) else subprocess.DEVNULL
    t0 = time.perf_counter_ns()
    r = subprocess.run(args, stdin=fin, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=env, timeout=60)
    t1 = time.perf_counter_ns()
    if r.returncode != 0: sys.exit(f'{args} failed {r.returncode}')
    return (t1 - t0) / 1e9
os.sched_setaffinity(0, {int(os.environ.get('WALL_CPU', '2'))})
keys = [(v, l) for v in ('base', 'proto') for l in (False, True)]
data = {k: [] for k in keys}
once('base', False); once('proto', False)  # warm the page cache
for i in range(pairs):
    order = keys if i % 2 == 0 else list(reversed(keys))
    for k in order:
        data[k].append(once(*k))
def q(xs, p):
    xs = sorted(xs); i = (len(xs) - 1) * p; lo = int(i); hi = min(lo + 1, len(xs) - 1)
    return xs[lo] + (xs[hi] - xs[lo]) * (i - lo)
out = {'row': row, 'pairs': pairs}
for (v, l), xs in data.items():
    out[f'{v}_{"load" if l else "whole"}'] = {'med': statistics.median(xs), 'q1': q(xs, .25), 'q3': q(xs, .75), 'min': min(xs), 'max': max(xs)}
for v in ('base', 'proto'):
    out[f'{v}_run'] = out[f'{v}_whole']['med'] - out[f'{v}_load']['med']
    rp = [w - l for w, l in zip(data[(v, False)], data[(v, True)])]
    out[f'{v}_run_pairs'] = {'med': statistics.median(rp), 'q1': q(rp, .25), 'q3': q(rp, .75), 'min': min(rp), 'max': max(rp)}
out['delta_pct'] = 100 * (out['proto_run'] - out['base_run']) / out['base_run']
d = [b - p for b, p in zip(data[('base', False)], data[('proto', False)])]
out['paired_whole_diff'] = {'med': statistics.median(d), 'q1': q(d, .25), 'q3': q(d, .75)}
print(json.dumps(out))
```

`wall-all.sh`:
```sh
#!/usr/bin/env bash
set -euo pipefail
s0=$S0
p="${1:-31}"
python3 -I $s0/wall.py "$p" logstat $ROOT/tests/ui/run/scripts/logstat/main.em $s0/data/access-40000k.log
for r in list tree rbtree std_map upsert records; do
  python3 -I $s0/wall.py "$p" $r $s0/wall/$r.em
done
```

`ir.sh` (`ir.sh BIN ROW [load]`; ROW is a bench name, `logstat`, `logstat40`, or a path to an `.em` file):
```sh
#!/usr/bin/env bash
set -euo pipefail
bin="$1"; row="$2"; mode="${3:-}"
root=$ROOT
export EML_WORKERS=1
unset EML_GUI
if [[ "$row" == logstat ]]; then file="$root/tests/ui/run/scripts/logstat/main.em"; in="$root/bench/scripts/access-1000k.log"
elif [[ "$row" == logstat40 ]]; then file="$root/tests/ui/run/scripts/logstat/main.em"; in=$S0/data/access-40000k.log
elif [[ "$row" == *.em ]]; then file="$row"; in=/dev/null
else file="$root/bench/$row.em"; in=/dev/null; fi
[[ -n "$mode" ]] && in=/dev/null
dir="$(mktemp -d)"
args=(run); [[ -n "$mode" ]] && args+=(--load-only)
systemd-run --user --scope -q -p MemoryMax=8G timeout 600 valgrind --tool=cachegrind --cache-sim=no --branch-sim=no \
  --cachegrind-out-file="$dir/out" --log-file="$dir/log" "$bin" "${args[@]}" "$file" < "$in" > /dev/null 2>&1
awk '/I refs:/ { gsub(",", "", $NF); print $NF }' "$dir/log"
rm -rf "$dir"
```

#### Representativeness check [M]

The scaled programs' ΔIr matches the original rows' ΔIr to within 1.2 points:

| Row | Scaled ΔIr | Original ΔIr |
|---|---:|---:|
| `logstat` (40 MB) | −15.03% | −14.94% |
| `list` | −25.59% | −24.43% |
| `tree` | −4.88% | −4.98% |
| `rbtree` | −11.01% | −10.84% |
| `std_map` | −2.11% | −2.24% |
| `upsert` | −1.04% | −0.95% |
| `records` | 0.00% | +0.02% |

#### Resolution [M]
- The IQR of whole-process time is ≤1% of the run part on every row, except `list` base (about 5%).
- The two replicates differ by ≤1.7 points on `list` and ≤0.5 points elsewhere.
- A 10% difference therefore resolves clearly.

#### Warm-heap caveat
- After the first `work`, the free lists hold blocks, so the scaled runs measure steady state.
- The original rows are cold. `list` and `tree` carve fresh pages: page faults, first-touch cache misses, and the refill touching a page early.
- The Ir check above covers the instructions only, not those wall effects. The wall cells describe the scaled workloads, not the bench rows.
- The original rows' wall time was never measured.

What it would take to check the caveat:
1. **Time the original rows directly.** Use `wall.py` with many pairs (about 201) on the unscaled `bench/*.em`.
   - Their run parts are 5–10 ms, so the 10% line is 0.5–1 ms.
   - The harness first has to show that its per-pair IQR is below that on this machine.
2. **Or scale by input size instead of repetition, so every allocation stays cold.** For example:
   - `list` with a longer `range` (the stack depth has to be checked first);
   - `tree`/`rbtree` with more inserts.

   This changes the mix of each operation, because deeper trees mean more comparisons per insert. So the ΔIr check must be repeated on these programs too.

Neither was run. The verdict does not need them, because the line fails on Ir (section 1). They matter only if this method becomes the stage's recorded method.



## 4. Execution flow

Branch `plan/native-alloc` from main (605cd419). Two commits, then merge. No crate, `std/`, `bench/` or test file changes in either commit.

### U0: `Start native-alloc`

Precondition: the user approves the plan text (the approval is the agreement, 進め方).

Files added (three):
- `docs/plans/2026-12-14-native-alloc.md`: this file, unchanged.
- `docs/plans/2026-12-14-native-alloc/proto.diff` = `/home/arakaki/.cache/eml-tmp/na/S0-proto.diff`, byte-identical.
- `docs/plans/2026-12-14-native-alloc/scaled.diff` = `/home/arakaki/.cache/eml-tmp/na/s0/wall/scaled.diff`, byte-identical.

No script file is committed. The two diffs are the only parts that are both checkable by a gate and not derivable from the finding: `proto.diff` shows exactly which shortcuts the measured code took, and `scaled.diff` defines the wall workloads.

Gates for U0:
```sh
cd /home/arakaki/Projects/eml
git diff --name-only main..HEAD | grep -v '^docs/plans/'            # prints nothing
git diff --name-only main..HEAD | wc -l                             # 3
grep -rn '/home/' docs/plans/2026-12-14-native-alloc/                # prints nothing (the plan file itself may name scratch paths)
cmp docs/plans/2026-12-14-native-alloc/proto.diff /home/arakaki/.cache/eml-tmp/na/S0-proto.diff            # exit 0
cmp docs/plans/2026-12-14-native-alloc/scaled.diff /home/arakaki/.cache/eml-tmp/na/s0/wall/scaled.diff     # exit 0
git apply --check docs/plans/2026-12-14-native-alloc/proto.diff     # exit 0
D=/home/arakaki/.cache/eml-tmp/na/scaled-check
mkdir -p $D
cp bench/list.em bench/tree.em bench/rbtree.em bench/std_map.em bench/upsert.em bench/records.em $D/
git -C $D apply -p0 --check /home/arakaki/Projects/eml/docs/plans/2026-12-14-native-alloc/scaled.diff     # exit 0; then remove $D
```
(`git -C $D apply` outside a repository applies to the files in `$D`; if it refuses, run `git apply` with `$D` as the working directory.)

### U1: `Close native-alloc`

The 進め方 close steps, as they apply:

| Step | Applies | Action |
|---|---|---|
| 1 `spec/` | no | Nothing was written; `grep -rn native-alloc docs/spec` is already empty [V] |
| 2 計測 | no remeasurement | The stage changes none of `crates/eml_heap`, `crates/eml_lir`, `crates/eml_core_ir`, `std/`, `bench/`, nor any path in the `bench/aot.sh` list, so no table is replaced [V: rule text at roadmap.md:23; diff from the tables' commit 29425935 is empty]. The step's other clause applies: "今後も判断の根拠になる計測は題名の見出しで足す" → section 2.3 (c). Findings that rest on a changed rule: none |
| 3 status.md | no | |
| 4 architecture.md | no | |
| 5 roadmap.md | yes | Section 2.1 (a)–(e) |
| 6 overview.md, README.md | no | |
| 7 CLAUDE.md | no | |
| 8 `docs/plans/` | yes | `git rm -r docs/plans/2026-12-14-native-alloc.md docs/plans/2026-12-14-native-alloc`. Before deleting, confirm every number in section 2.3 is in `docs/` |
| 9 message | yes | Below |

Also in U1: sections 2.2 and 2.3 (a), (b).

Files changed by U1 (three), and deleted (three):
- `docs/future/roadmap.md`: 2.1 (a) delete the stage bullet; (b) replace the inline-free item by N; (c) the page-return clause; (d) the new 「処理系」 item; (e) the new 進め方 bullet.
- `docs/future/native.md`: 2.2.
- `docs/implementation/benchmarks.md`: 2.3 (a), (b), (c).
- Deleted: `docs/plans/2026-12-14-native-alloc.md`, `docs/plans/2026-12-14-native-alloc/proto.diff`, `docs/plans/2026-12-14-native-alloc/scaled.diff`.

Commit message of U1 must state:
- closed without implementation under the roadmap's line, read as every row and both metrics; decided 2026-12-14;
- the decisive figures, which the roadmap item no longer carries: run-part ΔIr `logstat` −14.9%, `list` −24.4%, `rbtree` −10.8%, `tree` −5.0%, `std_map` −2.2%, `upsert` −0.9%; entry shares 6.1%, 2.1%, 1.2% on the three failing rows; wall on the scaled copies passing only for `logstat` and `list`; load part +20.8% on `rbtree`;
- what moved where: the stage's text to 「その後の項目」→「ネイティブ化」 as item N; the item 「一意な道で箱をインラインで空けること」 merged into N; the page-return item's clause renamed to N; the measurement to benchmarks.md 「H」;
- added to 「その後の項目」→「処理系」: the item 「実行系の中の解放の連鎖の費用」, decided 2026-12-14; its figures (`eml_rt_decref_slow` at 19.2% of `list`'s run part, 9.2% of `logstat`'s, 4.7% of `tree`'s; 77 instructions per block on `list`) are in the finding;
- added to 「進め方」: the bullet on prototype gates, with its reason (this stage's line included rows whose ceiling was below it, and a measure the harness cannot compare); `par-lockfree`'s line was checked against it and is unchanged;
- test changes: none; tables: not remeasured, with the reason;
- the prototype diff, the scaled-workload diff and the method are in the tree of the `Start native-alloc` commit (give its hash) under `docs/plans/`.

Gates for U1 (all must hold on the branch head):
```sh
cd /home/arakaki/Projects/eml
# G1 docs only
git diff --name-only main..HEAD | grep -v '^docs/'                               # prints nothing
git diff --name-only main..HEAD                                                  # exactly: docs/future/native.md, docs/future/roadmap.md, docs/implementation/benchmarks.md
# G2 no stage name, no plan left
grep -rn 'native-alloc' -I --exclude-dir=target --exclude-dir=.git .             # prints nothing
test ! -e docs/plans                                                             # exit 0
# G3 the old item is gone; the new one and the finding are there once each; the item holds no figure
grep -c '^- 一意な道で箱をインラインで空けること' docs/future/roadmap.md              # 0
grep -c '^- 決まった形の物体の確保と一意な道での解放を、生成したコードで展開すること: ' docs/future/roadmap.md   # 1
grep -c '^### 確保と解放をインラインで展開する試作$' docs/implementation/benchmarks.md  # 1
grep -A2 '^- 決まった形の物体の確保と一意な道での解放を、生成したコードで展開すること: ' docs/future/roadmap.md | tail -2 | grep -c '[0-9]%'   # 0
# G3b the new 「処理系」 item and the 進め方 bullet are there once each; the item holds no figure; the other stage's line is untouched
grep -c '^- 実行系の中の解放の連鎖の費用: ' docs/future/roadmap.md                  # 1
grep -A2 '^- 実行系の中の解放の連鎖の費用: ' docs/future/roadmap.md | grep -c '[0-9]%\|[0-9]命令'   # 0
grep -B3 '^- 実行系の中の解放の連鎖の費用: ' docs/future/roadmap.md | grep -c '^- 解放の連鎖に上限を置くこと: '   # 1
grep -c '^- 設計を試作から始める段は、試作の前に門を確かめる。' docs/future/roadmap.md  # 1
grep -A1 '^- 「決めたこと」は方針で' docs/future/roadmap.md | grep -c '^- 設計を試作から始める段は、'   # 1
git diff main..HEAD -- docs/future/roadmap.md | grep -c 'par-lockfree'           # 0
# G4 citations and links (roadmap.md cites the new heading three times, and 「核の操作」, 「`decref`が一意な物体を空ける道」, 「局所の解放の費用とコード生成単位」, 「`bench/run.sh`」)
/home/arakaki/.cache/eml-tmp/alloc-rc/dev cargo nextest run -p eml_cli --test integration -E 'test(citations::)'   # all pass
# G5 the finding's environment claim; on a mismatch, write the actual value in the finding
/home/arakaki/.cache/eml-tmp/alloc-rc/dev rustc -V              # rustc 1.100.1 (20ddd0171 2026-11-25)
/home/arakaki/.cache/eml-tmp/alloc-rc/dev valgrind --version    # valgrind-3.27.1
# G6 no space between Japanese and Latin in added lines (parentheses excepted, as the docs use them)
git diff main..HEAD -- docs | grep '^+' | grep -P '[\p{Han}\p{Hiragana}\p{Katakana}] [A-Za-z0-9`\[]|[A-Za-z0-9`\]] [\p{Han}\p{Hiragana}\p{Katakana}]'   # prints nothing
# G7 no remeasurement needed
git diff --stat 29425935 HEAD -- crates std bench Cargo.toml .cargo nix           # prints nothing
```
Not gates for this stage: `cargo test --workspace`, clippy, Verus, `bench/*.sh`, `nix/crate-graph.sh` (no code, feature or bench file changes). CI on main still runs them after the merge.

### Review and merge

- One fresh-context review of the U1 diff: every number in benchmarks.md against `s0/out/ir-3.txt`, `wall-1.jsonl`, `wall-2.jsonl` and the `cgb-*.cg` shares; no stage name, date or measured figure in roadmap.md's new text (item N, the 「処理系」 item, the 進め方 bullet); the wording rules.
- No Fable final review: nothing soundness-relevant ships [I, from the standing rule that such reviews are for soundness-heavy stages].
- Merge `plan/native-alloc` into main with a merge commit, as the previous stage did, then delete the branch locally and on origin. Commits, pushes and the merge happen only on the user's word.
- Keep `/home/arakaki/.cache/eml-tmp/na/` until the review of U1 is done (the review reads its raw files); then it may be removed. No worktree of mine exists [V].

## 5. Decisions taken, and what is left

| # | Question | The user's answer | Where applied |
|---|---|---|---|
| Q1 | Commit the prototype at all? | The two diffs only | Section 4, U0 |
| Q2 | What reopens item N? | Only the self-hosted compiler | 2.1 (b) |
| Q3 | Figures in the roadmap item? | No; qualitative, citing the finding | 2.1 (b), gate G3 |
| Q4 | A roadmap item for the chain free? | Yes, under 「処理系」 | 2.1 (d), 2.3 (c), gate G3b |
| Q5 | Do the guideline observations change 進め方? | Yes, one bullet, written in the Close | 2.1 (e), gate G3b |
| Q6 | How much design text stays in item N? | The shape, the open design points, the page-return ordering, the scope | 2.1 (b) |

Left open, each with a default:

| # | Question | Default |
|---|---|---|
| R1 | Should `par-lockfree`'s gate sentence name its program again? | **No change**; the line conforms to the new bullet as it stands |
| R2 | The new 進め方 bullet's place | **After the 「決めたこと」 bullet** (the bullets on what a stage's design decides); any place in 「進め方」 before the closing steps serves |


## 6. Claim tags (S1)

Verified, and how:
- S0's Ir, wall, share, variant, load and refill figures: recomputed from the raw files with S0's own scripts.
- The three failing rows' Ir deltas: re-measured independently with cachegrind (deltas only; see section 1).
- S0's repeatability (≤0.03%): `ir-1.txt`, `ir-2.txt`, `ir-3.txt`.
- Both ceilings (in-form and widest): my computation from `cgb-tree.cg`, `cgb-std_map.cg`, `cgb-upsert.cg`.
- `con` and closures share `eml_rt_alloc_data`: docs/spec/native.md:965, :983.
- The stage name occurs in six lines of three files: grep over the repository.
- No remeasurement is due: the rule text at roadmap.md:23 and the empty diff since 29425935.
- The citation test exists and excludes `docs/plans`: crates/eml_cli/tests/citations.rs:17-45.
- `S0-proto.diff` applies to 605cd419 (`git apply --check`).
- All "before" texts in section 2: read from the files at 605cd419.
- The README rule on figures: docs/README.md:87.
- `par-lockfree`'s line against the new bullet: roadmap.md:37 and benchmarks.md:690-692.
- The place and term of the new 「処理系」 item: roadmap.md:239-241 (「解放の連鎖」); the heading 「核の操作」 is cited there already.

Inferred:
- `tree` cannot reach its widest ceiling in practice (the traversal has a cost).
- No self-hosted compiler part exists yet, so N's 見直す条件 does not hold.
- No prototype of a generated chain-free loop exists, so the new 「処理系」 item's 見直す条件 does not hold.
- The citation test accepts 「`decref`が一意な物体を空ける道」 for a heading written with a space (`without_whitespace` in citations.rs); gate G4 decides.
- rustc and valgrind of the finding's environment line (gate G5 checks them).
- `scaled.diff` applies to the bench files (S0 reports checking it; gate U0 rechecks).
- That one reviewer suffices and no soundness review is due.
- That the gate commands pass after the edits (they were not run; the edits do not exist yet).

Additional checks beyond the briefing's context: the citations test, the tables' commit, docs/README.md lines 41 and 84-90, S0's three Ir passes, and the three-row cachegrind re-measurement (existing binaries, no worktree).
