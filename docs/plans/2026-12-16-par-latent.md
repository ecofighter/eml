# 段par-latent: forkは、関数の入口を数える時計が引き上げるまで持ち主のworkerだけのものにする

- 作成: 2026-12-16
- 基点: main @ 873ccfe7 (`plan/par-linger`のmerge)。この文書の`file:line`はどれも873ccfe7を指す
- 状態: Fableの見直しを反映した。ユーザーに聞く項目が残る (10を見る)。どれにも既定の扱いを書いた
- 段のブランチ: `plan/par-latent`。873ccfe7から切る。1つの単位が1つのコミットである
- 付録: `docs/plans/2026-12-16-par-latent/`。この文書と一緒に`Start par-latent`でコミットし、`Close par-latent`で消す

  | ファイル | 中身 |
  |---|---|
  | `par_flat.em` | U1が`bench/par_flat.em`に写す、平らな`par`のループ。引数がなければ100,000回、あれば1,000,000回回す |
  | `pfib_cos.em` | U3が`bench/pfib_cos.em`に写す、葉でCの`cos`を呼ぶ`pfib`。引数がなければ大きさ20、あれば30 |
  | `programs/*.em` | 計測だけに使うプログラム。呼び出しだけの`fib38`、`tak`、`ack`、`evenodd`、`fib3`と、確保の多い`rbtree_long`、`std_map_long`、`list_long`、`orders_long`。どれも873ccfe7で型が通る |
  | `bench.py` | 条件を交互にして、実時間、`--load-only`、実行の分、CPU時間、自発的な文脈切り替えの中央値を出す |
  | `ir.sh` | 1回のrunの命令の数 (cachegrindの`Ir`) を、プロセス全体と`--load-only`で数える |
  | `ir-rows.sh` | `bench/`のどの行と、`fib38`、`pfib30`、`par_flat1m`、`pfib_cos30`の命令の数を、条件ごとに数える |
  | `ir-summary.py` | `ir-rows.sh`の出力から、U1の費用の線 (`u1`)、U2の線 (`u2`)、U3の線L1〜L3、L8、L11、L12 (`u3`) を判定する |
  | `wall-u1.sh`、`wall-summary.py` | U1の実時間の線。呼び出しだけの5つの行の平均と、確保の多い4つの行 |
  | `par-wall.sh`、`par-summary.py` | U3の並列の実時間の線L4〜L7 |
  | `forkpath.py` | testing.mdの「`eml_steps`の検証」にあるforkの道の実時間の確かめ。プログラムを引数で替えられる |

  どのスクリプトもリポジトリの根から`docs/plans/2026-12-16-par-latent/<名前>`で呼ぶ。集計のスクリプトは、873ccfe7と、試作の形Sのビルドで測った既存の生の値で確かめた (`ir-summary.py u1`は下の3の数値をそのまま出す)。`u2`と`u3`の判定は、作った入力で通る場合と落ちる場合を確かめただけで、本物の値ではまだ流していない。
- 数値を測った機械: x86_64 i7-13700K (P 8コア + E 8コア、24スレッド)、WSL2のLinux 6.18、31 GB。下の数値はどれもこの機械のものである。

## 1. 目的と成功の条件

- 目的: `par`のforkを、持ち主のworkerの中で記録するだけにする。forkは、関数の入口を数える時計が`BEAT`回 (4096回) の入口を数えたとき、Cの関数を呼ぶ前、または記録の輪が満ちたときにだけ引き上げる (昇格)。印付け (`Heap::share`)、deckへの公開、子のIDは昇格のときにだけ払う。短い`par`は関数の呼び出しに近い費用で済み、平らなループで小さい子を盗み合って眠りと起こしを繰り返すことがなくなる。
- 成功の条件 (確かめ方は9):
  - U1: 入口の費用が線の中に収まる。`bench/run.sh`のどの行もプロセス全体の命令の数が+4.5%以下、逐次の行の中央値が+2.0%以下、`fib 38`の実行の分の命令の数が+7.5%以下、呼び出しだけの5つのプログラムの実時間の平均が+6.0%以下、確保の多い4つのプログラムの実時間がそれぞれ+3.0%以下 (D-13)。
  - U3: 大きさ30の`pfib`のN = 1の実行の分の命令の数が873ccfe7の0.75倍以下 (L1)、1,000,000回の平らなループのN = 1の実行の分が35%以上減る (L3)、平らなループのN = 2、4、8の実時間が自分のN = 1の1.5倍以下 (L4)、ほかL2、L5、L6、L8、L11、L12 (D-13)。
  - どの単位でも`cargo test --workspace -q`が通り、`RunStats` (新しい`promotions`を含む) がworkerの数N = 1、2、8で等しい (D-4)。
  - 止める語を読む遅れの約束 (次の関数の入口で止まる) は変わらない (D-5)。

## 2. 範囲

- 含む:
  - `Native`の最後 (10番目) の語`clock`と、入口での数え (形S)
  - `par`の記録 (`Record`) の64バイト化と状態、workerごとの固定の輪、`promote`、`eml_rt_flush`、Cの呼び出しの前の昇格
  - `RunStats.promotions`
  - 項の始めでの輪の初期化と、項の終わり、`wait_join`の前、左、昇格でのシェルの検査
  - `share_walk`の`#[inline(always)]`
  - `bench/par_flat.em`と`bench/pfib_cos.em`、`crates/eml_cli/tests/bench.rs`の`PROGRAMS`
  - 仕様と実装の文書、仕様の食い違い1つ (object-model.md:869) の直し、Closeでの計測の表
- 含まない:
  - 時計をレジスタに留め、止める語の確かめをガードの語に畳む案 (E4)。docs/future/native.mdに段落を1つ置くだけにする (D-18)。
  - `eml_steps`の証明の変更。昇格前のforkはほかのスレッドから見えず、証明の対象の外に置く (D-3)。
  - `blocking`のCの呼び出し、Effectfulな行、externの行の前の確かめ。前の2つは昇格前のforkがある間に走らない。externの行は子を遅らせるだけである (D-1)。
  - 線形時間のextern、`decref`の連鎖、昇格の中の`share`の歩きが時計を数えない分。ロードマップの「その後の項目」に残す (D-18)。

## 3. 背景

### 今のforkの道

- `eml_rt_fork` (crates/eml_runtime/src/par.rs:135) は、forkのたびに`switch_task`、`limits::set(Stops)`、`mark_roots`、`fork::fork` (`Heap::share`で右の子の閉包に印を付け、`Hand::offer`でdeckに置き、子のIDを取る) を通る。`eml_rt_left` (:200) は`take_own`で右の子を取り戻し、`eml_rt_join` (:257) は`fork::join`か`wait_join` (:279) を通る。
- `Record` (par.rs、`PAR_RECORD_BYTES`は:54) は呼ぶ側のフレームにあり、`evv`、`serial`、`left`、`left_function`、`id`、`parent`、`in_place`、`left_site`、`class`を持つ。生成したコードは記録を読まない。LIRの`par`は1つの命令で、`eml_native`の`lower/par.rs`がそれを`eml_rt_fork`、左の子の`eml$apply$1`、`eml_rt_left`、右の子の`eml$apply$1`、`eml_rt_join`の決まった並びに下ろす。だから、forkした記録の左とjoinを飛ばすのは致命的な戻りだけである。
- 1つのworkerの`pfib 30` (カットオフ2) では、forkあたり約525 Irが消せる。内訳は`share` 165、`offer` 163、`take_own` 69、`transfer_back` 26、`retire` 20などである。消せる上限は、N = 1の実行の分の命令の数で`pfib 30`が33.9%、1,000,000回の平らなループが45.4%、`par_tree`が28.0%、`bench`の`pfib` (大きさ20) が33.8%である。平らなループの実時間はN = 2、4、8で79%、94%、93%減らせる。ほかの行は2.7%以下で、葉でCを呼ぶ`pfib_cos`はCの呼び出しの前の昇格の下では0である。
- 居残りのあるスケジューラ (873ccfe7) では、平らなループの実行の分はN = 1、2、4、8で44、97、332、344 msである。N = 4以上では盗み1回ごとにほぼ1回の眠りと起こしがあり、N = 4の実時間はビルドのたびの配置で152〜362 msに散る (par-lingerのCloseの記録)。

### 入口の安全点

- `entry_safepoint` (crates/eml_native/src/lower/safepoint.rs、61行) は、止める語へのポインタ (`CTX_STOP`) を通して32ビットの止める語を読み、`stack_limit` (`CTX_STACK_LIMIT`) とスタックポインタを比べ、`bor`して1回分岐する (docs/spec/native.md:584の「ロード3つ、…分岐1つ」)。冷たい側は`eml$raise`の`ENTRY_AT`か`eml_rt_safepoint`を呼び、どちらも`decide` (crates/eml_runtime/src/services.rs:188、`#[inline(always)]`) に入る。`decide`は止める語を見て、`sp >= ctx.stack_limit()`なら`Ok(false)`で戻り、そうでなければ`limit_hit`の`Stay`、`Raise`、`Stop`で分かれる。
- `Native` (crates/eml_heap/src/heap/ctx.rs:857-865) は`yielding`、`fault`、`stop`、`stack_limit`、`jmp`、`runtime`の72バイトで、`CTX_*`の定数は:4102-4115、`size_of::<Native>() == 72`の表明は:4126にある。定数は120以下で8の倍数でなければならない (:4117-4119のコメント)。
- 実行系のABIの識別子は`crates/eml_runtime/src/abi.rs:28-32`の`"6dcc7d02ab737dd4"`で、`text()` (:129) が`CTX_*`を並べ、テスト`the_id_is_the_hash_of_the_text`が比べる。

### 形Sの試作の数値

入口の形Sは「時計を数えて負なら冷たい側へ、次に止める語、次にスタックの限度、どれも別の分岐」である。使い捨ての試作 (時計は`CTX_STOP`の位置の40に置き、止める語へのポインタを72へ動かしたもの) で、873ccfe7と比べて次を測った。

- x86-64の入口は10命令から13命令になる。
- 命令の数: `fib 38`の実行の分+6.93%。逐次の43行のプロセス全体は+0.38〜+3.82% (中央値+1.39%、最大は`loop`)、実行の分は+0.73〜+8.28%。`pfib 30`の実行の分+0.40%、平らなループ+0.09%。
- `par`の行のプロセス全体: `par_map` +1.50%、`par_map_unboxed` +1.72%、`par_reduce` +1.11%、`par_tabulate_float` +1.19%、`par_tabulate_int` +1.18%、`par_tree` +0.66%、`pfib` +0.67%、`pfib_coarse` +0.64%。実行の分は`par_map` +1.66%、`par_map_unboxed` +2.89%、`par_reduce` +5.55%、`par_tabulate_float` −2.05%、`par_tabulate_int` +2.13%、`par_tree` +2.44%、`pfib` +0.72%。
- 実時間 (N = 1、CPU 0-7、5巡×5回、始めの負荷0.65): `fib38` +4.77%、`tak` −0.54%、`ack` +3.90%、`evenodd` +0.37%、`fib3` +10.07%、平均+3.71%。床の`bas2` (baseのバイトの写し) は平均−0.06%。確保の多い行は`rbtree` +0.28%、`std_map` −0.65%、`list` +1.43%、`orders` −1.21%。平らなループ−0.23%、`pfib 30` +0.24%。
- `share_walk`に`#[inline(always)]`を付けたbaseは、プロセス全体で−0.08〜+0.08%だった。
- x86-64のLinuxのdebugビルドで`cargo test --workspace`を流すと、振る舞いの失敗はなかった。構造の失敗は次のとおりである。CLIFのスナップショット44個 (eml_jitの`clif::`、`guarded::`、`atomic::`の3つ)、`par::the_sequence_checks_the_fault_word_once_after_the_join`、`rc::the_inline_store_is_dominated_by_the_local_range_compare`、`placement::heap_stores_have_four_sites`、`eml_aot`の`clif::entry_c_and_handle_calls_are_colocated`、`eml_heap`の`trust::the_trust_list_is_exactly_the_trusted_items`。最後の1つは試作が`stop_of`を`stop_ptr`に改名したためで、`clock`を最後の語として足すだけのこの計画では落ちない見込みである。プロファイラ入りのビルド、`#[ignore]`の行、Miri、Verus、サニタイザ、`.#cross`、aarch64、Windows、macOSは流していない。

