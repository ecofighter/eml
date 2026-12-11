# 段`par-direct`の計画

- 作成: 2026-12-11
- 基点: main @ afcbfe88 (この文書の`file:line`は、この時点のものである)
- 状態: 計画は確定した。未決の項目は10節にあり、どれにも既定の扱いがある

## 1. 目的と成功の条件

- 目的: `par`の子と`compute`の仕事から、`try_panic`の包みと`Result`の箱を取り除く。今は、カットオフ2の`pfib 30`で、forkあたりの費用の63%がこの包みの分である。panicを運ぶのは、stdの包みでなく実行系にする。panicしない子は、運ぶための費用を払わない
- 成功の条件:
  - `std/Par.em`と`std/Async.em`の`compute`に`try_panic`がない (T-7、T-6の確認)
  - N = 1、カットオフ2の`pfib 30`で、実行の分がforkあたり1,900命令以下 (見込みは約1,660命令。今は約4,420命令)。T-5とT-7で測る
  - 子のpanicの意味 (両方の子が最後まで動き、左が勝ち、メッセージを保つ) と、`Lin`の結果を一度だけ手放すことが、N = 1、2、8で保たれる (9節)
  - 捕まえないpanicは、子の中で最初に上がった位置を報告する

## 2. 範囲

- 含む: panicを底まで運ぶ規則 (D-1)、子と仕事の底 (D-2)、`par`をexternそのものにすること (D-3)、`compute`も同じ道を通すこと (D-4)、それに伴う`spec/`の更新、計測、段を閉じる作業
- 含まない:
  - joinでの手伝いとCASでの仕事の取り (D-5)。U8で測り直し、ロードマップの項目に読みを書くだけにする
  - 捕まえない`IO`の失敗を底の規則に乗せることと、stdのタスクの包み (`try_io`の中の`try_panic`) を外すこと (10節のQ-5)
  - `Ctx::exit_abort`の名前を変えること (Q-1)

## 3. 背景

- 今の`par`は、stdの関数である (`std/Par.em:14-20`)

  ```
  par f g = match fork_join (fn () -> try_panic f) (fn () -> try_panic g) with
    (Ok a, Ok b) -> (a, b) | (Err m, r) -> panic m | (l, Err m) -> panic m
  ```

  `par : (Unit -> <Panic> a) -> (Unit -> <Panic> b) -> <Panic> (a, b)`である。`fork_join : (Unit -> a) -> (Unit -> b) -> (a, b)`は非公開のexternで、子は全域である (`crates/eml_extern/src/lib.rs:1283`、purityは`Pure`)
- `try_panic` (`std/Prelude.em:234-239`) は、`ctl panicked message -> Err message`と`return x -> Ok x`を持つふつうの`handle`である。`Panic`はPreludeのエフェクトで、操作は`never panicked`の1つだけである
- `Num`のメソッドは`<Panic>`を持つ (`std/Prelude.em:60-65`)。そのため`pfib`の子を含め、ほとんどの子のrowに`Panic`がある。型で「panicしない子」を見分ける道は、実際の子には当たらない
- `Call::Par {left, right, pair}`は、Core IR (`crates/eml_core_ir/src/lib.rs:602`) にもLIR (`crates/eml_lir/src/lib.rs:796`) にもある。translateの`extern_call` (`crates/eml_core_ir/src/translate/program.rs`の631行の辺り) が作る。yieldの地点でなく、末尾呼び出しにもならず、巻き戻しの地点でもない (`crates/eml_lir/src/unwind.rs:83`で`(false, None)`)
- ネイティブのコード: `crates/eml_native/src/lower/par.rs`は、`eml_rt_fork`、左の子 (`eml$apply$1`)、`eml_rt_left`、分岐、右の子 (`eml$apply$1`)、`eml_rt_join`を出す。記録と表`PAR`は`crates/eml_runtime/src/par.rs`にある。記録は今32バイトで、親の`evv`、通し番号、子のID、親のID、`in_place`、上限の類を持つ。3つのエントリは、子の後で`at_boundary` (`par.rs:46-58`) を、どのビルドでも確かめる
- `exit`はすでに「底までの中断」を持つ。理由をworkerの構造体 (`exit: Option<i64>`) に置き、`Ctx::exit_abort` (`crates/eml_heap/src/heap/ctx.rs:1576-1607`) で不死のダミーを目標に中断し、項の底 (`crates/eml_runtime/src/exec.rs:418-435`の`returned`) が理由を読む。`rows.rs:310-320`も参照
- `eml$raise` (`crates/eml_native/src/lower/unwind.rs:95-141`) は、類1 (`Panic`) と類2 (`IO`) 以外では何も呼ばずに戻る。呼んだ側は0でない類を「上げた」とみなす
- `eml_rt_failed` (`crates/eml_runtime/src/services.rs`) は、`ev_find`がevidenceを見つけないとき`uncaught`で致命的な道に入る。`debug_assert_eq!(ctx.yielding(), 0)`がservices.rsの66行にある。`class()`は、どのpurityでも`Fault::Engine`を`Panic`に写す
- `compute` (`std/Async.em:164-166`) は、`fork_job (fn () -> try_panic f)`と`job_cell`で作る。結果は`Result String a`で、`take_job`の後で`Err m`を`panic m`で上げ直す。仕事は、取られた`par`の右の子と同じ`job`の`Door`と開いた仕事の一覧を通る (`Done::Cell`と`Done::Join`)
- スケジューラ: `fork::fork`、`take_own`、`wait_join`、`join`は`eml_sched`にある。証明したkernelは通知の型について汎用である (`crates/eml_sched/src/run.rs:74`、`crates/eml_steps/src/slot.rs:142`の`Slot<N, J>`)。そのため、`Notice::Joined`の中身を変えても`eml_steps`には触れない。runで最初に記録した原因が勝つ (`docs/spec/scheduler.md:347`)。`Worker`はrunごとに作る (`crates/eml_runtime/src/run.rs:314`)。セッションは、失敗したrunのヒープを丸ごと捨てる (docs/spec/object-model.mdの「回復」)
- `worker.keep`は、workerごとに1つの誤りを持ち、まだ持っていないことを`debug_assert`する (`crates/eml_runtime/src/worker.rs:253-260`)
- 位置の型`At` (`eml_runtime::worker`) は`eml_runtime`の中だけで使う。`eml_lir::At` (`crates/eml_lir/src/origins.rs:23`) は別の型である
- 計測 (docs/implementation/benchmarks.mdの「`par`の計測」、675-690行):
  - N = 1、カットオフ2の`pfib 30` (fork 1,346,268回): 実行の分は約4,390命令/fork (e8ec4d6) と約4,420命令/fork (78110541)。`par`を`fork_join`にした使い捨てのstdでは約1,637命令/forkで、差の約2,783命令 (63%) が`try_panic`、`Result`、`match`の分である
  - 3つのエントリは884命令/fork (20%)。lockの行は34命令/fork (0.77%)。lockの下の`idle::publish`と`Run::list`は257命令/fork (5.8%)。mutexはforkあたり2回取る。ネスト1段あたりのスタックは296バイト
  - 実行の分の伸び: カットオフ2の`pfib 30`はN = 2、4、8で1.78、2.43、3.22倍。カットオフ20、大きさ40は1.97、3.40、5.64倍
  - ロードマップの見直しの条件: joinでの手伝いは、N = 4で0.8 Nを下回るとき (今は0.85 N)。CASでの取りは、lockがforkの15%を超えるとき (今は0.8%以下)
- `RunStats`: `pfib`の大きさ20 (fork 10,945回) は、allocations 142287、boxes 32836、shared_objects 10945 (`crates/eml_cli/tests/bench.rs:1645`)
- forkの道の性能の守り: docs/implementation/testing.md:237 (N = 1の`pfib 30`、中央値の増加は+2%まで)