### 仕様の食い違い

docs/spec/object-model.md:869は「forkは右の子の閉包に印を付け、取られた子はその結果に印を付ける」と書く。docs/spec/scheduler.md:149 (「`par`のforkとjoin」、:141) は「終わりには印を付けない」と書き、`send_back`の説明 (crates/eml_sched/src/fork.rs:111-113) もそれに合う。直すのはobject-model.mdの側である (D-18)。

## 4. 前提

| 要るもの | 何のため | 確かめ方 | ないとき |
|---|---|---|---|
| devShell (`nix develop`) | すべて | `cargo --version`がfenixのstableを出す | 止めて聞く |
| valgrind | U1〜U3の命令の数、`bench/heap-gate.sh`、`bench/run-gate.sh` | `valgrind --version` → 3.x | 止めて聞く |
| `systemd-run --user` | `ir.sh`のメモリの上限 | `systemd-run --user --scope -q true` → 0で終わる | 止めて聞く |
| Verusとverusfmt | U1の`eml_heap`の門 | `cargo verus --version`、`verusfmt --version` | 止めて聞く |
| Miriの`.#miri` | U1の`eml_heap`の門 | `nix develop .#miri -c cargo miri --version` | 止めて聞く |
| `.#cross`のdevShell | U1のcross-targetのclippy | `nix develop .#cross -c true` | 止めて聞く |
| 静かな機械 | 実時間の線 (U1、U3) | `uptime`の1分の負荷が1未満 | 待つ。下がらなければ測らずに止めて伝える |
| `taskset`、`/usr/bin/time` | 実時間の計測 | `taskset -c 0 true` | 止めて聞く |
| GitHubへのpush | U1のCI (macos-15、ubuntu-24.04-arm、windows-2025) | `git ls-remote origin` | 止めて聞く |
| 基点のreleaseの`eml` | 計測の`base`と`bas2` | 9の基準の手順で作る | — |

## 5. 決定

### 5.1 長く守る決定 (変えるには見直しが要る)

実装がこれらとぶつかったら、止めて報告する。

#### D-1: forkは昇格まで持ち主のworkerだけのものである

- 決定: `eml_rt_fork`は記録を書いて、workerごとの固定の輪に入れるだけにする。昇格は次の3つの時点でだけ、いちばん古いものから行う。
  - 拍: 輪が空でないとき、時計が`BEAT`回の入口を数え終えた入口の安全点で1つ。
  - Cの前: `blocking`でない利用者のCの関数 (`pure`の関数を含む) を呼ぶ前に、輪のすべて。確かめは`c_row`の最初に出し、引数の範囲の確かめと貸し出しより前に置く。
  - 満杯: 輪が満ちたforkで、いちばん古い1つ。
  昇格は今と同じ`mark_roots`と`fork::fork`を通る。印付け、deckへの公開、子のIDは昇格のときにだけ起こる。
  - 昇格前のまま左が戻ったforkの右の子は、親のフレームで親のIDのまま動く。子のIDを取らないので、joinは`transfer_back`も`retire_worker`も呼ばない。そのため、その子が漏らした物体をjoinの`TransferLeak`は見つけず、runの終わりの検査が見つける。子が物体を漏らすのは手書きのLIRだけである。
- 理由: forkの費用の大部分は印付けと公開である (3)。短いforkはどちらも要らない。拍は持ち主の入口の数で決まるので、昇格の集合はプログラムだけで決まる (D-4)。
- 採らなかった案: 付録の表 (「レビューで変えたこと」の後) にまとめた。
- 及ぶ所: `eml_runtime` (`par.rs`、`services.rs`、`worker.rs`、`exec.rs`)、`eml_native` (Cの呼び出しの下ろし方)。
- 健全さの論 (CPがコードで確かめる):
  - 昇格の`share`の前提は、呼び出しの時点の状態についてのものである。forkから昇格までの間、`g`から届くグラフは変わらない。左の子が`g`のグラフの物体に届くのは、`g`の外にある数えた参照を通してだけなので、その物体のrcは2以上で、その場の書き換えも再利用もできない。`<Panic>`のコードは共有の書ける物体を持たない (`Std.Atomic`は`IO`である)。
  - 昇格の時点の`Ctx`の`evv`は左の子のもので、空とは限らない。今のforkは`evv`を`()`にした後で閉包を`share`するので、ここが今と違う。`Ctx::heap_mut`の`# Safety`が`share`から外す物体 (`ev_set_state`と`ev_take_state`のevidence、`ev_set_clause`のエントリの表) に`g`と根が届かないことは、値から届くevidenceが退いたものだけであること (docs/spec/object-model.mdの「evidence の3つの物体」) と、forkの後に作った物体に`g`が届かないことによる。退いたevidenceと走っているevidenceが分け合うエントリの表は、昇格で共有になりうるが、表を書くのは`ev_new`から`evv_enter`までだけなので、そのときには書き終わっている。
  - 昇格はyieldの途中では行わない。yieldの状態の語を`Ctx`が持つ間は`share`しない。
  - 昇格の3つの時点は、どれも文の境目か関数の入口で、作っている途中の物体がない。`eml_rt_safepoint`と`eml_rt_failed`の`# Safety`は「関数の入口の状態で、`heap_mut`の前提を守っている」を今も求める。
  - 根の印付け (`mark_roots`) も昇格に移る。根の表は項の間しか変わらないので、昇格の時点で読んでよい。
- 見直す条件: プロファイルで、あるworkerが暇な間に、ほかのworkerがforkを昇格前のまま1 ms以上、時計の数えない所 (線形時間のextern、`decref`の連鎖、`share`の歩き) にいるのが見えたとき。
- 守っているかの確かめ:
  - G-1: U3の後、`eml_rt_fork`は`mark_roots`、`fork::fork`、`share`、`Hand`のどのメソッドも、輪が満ちたときの`promote`を通す以外に呼ばない (読んで確かめる。L1とL3)。
  - G-2: 昇格はいちばん古いものからで、変えない`fork::fork`を通り、どのビルドでも`parent == current`を確かめる (`latent`の入れ子のテスト)。
  - G-3: 昇格は`yielding != 0`の間、上げる失敗を置いた後、`sp < stack_limit`のときには行わない。後の2つは、拍を`decide`の「何も求めない」戻りにだけ置くことで成り立つ (D-12。中断とyieldのテスト)。
  - G-11: `blocking`でない利用者のCの呼び出しの前にだけ時計の確かめを置き、externの行には置かない (`latent`のCのテスト、配置の検査)。
- リポジトリに残す所: docs/spec/native.mdの「`par`」と新しい「時計」、docs/future/multicore.mdの決定10と「`par` の印付け」、docs/spec/scheduler.mdの「`par`のforkとjoin」。U2とU3が書く。

#### D-2: 時計は`Native`の最後の語で、関数の入口が数える (形S)

- 決定:
  - `Native`に`clock: i64`を最後 (10番目) の語として足す。`CTX_CLOCK = 72`、`Native`は80バイトになる。`CTX_STOP = 40`と`CTX_STACK_LIMIT = 48`は変えない。
  - `Ctx::clock`と`Ctx::set_clock`は、`stack_limit`と`set_stack_limit` (ctx.rs:1271-1283) の隣に、`verus!`の中で、`set_stack_limit`と同じ`ensures` (`wf`、`held_ok`、ヒープ、`evv`、yieldの状態が変わらない) を付けて置く。`verus!`の外の安全な糊にはしない。信頼の一覧も、object-model.mdの「`unsafe`の核」の糊の一覧も変わらない。
  - LIRのどの関数の入口も、EPの補助と入口の関数も、まず時計を数える (`c = load ctx+CTX_CLOCK; c1 = c - 1; store c1`)。`c1 < 0`なら冷たい側へ分岐する。次に今の止める語の確かめを自分の分岐で、その次に今のスタックの限度の確かめを自分の分岐で行う。
  - `eml$apply$m`のスタックの確かめは変えず、数えない。
  - ガードの語、留めたレジスタ、stubとasmの変更、ISAの旗は置かない。`Control`、止める語、`stack_limit`、`limits::set`は変えない。
- 理由: 数えを止める語やスタックの確かめと`bor`でまとめると、ストアからロードへの依存が入口の熱い道に入る (別の試作で`fib3`が+14%)。別の分岐にすれば、その依存は分岐予測の後ろに隠れる。命令の数と実時間の費用は線の中に収まる (3)。レジスタを留める案は実時間でほぼ0だが、stub 3つ、呼び出しの包み、ISAの旗、検証した`eml_heap`の中のガードの語の約束が要る。
- 採らなかった案: E1、G、E4、B、E3 (付録の表)。
- 及ぶ所: `eml_heap` (`ctx.rs`)、`eml_native` (`mem.rs`、`lower/safepoint.rs`)、`eml_runtime` (`abi.rs`、`services.rs`)。
- 時計の値は安全の前提にしない。どの値を書いても、拍とCの前の確かめが早まるか遅れるだけである。`promote`は輪の長さと`parent`を自分で確かめ、左とjoinは記録の状態で分かれ、時計を読まない。だから2つの関数は安全な関数でよい。
- 生成したコードが`ctx`を通して書くことは新しくない。yieldの語とfaultの語を今も書く。生成したコードが走る間`Ctx`への参照を持たない規則 (`placement::enter_holds_no_reference_across_eml_enter`) は変えず、時計はその下の語を1つ増やすだけである。ロードとストアは今の`ctx`の欄と同じ`MemFlagsData::trusted()`で出し、`readonly`を付けない。実行系のエントリが時計を書くからである。
- 見直す条件: 時計のための費用が線を超えたとき、または入口の形を別の理由で変えるとき。E4はdocs/future/native.mdの段落から始める。
- 守っているかの確かめ:
  - G-7: どのLIRの入口も、まず無条件に数え、次に止める語、次にスタックの限度を確かめる (CLIFのスナップショット)。
  - G-8: `ctx+CTX_CLOCK`へのストアは入口の最初のブロックにだけあり、ロードはそことCの呼び出しの前の確かめにだけある (配置の検査。U1で足すテスト)。
- リポジトリに残す所: docs/spec/native.mdの「安全点」と「時計」、docs/spec/object-model.mdの「欄」。U1が書く。

#### D-3: 輪はシェルの検査で守り、証明は変えない

- 決定:
  - 不変条件L: 輪は昇格前のforkをforkの順に持つ。それらはこのworkerのjoinしていないforkの後ろの並び (どれより新しいforkも昇格前か`PARENT`) で、生成したコードが走る間はどれも`parent ==`今のIDである。
  - 不変条件K: 生成したコードが走る間、輪が空であることと`clock > BEAT`は同値である。Kは費用と決定性のための規則で、安全の前提ではない (D-2)。
  - 時計を書くのは次の所だけである。入口の数え、項の始め (`IDLE`)、空の輪へのfork (`BEAT`)、輪を空にする`eml_rt_left` (`IDLE`)、拍 (輪で`BEAT`か`IDLE`)、`eml_rt_flush` (`IDLE`)。`eml_enter`のstubは書かない。`Ctx::for_worker`は`IDLE`で始める。
  - 項の始め (`Exec::enter`が`eml_enter`を呼ぶ前) に、輪を中身に触れずに空にし (`head = len = 0`)、時計を`IDLE`にする。致命的な戻りの後の輪は、切られたフレームを指すポインタを持ったままだが、次の項の始めまで誰も読まない。致命的な戻りのための別の初期化と、項の始めの「空であること」の検査は置かない。この1つの規則が両方を兼ねる。
  - どのビルドでも確かめるシェルの検査: 左の順 (`eml_rt_left`の記録が輪の最後と同じ)、昇格の`parent == current`、`wait_join`の前の空の輪、普通に戻った項の空の輪。
  - `eml_steps`は変えない。`eml_sched/src`は`config.rs` (`RunStats.promotions`) だけを変える。
- 輪のポインタが生きていること: 輪が持つのは`LATENT`の記録のアドレスだけである。記録のフレームがなくなるのは、`eml_rt_left`が記録を輪から取った後か、致命的な戻りである (3の`par`の下ろし方)。yieldは`par`の子の境目を越えない。越えようとするyieldと`exit`は`boundary`が内部の誤りにする。だから、`promote`と`eml_rt_left`が輪から読むポインタは、生きている記録を指す。
- 理由: 輪は検証していない`eml_runtime`のスレッドごとの状態で、生成したコードの`par`の形がそれを動かす。ほかのスレッドは昇格前のforkを名指せないので、スレッドをまたぐ進行はこれに頼らない。Verusの主張にしても、その形を仮定することになり、シェルの検査以上のことは示せない。昇格は必ず`Hand::offer`を通り、証明した核の拒み (hand.rs:148) が今のまま守る。
- 及ぶ所: `eml_runtime`、`eml_sched/src/config.rs`。
- 見直す条件: 昇格前のforkをほかのスレッドが見る設計にするとき。
- 守っているかの確かめ:
  - G-4: 輪は項の始めに中身に触れずに空にし、普通に戻った項と`wait_join`の前では空であることをどのビルドでも確かめる。`Worker`を作った後は確保しない (standのテスト、読んで確かめる)。
  - G-5: `git diff <U0のコミット> --stat -- crates/eml_steps crates/eml_sched/src`が`crates/eml_sched/src/config.rs`だけを出す。
- リポジトリに残す所: docs/spec/scheduler.mdの「証明すること」の「証明が捕まえないもの」に1段落 (U3)、docs/spec/native.mdの「時計」 (U1とU3)。

#### D-4: 昇格の集合と`RunStats`はスケジュールで変わらない

- 決定: 昇格の集合はプログラムだけで決まり、`RunStats.promotions`はN = 1、2、8で等しい。論は次のとおりである。
  - 時計が意味を持つのは輪が空でない間だけで、その間に走るのは1つの項の中の`<Panic>`のコードである。時計は、輪が空から空でなくなったforkで`BEAT`になり、そこからこのworker自身の入口だけを数える。その前の`IDLE`からの減り方は結果に入らない。
  - 昇格した右の子は、取り戻されても盗まれても、空の輪で始まる。取り戻すときは、昇格したforkの左で輪が空である (それより古いforkはどれも昇格していて、新しいforkはどれもjoinしている)。盗まれたときは、取ったworkerの項の始めが輪を空にする。joinの後の親も、どちらの場合も空の輪で続く。
  - 昇格前のまま左が戻るか昇格するかは、左の子の入口の数とCの呼び出しで決まり、ほかのworkerに依らない。
  - 拍を見送るのは`yielding != 0`のときだけで、これはプログラムで決まる。昇格前のforkがある間の類は`Stops`なので、`sp < stack_limit`の入口は`Hit::Stop`でrunを終え、拍に届かない。
  - 止める語 (知らせを含む) で冷たい側に入った入口は、`clock >= 0`なら拍を打たない。知らせの届く時点は結果に入らない。
  - 止まるrun (中断、上限、ほかのworkerの誤り) の`RunStats`は、今と同じくスケジュールで変わりうる。
- 理由: 印付けの集合が実行ごとに変わると、`shared_objects`などの数とテストが揺れる。
- 守っているかの確かめ: G-12: `ui::run_workers::par`と`stress::par_at_eight_workers_checked`が、`promotions`を含む和をN = 1と比べる。
- リポジトリに残す所: docs/implementation/testing.mdの「workerとseed」、docs/future/multicore.mdの決定10 (U3)。

#### D-5: 止める語を読む遅れの約束は変えない

- 決定: 止める語は今のとおりどの入口でも読む。拍のときだけ読む案 (B、E3) は採らない。
- 理由: 止まるまでの遅れが「次の入口」から「`BEAT`回の入口のうち」に変わると、意味が変わり、止まる位置を見るテストの期待値も変わる。
- 守っているかの確かめ: G-7と同じ。docs/spec/native.mdの「eml_enter」、docs/spec/object-model.mdの「実行の制御」、docs/spec/scheduler.mdの「上限と割り込み」は変えない。
- リポジトリに残す所: 変えないので要らない。

### 5.2 短期と中期の設計

正当な理由があれば実装の中で変えてよい。変えたら、コミットのメッセージと計画の修正の行に書く。

#### D-10: 定数と名前

- `BEAT: i64 = 4096`と`IDLE: i64 = i64::MAX`は`CTX_CLOCK`の隣 (crates/eml_heap/src/heap/ctx.rs) に置く。`IDLE`の時計は下がり続けるが、`BEAT`より上に2^63 − 4096回の入口の間とどまるので、逐次のコードは拍を打たない。
- `LATENT_CAP = 4096`。輪は`Worker`を作るときに1回だけ確保し (32 KiB)、伸ばさない。
- 名前: `promote`、`eml_rt_flush`、`RunStats.promotions`、状態`LATENT`、`PROMOTED`、`CHILD`、`PARENT`、`Worker.latent`、`Ctx::clock`、`Ctx::set_clock`。
- `RunStats.promotions`は`shared_objects`の直後に置き、`fields()`は22から23になる。検査モードだけで数える。数は`eml_runtime`の`Worker`が持ち、`eml_runtime`の`run.rs`がほかの数と同じ所で足す。`eml_sched/src`で変えるのは`config.rs`だけである。

#### D-11: 記録、輪、4つのエントリ

- `Record`は`#[repr(C)]`のまま64バイトになる。`g: Word`を足し、`in_place: u32`を`state: u32`に替える。`PAR_RECORD_BYTES`は`size_of`に従う。状態は`LATENT` (輪の中)、`PROMOTED` (昇格した)、`CHILD` (取り戻した。子のIDで走る)、`PARENT` (左で昇格前だった。親のIDで走る) である。
- `eml_rt_fork(ctx, g, record)`:
  1. yieldの確かめ (今のとおり)
  2. `evv = switch_task(UNIT, parent)` (今のとおり、同じID)
  3. 今の類を`class`に取ってから`limits::set(Stops)`
  4. `len == LATENT_CAP`なら`promote`でいちばん古いものを昇格する
  5. `Record { evv, g, state: LATENT, parent, class, left: UNIT, left_function: 0, left_site: u32::MAX, serial: 0, id: 0 }`を書く
  6. 輪の最後に入れる
  7. 輪が空だったなら`ctx.set_clock(BEAT)`

  U2の間だけ、7の代わりに`eml_rt_flush`と同じ手順 (輪のすべてを昇格し、`set_clock(IDLE)`) を続ける (D-15)。
- `promote(ctx, worker)`は`#[inline(never)]` (forkの道の確かめが記号を探すため):
  1. 輪の先頭から`rec`を取る
  2. どのビルドでも`rec.parent == ctx.heap().worker()`を確かめ、違えば`Internal("a promoted fork has another parent")`
  3. `mark_roots`
  4. `fork::fork(&mut worker.core, ctx, rec.g, 0)`を変えずに呼び、`(id, serial)`を受ける
  5. `rec.id`、`rec.serial`、`state = PROMOTED`を書く
  6. 検査モードで`promotions += 1`
  誤りは今のとおり記録して`Fatal`を返す。
- `eml_rt_left(ctx, record)`: 今の`boundary`とpanicの記録の後、状態で分ける。
  - `LATENT`: 輪の最後から取り、どのビルドでもそれが`record`であることを確かめる (違えば`Internal("a par left is not the newest latent fork")`)。`state = PARENT`とし、輪が空になったら`set_clock(IDLE)`、`rec.g`を返す (`switch_task`はしない)。
  - `PROMOTED`: 今の`take_own`の道。`Here`なら`CHILD`、`Stolen`なら`()`を返す。
  - ほかの状態: `Internal`。
- `eml_rt_join(ctx, l, r, tag, record)`: `PARENT`なら、`boundary`の後、`switch_task(evv, parent)`、`limits::set(class)`を行い、組を作るかpanicを運ぶ。`fork::join`は呼ばない。右の子は親のIDの下で動いたので、その結果もpanicのメッセージもすでに親の局所の値である。`CHILD`と盗まれたforkは今のとおり。`wait_join`の前に、どのビルドでも`len == 0`を確かめる (違えば`Internal("a join waits with a latent fork")`)。
- `eml_rt_flush(ctx)`: 輪が空なら`set_clock(IDLE)`して戻る。`yielding != 0`なら何もせず戻る。そうでなければすべてを古い順に昇格し、`set_clock(IDLE)`する。エントリの類は`par`の3つと同じ`Task`である。
- 項の境目 (crates/eml_runtime/src/exec.rs:160、`eml_enter`の唯一の呼び出し): 入る前に、中身に触れずに`head = len = 0`とし、`set_clock(IDLE)`する (D-3)。普通に戻ったら、`len == 0`でなければ`Internal("an item returns with a fork it did not join")`。致命的に戻ったときは何もしない。
- 輪は、forkで最後に入れ、昇格前のforkの左で最後から取り、昇格で先頭から取る。serial、take、居残りは変えない。

#### D-12: 拍は`decide`の「何も求めない」戻りに置く

`decide`は、止める語のループの後、`sp >= ctx.stack_limit()`なら`Ok(false)`で戻る。拍はこの戻りにだけ置き、ほかは変えない。

```
let sp = arch::stack_pointer();
if sp >= ctx.stack_limit() {
    if ctx.clock() < 0 {
        beat(ctx)?;          // #[cold] #[inline(never)]
    }
    return Ok(false);
}
// この後は今のまま (limit_hit、Stay、Raise、Stop)
```

`beat`は、`len > 0`かつ`yielding == 0`なら`promote`でいちばん古いものを昇格し、その後`set_clock(if len > 0 { BEAT } else { IDLE })`する。

- `sp < stack_limit`の入口は、時計が尽きていても拍を打たず、時計も戻さない。そういう入口は時計がなくても冷たい側に入るので、費用は増えない。`sp >= stack_limit`に戻った最初の入口が拍を打つ。昇格前のforkがある間は類が`Stops`で、`sp < stack_limit`は`Hit::Stop`になるので、ここで見送った拍が昇格の集合を変えることはない (D-4)。
- 上げる失敗を置く道 (`Hit::Raise`) と止まる道は、拍に届かない。G-3の3つの条件のうち2つは、この置き場所で成り立つ。
- U1には輪がないので、`beat`は`set_clock(IDLE)`だけである。`Ctx::for_worker`が`IDLE`で始めるので、U1では実際には呼ばれない。
- `eml_rt_failed`は、`ENTRY_AT`で時計だけが尽きたとき、`RAISE_NONE`を返す (今の`Ok(false)`)。`decide`は`eml_rt_safepoint`と`eml_rt_failed`の両方に入っているので、拍はどちらの冷たい道でも打つ。`eml$apply$m`の`n < m`の腕は数えず、スタックの限度だけを確かめて`eml_rt_safepoint`を呼ぶので、拍には届かない。