## 4. 前提

| 要るもの | 使う所 | 確かめ方 | ないとき |
|---|---|---|---|
| devShell (既定) | すべて | `cargo --version`がfenixのstable | `direnv allow`かdevShellに入る |
| Miriのnightly (`.#miri`) | T-1、T-3、T-4 | `nix develop .#miri -c cargo miri --version` | 止めて報告する |
| sanitizer (TSan、ASan) の手順 | T-1、T-3、T-4 | docs/implementation/testing.mdの「よく使うコマンド」の行が動く | 止めて報告する |
| `valgrind` | T-5、T-7、T-8 | devShellで`valgrind --version` | 止めて報告する (性能の門を飛ばさない) |
| プロファイル用のビルド | T-3、T-4 | CLAUDE.mdのprofiling buildの`cargo test`が通る | 止めて報告する |

## 5. 決めたこと

### 5.1 長く効く方針 (変えるには見直しが要る)

実装の途中でこれらと食い違ったら、止めて報告する。

#### D-1: 捕まえない`Panic`は、動いているものの底まで巻き戻る。上げる側は文脈を見ない

- 決めたこと: `try_panic`が扱わない`Panic`は、どの文脈でも同じに扱う。`eml_rt_failed`は、類が`Panic`で`ev_find`がevidenceを見つけないとき、`Bottom::Panic { fault, message, at }`をworkerに置き、`Ctx::exit_abort`で底までの中断を始め、新しい類`RAISE_BOTTOM = 3`を返す。底が、受け取ったpanicをどうするかを決める
  - `par`の子の底は、panicをjoinに渡す
  - `compute`の仕事の底は、panicを仕事の終わりに入れる
  - 根とタスクの項の底は、それをrunの実行時エラーにする (誤りの文と位置は今と同じ)
- 理由: 子は`evv`が空なので、子の中の`ev_find`は親の`try_panic`を見つけない。そのため、底までの中断は`par`のフレームを越えない。運ぶ仕組みは`exit`がすでに使っている。`eml_heap`と`eml_steps`は変えない。「子の中か」を調べる述語がないので、保つべき状態もない
- 却下した案:
  - 子のrowを`par`の型引数にする、rowで`try_panic`を消す、2つ目のstdの関数を足す — 実際の子は`<Panic>`を持つので、どれも当たらない
  - `Running::Job`か`forks > 0`のときだけ底まで中断する — evidenceの外の事実で振り分けることになり、`forks`が古くならない不変条件も要る
  - 子の`evv`の底に不死の`Panic`のevidenceを置く — `ev_find`はevidenceを`dup`し、`evv`のセルはIDごとに参照を数える。不死のevidenceという考えを検証済みの`eml_heap`に足すか、子ごとに割り当てることになる。転送するだけの節もネイティブのコードで要る
  - `eml_heap`に新しい中断の種類を足す — `exit_abort`がすでに底までの中断である
  - longjmpで子の底へ飛ぶ — フレームが片付かずに切られる
- 及ぶ範囲: `eml_rt_failed`と、今後`Panic`を上げるすべての所
- 見直す時: `Panic`以外の失敗 (`IO`など) を底の規則に乗せるとき
- 適合の確認:
  - G-2: 上げる側は、捕まえない`Panic`をどの文脈でも同じに扱う (底までの中断)。動いているものを調べてはならない。確かめ方: T-3の`services`の単体テスト。`rg -n "Running::" crates/eml_runtime/src/services.rs`が`Panic`の腕に現れない
  - G-11: 根かタスクの底に着いた捕まえない`Panic`は、記録の前に、失敗した項のフレームを解放しなければならない。記録はrunの「最初が勝つ」記録を通す。失敗するworkerが1つのrunでは、上げた時に記録した場合と同じ誤りの文と位置を報告する。確かめ方: `an_uncaught_panic_runs_the_destructors_of_its_frames_once`、`an_uncaught_panic_keeps_its_position`、`a_root_panic_after_another_workers_error_does_not_replace_it`
- リポジトリに残す所: docs/spec/effects.mdの「組み込みの`Panic`」、docs/spec/native.mdの「externの失敗」、docs/spec/stdlib.mdの「`try_panic`」「実行時エラー」「`exit`」、docs/spec/scheduler.mdの「誤り、止めること、終わり」 (T-3)

#### D-2: 子と仕事の底は`Bottom::Panic`の中断だけを受け、そこで終える。親では新しく上げる

- 決めたこと: 子と仕事の底 (`eml_rt_left`、`eml_rt_join`、仕事の項の`returned`) が受ける中断は、`Bottom::Panic`の底までの中断だけである。底はそれを`yield_finish`と`evv_set(())`で終える。親では、`par`の文 (仕事なら`take_job`) で新しく上げる。`par`は、両方の子が最後まで動くのを待ち、左の子のpanicを、なければ右の子のpanicを上げる。もう一方の語は、何かを`park`する前にちょうど一度手放す。panicは、最初に上がった位置を、`try_panic`が捕まえるか根かタスクの底が報告するまで保つ
- 理由: ID、`evv`、workerをまたいで巻き戻さない。結果は決定的で、`Lin`は安全なままで、`park`する失敗はいつも1つである。並列のコードで捕まえないpanicは、失敗した文を名指すべきである
- 却下した案:
  - 位置を`par`の呼び出しにする — 失敗した所が分からなくなる。後で変えると、`End`、仕事のセル、記録の形をまた変えることになる
  - `Fault`そのものをjoinの先へ運ぶ — 親の`try_panic`にはどのみちメッセージの語が要るので、語と位置で足りる
- 及ぶ範囲: `eml_rt_left`、`eml_rt_join`、`returned`、`take_job`の行
- 見直す時: joinでの手伝いか兄弟の取り消しを入れるとき
- 適合の確認:
  - G-3: 子の捕まえない`Panic`は、その子だけを終えなければならない。両方の子が最後まで動き、左、なければ右のpanicを上げる。もう一方の語は、何かを`park`する前にちょうど一度手放す。確かめ方: `par::the_left_panic_wins`、`par::the_other_childs_lin_result_is_dropped`、UIの`leftmost_panic_wins.em`と`lin_result_dropped_on_panic.em`をN = 1、2、8で
  - G-4: 中断は、子か仕事の底を越えてはならない。底が受けるのは`Bottom::Panic`の中断だけで、そこで終え、親では`par`の文か`take_job`で新しく上げる。確かめ方: `par::a_child_returning_in_an_abort_is_an_internal_error`が通る。T-2のCLIFの固定
  - G-5: panicは、最初に上がった位置を、`try_panic`が捕まえるか根かタスクの底が報告するまで保たなければならない。確かめ方: `par::an_uncaught_child_panic_is_a_runtime_error` (文は変わらない)。E-2のsnapshot
  - G-6: 子がpanicしたかどうかで、同じ子をその場で動かしたときと取られて動いたときとの間で、共有、移動、数える物が変わってはならない。確かめ方: `ui::run_workers::par`がN = 1と等しい。`workers::the_counts_at_two_and_eight_workers_equal_one_worker`
  - G-7: 子の`Panic`以外の誤り (ヒープの誤りと内部の誤り、深さとメモリの上限、止まり、`Pure`の行の失敗、子の中でハンドラのない操作、`exit`) は、引き続きrunを終えなければならない。確かめ方: `par::a_depth_error_in_either_child_ends_the_run`、`par::a_childs_depth_error_escapes_the_callers_try_panic`、`par::a_child_operation_finds_no_evidence_of_the_parents_handler`
- リポジトリに残す所: docs/spec/native.mdの「`par`」「タスク」「実行の始めと終わり」、docs/spec/scheduler.mdの「`par`のforkとjoin」「子の誤り」「子の`evv`」、docs/spec/stdlib.mdの「`Std.Par`」 (T-1、T-4、T-5)