#### D-13: 門

- U1は、意図した費用の線で判定する (873ccfe7に対して)。
  - `bench/run.sh`のどの行もプロセス全体の命令の数が+4.5%以下。逐次の行の差の中央値が+2.0%以下。`fib 38`の実行の分が+7.5%以下。
  - 呼び出しだけの5つ (`fib38`、`tak`、`ack`、`evenodd`、`fib3`) の実時間の差の平均が+6.0%以下 (`bas2`を同じ組に入れ、5巡×5回、始めの負荷1未満)。5つの値をそれぞれ報告する。
  - 確保の多い4つ (`rbtree_long`、`std_map_long`、`list_long`、`orders_long`) の実時間がそれぞれ+3.0%以下。
  - 大きさ30の`pfib`と1,000,000回の平らなループのN = 1の実行の分の命令の数が+1.0%以下。
  - `grep -ao 'share_walk[A-Za-z0-9_$]*' target/release/eml | sort -u | wc -l`が0を出す。
- 後の単位の線は、減らす線 (L1〜L3、L5、L8) を873ccfe7に対して、費用の線 (`par`でない行の+0.5%、L11、L12) をU1のコミットに対して判定する。873ccfe7に対する費用のうち形Sの分は、U1の線がすでに判定しているからである。
- U2 (`ir-summary.py u2`。U1のバイナリに対して):
  - `par`でない`bench/`の行は、プロセス全体の命令の数が+0.5%以下。
  - 大きさ30の`pfib`と大きさ30の`pfib_cos`のN = 1の実行の分が+5.0%以下。U2はどのforkもすぐ昇格するので、これはすべて昇格する道の値段で、L11と同じ線である。
  - `par`の行のほかの差は出すだけで、判定しない。U2は足場の単位で、forkごとに輪と`promote`の呼び出しの費用が乗り、U3がそれを外す。`bench/run-gate.sh`は`par`の行も+0.5%で落とすので、U2では使わない。
- U3は、U1のコミットに対して`bench/run-gate.sh`の普通の+0.5%の規則で判定する。`par`の行が下がるのは目的どおりである。`pfib_cos`はU1の表にないので、`run-gate`は判定せず、L11が判定する。
- U3の線 (`ir-summary.py u3`と`par-summary.py`):
  - L1: 大きさ30の`pfib`のN = 1の実行の分の命令の数が873ccfe7の0.75倍以下
  - L2: `bench`の`pfib` (大きさ20) が873ccfe7より25%以上少ない
  - L3: 1,000,000回の平らなループのN = 1の実行の分が873ccfe7より35%以上少ない
  - L4: 平らなループのN = 2、4、8の実時間の実行の分が、どの巡でも自分のN = 1の1.5倍以下
  - L5: 平らなループの実行の分が、どの巡でもN = 2で873ccfe7の0.50倍以下、N = 4と8で0.25倍以下
  - L6: 平らなループのN = 4と8の自発的な文脈切り替えが、どの巡でも1,000以下
  - L7: 大きさ30の`pfib`のN = 4と8の実時間の比の中央値が0.80以下。報告するだけで、合否に入れない
  - L8: `par_tree`のN = 1の実行の分が873ccfe7より20%以上少ない
  - L11: 大きさ30の`pfib_cos`のN = 1の実行の分が、U1のコミットの1.05倍以下 (すべて昇格する場合の値段。forkあたり約70 Irを1,775 Irに足す見込みで、約3.9%)
  - L12: `par_map`、`par_reduce`、`par_tabulate_float`、`par_tabulate_int`、`par_map_unboxed`のN = 1の実行の分が、U1のコミットの+0.5%以下 (配列の子に隠れた費用がないこと)
- forkの道の確かめ (testing.mdの「`eml_steps`の検証」。U3で書き換える):
  - `sed`の範囲を`eml_runtime::par::(eml_rt_fork|promote)::|eml_sched::fork::(fork|take_own)::`にする。
  - `grep -E 'call.*eml_steps::hand::Hand<.*>::(offer|take|lift|lay)\b'`と`grep -E 'call.*eml_steps::idle::step' forkpath.txt`が何も出さず、`forkpath.txt`が関数を1つ以上持つ。
  - 実時間の行は`bench/pfib_cos.em 30`のN = 1 (すべて昇格する道) で、親との差が2%以内。U3で親 (U2) と比べる。U2では実時間の行を判定しない。U2は`Hand`も`idle`も変えず、呼ぶ側に輪と`promote`の呼び出しを足すだけなので、畳み込みの検査 (`objdump`) と上のU2の命令の数の線で足りる。U2の`pfib 30`の実時間は出すだけにする。
  - 昇格前の道の行: 1,000,000回の平らなループのN = 1の実行の分の命令の数が親の+0.5%以下。
- par-lingerで決めた門 (forkの道の確かめ、`RunStats`のN = 1、2、8の一致) はそのまま使う。

#### D-14: `share_walk`を必ずインライン化する

`crates/eml_heap/src/heap/share.rs:1649`の`share_walk`に、`:1648`の`#[verifier::spinoff_prover]`の下で`#[inline(always)]`を付ける。base (873ccfe7) では`share_walk`の記号は1つで、`Heap::share`からだけ呼ばれる。別のビルドでは記号が3つに分かれ、`pfib 30`と平らなループの命令の数が配置だけで動いた。属性を付ければこの分かれ方は起きない。U1の`eml_heap`の門に乗る。

#### D-15: U2は昇格をforkですぐ行う

U2では`eml_rt_fork`が記録を書いて輪に入れた直後に、`eml_rt_flush`と同じ手順で輪のすべてを昇格し、時計を`IDLE`にする (すぐの昇格)。輪はforkのたびに空に戻るので、不変条件Kは成り立ち、拍もCの前の確かめも何も昇格しない。振る舞いは今と同じで、`RunStats`は`promotions`が加わる (forkの数に等しい) 以外は変わらない。今の`eml_rt_fork`との違いは、`mark_roots`が`switch_task`の後に来ることだけで、根の`share`は`evv`に依らない。輪、状態、`promote`、`eml_rt_flush`、シェルの検査をこの単位で入れ、U3は「すぐの昇格」を外して拍を有効にするだけにする。費用と振る舞いの変化を別のコミットで測るためである。

#### D-16: テストのプログラムは仕様の規則で昇格させる

昇格前のままでは意味を失うテストは、仕様の規則でforkを昇格させる形に書き換える。テスト用の継ぎ目は足さない。

- `eml_runtime`の`par::stands` (エントリを呼ぶRustのstand) は、`eml_rt_fork`の後に本物のエントリ`eml_rt_flush`を呼ぶ。standは記録のポインタを1回だけ取り (`&raw mut`)、どのエントリにも同じポインタを渡す。エントリごとに`&mut`から取り直すと、輪が持つ前のポインタがStacked Borrowsで無効になり、Miriが落とす。生成したコードでは、どのポインタも同じスタックの領域のアドレスである。
- `eml_jit`のテストは、左の子が`2 × BEAT`回自分を末尾で呼ぶLIRの関数`spin`を呼ぶ。
- UIのプログラムは、左の子で`spin 8192` (`2 × BEAT`回の入口) を呼ぶ。出力は変えない。`flat_loop.em`だけは`spin 4200`にする。このファイルは、盗む側の訪れと持ち主の取り戻しが並ぶこと (`Raced`の後の繰り返し) を本物のrunで通すためのもので、`BEAT`を少し超えた所で左が戻れば、昇格の直後に取り戻しが来る。

testing.mdの「テストの変更の運用」の定義では、期待値を変えずテストの組み立てだけを変えるので機械的な追随に当たる。ただし、テストが何を通るかを変えるので、8に1つずつ挙げ、この計画の承認を合意とする。

#### D-17: 基準のプログラムを2つ足す

- U1で`bench/par_flat.em` (付録の`par_flat.em`) を足す。引数がなければ100,000回で、873ccfe7のdebugビルドに`--debug-heap`を付けて0.12秒である。1,000,000回では0.86秒になり、`bench/`の大きさの規則 (debugビルドで1本1秒以内) に余裕がないので、1,000,000回は引数で選ぶ。`crates/eml_cli/tests/bench.rs`の`PROGRAMS`を51から52にし、回数を固定したテストを足す (873ccfe7では`rc_decrements=100001 boxes=200000 unboxes=200000 allocations=100002 shared_objects=0`)。
- U3で`bench/pfib_cos.em` (付録の`pfib_cos.em`) を足す。`link`の行はLinux、macOS、Windowsのどれでも書く (`tests/ui/run/ffi/libm_sqrt.em`と同じ)。`PROGRAMS`を52から53にする。873ccfe7では大きさ20で`7836.145`を出し、`shared_objects=10945`である。この行はforkの道の確かめの実時間の行に使う。

#### D-18: 文書の直し

- object-model.md:869は、「取られた子はその結果に印を付ける」を「取られた子の結果は印を付けずに移り、joinが移し戻す」にし、同じ文の「forkは右の子の閉包に印を付け」を昇格に合わせる (U3)。同じ項目の「`par`の左の子は親のIDの下で動く」に、昇格前のまま左が戻ったforkの右の子も親のIDの下で動くことを足す。
- multicore.mdの決定10 (:40) を「`par`は昇格のときに印を付ける。昇格は、forkがその持ち主のコードの入口を`BEAT`回数える間昇格前だったとき、Cの呼び出しの前、輪が満ちたときに起こる。共有の集合はプログラムで決まる」にする。「`par` の印付け」 (:247-263) の表に「昇格の時点 | プログラムだけで決まる | 短いforkでは印付けが起きない」の行を足し、forkの項目を「昇格」と書く。:485の専用のdequeの項目を消す (U3)。
- roadmap.md: Closeで`par-latent`の項目を消し、「その後の項目」に時計の数えない分の項目を足す (D-1の見直す条件を見直す条件として書く)。par-lingerのCloseで残した2つは、この段で片付く。平らなループの基準のプログラムがないことは、U1の`bench/par_flat.em`で片付く (D-17)。ロードマップの`par-latent`の項目に、N = 4の配置による152〜362 msの散らばりと決定10を書き足すことは、項目そのものをCloseで消すので行わない。散らばりは、L4を自分のN = 1との比にし、L5とL6を巡ごとに判定することで門に入れ、決定10はこの段で書き換える。
- docs/future/native.md「安全点とスタック」 (:59) に、後の最適化の段落を1つ足す (Close)。時計をレジスタに留め、止める語の確かめをスタックの限度の確かめに畳む形 (E4) は、測った実時間の平均で−0.2%だったが、stub 3つ、入口の呼び出しの包み、ISAの旗、ガードの語の約束が要る。

## 6. 実装の約束事

- コードのコメントと文書は日本語のである体で書く。Linuxの機械なので、`natural-japanese`の規則で書き、日本語とラテン文字やインラインのコードの間に空白を入れない。コメントは理由を書き、規則は`docs/`の節を引く。コードと`docs/`は`docs/plans/`を引かない (CLAUDE.md)。
- 規則を実装するコミットで、その規則の仕様の節を書く (CLAUDE.md、8の各単位の「仕様」)。
- `eml_heap`を変える単位 (U1) は`crates/eml_heap/CLAUDE.md`の門をすべて通す。後の単位が`eml_heap`に触れたら、その単位も通す (D-14)。
- Rustの側の時計の読み書きは`Ctx::clock`と`Ctx::set_clock`だけで行う。どちらも`verus!`の中の安全な関数で、どの値を書いても未定義の動作にならない (値は拍を早めるか遅らせるだけである)。`unsafe`のコードは時計の値を前提にしない。`crates/eml_cli/tests/surface.rs`の一覧は変わらない見込みで、変わったらその理由を書いて項目を足す (D-2、D-3)。
- 生成したコードは記録を読まない。記録はforkからjoinまで生き、左とjoinはいつも呼ばれる。飛ばすのは致命的な道だけである。エンジンは、左の子の中のどの関数の入口でも、どのCの呼び出しの前でも、右の子の閉包と根に印が付きうることを前提にする (docs/spec/lir.mdの「エンジンの約束」に書く。D-1、D-11)。
- テストのための継ぎ目 (昇格を強いる関数、`BEAT`を変える設定) を足さない (D-16)。
- `eml_steps`を変えない。`eml_sched/src`は`config.rs`だけを変える (G-5)。
- 実行するemlのプログラムは`timeout`の下で流す。新しい`.em`はRSSの見張りも付け、1つずつ流す。
- 時間切れで背景に回ったBashの仕事は、単位を終える前に止めるか終わるのを待つ。
- 1つの単位が1つのコミットである。コミットのメッセージに、テストの変更の種類と理由、計測の目立つ差、門の数値を書く。

## 7. 実装の単位

| ID | 単位 | 基づく決定 | 先に要るもの | 並べられるか |
|---|---|---|---|---|
| U0 | `Start par-latent`: この文書と付録 | — | — | いいえ |
| U1 | 時計と入口の形S、`share_walk`のインライン化、`bench/par_flat.em` | D-2、D-5、D-10、D-12、D-13、D-14、D-17 | U0 | いいえ |
| U2 | 記録、輪、`promote`、`eml_rt_flush`とCの呼び出しの前の確かめ、`promotions`、シェルの検査。forkですぐ昇格する | D-1、D-3、D-10、D-11、D-13、D-15 | U1 | いいえ |
| U3 | すぐの昇格を外し、拍を有効にする。テストのプログラムの変更、`bench/pfib_cos.em`、仕様 | D-1、D-3、D-4、D-12、D-13、D-16、D-17、D-18 | U2 | いいえ |
| CP | Fableの確認 (直しがあれば`Tidy after the par-latent review`の1コミット) | D-1、D-2、D-3、D-4 | U3 | いいえ |
| U4 | `Close par-latent`: 計測の表、文書、計画の削除 | D-13、D-18 | CP | いいえ |

### U0: `Start par-latent`

- 目的: 計画を段の最初のコミットにする。
- 対象: `docs/plans/2026-12-16-par-latent.md`、`docs/plans/2026-12-16-par-latent/`。
- 作業: 873ccfe7から`plan/par-latent`を切り、この文書と付録を足してコミットする。
- 実装者に任せること: なし。
- 条件: いつも。
- 完了の条件:
  - `git show --stat HEAD`が`docs/plans/`の下のファイルだけを出す。
  - `bash -n docs/plans/2026-12-16-par-latent/*.sh`が0で終わる。`python3 -I -m py_compile docs/plans/2026-12-16-par-latent/*.py`が0で終わる。
- 気をつけること: `__pycache__`をコミットしない。

### U1: 時計と入口の形S

- 目的: 入口が時計を数える形を入れ、その費用を線で確かめる。まだ輪はない。
- 対象: `crates/eml_heap/src/heap/ctx.rs`、`crates/eml_heap/src/heap/share.rs`、`crates/eml_heap/src/lib.rs`と`heap/mod.rs`の再輸出、`crates/eml_heap/src/heap/tests/ctx.rs`、`crates/eml_native/src/mem.rs`、`crates/eml_native/src/lower/safepoint.rs`、`crates/eml_native/tests/placement.rs`、`crates/eml_runtime/src/abi.rs`、`crates/eml_runtime/src/services.rs`、`bench/par_flat.em`、`crates/eml_cli/tests/bench.rs`、eml_jitとeml_aotのCLIFのスナップショット、文書。
- 作業:
  1. `Native`の最後に`clock: i64`を足し、`CTX_CLOCK`、`BEAT`、`IDLE`を定義する。`size_of::<Native>() == 80`にし、`CTX_CLOCK`を定数の確かめの並びに入れる。`Ctx::for_worker`は`clock: IDLE`で始める。`clock`と`set_clock`は、`stack_limit`と`set_stack_limit`の隣に、`verus!`の中で同じ`ensures`を付けて置く (D-2)。`stop`、`stop_of`、`stop_word`は変えない。
  2. `crates/eml_runtime/src/abi.rs`の`text()`に`CTX_CLOCK`を足し、`abi_id!`のリテラルを`the_id_is_the_hash_of_the_text`が出す値にする。
  3. `mem.rs`に、時計を数えて`c1 < 0`の比較を返す補助を置く。`entry_safepoint`は、数えと分岐、止める語の分岐、スタックの限度の分岐の3つを順に出す。冷たい側は今のまま共有する。
  4. `decide`をD-12の形にする (輪はまだないので`beat`は`set_clock(IDLE)`だけ)。
  5. `share_walk`に`#[inline(always)]`を付ける (D-14)。
  6. 付録の`par_flat.em`を`bench/par_flat.em`に写し、`bench.rs`の`PROGRAMS`を52にして、回数を固定したテストを足す (D-17)。
  7. テストを足す: `eml_native`の配置の検査 (`ctx+CTX_CLOCK`へのストアは時計の補助の1か所で、その補助は`lower/safepoint.rs`からだけ呼ばれる。`heap_stores_have_four_sites`はヒープへのストアを数え続け、時計のストアは新しいテストが数える)、`eml_heap`の`Ctx`の時計の単体のテスト (`for_worker`が`IDLE`で始まる、`set_clock`と`clock`の往復)。
  8. 期待値を更新する (8の「U1」の範囲)。
  9. 仕様を書く。native.mdの「安全点」 (:584の文を、ロード4つ、ストア1つ、引き算1つ、スタックポインタの読み1つ、比較2つ、分岐3つの形に書き換える。数はCLIFで確かめて書く)、新しい「時計」の節 (時計の語、`CTX_CLOCK`、`IDLE`、入口の数え、`decide`の戻し)、「ABIの識別子」 (`CTX_CLOCK`)。object-model.mdの「欄」 (最後の語、80バイト)。benchmarks.mdの「基準のプログラム」に`par_flat.em`の行。
  10. 門を流す (下の完了の条件)。
- 実装者に任せること: 時計の補助の名前 (`tick`など)。時計の`Native`の中の位置は最後の語 (72) で始める。下の止める条件にある1回の並べ替えのほかは変えない。
- 条件: いつも。
- 完了の条件:
  - `cargo test --workspace -q` → 失敗なし。変わった期待値は8の「U1」の範囲の中だけ。
  - `cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`bash nix/crate-graph.sh --check` → どれも0で終わる。
  - `cargo verus verify -p eml_heap` → 誤りなし。`verusfmt --verus-only --check $(git ls-files 'crates/eml_heap/src/*.rs')` → 0で終わる。
  - Miri: `nix develop .#miri -c cargo miri test -p eml_heap trusted::`を、`MIRIFLAGS="-Zmiri-strict-provenance"`と`MIRIFLAGS="-Zmiri-strict-provenance -Zmiri-tree-borrows"`で1回ずつ流す → 失敗なし。ビルド済みの木での`/usr/bin/time -p`の`user`が、280秒と365秒に収まる。
  - きれいな木で`bench/heap-gate.sh 873ccfe7` → 0で終わる。
  - `nix develop .#cross -c cargo clippy --target <T> --workspace --exclude eml_tls --all-targets --no-default-features --features eml_cli/run,eml_test_support/run -- -D warnings`を、`<T>`が`x86_64-pc-windows-msvc`、`aarch64-unknown-linux-gnu`、`aarch64-apple-darwin`の3つで流す → 警告なし。
  - `cargo test -p eml_heap -q trust::` → 通る (信頼の一覧は変わらない)。
  - `cargo build --release -p eml_cli && grep -ao 'share_walk[A-Za-z0-9_$]*' target/release/eml | sort -u | wc -l` → `0`。
  - `JOBS=8 docs/plans/2026-12-16-par-latent/ir-rows.sh base=$BASE cand=target/release/eml > $W/ir-u1.txt` (devShellの中、`$BASE`と`$W`は9の基準) の後、`python3 -I docs/plans/2026-12-16-par-latent/ir-summary.py u1 $W/ir-u1.txt` → 最後の行が`IR PASS`。
  - 静かな機械で`docs/plans/2026-12-16-par-latent/wall-u1.sh $BASE $BAS2 target/release/eml > $W/wall-u1.txt`の後、`python3 -I docs/plans/2026-12-16-par-latent/wall-summary.py $W/wall-u1.txt` → 最後の行が`WALL PASS`。5つの行の値をコミットのメッセージに書く。
  - ブランチをpushし、CIの`test`のジョブがmacos-15、ubuntu-24.04-arm、windows-2025で通る。aarch64とWin64の入口の形を確かめるのはこれだけである。
- 止める条件: `IR`か`WALL`が`FAIL`なら、数値を添えて止めて報告する。測り直して通すことはしない (負荷が高かったときの測り直しは除く)。ただし、止める前に1回だけ、試作が測った並び (`clock`を`stop`の位置の40に置き、`stop`を最後の語の72に置く。`CTX_STOP = 72`、`CTX_CLOCK = 40`) にして門を流し直してよい。3の数値はこの並びのものだからである。それで通ったら、その並びを採り、D-2の定数の値を計画の修正の行とコミットのメッセージに書く。それでも落ちたら、2つの並びの数値を添えて止める。Verusが`share_walk`の`#[inline(always)]`を断ったときも止める。
- 気をつけること:
  - 試作は時計を`CTX_STOP`の位置に置いたので、試作の失敗の一覧の`trust::`の失敗はこの単位では起きないはずである。起きたら、`stop`の周りを変えすぎている。
  - `heap-gate`はコミットを交互にcheckoutするので、きれいな木で流す。`share`の行が+0.1%を超えたら、属性の効果かを`--displaced`で調べず、数値を添えて止める。
  - CLIFのスナップショットは`cargo insta review`で見て、入口の形の変化 (数え、3つの分岐) だけであることを確かめてから受け入れる。
  - ABIの識別子が変わるので、前に`nix/runtime.sh`で組んだ実行系のライブラリは古くなる。`eml build`を使う確かめ (`#[ignore]`の`aot::`のテスト、U4の`bench/aot.sh`) の前に`bash nix/runtime.sh`を流し直す。

### U2: 記録、輪、昇格。forkですぐ昇格する