#### D-3: `par`はexternそのものであり、1つの命令である

- 決めたこと: 最後の形は`pub extern par : (Unit -> <Panic> a) -> (Unit -> <Panic> b) -> <Panic> (a, b)`である。`fork_join`、2つのラムダ、2つの`try_panic`、2つの`Result`の箱と`match`はなくなる。行の名前は`Std.Par.par`、purityは`Panics`である。`Call::Par`は種類`Faults`の巻き戻しの地点になる。`eml_rt_join`の後に、`CTX_FAULT`の読み込みが1つと、取られない分岐が1つ付く
- 理由: 包みを残すと、forkごとにフレームと呼び出しが1つずつ増える。値として使う`Par.par`の包みの関数は、どのexternにもすでにある (`translate/program.rs:590-612`)
- 及ぶ範囲: `std/Par.em`、`eml_extern`の表、translate、verifier、`lower/par.rs`
- 適合の確認:
  - G-1: `par`の子と`compute`の仕事を、`Panic`を運ぶために、stdや実行系がハンドラ、箱、閉包で包んではならない。確かめ方: `rg -n "try_panic" std/Par.em`が空。`std/Async.em`の`compute`にもない。命令数の門
  - G-8: `par`は1つの命令のままでなければならず、そのコードは、組の構築子のほかに子の型に依存してはならない。`Std.Par.par`が`extern`の命令として現れてはならない。確かめ方: `verify`のテスト。`translate::a_saturated_par_is_a_par_call`
  - G-10: panicしないforkの道は、`eml_rt_fork`、`eml_rt_left`、`eml_rt_join`に、joinの後の失敗の語の読み込み1つのほかに、呼び出しも割り当ても足してはならない。確かめ方: 命令数の門。`bench.rs`の`pfib`のallocations
- リポジトリに残す所: docs/spec/core-ir.md、docs/spec/lir.md、docs/spec/native.md、docs/spec/declarations.md (T-2、T-7)

#### D-4: `compute`も同じ道を通る

- 決めたこと: `compute f`は`let (c, j) = job_cell (fork_job f)`の後、`Woke -> take_job j`にする。`fork_job : (Unit -> <Panic> a) -> <IO> Job a`、`take_job : Job a -> <IO, Panic> a`である。底の規則と`End`の型を`par`と共有する
- 理由: 仕事はすでに`par`の右の子と同じ`Door`と一覧を通る。規則を1つにすれば、specに書く文も1つになる
- 適合の確認:
  - G-9: `compute`と`par`は、底の規則と`End`の型を共有しなければならない。仕事だけ、`par`だけのpanicの道を足してはならない。確かめ方: `rg -n "End::Panic" crates/eml_runtime/src`で、作る所が`returned`の仕事の腕 (両方の`Done`) と、その場で動いた子のための`eml_rt_join`だけである
- リポジトリに残す所: docs/spec/stdlib.mdの「`compute`」、docs/spec/scheduler.mdの「`compute`の仕事」 (T-1、T-6)

#### D-5: joinでの手伝いとCASでの仕事の取りは、この段に入れない

- 決めたこと: どちらもこの設計に入れない。joinでの手伝いは待ち方の方針で、フレームの下で待つフレームと、証明したkernelの拒みの変更が要る。CASでの取りは、slotのlockを置き換える。どちらもpanicの運び方に触れず、`End`もどちらを縛らない
- 見込み: joinでの手伝いの条件を読むカットオフ20、大きさ40では、forkは実行の分の約0.7%なので、N = 4は約0.85 Nのままだろう。lockの行は34命令/fork以下のままで、約1,660命令の約2.1%になるだろう。どちらも推定である
- 扱い: T-8で両方を測り、2つのロードマップの項目に読みと「当たる/当たらない」を書く。結果にかかわらずCloseは進める。条件に当たったら、Closeでユーザーに報告する。その項目をいつ進めるかはユーザーが決める

### 5.2 細部の設計 (理由があれば実装中に変えてよい。変えたらコミットのメッセージに書く)

#### D-10: `Panic`を上げるすべての所

`Panic`はどれも`eml$raise`から`eml_rt_failed`を通る。

| 上げる所 | サービスへの届き方 |
|---|---|
| 戻る`faults`の行 (`Faults`): 添字の確かめ、`Char.of_int`、Cの助け`eml_x_c_handle_new`、blockingのtake、`take_job` (新) | 失敗を`park`し、呼び出しの後で確かめる |
| その場の算術 (`Arith`) | 冷えたブロックで、サービスが`Fault::Arith`を`park`する |
| `panic`と`eml_x_c_narrow` (`Never { raise }`) | `park_panic`、無条件の冷えたブロック |
| `par`の文 (新、`Faults`) | `eml_rt_join`が`park`し、エントリの後で確かめる |
| 関数の入口 (`ENTRY_AT`) | 類`IO`だけを上げる。`Panic`の所ではない |

ほかに`Panic`を届ける所はない。新しく上げる所は、`faults`の地点で失敗を`park`するだけでよい。

#### D-11: workerの状態 (`crates/eml_runtime/src/worker.rs`)

- `exit: Option<i64>`を`bottom: Option<Bottom>`に置き換える

  ```rust
  enum Bottom { Exit(i64), Panic { fault: Fault, message: Option<Word>, at: Option<CodeAt> } }
  ```

  `message`が`Some`になるのは`Fault::Engine`のときだけで、`park`されたメッセージの語の参照を1つ持つ。不変条件: このworkerで底までの中断が進んでいる間だけ`Some`である
- `panic: Option<Word>`を`panic: Option<Parked>`にする (`struct Parked { message: Word, at: Option<CodeAt> }`)。`park_panic(ctx, message)`は`at: None`で`park`する。新しい`park_carried(ctx, message, at)`は元の位置で`park`する。安全の約束は`park_panic`と同じである
- 初期化: `Worker`はrunごとに作る。`opened`は、どのビルドでも`bottom.is_none()`を確かめる。`bottom`、`panic`、記録が語を持ったまま致命的な道に入ったら、その語はrunのヒープとともに漏れ、セッションの`recover()`がそのヒープを捨てる。runを越えて残るフィールドはない

#### D-12: `eml_rt_failed` (`crates/eml_runtime/src/services.rs`)

- 失敗を取った後、失敗が`Engine`で、`park`されたpanicが位置を持つときは`let origin = parked.at.or(at)`とする。そうでなければ`at`である
- evidenceのない腕で`class == Some(Class::Panic)`のとき:
  1. どのビルドでも`ctx.yielding() == 0`を確かめる。違えば`RunFault::Internal("a failure is raised while a yield is in flight")`を記録し、致命的な道に入る
  2. `bottom = Some(Bottom::Panic { fault, message, at: origin })`とする
  3. `ctx.exit_abort()`を呼ぶ (ヒープの誤りなら`park`する)
  4. `Ok(RAISE_BOTTOM)`を返す
- evidenceのない類`None`と類`IO`は変えない (`uncaught`、致命的な道)
- `RAISE_BOTTOM: i64 = 3`を`eml_runtime::image`に置く
- `uncaught`から、誤りを作る部分を`fn panic_error(ctx, worker, fault, message, at) -> RuntimeError`として切り出す。`uncaught`と底が共有する。`Engine`なら`RunFault::Panicked(copy_string(message))`、それ以外は`RunFault::Extern(fault)`である。`Root::Result`は`record_root`の名付けを使う

#### D-13: 項の底 (`exec::returned`)

`ctx.yielding() != 0`のとき、`bottom`を取る。