- 目的: 昇格の仕組みを、振る舞いを変えずに入れる。
- 対象: `crates/eml_runtime/src/par.rs`、`worker.rs`、`exec.rs`、`services.rs`、`crates/eml_sched/src/config.rs`、`crates/eml_native/src/lower/c.rs`と`mem.rs` (呼び出しの前の確かめ)、`crates/eml_native/src/lower/par.rs` (記録の大きさ)、`crates/eml_native/tests/placement.rs` (時計のロードの2つ目の場所)、テスト、文書。
- 作業:
  1. `Record`をD-11の形にし、`Worker.latent` (固定の輪、`head`、`len`) を足す。
  2. `promote`、`eml_rt_flush`、`eml_rt_left`と`eml_rt_join`の状態ごとの道、項の境目の検査、`wait_join`の前の検査を入れる。
  3. `eml_rt_fork`は記録を書いて輪に入れた直後に、輪のすべてを昇格して時計を`IDLE`にする (D-15)。
  4. `beat` (D-12) を輪で書く。すぐの昇格の下では輪はいつも空なので、`beat`は`IDLE`に戻すだけになる。
  5. `blocking`でない利用者のCの呼び出しの前に時計の確かめを出す。`c = load.i64 ctx+CTX_CLOCK; brif c <= BEAT → 冷たい側; 冷たい側: eml_rt_flushを呼ぶ`。`c_row`の最初に置く (D-1)。`eml_rt_flush`を新しいエントリとして加える (エントリの表、類`Task`)。生成したコードが`BEAT`を埋め込むので、`abi.rs`の`text()`に`BEAT`の行を足す。
  6. `RunStats.promotions`を足す (D-10)。
  7. テスト: 等しさのテスト (どの`RunStats`も、`promotions`がそのプログラムのforkの数になるほかは変わらない。`bench.rs`の`pfib`では10945) を足す。機械的な追随 (`in_place`を`state`に、大きさの表明) を行う。期待値を更新する (8の「U2」)。
  8. 仕様: native.mdの「`par`」 (記録、状態、輪、`promote`、状態ごとの左とjoin、forkですぐ昇格すること)、「Cの関数の呼び出し」 (呼び出しの前の確かめ)、「時計」に`BEAT`と不変条件Kと書く所の一覧、「エントリ」の表に`eml_rt_flush`。scheduler.mdの「`RunStats`」に`promotions`。architecture.mdの「`eml_runtime`の内部」に`Worker.latent`。
- 実装者に任せること: 輪のコードの置き場所 (`worker.rs`か新しいファイル)。基準: `Worker`を作る所で確保し、`par.rs`と`exec.rs`と`services.rs`から呼べること。
- 条件: いつも。
- 完了の条件:
  - `cargo test --workspace -q` → 失敗なし。期待値の変化は8の「U2」の範囲だけ。
  - `cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`bash nix/crate-graph.sh --check` → 0で終わる。
  - `git diff <U1のコミット> --stat -- crates/eml_steps crates/eml_sched/src` → `crates/eml_sched/src/config.rs`だけ。
  - `nix develop .#miri -c cargo miri test -p eml_runtime --lib -- par::`を、U1と同じ2つの`MIRIFLAGS`で流す → 失敗なし。輪が持つ記録のポインタを、Stacked BorrowsとTree Borrowsの両方で通す。
  - `cargo build --release -p eml_cli`の後、`target/release/eml`を`$W/u2/eml`に写す。`JOBS=8 docs/plans/2026-12-16-par-latent/ir-rows.sh u1=$W/u1/eml cand=target/release/eml > $W/ir-u2.txt`の後、`python3 -I docs/plans/2026-12-16-par-latent/ir-summary.py u2 $W/ir-u2.txt` → 最後の行が`IR PASS` (D-13)。
  - forkの道の確かめ: `objdump -d -C --no-show-raw-insn target/release/eml | sed -n -E '/^[0-9a-f]+ <(eml_runtime::par::(eml_rt_fork|promote)::|eml_sched::fork::(fork|take_own)::)<.*>>:$/,/^$/p' > $W/forkpath.txt`が関数を1つ以上出し、`grep -E 'call.*eml_steps::idle::step' $W/forkpath.txt`と`objdump -d -C --no-show-raw-insn target/release/eml | grep -E 'call.*eml_steps::hand::Hand<.*>::(offer|take|lift|lay)\b'`が何も出さない。
  - `python3 -I docs/plans/2026-12-16-par-latent/forkpath.py $W/u1/eml target/release/eml`の3巡の値をコミットのメッセージに書く。判定しない (D-13)。
- 止める条件: `ir-summary.py u2`が`FAIL`なら、数値を添えて止める。`pfib30`か`pfib_cos30`が+5.0%を超えたなら、U3のL11も落ちる見込みなので、U3に進まない。
- 気をつけること:
  - `promote`が`#[inline(never)]`でないと、上の`sed`が関数を見つけない。
  - standのテストは記録のポインタを1回だけ取る (D-16)。

### U3: 拍を有効にする

- 目的: forkを昇格前のままにし、段の利得を出す。
- 対象: `crates/eml_runtime/src/par.rs`、テスト (8に挙げたもの)、`tests/ui/run/par/`、`bench/pfib_cos.em`、`crates/eml_cli/tests/bench.rs`、文書。
- 作業:
  1. `eml_rt_fork`のすぐの昇格を外す。
  2. 8の「テストのプログラムの変更」を1つずつ行う。
  3. `bench/pfib_cos.em`を足し、`PROGRAMS`を53にして回数を固定したテストを足す (D-17)。
  4. 新しいテストを足す (8の「新しいテスト」のU3)。
  5. 期待値を更新する (8の「U3」)。
  6. 仕様: native.mdの「`par`」と「時計」 (拍、昇格の3つの時点、昇格前のまま左が戻った子が親のIDで動くことと、その子の漏れをjoinが見つけないこと)、lir.mdの「エンジンの約束」 (6の約束事の文)、object-model.md:869と、forkのときの印付けを書く:203-213、:265、:375、:915、「別のスレッドからの解放」が挙げる`reclaim_if_due`の地点 (forkを昇格に)、scheduler.mdの「`par`のforkとjoin」 (`fork::fork`は昇格で走る) と「証明が捕まえないもの」の段落、:470の`shared_objects`の説明、multicore.md (D-18)、stdlib.mdの「`Std.Par`」 (:1022と費用の約束: 短い`par`は呼び出しに近い費用で、forkは`BEAT`回の入口の後かCの呼び出しの前に見えるようになる)、testing.md (forkの道の確かめをD-13の形に、`flat_loop`の段落、「workerとseed」で`promotions`がスケジュールで変わらないこと)、benchmarks.mdの「基準のプログラム」に`pfib_cos.em`の行。
- 実装者に任せること: なし。
- 条件: いつも。
- 完了の条件:
  - `cargo test --workspace -q` → 失敗なし。
  - `cargo nextest run -p eml_cli --test integration -E 'test(ui::)'` → 失敗なし。`flat_loop.em`はどのworkerの数でも`6000`を出す。
  - `cargo nextest run -j 1 -p eml_cli --test integration -E 'test(ui::run::par)'` → 1ファイル1秒、全体5秒の中。
  - CLAUDE.mdのプロファイラ入りのビルドのテストの行 → 失敗なし。
  - `cargo nextest run -p eml_cli --release --run-ignored only -E 'test(stress::par_at_eight_workers_checked)'` → 失敗なし。
  - `nix develop .#miri -c cargo miri test -p eml_runtime --lib -- par::`を、U1と同じ2つの`MIRIFLAGS`で流す → 失敗なし。
  - `cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`bash nix/crate-graph.sh --check` → 0で終わる。
  - `git diff <U0のコミット> --stat -- crates/eml_steps crates/eml_sched/src` → `crates/eml_sched/src/config.rs`だけ。
  - ブランチをpushし、CIの`test`のジョブがmacos-15、ubuntu-24.04-arm、windows-2025で通る。`bench/pfib_cos.em`の`link`の行と、昇格の道をほかのOSで確かめるのはこれである。
  - `ir-rows.sh base=$BASE u1=$W/u1/eml u2=$W/u2/eml cand=target/release/eml > $W/ir-u3.txt`の後、`ir-summary.py u3 $W/ir-u3.txt` → `IR PASS`。
  - 静かな機械で`par-wall.sh $BASE target/release/eml > $W/par.txt`の後、`par-summary.py $W/par.txt` → `PAR PASS`。L7の値は報告する。
  - `bench/run-gate.sh <U1のコミット>`で、+0.5%を超えて増えた行がない (`par`の行は下がる。`pfib_cos`はU1の表にないので判定されない)。
  - forkの道の確かめ (D-13): U2と同じ`objdump`の検査と、`forkpath.py $W/u2/eml target/release/eml bench/pfib_cos.em 30` → どの巡も+2%以下。`ir-summary.py u3`が出す`par_flat1m`のU2に対する実行の分の差が+0.5%以下。
- 止める条件: L1〜L6、L8、L11、L12のどれかが落ちたら、数値を添えて止める。期待値の変化が8の範囲を超えたら止める。8に挙げていないテストが、forkが昇格しないために落ちたら、先にそのテストの名前を計画の修正の行に足し、D-16と同じ形 (仕様の規則で昇格させ、期待値を変えない) に書き換える。その形で直せないテスト、つまり期待値を変えるか、`run`、`run-fail`、`check-fail`の間を動かすか、消すしかないテストが出たら、止めてユーザーに聞く。N = 1、2、8の`RunStats`が食い違ったら、D-4の論が破れているので、テストを直さずに止める。
- 気をつけること:
  - 7つの`eml_jit`のpanicのテストは、昇格しない試作では、その場のjoinがpanicを運ばずに止まった。本物の`PARENT`のjoinはpanicを運ぶので、そのまま通る見込みである。通らなければ、`PARENT`のjoinの誤りとして直す (テストは変えない)。
  - L11の見込みの余裕は約1点、L8は約2点である (10のQ-4)。落ちたら、測り直さずに止めて報告する。
  - `flat_loop.em`は2,000回×約4,200回の入口になる。1ファイル1秒の条件を上のコマンドで確かめる。

### CP: Fableの確認

- 目的: 健全さの論を、強い助言者がコードで独立に確かめる。設計の段階の論はこの計画の見直しで確かめてあり (D-1〜D-4)、CPは実装がそれに合うかを見る。
- 作業: 新しいFableに、`git diff <U0のコミット>..<U3のコミット> -- crates`と次の項目を渡す。この計画の結論は渡さず、項目だけを渡す。
  - `Heap::share`の`# Safety` (share.rs:2319-2326) の各節、`Ctx::heap_mut`の`# Safety` (ctx.rs:1182-1189)、`fork::fork`の`# Safety` (fork.rs:19-22) が、3つの昇格の時点で成り立つか。とくに、昇格の時点の`evv`が空でないこと、退いたevidenceと走っているevidenceが分け合うエントリの表、借用の推論の下で左の子が`g`のグラフの物体をrc 1で持てないこと。
  - `beat`と`eml_rt_flush`を呼ぶ所の`ctx`が、`eml_rt_safepoint`の`# Safety`の言う状態か。`c_row`の確かめが、引数の範囲の確かめと貸し出しより前にあるか。
  - 輪が持つ記録のポインタが、読む時点でいつも生きているか (D-3)。項の始めの初期化のほかに、輪を読みうる道がないか。REPLのセッションで致命的に終わったrunの後の入力。
  - 不変条件LとK。`unsafe`のコードが時計の値を前提にしていないか (`Ctx::clock`と`Ctx::set_clock`を安全な関数に分けること。architecture.mdの「公開の面と`unsafe`」)。
  - 昇格前のまま左が戻った子が親のIDで動くことで、検査モードの持ち主の検査と`TransferLeak`の検出がどう変わるか。