- `Exit(code)`: 今のとおり。`Running::Job`では今のとおり内部の誤りにする
- `Panic { fault, message, at }`: `yield_finish`、`evv_set(())`の後、項の種類で分ける
  - `Running::Root(_)`、`Running::Task(_)`: `panic_error`で誤りを作り、今`exit`の腕が戻る所で、すぐに`Err(Ended::Error(..))`を返す
  - `Running::Job(_)`: `end = End::Panic { message: word, at }`を作る。`word`は`message`か、ほかの失敗なら`ctx.fresh_string(&fault.to_string())` (仕事のIDの下で割り当てる) である。早く戻らずに、今ある`check_finished`とchannelの予約の確かめを通り、最後の`match kind`で`set_end(end)`を呼ぶ。panicしなかった仕事は`end = End::Value(result)`である。panicした仕事の`argv[0]`のダミーは、どこにも入れない
- `None`: 今ある内部の誤り

#### D-14: 捕まえない`Panic`が項の底に着いたときの意味

- 失敗した項のフレームは、誤りを記録する前に、失敗したworkerの上で値を手放す (`Child`のkillと待ち、`FileOut`のflush、ユーザーのCのデストラクタ、タスクのハンドル)。デストラクタも順番も、そのフレームから`exit`したときと同じである。ほかの項とほかのworkerは巻き戻さない。それらが持つ物は、今と同じく捨てるヒープとともに消える
- 誤りは、上げた時でなく、底に着いた時に記録する。runの「最初に記録したものが勝つ」規則は変えない。そのため、項が巻き戻る間にほかのworkerが誤りを記録したら、そちらを報告し、このpanicは報告しない。どちらもrunの本当の誤りで、2つのworkerが失敗したときにどちらを報告するかは、今も時間で決まる (docs/spec/scheduler.mdの「子の誤り」)
- 巻き戻しには安全点がないので、その間に立った止まりのビットは巻き戻しを止めない。項は底に着き、その誤りも同じ「最初が勝つ」記録を通る
- stdのタスクの包みはタスクの`Panic`をすでに捕まえるので、`Async`のタスクの振る舞いは変わらない。この規則が効くのは、タスクのないプログラムの根の項、`Root::Result`、手書きのLIRである

#### D-15: `par`の境界と記録 (`crates/eml_runtime/src/par.rs`)

- `at_boundary`を1つの助け関数に置き換え、`eml_rt_left`、`eml_rt_join`、`returned` (共通の確かめの分) が使う

  ```rust
  fn boundary(ctx, worker) -> Result<Option<(Word, Option<CodeAt>)>, RunFault>
  ```

  - yieldの途中でない: `evv == ()`を確かめ、`Ok(None)`を返す
  - `Bottom::Panic`でyieldの途中: `yield_finish`、`evv_set(())`、`bottom`を取り、上と同じくメッセージの語を作り (子が動いたIDの下で)、`Ok(Some((word, at)))`を返す
  - それ以外: 内部の誤り`an abort reached the boundary of a par child` (子の中の`exit`は内部の誤りのままである)
- 記録に足すもの:
  - `left: Word` (`()`は、左の子が値を返したことを表す)
  - `left_function: usize` (`0`は位置がないこと、つまり`at == None`を表す。コードの番地は0にならない)
  - `left_site: u32` (`u32::MAX`はsiteがないことを表す)

  読み方: `left_function == 0`なら`None`、そうでなければ`Some(CodeAt { function, site })`である。`PAR_RECORD_BYTES`は56になる (8バイトにそろう)。`eml_rt_fork`は`left = ()`を書く。位置の2つのフィールドは、左の子がpanicしたときだけ書き、読む
- `eml_rt_left`: `boundary`が`Some((m, at))`を返したら3つのフィールドを書く。それ以外は変えない。右の子はそのまま動く
- `eml_rt_join`は、次の順に進む
  1. `boundary`。右の子の`End`を、どちらの場合も同じ形で作る。その場で動いたなら、`End::Value(r)`か、`boundary`が返した`End::Panic { message, at }`である。取られたなら (`in_place == 0`、`r == ()`)、`wait_join(...)?.into_end()`である
  2. 親を戻す: `switch_task(record.evv, record.parent)`、`limits::set(record.class)`
  3. `fork::join(ctx, right.word(), record.id)` (移し戻しと引退。値でもメッセージでも同じ呼び出し)。`Err`なら`worker::record`で致命的な道に入る
  4. 決める。どの手放しも、何かを`park`する前に行う
     - 左がpanicした: `decref(右の語)`。`Err`なら`error.park(ctx)` (ほかに何も`park`されていない。致命的な道)。次に`park_carried(left, left_at)`で、ダミーとして`Ok(())`を返す。`l`は後始末のダミー`()`なので手放さない (`debug_assert_eq!(l, Word::UNIT)`)。両方の子は`eml$apply$1`を通り、その結果は`tobj`の語1つなので、ダミーはいつも`()`である (docs/spec/native.md:330)
     - そうでなく右がpanicした: `decref(l)`。`Err`なら`error.park(ctx)`。次に`park_carried(右のメッセージ, 右の位置)`で、`Ok(())`を返す
     - どちらでもない: 今のとおり組を作る

     `park_carried`の後、エントリは失敗しうることを何もしない

#### D-16: `eml_sched`

- `eml_runtime::worker::At`を`eml_sched::error`へ移し、`CodeAt`と名を変える (`eml_lir::At`と区別するため)。`eml_runtime`はそれをimportし、re-exportしない。`nix/crate-graph.sh`はこの型を挙げていない。ただの値 (`usize`の番地とsiteの番号) なので、`crates/eml_cli/tests/surface.rs`が新しい公開の項目を挙げたら、その理由でentryを足す
- `job.rs`に`pub enum End { Value(Word), Panic { message: Word, at: Option<CodeAt> } }`を置く。`word()`は語を1つ返す
  - `WorkerCore::set_end(End)`、`take_end`
  - `Moved`は`End`を包む (`Moved::end(End)`、`into_end()`)
  - `Notice::Joined`と`fork::wait_join`の形は変えない
  - 仕事のセルは`end: Option<End>`、`Registry::take_job -> (u32, End)`、`free_job`はどちらの変種の語も手放す
  - SM-5とSM-6は「終わりの語」と書く

#### D-17: 行 (`crates/eml_runtime/src/rows/task/async_.rs`)

- 共有の`take_job`は、`transfer_back`と`retire_worker`の後で`End`を返す
- `AsyncTakeJob`: `Value(w)`なら`Ok(w)`、`Panic { message, at }`なら`park_carried`。`rows!`の体が`park`したまま`Ok(ダミー)`を返せない場合は、メッセージを置いて`Err(RunFault::Extern(Fault::Engine))`を返す (Q-3)
- `AsyncDropJob`: 語を`decref`する
- `take_job`の`eml_extern`の行は変えない。`Effectful`なので`faults`は真であり (`crates/eml_extern/src/lib.rs:2504`)、`class()`はどのpurityでも`Fault::Engine`を`Panic`に写す

#### D-18: LIRとネイティブ

- `crates/eml_lir/src/unwind.rs`の`point`: `Rhs::Call(Call::Par { .. }) => (true, None)` (着地の印のない地点)
- `crates/eml_native/src/lower/par.rs`: `eml_rt_join`の後に`after_unwind_point(point, After::Faults { site, purity: Purity::Panics })`を置く。`par`の文に、その出どころを持つ`SiteRow`を与える。`lower/function.rs`のsiteの行の規則と数え方を広げる。子の適用と`eml_rt_left`の後には確かめを置かない
- `eml_extern`の行: T-2でpurityを`Panics`にし、T-7で名前を`Std.Par.par`にする
- Core IRのパスは論理を変えない。「子は全域」と書いたコメントを直す (`optimize/handlers/touch.rs:54`、`evidence/split.rs:155`、`evidence/handlers.rs:757`)。最適化は`never`の操作だけを持つハンドラを特殊化しない (docs/spec/core-ir.mdの「handler への特殊化」) ので、`try_panic`が生きている間は`Panic`のevidenceがある。`Panic`の中断はyieldでないので、`par`は「yieldの地点でなく、ハンドラに触れない」ままである