- 完了の条件: どの指摘も直したか、理由を付けて計画の行に残した。直しは1つのコミット (`Tidy after the par-latent review`) にまとめ、U3の完了の条件のうち`cargo test --workspace -q`、clippy、fmt、Miriの`par::`を流し直す。生成したコードか`par`のエントリを変えた直しなら、`ir-summary.py u3`も流し直す。
- 止める条件: 健全さの穴を指摘されたら、この段の中で直す。直しが5の決定を変えるなら、計画を修正してユーザーに伝えてから直す。直せなければ止めてユーザーに伝える。

### U4: `Close par-latent`

- 目的: 計測の表と文書を今の状態にし、計画を消す。
- 作業 (roadmap.mdの「進め方」の手順):
  1. `bench/run.sh`、`bench/heap.sh`、`bench/scripts.sh`、`bench/aot.sh`を流し、benchmarks.mdの「今の数値」の表を置き換える (`par_flat`と`pfib_cos`の行を含む)。「`par`の計測」の数値を、U3の`par-wall.sh`の値で書き換える。
  2. status.md、architecture.md (`eml_sched`と`eml_runtime`の内部、時計)、roadmap.md (D-18)、docs/future/native.mdの段落 (D-18) を書く。docs/overview.mdの確定した設計判断の表とdocs/README.mdの「文書の地図」は、変わった所だけ直す。CLAUDE.mdは、不変条件の箇条 (`par`の右の子の置き方) の文が昇格に合わなくなるなら、その文だけ直す。
  3. 計画のファイルと付録を消す。
- 完了の条件:
  - `git grep -n 'docs/plans' -- crates docs` → 何も出さない。`git grep -n 'par-latent' -- docs crates` → 何も出さない。
  - `cargo test --workspace -q`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`bash nix/crate-graph.sh --check` → どれも通る。
  - `test -e docs/plans/2026-12-16-par-latent.md` → 1で終わる。

## 8. テストの変更 (種類ごと)

### 合否の変更

ない。`run`、`run-fail`、`check-fail`の間を動くテストも、消すテストもない。ただし、確かめた範囲は次のとおりである。U1は、形Sの試作でx86-64のLinuxのワークスペース全体を流した。U3は試作がなく、昇格しない使い捨てのビルドで`eml_runtime`と`eml_jit`を途中まで流しただけで、`eml_cli`のUIテストは流していない。合否の変更が要るテストが見つかったら、実装者は直さずに止め、計画の修正としてユーザーに聞く (U3の止める条件)。

### 期待値の変更 (範囲)

| 単位 | 範囲 |
|---|---|
| U1 | 入口を写すCLIFのスナップショット (`crates/eml_jit/tests/`の`clif.rs`、`guarded.rs`、`atomic.rs`、`par.rs`、`rc.rs`、`crates/eml_aot/tests/clif.rs`)。とくに`par::the_sequence_checks_the_fault_word_once_after_the_join`、`rc::the_inline_store_is_dominated_by_the_local_range_compare`、`clif::entry_c_and_handle_calls_are_colocated`。`placement::heap_stores_have_four_sites`の`found`のリテラル (時計のストアを別に数える形にする)。`eml_heap`の`CTX_*`を並べるテスト (`src/heap/tests/ctx.rs:1037`) に`CTX_CLOCK`。`bench.rs`の`PROGRAMS`の大きさと`par_flat`の回数 |
| U2 | `RunStats`と`--stats`の出力に`promotions`が加わる (すぐの昇格ではforkの数)。どの`RunStats`のスナップショットも、その後ろの欄の並びとともに変わる。`par`の場所のCLIF (記録の枠が64バイト)。利用者のCの関数を呼ぶ所のCLIF (呼び出しの前の確かめ)。エントリの名前と類を並べるテスト (`crates/eml_runtime/src/entries.rs`の`eml_rt_fork`、`eml_rt_left`、`eml_rt_join`の行に`eml_rt_flush`) と、エントリの表を写すスナップショット。ABIの識別子のリテラル。`placement::the_clock_has_one_store_site`の隣に、時計のロードがCの呼び出しの前の確かめの補助とその呼び出し元にだけあることを固定するテストを足す (G-8) |
| U3 | `par`のプログラムの`RunStats`のスナップショットの`promotions`、`shared_objects`と、それに従う数 (`bench.rs`の`par`の行、`par_flat`、`pfib_cos`、`par`の`--stats`のUIテスト、U2の`bench::every_fork_is_promoted_once`を書き換えた行ごとの`promotions`の固定)。`eml_runtime`のテストで、その場の子 (`in_place`と子のID) を見ていた所が、`PARENT`と親のIDを見る: `par::stands::a_child_run_in_place`、`a_left_panic_in_place`、`the_record_restores_the_parent`、`par::tests::a_nested_par_runs_in_place`、`the_boundary_finishes_the_abort_and_restores_the_parent` |

範囲の外の期待値が変わったら止める。

### 機械的な追随

- U2: アサーションの`in_place`を同じ意味の`state`に替える。記録の大きさの表明。
- U3 (D-16。1つずつ挙げ、期待値は変えない):
  - `eml_runtime`の`par::stands`で、`eml_rt_fork`の後に`eml_rt_flush`を呼ぶ: `a_taken_child`、`a_taken_childs_panic`、`a_join_wait_with_a_compute_and_a_task`、`fatal::a_stop_during_the_wait`、`fatal::a_failing_taken_child_ends_the_run`。理由: 取られた子の道を通るには、forkが昇格していなければならない。
  - `eml_jit`で、左の子が`2 × BEAT`回の`spin`を呼ぶ: `par::a_right_child_taken_by_another_worker_enters_the_job_door`、`par::fatal::an_interrupt_stops_the_wait_for_a_taken_child`、`par::fatal::a_leak_in_a_child_fails_its_join_in_native_code`、`workers::fatal::a_heap_fault_in_a_taken_child_ends_the_run`、`workers::fatal::a_depth_error_ends_the_run_while_the_other_child_spins`。理由は同じ。
  - UI: `tests/ui/run/par/shared_capture.em`の`spin 40`を`spin 8192`に、`fresh_result.em`の2つの`spin 40`を`spin 8192`に、`flat_loop.em`の左の子を`fn () -> spin 4200 + 1` (`spin`を足す。D-16) にする。出力は変わらない。理由: 共有の印と移し戻しを確かめるテストなので、右の子が昇格していなければならない。各ファイルの先頭のコメントに、左の子が`BEAT`回を超える入口を数えるので右の子が昇格することを書く (docs/spec/native.mdの「時計」を引く)。

### 新しいテスト

| 単位 | テスト |
|---|---|
| U1 | `eml_native`の配置の検査 (G-8)。`eml_heap`の時計の単体のテスト。`bench.rs`の`par_flat` |
| U2 | すぐの昇格の等しさ: どの`RunStats`も`promotions == forks`のほかは変わらない |
| U3 | `crates/eml_jit/tests/par.rs`のモジュール`latent` (検査モードで`RunStats.promotions`を見る): 左が`BEAT`回を超える → 1。短い → 0。昇格したforkの右の子の中の短いfork → 足されない (右の子は空の輪で始まる)。長い左の中の3つの入れ子 → 古い順。中断の間の拍 → 0。昇格前のforkがある長い左の子の中の`Std.State`のyield → 正しい結果で、昇格はyieldの外の拍だけ。左の子でのCの呼び出し → 1。同じプログラムを`run/par/`のUIテストにも置き、N = 2と8で等しいことを確かめる。`eml_runtime`のstand: `LATENT_CAP + 1`回のfork → 最初の記録が`PROMOTED`。昇格前のforkを残して項が戻る → `Internal`。輪が空でない間の致命的な誤りの後、同じマシンで2つ目の項が走る。`bench.rs`の`pfib_cos` |

## 9. 確かめ方

- 基準 (最初の変更の前):
  - 873ccfe7で`cargo test --workspace -q` → 失敗なし。
  - リポジトリの外に作業の場所`W`を作る (`W=~/.cache/eml-tmp/par-latent; mkdir -p $W`)。単位ごとに別の実行者が使うので、決まった場所にする。段を閉じたら消す。873ccfe7で`cargo build --release -p eml_cli`し、`target/release/eml`を`$W/base/eml`に写し、同じバイトを`$W/bas2/eml`にも写す (`cmp`で同じことを確かめる)。`BASE=$W/base/eml`、`BAS2=$W/bas2/eml`とする。U1、U2のreleaseの`eml`も`$W/u1/eml`、`$W/u2/eml`に残す。
  - 付録の集計のスクリプトが動くことを、`ir-rows.sh base=$BASE cand=$BAS2`と`ir-summary.py u1`で確かめる (どの差もほぼ0で`IR PASS`)。同じバイナリどうしの差の大きさが、U2の+0.5%の線の床になる。どれかの行の差が0.2%を超えたら、U2の前に伝える。
- 全体の確かめ (U4の後):
  - `cargo test --workspace -q`、`cargo nextest run`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`bash nix/crate-graph.sh --check` → どれも通る。
  - `cargo verus verify -p eml_heap`、`cargo verus verify -p eml_steps` → 誤りなし。
  - CIがmacos-15、ubuntu-24.04-arm、windows-2025で通る。
- ユーザーが手で確かめること:
  - macOS (aarch64) の開発機で、`fib38`、`tak`、`ack`、`evenodd`、`fib3`の実時間を873ccfe7と比べる。aarch64の入口の費用はこの計画では測っていない (Q-5)。
  - `eml run --workers 4 bench/par_flat.em 1`と`--workers 8`が、N = 1と同じくらいの時間で終わること (L4の実感)。
  - U3の報告にあるL7の値を見て、`pfib 30`の速さの伸びが受け入れられるかを決める (Q-3)。

## 10. 危険と未決の項目

| ID | 項目 | 影響 | 決め方と時期 | 決まらないときの既定 |
|---|---|---|---|---|
| Q-1 | `BEAT`と`LATENT_CAP`の値 | U1〜U3 | 実装の中で、変える理由があれば計画の修正 | どちらも4096。別の調べでは`BEAT`を変えても結果はほぼ平らだった |
| Q-2 | 費用の線L11とL12の基準 | U3 | ユーザーが既定どおりに決めた (2026-12-16) | U1のコミット。L12は、形Sの入口だけで`par_reduce`の実行の分が+5.55%増えるので、873ccfe7に対する+0.5%は入口の費用だけで落ちる。L11は、873ccfe7に対する1.05倍では形Sの分 (`pfib`で+0.4〜0.7%) が余裕の約1点を食う。どちらも「後の単位はU1に対して判定する」に合わせた。減らす線L1〜L3、L5、L8は873ccfe7に対するままである |
| Q-3 | L7 (`pfib 30`のN = 4と8) | U3 | ユーザーが報告を見て | 報告するだけ |
| Q-4 | L11とL8の余裕が小さい。L11は見込み約3.9%に対して線5.0%。L8は上限28.0%から、形Sの`par_tree`の実行の分+2.44%と、昇格前の道の費用 (約3点の見込み) を引くと約22%で、線は20% | U2 (`pfib30`と`pfib_cos30`の+5.0%)、U3 | ユーザーが既定どおりに決めた (2026-12-16) | 線は変えない。U2の値で先に分かる |
| Q-5 | aarch64とWin64の入口の費用を測っていない | U1 | 手での確認 | CIの振る舞いの確かめだけで進める |
| Q-6 | 試作は時計を40に置いて測った。計画の72で費用が変わるかは未確認。どちらの並びでも入口が読む位置は40、48、72の3つで、違うのはストアの行き先だけである | U1 | ユーザーが既定どおりに決めた (2026-12-16) | 72で始める。門が落ちたら、止める前に1回だけ試作の並びで流し直す (U1の止める条件) |
| Q-7 | `fib3`が+10%になる理由 (入口の長さに敏感なことを含む) は分かっていない | U1 | — | 平均の線の中なら受け入れる |
| Q-8 | `share_walk`の属性と形Sを1つのビルドで測っていない。`bench/heap.sh`の行への効果も未確認 | U1 | U1の`heap-gate`と`ir-summary`で決まる | 落ちたら数値を添えて止める |
| Q-9 | 輪、昇格、Cの呼び出しの前の昇格は試作していない。不変条件KとLはテストでなく論で示しただけである。U3で変わるテストの一覧は、`eml_cli`のUIテストを流さずに作った | U2、U3 | U2の等しさのテストとU3の`latent`のテスト、CP | 8の止める条件に従う。挙げていないテストは、D-16の形で直せるものだけ実装者が計画の修正の行に足す |
| Q-10 | `pfib_cos`の行を`bench/`に足すこと。`link`の行を持つ最初の基準のプログラムになる | U3 | ユーザーが既定どおりに決めた (2026-12-16) | 足す。この段の後、`pfib 30`は昇格の道をほとんど通らないので、forkの道の確かめの実時間の行に、すべて昇格するプログラムが要る。足さないなら、その行は`tests/ui/run/ffi/`に置いたプログラムを使う形にtesting.mdを書く |
| Q-11 | U2は足場の単位で、`par`の行は判定せず、すべて昇格する道の+5.0%だけを判定する | U2 | ユーザーが既定どおりに決めた (2026-12-16) | D-13のとおり。U2とU3を1つの単位にまとめる案は採らない。U2は、既存のテストを1つも変えずに輪と`promote`を通すので、仕組みの誤りと振る舞いの変化を別のコミットで見分けられる |
| Q-12 | 昇格前のまま左が戻った子は親のIDで動くので、その子の漏れをjoinの`TransferLeak`は見つけず、runの終わりの検査が見つける | U3 | ユーザーが既定どおりに決めた (2026-12-16) | 受け入れる。子が物体を漏らすのは手書きのLIRだけで、検査モードはrunの終わりに見つける |

止める条件のまとめ: U1の`IR`か`WALL`が落ちたとき (並べ替えの1回を除く)。Verusが`share_walk`の属性を断ったとき。U2の`ir-summary.py u2`が落ちたとき。U3のL1〜L6、L8、L11、L12が落ちたとき。期待値の変化が8の範囲を超えたとき。D-16の形で直せないテストが出たとき。N = 1、2、8の`RunStats`が食い違ったとき。CPで直せない健全さの穴が見つかったとき。どれも数値か指摘を添えてユーザーに報告する。

## 付録: レビューで変えたこと

- 入口の形は、E4 (レジスタに留めた時計とガードの語) から形S (メモリの時計を別の分岐で数える) に変えた。E4は`fib 38`の実時間の線 (+1.0%以下) を約7.6〜7.9点超えたが、5つの呼び出しだけのプログラムの平均では−0.2%だった。`fib 38`だけでは入口の形を比べられないので、線を5つの平均と意図した費用の上限に替え、形Sがその中に収まることを測った。
- CP-1 (ガードの語と留めたレジスタの確認) は、それらを置かないので消した。残った1項目 (時計の読み書きを安全な関数にすることと不変条件K) はCPに移した。
- `Native`を72バイトに保つ求めは外した。72バイトでも`share_walk`の分かれ方を防げず、`#[inline(always)]`で防ぐ。
- L12は、873ccfe7に対しては形Sの入口だけで落ちるので、U1のコミットに対する線にした (Q-2)。
- U2では`Hand`も`idle`も変えないので、forkの道の確かめは`objdump`の検査と、今の`pfib 30`の実時間の行で行う。
- `bench/par_flat.em`は、1,000,000回ではdebugビルドの1秒の規則に余裕がないので、引数のないときは100,000回にした。
- scheduler.mdの取られた子の印の記述は:143でなく:149にある。

Fableの見直しで変えたこと:

- 時計の2つの関数を、`verus!`の外の糊でなく、`set_stack_limit`の隣の`verus!`の中に置く。信頼の一覧と糊の一覧を変えずに済む。
- 拍を、`decide`の今の「何も求めない」戻りにだけ置く。`decide`を組み替えずに済み、失敗を置いた後と`sp < stack_limit`で昇格しないことが置き場所で成り立つ。
- 項の始めに輪を空にして時計を`IDLE`にする規則1つで、致命的な戻りの後の初期化と項の始めの検査を置き換えた。
- 不変条件Kを安全の前提から外し、`unsafe`のコードが時計の値に頼らないことを決定に書いた。
- 健全さの論を決定に書いた。昇格の時点の`evv`が空でないこと、分け合うエントリの表、輪のポインタが生きていること、昇格前のまま左が戻った子が親のIDで動くことである。
- 決定性の論を、時計がどこから数え始めるか、右の子と親が空の輪で続くこと、知らせで拍を打たないことまで書いた。
- U2の門を、`bench/run-gate.sh`と`pfib 30`の実時間から、`ir-summary.py u2`に替えた。すぐの昇格はforkごとに輪と`promote`の費用を足すので、前の2つは設計どおりの実装でも落ちうる。
- L11をU1のコミットに対する線にした。費用の線はどれもU1に対して、減らす線は873ccfe7に対して判定する。
- U1の門が落ちたときに、試作が測った語の並びで1回だけ流し直せるようにした。
- `flat_loop.em`の左の子を`spin 4200`にした。`spin 8192`では、昇格から取り戻しまでの間に盗みがほぼ終わり、このファイルが通したい競り合いが起きにくい。
- U2とU3にMiriの`par::`を、U3にCIを足した。CPに渡す項目を書き直し、直しのコミットを決めた。
- 挙げていないテストについて、実装者が自分で足してよいのはD-16の形で直せるものだけにし、ほかは止めることにした。

採らなかった案:

| 案 | 採らなかった理由 |
|---|---|
| E1: 時計をレジスタに留め、確かめを分ける | 実時間で+2.8%。stub、呼び出しの包み、ISAの旗など5つの規則が要る |
| G: メモリの時計とガードの語をまとめて比べる | 実時間で+4.5%。ストアからロードへの依存で`fib3`が+14% |
| E4: 留めたレジスタとガードの語 | 実時間で−0.2%だが、asmのstub 3つ、入口5つの呼び出しの包み、ISAの旗、検証した`eml_heap`の中のガードの語の約束が要る。docs/future/native.mdの段落として残す |
| B、E3: 止める語を拍のときだけ読む | 止まるまでの遅れが`BEAT`回の入口のうちに変わる。Bでは振る舞いのテストが4つ落ちた |
| externの行に「伸びる」の欄を置く | 配列と文字列の子が遅くなる |
| 伸びる輪 (`VecDeque`) | forkの道で確保が起こる |
| 昇格前のforkを`proto`で模す | ほかのスレッドが見ないので、シェルの検査以上のことを示せない |
| 時間やforkの数で昇格する | 決定的でないか、forkのない長い左の中で昇格できない |
| forkで印を付け、公開だけ遅らせる | `share`の費用が残る |

## 11. 計画の修正

| 単位 | 修正 | 理由 |
|---|---|---|
| U1 | `BEAT`と`IDLE`を、`CTX_CLOCK`の隣でなく、`verus!`の中の`Native`の隣に置いた (D-10) | 検証した`Ctx::for_worker`が`IDLE`を使うので、Verusが定数を見られなければならない |
| U1 | native.mdの「安全点」は比較を3つと書いた (7のU1の作業9は2つ) | CLIFには`icmp slt`、`icmp ne`、`icmp ult`の3つがある |
| U1 | `clock`は`Native`の10番目 (最後) の語である。D-2などの「9番目」を直した | `yielding`が4語を占めるので、72は10番目の語である |
| U1 | roadmap.mdの入口の安全点の2つの項目 (「分岐2つの安全点」と「ロード1つの入口の安全点」) を、U1で今の形に合わせた (D-18に足す) | 形Sで「分岐2つ」は実現し、「ロード1つ」の項目が書く今の入口は古くなった |
| U1 | `placement::the_clock_has_one_store_site`は、時計のストアの場所 (`mem::tick`と、その唯一の呼び出し元の`lower/safepoint.rs`) だけを固定する。ロードの場所はU2が足す | U2のCの呼び出しの前の確かめが時計を読むので、U1のテストが読みの場所の数を固定するとU2で範囲の外の変化になる |
| U2→U3 | U2の等しさのテスト`bench::every_fork_is_promoted_once` (`promotions`が手で数えたforkの数に等しい) を、U3で`bench.rs`の行ごとの`promotions`の値を固定するテストに書き換える (8の「U3」の期待値の変更に足す)。どのworkerの数でも等しいことは`ui::run_workers::par`が見る | このテストはU2で足したすぐの昇格 (D-15) の足場で、U3がすぐの昇格を外すので、forkの数との一致は成り立たなくなる。期待値の変更で、合否の変更ではない |
| U3 | 輪の枠を0で埋めずに確保する (`MaybeUninit`)。読むのは`push`が書いた窓の中の枠だけで、そのことを`Latent`の単体のテストでMiriの`par::`の行が確かめる。L12の線は変えない | U2の`calloc`による0埋め (32 KiBの`memset`) がrunごとに約65k Irかかり、実行の分の小さい`par_tabulate_int`と`par_tabulate_float`でL12を落とした |
| U3 | 8の`eml_jit`の行が挙げる5つのテストのうち、`a_leak_in_a_child_fails_its_join_in_native_code`だけに`spin`を足し、ほかの4つ (`par::a_right_child_taken_by_another_worker_enters_the_job_door`、`par::fatal::an_interrupt_stops_the_wait_for_a_taken_child`、`workers::fatal::a_heap_fault_in_a_taken_child_ends_the_run`、`workers::fatal::a_depth_error_ends_the_run_while_the_other_child_spins`) は変えない | 4つの左の子は、取られた右の子だけが立てる印を待って回るか、終わらずに回るか、深く再帰するので、拍が昇格させる。昇格して取られた右の子をそのまま通り、昇格しなければ止まったままになって落ちる |
| U3 | 8の新しいテストの「`Std.State`のyield」は、利用者のエフェクト`Gen`のyieldで書き、handlerの特殊化がyieldを消さないよう生産者を`hide`で箱に隠す。確かめるのは、結果、`yields > 0`、`promotions == 1`だけである。yieldの中の拍を見送ることは、`a_beat_in_an_abort_promotes_nothing`が入口の数を固定して確かめる | 昇格前のforkが1つなら、yieldの中で拍が昇格しても見送っても`promotions`は1で、ソースのプログラムでは見分けられない。見分けるには拍がyieldの中に落ちる入口の数を固定しなければならず、手書きのLIRが要る。その形は中断の拍のテストがすでに持つ |
| U3 | `eml_jit`の`workers::fatal::the_first_error_written_wins_at_two_workers`の2つの子 (`early`と`late`) が、行を出す前に`spin_tail(8192)` (`2 × BEAT`回の末尾呼び出し) を呼ぶ (8に挙げていない機械的な追随。D-16の形で、期待値は変えない) | 左の子は行を出すhostの呼び出しの中で、右の子が取られるのを待つ。待つ間は入口を数えず、`println`はCの関数でないので昇格させない。そのため右の子は昇格前のまま残り、テストは10秒の見張りで終わるまで待ち、CIのnextestの2秒の上限を超えた (CIの実行49707147818)。左が行を出す前に拍が右の子を昇格させれば、どちらの組 (`("early", "late")`と`("late", "early")`) も元の競り合いを通る |