#### D-19: 健全さ (この段の判定)

Fableが判定した。実装の途中で、S-1からS-6のどれかが成り立たないと分かったら、止めて報告する。

- S-1 底までの中断の間に、2つ目の失敗は上がらない。サービスが上げるのは、yieldも中断も進んでいないときだけである。これは、3つの窓に巻き戻しの地点がないという今の規則に頼る。後始末のブロックは行を呼ばない (`eml_rt_decref`と`eml_rt_drop_token`だけ)。着地から`yield_finish`までと、yieldする呼び出しからその確かめまでも同じである (docs/spec/native.mdの「externの失敗」の最後の段落。`Trusted::new`がどのビルドでも確かめる)。`decref`が走らせるCのデストラクタはふつうのCの関数である。`park_panic`を呼ぶのは`eml_x_Panic`、`eml_x_c_narrow`、`eml_x_c_handle_new`と、新しく`eml_rt_join`と`take_job`だけで、どれも生成したコードが地点で呼び、後始末からは呼ばない。後始末の中のヒープの誤りは致命的な道に入り、`exit_abort`を呼ばない。底までの中断は着地しない (ダミーに等しい`Land`の印はない)。同じ論は`exit`と`try_panic`の中断にもすでに当たる。加えて、新しい腕は`exit_abort`の前に、どのビルドでも`yielding() == 0`を確かめる
- S-2 巻き戻しは、`par`のフレーム、ID、`evv`、workerを越えない。子の中断は、子を呼んだフレームのエントリ (仕事なら`returned`) が終える。親で上げるのは、ID、`evv`、類を戻した後の新しい上げで、yieldは進んでいない
- S-3 子が戻ってから次の`par`のエントリまで、emlのコードは動かず、巻き戻しの地点もない。仕事の閉包と`returned`の間も同じである
- S-4 `yield_finish`と`evv_set(())`の後で、`switch_task`の前提が成り立つ。目標は不死のダミーで、節と継続は`()`である (`ctx.rs:1589-1607`)
- S-5 メッセージの語は、上げてから底までは`bottom`だけが持つ。底は`fork::join`の前にそれを取るので、`transfer_back`と`retire_worker`では、値と同じく右の子の終わりの語である。workerをまたぐのは`Moved`か仕事のセルの中だけで、値と同じlockと前後関係の下にある (今は`Err m`の箱が同じように渡る)。門は、T-4のcheckedモードのテストを1と2のworkerで流すことである
- S-6 語を持ったまま致命的な道に入ると、その語はrunのヒープとともに漏れる。未定義の動作にはならない
- safeなコードから届く新しい`unsafe`の境界はない。`eml_heap`と`eml_steps`には触れない

## 6. 実装の制約

- 規則を実装するコミットで`spec/`の節を書く (5.2の表、T-nの「文書」)。コードのコメントは`spec/`の節を引き、この計画を引かない。docs/には段の名前も経緯も書かない
- 日本語の文 (docs/とコメント) は、natural-japaneseのスキルに従って書く (このマシンにPLaMoはない)。日本語と英字やinline codeの間に空白を入れない。手を入れた段落にある古い空白も消す
- `.em`のプログラムは`timeout 20`の下で1つずつ流す
- 新しい`extern`の行はstdの宣言と一緒に変える (D-3)
- テストのための裏口を作らない。テストの変更は7.10節の種類どおりに扱う
- D-19の判定を崩す変更 (`eml_heap`か`eml_steps`に触れる、`unsafe`の境界を足す) が要ると分かったら、止めて報告する。どちらかのファイルに触れたら、そのcrateの門 (`cargo verus verify`など) を通す
- 共通の門 (どの単位も): `cargo clippy --all-targets -- -D warnings` → 警告0、`cargo fmt --check` → 差分なし、`cargo test --workspace -q` → 失敗0、`bash nix/crate-graph.sh --check` → 終了コード0

## 7. 単位

| ID | 内容 | 根拠 | 前提 | 並べられるか |
|---|---|---|---|---|
| T-1 | `eml_sched`: 仕事の終わりは値かpanic | D-2、D-4、D-16 | - | T-2、T-3と |
| T-2 | LIRとネイティブ: `par`は巻き戻しの地点 | D-3、D-18 | - | T-1、T-3と |
| T-3 | 実行系: 捕まえない`Panic`は項の底まで巻き戻る | D-1、D-11〜D-14、D-19 | - | T-1、T-2と |
| T-4 | 実行系: 子と仕事の底が`Panic`を運ぶ | D-2、D-15〜D-17、D-19 | T-1、T-2、T-3 | いいえ |
| T-5 | std: 子は`try_panic`なしで動く | D-2、G-1 | T-4 | T-6と |
| T-6 | std: `compute`から`try_panic`を外す | D-4 | T-4 | T-5と |
| T-7 | std: `par`はexternそのもの | D-3 | T-5 | いいえ |
| T-8 | 計測 | D-5 | T-6、T-7 | いいえ |
| T-9 | `Close par-direct` | - | T-8 | いいえ |

「並べられる」は互いに依存しないという意味である。コミットは表の順に積む。

### T-1: `eml_sched`: 仕事の終わりは値かpanic

- 目的: 子と仕事がpanicで終わったことを、親へ値と同じ道で返せるようにする
- 対象: `crates/eml_sched/src/{job.rs,error.rs,fork.rs,...}`、`crates/eml_runtime`の呼び出し側、`crates/eml_sched/tests/`
- 作業: D-16のとおり。`At`を`eml_sched::error::CodeAt`へ移す。実行系の呼び出し側は`End::Value`を渡す。`take_job`の行は、`End::Panic`を内部の誤りに写す (T-4まで届かない)
- TDD: `crates/eml_sched/tests/par.rs`に`a_taken_childs_panic_end_is_sent_back`、仕事のテストに`a_job_cell_keeps_a_panic_end`を足す
- 文書: docs/spec/scheduler.mdの「`par`のforkとjoin」「`compute`の仕事」「信頼の一覧」のSM-5とSM-6 (`End`)
- 任せること: `Moved`が`End`を包むか、`End`を`Moved`の中身の型にするか
- 完了の条件:
  - 共通の門
  - `cargo nextest run -p eml_sched -p eml_runtime` → 失敗0
  - docs/implementation/testing.md:968のMiriの`eml_sched`の行を、両方のborrowのモデルで → 失敗0、それぞれ`user` 120 s以下
  - docs/implementation/testing.md:952の形でTSanを`-p eml_sched --test integration`に → 報告0

### T-2: LIRとネイティブ: `par`は巻き戻しの地点

- 目的: 親で上げる地点を、振る舞いを変える前に用意する
- 対象: `crates/eml_lir/src/unwind.rs`、`crates/eml_native/src/lower/{par.rs,function.rs}`、`crates/eml_extern/src/lib.rs`、`std/Par.em`
- 作業: D-18のとおり。`eml_extern`の行のpurityを`Panics`にし、`std/Par.em`の宣言を`extern fork_join : (Unit -> a) -> (Unit -> b) -> <Panic> (a, b)`にする (`par`の体は変えず、そのまま型が付く)。`eml_rt_join`はまだ`park`しないので、振る舞いは変わらない
- TDD: `par::the_sequence_has_no_unwind_point`を消し、`par::the_sequence_checks_the_fault_word_once_after_the_join`を足す (`CTX_FAULT`の読み込みがちょうど1つで、`eml_rt_join`の後にある。列の中に`CTX_YIELD_ABORT`の読み込みはない)。`eml_lir`の巻き戻しのテストに「`par`の文は着地のない地点」を足す
- 期待値の変更: E-4a、E-6
- 文書: docs/spec/lir.mdの「LIRの命令」(31行) と「巻き戻しの地点」、docs/spec/native.mdの「巻き戻しの地点」 (`par`の後の`Faults`、`par`の文のsiteの行、`exit_abort`を「底までの中断」と書く)、docs/implementation/testing.mdの324行 (テストの名前と固定するもの)
- 任せること: なし
- 完了の条件:
  - 共通の門
  - `cargo nextest run -p eml_lir -p eml_core_ir -p eml_native -p eml_hir` → 失敗0
  - docs/implementation/testing.mdにある無視したテスト`bench::origins_do_not_change_the_code`のコマンド → 通る

### T-3: 実行系: 捕まえない`Panic`は項の底まで巻き戻る

- 目的: D-1の規則を、子の運びより先に、根とタスクで入れる
- 対象: `crates/eml_runtime/src/{worker.rs,services.rs,exec.rs,image.rs,par.rs}`、`crates/eml_native/tests/`
- 作業: D-11〜D-14。`Bottom`、`Parked`、`panic_error`、`eml_rt_failed`の新しい腕、`returned`の根とタスクの腕。T-4で置き換える子と仕事の底の仮の腕は、次の形にする
  - `bottom`を取り、`let error = panic_error(ctx, worker, fault, message, at)`を作る
  - `eml_rt_left`と`eml_rt_join`では、それをworkerの`keep`に入れ (`worker::record(ctx, fault, at)`と同じ入れ方)、その`Fatal`で`return Err(fatal)`とする。今ある`return Err(unsafe { worker::record(ctx, fault, None) })`の行と同じで、運んだ`at`を渡す
  - `returned`の`Running::Job`では`Err(Ended::Error(error))`を返す
  - エントリの体から`Err(RunFault::..)`を返してはならない。その道は`<native code>`を位置なしで記録する。runが終わるので、この腕では`yield_finish`は要らない
  - これで`par::an_uncaught_child_panic_is_a_runtime_error`は``panicked: boom in `boom` ``のまま通る
- TDD:
  - `eml_native`: `an_uncaught_panic_releases_the_frames` (checkedモード。panicより上のフレームが持つ`Lin`の値が手放され、誤りは変わらない)、`an_uncaught_panic_keeps_its_position`、`an_uncaught_panic_runs_the_destructors_of_its_frames_once` (数えるデストラクタを持つCのハンドルを、panicより上のフレームが持つ。runの終わりで数は1)
  - `eml_native`の2 workerのテスト`a_failure_during_a_root_unwind_ends_the_run_with_one_of_the_two` (根が値を持ったままpanicし、worker 1のタスクが失敗する。runは終わり、誤りは2つのどちらかである。docs/implementation/testing.md:326に従い、時間に依らない事実だけを確かめる)
  - `services`の単体テスト (類`Panic`でevidenceなし → `RAISE_BOTTOM`、`bottom`が立ち、中断が始まる)
  - `exec`のテスト: `Bottom::Panic`の根の底は誤りを返す。`a_root_panic_after_another_workers_error_does_not_replace_it` (runはほかのworkerの原因をすでに持ち、その後で根の底がpanicを報告する。終わったrunの誤りは最初のものである。決定的で、スレッドは競わない)
- 期待値の変更: E-7
- 文書: docs/spec/effects.mdの「組み込みの`Panic`」、docs/spec/stdlib.mdの「`try_panic`」「実行時エラー」「`exit`」(157-159行)、docs/spec/scheduler.mdの「誤り、止めること、終わり」(347行)、docs/spec/native.mdの「externの失敗」(4番目の手順を分ける。`RAISE_BOTTOM`、`Bottom`、`Parked`、位置、`eml$raise`の文)と「実行の始めと終わり」(項の底)、docs/spec/object-model.mdの`exit_abort`を名指す所 (`exit`と捕まえない`Panic`が使う)
- 任せること: 非公開の助け関数の名前
- 完了の条件:
  - 共通の門
  - `cargo nextest run -p eml_runtime -p eml_native -p eml_cli` → 失敗0。run-failのsnapshotはE-7の範囲のほかは変わらない
  - docs/implementation/testing.md:972のMiri (`eml_runtime --lib -- entries:: census:: constants:: stack:: exec:: limits:: rows::task:: par::`) を両方のモデルで → 失敗0
  - ASanを`-p eml_runtime -- --skip fatal::`と`-p eml_native -- --skip kept::`に → 報告0
  - CLAUDE.mdのprofiling buildの`cargo test` → 失敗0
- 落とし穴: 失敗するworkerが1つのrunで誤りの文、位置、終了コード、stderrの中身が変わったら、それは期待値の変更でなく欠陥である (Q-4)

### T-4: 実行系: 子と仕事の底が`Panic`を運ぶ

- 目的: D-2を実装する。stdはまだ子を包んでいるので、この単位の費用を切り分けて測れる
- 対象: `crates/eml_runtime/src/{par.rs,exec.rs,rows/task/async_.rs}`、`crates/eml_native/tests/par.rs`、`tests/ui/run/par/`
- 作業: D-15、D-13の仕事の腕、D-17。T-3の仮の腕を置き換える
- TDD (手書きのLIR、`crates/eml_native/tests/par.rs`、両方のモード、1 workerと、2 workerで取られる形 (`a_right_child_taken_by_another_worker_enters_the_job_door`の形)):
  - `a_child_panic_is_raised_at_the_join` (親の`try_panic`が`Err "boom"`を得る。もう一方の子の出力で、その子が動いたことを確かめる)
  - `the_left_panic_wins` (その場で動いた場合と取られた場合)
  - `a_panic_in_a_nested_par_stops_at_the_nearest_boundary`
  - `the_other_childs_lin_result_is_dropped` (checkedモードで漏れなし、1と2 worker。S-5の門)
  - `a_childs_arithmetic_panic_carries_its_text` (`Engine`でない失敗)
  - `a_std_shaped_par_reaches_the_callers_try_panic` (体が`let t = par (,) #0(f, g); return t`だけの関数を、体があふれる閉包で、呼び出し側の`try_panic`の下で呼ぶ。T-5でstdがとる形)
  - `an_uncaught_child_panic_is_a_runtime_error`は変えずに通る (位置を運ぶので)
  - `crates/eml_runtime/src/par.rs`の`par::stands`に`a_left_panic_in_place`と`a_taken_childs_panic`、`par::tests` (Miri) に「中断を終えて親を戻す境界」、`rows::task`に「panicの終わりの`take_job`は、メッセージと位置を`park`する」
  - UIの新しいテスト (古いstdでも通る。メッセージだけを出す): `tests/ui/run/par/panic_not_caught_in_child.em`、`tests/ui/run/par/panic_through_map.em` (コールバックのあふれが`Par.map`を通って呼び出し側の`try_panic`に届く)、`tests/ui/run/par/panic_through_handler.em` (`State`のハンドラの節が、panicする子を持つ`par`を呼び、外の`try_panic`がメッセージを得る)
- 文書: docs/spec/native.mdの「`par`」(記録のフィールド、エントリ、joinの順、残る内部の誤り)、「タスク」(179行、仕事の項)、「実行の始めと終わり」(仕事の底が`End`を立てる)、docs/spec/scheduler.mdの「子の誤り」(子の`Panic`はrunの誤りでない。ほかの誤りは引き続きrunを終える)、docs/implementation/testing.mdの60行と352行
- 任せること: `boundary`の形
- 完了の条件:
  - 共通の門
  - `cargo nextest run -p eml_runtime -p eml_native -p eml_sched -p eml_cli` → 失敗0
  - T-3のMiriの行 → 失敗0
  - TSanを`eml_runtime` (`par::stands::`など) と`eml_native` (`par:: tasks:: workers::`) に → 報告0
  - T-3と同じASan → 報告0。profiling buildのテスト → 失敗0
  - 費用の確認: docs/implementation/testing.md:237の守りを、T-2の前のコミットと比べる (N = 1の`pfib 30`、21回 × 3巡)。どの巡でも、このコミットの中央値の増加が+2%以下。`objdump`の確かめは変わらない

### T-5: std: 子は`try_panic`なしで動く

- 目的: 包みの費用を取り除く
- 対象: `std/Par.em`だけ (とsnapshot)
- 作業:

  ```
  extern fork_join : (Unit -> <Panic> a) -> (Unit -> <Panic> b) -> <Panic> (a, b)
  par f g = fork_join f g
  ```

- 期待値の変更: E-2、E-3。今ある`run/par/`のテストとT-4の3つの新しいテストは、stdoutを変えずに通る
- 文書: docs/spec/stdlib.mdの「`Std.Par`」(境界の規則、位置、`try_panic`なし)、docs/spec/core-ir.mdの「Core IR の命令」(32行) と「yield の地点」(943行。理由は「`Panic`の中断はyieldでない」で、全域だからではない)、docs/spec/scheduler.mdの「子の`evv`」(171行、「全域」を消す)、docs/spec/declarations.mdの「`extern`」(120、122、123行。コールバックの結果の規則: `par`は各子の結果を組に一度入れるか、子がpanicしたら一度手放す。子は`Lin`を捕まえてよい)、docs/future/multicore.md (38、350、360-362行。子の中の`try_panic`の代わりに境界の規則)
- 任せること: snapshotの受け入れ (範囲の中で)
- 完了の条件:
  - 共通の門
  - docs/implementation/testing.md:933のparのUIのコマンド → N = 1、2、8で失敗0
  - `cargo nextest run -p eml_cli -p eml_core_ir -p eml_hir` → 失敗0
  - `cargo nextest run -j 1` → 列挙した集め役のほかに1 sを超えるテストがない
  - 性能の門 (release、devShell): `EML_WORKERS=1 target/release/eml run bench/pfib.em 30`と`EML_WORKERS=1 target/release/eml run --load-only bench/pfib.em 30`を`valgrind --tool=cachegrind --cache-sim=no --branch-sim=no`で流し、Irの差 ÷ 1,346,268 → 1,900以下 (見込みは約1,700)。超えたら止め、callgrindの内訳を添えて報告する (Q-2)

### T-6: std: `compute`から`try_panic`を外す

- 目的: D-4
- 対象: `std/Async.em` (`compute`と2つのexternのシグネチャ)
- 作業: D-4のとおり
- TDD: `tests/ui/run/async/compute_panic_caught.em`は変えずに通る。捕まえない仕事のpanicを覆うテストがなければ、`tests/ui/run-fail/async/compute_panic_fails_task.em` (タスクが`Panicked`で終わり、runは実行時エラーで終わる) を足す。`ui::run_counts`のsnapshotは機械的に追随する
- 期待値の変更: E-5
- 文書: docs/spec/stdlib.mdの「`compute`」(`take_job`がpanicを上げる)
- 任せること: なし
- 完了の条件:
  - 共通の門
  - `EML_UI_FILTER=/async/compute cargo nextest run -p eml_cli --test integration -E 'test(ui::)'` → 失敗0
  - `cargo nextest run -p eml_hir -p eml_core_ir` → 失敗0

### T-7: std: `par`はexternそのもの

- 目的: D-3の最後の形にする
- 対象: `std/Par.em`、`crates/eml_extern/src/lib.rs`、translateとverifierの文、テスト
- 作業: `pub extern par : (Unit -> <Panic> a) -> (Unit -> <Panic> b) -> <Panic> (a, b)`。`fork_join`を消し、行の名前を`Std.Par.par`にする
- 成否の変更: 7.10の2
- 期待値の変更: E-4b
- 文書: docs/spec/core-ir.mdの「`par` の呼び出し」(358-363行。`Std.Par.par`は、ユーザーのコードが呼ぶ公開のextern)、docs/spec/native.mdの451行 (閉包を取るstdのextern)、docs/spec/lir.mdの「verifier」(880行。拒む文が`Std.Par.par`を名指す)、docs/spec/declarations.mdの120-123行の名前、docs/spec/stdlib.mdの「`Std.Par`」
- 任せること: なし
- 完了の条件:
  - 共通の門
  - `cargo nextest run` → 失敗0
  - T-5の性能の門 → 1,900以下 (見込みは約1,660)、T-5の値を超えない

### T-8: 計測

- 目的: 変えた規則を根拠にする数を取り直す
- 作業: docs/implementation/benchmarks.mdの「`par`の計測」を、その節の方法で測り直す。カットオフ2の`pfib 30`の実時間 (N = 1、2、4、8) とIr、大きさ40でカットオフ20の伸び、3つのエントリの割合とlockの行、ネスト1段あたりのバイト数である。その節の数を入れ替え、1252-1256行の所見を書き直し、docs/spec/stdlib.mdの1段あたりのバイト数と塊の最大の数を直す。2つの読みと「当たる/当たらない」をdocs/future/roadmap.md 346-352行に書く (D-5)
- 任せること: なし
- 完了の条件:
  - 節の数がすべてこのコミットのバイナリから出ている
  - `rg -n "try_panic" docs/implementation/benchmarks.md` → forkの費用を包みで説明する行がない

### T-9: `Close par-direct`

- 作業: docs/future/roadmap.mdの「進め方」の閉じる手順に従う
  - `bench/scripts.sh`を流し、範囲を外れた行があれば先に`Resize bench rows`のコミットを作る。次に`bench/run.sh`、`bench/heap.sh`、`bench/scripts.sh`を流し、docs/implementation/benchmarks.mdの「今の数値」の表を入れ替える
  - docs/implementation/status.md (150-154行。「全域」を消し、捕まえない子のpanicの位置を書く)
  - docs/future/roadmap.md: `par-direct`の項目 (36行) を消し、457行の「子は全域なので」を直す
  - docs/implementation/architecture.md: `fork_join`、`exit`のフィールド、`at_boundary`を名指す所
  - docs/overview.mdとdocs/README.mdは、変わった所だけ直す
  - この計画のファイルを消す
  - D-5の条件に当たったら、ユーザーに報告する
- 完了の条件:
  - `rg -n "fork_join|全域" docs/ std/ crates/ --glob '!docs/reports/**'` → 今の設計を説明する行がない
  - `cargo nextest run` → 失敗0。Linuxで`cargo nextest run --profile timing -j 1` → SLOWの失敗なし

### 7.10 テストの変更 (種類ごと)

成否の変更:

1. `eml_native`の`par::the_sequence_has_no_unwind_point`を消し、`par::the_sequence_checks_the_fault_word_once_after_the_join`に替える (T-2)。理由: `par`は巻き戻しの地点になる
   - 同じ理由で、`eml_lir`の`unwind::par_is_not_a_point`を`unwind::par_is_a_point_with_no_landing`に替える (T-2)
2. `eml_core_ir`の`translate::a_saturated_fork_join_is_a_par_call`を、`Par.par`を呼ぶユーザーの関数で確かめる`translate::a_saturated_par_is_a_par_call`に替える (T-7)。理由: 実体`Std.Par.par@[..]`がなくなる
3. `eml_runtime`の`tests/services.rs`の`fatal::a_parked_panic_reports_its_text`を、捕まえない`Panic`で`eml_rt_failed`が`RAISE_BOTTOM`を返し、メッセージの語を残したまま底までの中断を始めることを確かめるテストに書き直す (T-3)。入れ子の`eml_enter`の補助`raise_inside`は消す。理由: 捕まえない`Panic`は上げた所で致命的な道に入らなくなり、`eml_enter`が`Err(FATAL_RECORDED)`を返さない。文と位置 (`panicked: oh no`と`dir/file.em:3:16`) は、同じテストが根の項の底 (`exec::returned`) の作る誤りで確かめる
4. `eml_hir`の`externs::every_extern_function_is_declared_once_in_std`が課す「内側の矢印のrowは空」の規則を緩め、純粋さ`Panics`の行の、持たないコールバックは`Panic`だけのrowを持ってよいとする (T-5)。T-6で、`Pure`でないすべての行に広げる (`fork_job`は`Effectful`である)。理由: `par`の子は`<Panic>`を持ち、子のpanicは子の底が運ぶ

期待値の変更 (範囲):

- E-2 (T-5) 捕まえない子のpanicの位置: `integration__ui__run_fail@par__uncaught_child_panic.em.snap` (`<std>/Par.em:18:21`から、テストのファイルの11行の`1 / 0`へ)、`integration__repl__transcripts@par__recover.repl.snap` (`<std>/Par.em:19:21`から、入力の失敗した式へ)。テストのファイルの頭のコメントも直す
- E-3 (T-5) forkするプログラムの`RunStats`と操作の数のsnapshot: `crates/eml_cli/tests/bench.rs` (`pfib`、`pfib_coarse`、`par_tree`、`par_map*`、`par_reduce`、`par_tabulate_*`、1886行の辺りの操作の数)、`run/par/`の`--stats`の出力、`cli.rs`の`stats-four`。数は同じか減るだけである。`pfib`の大きさ20のallocationsは、少なくとも2 × 10945減る
- E-4a (T-2) siteの行とpurity: siteの行を並べる出どころのテスト (`par`の文が1行持つ)、`eml_native`の`tests/rows.rs`、`eml_core_ir`のexternのテスト (`fork_join`の行のpurity)、文を挙げるなら`lowering::faulting_extern_positions`の出力、`crates/eml_cli/tests/bench.rs`の`bench::unwind_points` (T-2では`par`の文ごとに地点が1つ増える。T-5とT-7ではstdの包みが変わるので、行によって増えも減りもする)
- E-4b (T-7) 名前: `Std.Par.fork_join`か実体`par@[..]`を含む段の出力と文 (`verify`の拒む文、`crates/eml_core_ir/tests/externs.rs:621`のKindの表の行、translateのsnapshot)。消えた包みの呼び出しが`RunStats`に出るなら、E-3と同じ向きの規則で。ただし、割り当てが再利用に替わった分だけ`reuses`は増えてよい (`allocations`と`reuses`の和は増えない)
- E-5 (T-6) `compute_*`のUIのテストと、`compute`を使うasyncのbenchの行の`RunStats`: 同じ向きの規則
- E-6 (T-2) `par`の列を含むCLIFとLIRのsnapshot: 失敗の確かめ1つと冷えたブロック1つが増える
- E-7 (T-3) タスクの外の捕まえない`Panic`で終わる失敗のrun: フレームの解放が見える所 (デストラクタの出力と誤りの順番、失敗したrunが統計を出すときの`unwound_frames`とRCの数、誤りの後のREPLのtranscriptのヒープの数)。失敗するworkerが1つのrunでは、誤りの文、位置、終了コード、stderrの中身は変わらない。変わったら欠陥である。2つのworkerが失敗するテストでは、報告する誤りが他方になりうる。そのテストは「2つのどちらか」を確かめていなければならない (docs/implementation/testing.md:60)。1つの誤りを確かめるテストがあったら、変える前に成否の変更としてこの計画に足す
- E-8 (T-4) 記録と子のpanicの運び方 (D-15):
  - `eml_native`の`par::the_sequence_checks_the_fault_word_once_after_the_join`のCLIFのsnapshotで、記録の領域が`explicit_slot 32`から`explicit_slot 56`になる (`PAR_RECORD_BYTES`が56になる)
  - `eml_native`の`session::a_par_after_a_child_error_reads_the_roots_again`の入力`FAIL_IN_A_CHILD`で、右の子の誤りを0での割り算から深さの上限に替え、期待する文が``the call depth limit is exceeded in `deeper` ``になる。子の`Panic`はもうrunを終えないので、forkを開いたまま子の中でrunを終える誤り (G-7) に替えて、テストの目的 (その後の回復) を保つ

機械的な追随 (合意は要らない): 今ある呼び出し側の`End::Value(..)`、コードと単体テストの`exit` → `bottom`、`At` → `CodeAt`、コメントの直し。

## 8. 順序

```
T-1 ─┐
T-2 ─┼─ T-4 ─┬─ T-5 ── T-7 ─┬─ T-8 ── T-9
T-3 ─┘       └─ T-6 ────────┘
```

コミットはT-1からT-9の順に積む。T-1、T-2、T-3は互いに依存しない。

## 9. 検証

- 基準 (最初の変更の前、afcbfe88で): `cargo test --workspace -q` → 失敗0。`cargo clippy --all-targets -- -D warnings` → 警告0。T-4の+2%の守りのために、T-2の前のコミットのバイナリを残しておく
- 全体の検証 (すべての単位の後):
  - `cargo nextest run` → 失敗0
  - docs/implementation/testing.md:933のparのUIのコマンド → N = 1、2、8で失敗0
  - T-7の性能の門 → 1,900命令/fork以下
  - `rg -n "try_panic" std/Par.em` → 出力なし
- ユーザーの手での確認: なし。macOSとWindowsでの計測は、この段では求めない

## 10. 未決の項目

| ID | 項目 | 影響 | 決め方 | 決まらないときの既定 |
|---|---|---|---|---|
| Q-1 | `Ctx::exit_abort`の名前を変えるか | `eml_heap`の門 | 変えるなら、`cargo verus verify -p eml_heap`、verusfmt、`bench/heap-gate.sh`を通す別の最初の単位にする | 変えない。docsでは「底までの中断」と書く |
| Q-2 | 測った費用が1,900命令/forkを超える | T-5、T-7 | 実装者がcallgrindの内訳で報告し、ユーザーが決める | T-5かT-7で止めて報告する。仕組みを足さない |
| Q-3 | `rows!`のマクロが、`park`したままの`Ok`を拒む | T-4 | 実装者が確かめる | D-17の代わりの形 (`Err(RunFault::Extern(Fault::Engine))`) |
| Q-4 | E-7で誤りの文か位置が変わる | T-3 | - | T-3の欠陥として直す。期待値の変更にしない |
| Q-5 | 捕まえない`IO`の失敗と、stdのタスクの包みを底の規則に乗せる | 後の段 | ユーザーが後の段で決める | この段では入れない |

## 付録: レビューで変わったこと

蒸し返さないために要る分だけを書く。

- 最初の案は「子の中か」を`Running::Job`か`forks > 0`で見分けた → レビューで不変条件の弱さを指摘され、文脈を見ない1つの規則 (D-1) に替えた。底のevidenceを置く案は、`eml_heap`を変えるか子ごとに割り当てるので却下した
- 最初の案は、捕まえない子のpanicの位置を`par`の呼び出しにした → 後で変えると`End`と記録の形をまた変えることになるので、最初に上がった位置を運ぶ (G-5)
- 根とタスクの底でフレームを解放してから記録することについて、意図を問われた → 意図どおりとした (D-14)。`exit`と捕まえた`Panic`と同じ規則で、デストラクタは今も捕まえない実行時エラーで走るものと同じである。根とタスクだけ致命的な切り方を残すには、上げる側に文脈の確かめが要る
- 巻き戻しの間の2つ目の失敗 → 起きないと判定した (S-1)。加えて、`yielding() == 0`をどのビルドでも確かめる
- 単位の並べ方 → 各単位が単独で通るように分けた (T-1〜T-7)。T-3の仮の腕の形を決め、`par`の文のsiteの行とpurityのsnapshotをT-2に移した
- `debug_assert_eq!(l, Word::UNIT)`は、子が`eml$apply$1`を通り`tobj`の語を返すので残す
