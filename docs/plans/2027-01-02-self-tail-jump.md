# self-tail-jump: 自分への末尾呼び出しを関数の中の`jump`に下ろす

- 作成: 2027-01-02。置く先は`docs/plans/2027-01-02-self-tail-jump.md`。段の最初のコミットで入れ、Closeで消す
- 基にするコミット: 9cce63ab9 (main)。以下「main」はこれを指す。枝は`plan/self-tail-jump`
- 側: stage 0。優先: (2)。bump: なし。裁定: 2027-01-02に受けた (条件付きの「進めてよい」)。条件はこの計画にすべて入れた (7節)
- 承認: 利用者が2027-01-02に承認した。深さの上限の間際の違い (1節)、`volatile`の加わる76行 (4節)、`cat_fuse_chain`の読み込みの+6% (7節) を含む。mainへのmergeは別に尋ねる
- 試作: `S1-prototype-r3.diff` (この計画と同じディレクトリ)。mainへの差分で、T1からT6とT8からT11、変わるスナップショットを含む。コードとテストはそのまま写せるが、`safepoint.rs`の今のコメントは落ちているので、単位3の2のとおりに残す。T7と、ほかのコメントと文書の直しは入っていない。木は`~/.cache/eml-stj-v2`のコミット902d5d295
- 単位のコミットの上限: 計画とCloseを除いて5。超えるときは止まらずに上げる
- 印: [V]は計画の作成者が動かすか読んで確かめたこと。[R]は`LOOP-response-r1.md`の報告にあること。[S]はレビュー (`S1-review-1.md`) が動かして確かめたこと。[I]は推論

## 1. 目標と完了の条件
自分を直接呼ぶ末尾呼び出しが、1周ごとにフレームを片付けて作り直すのをやめ、関数の中の`jump`になる。LIRは`tail call`のままで、変えない。

完了は、次がすべて成り立つことである。
1. 既存のテストが、4節の「期待値の変更」の範囲のほかは、期待値を変えずに通る (試作で通った [V])
2. 4節の新しいテストが通り、5節の変異をそれぞれのテストが落とす
3. 6節の門が通る
4. `RunStats`の`promotions`と、スケジュールによらない欄が、mainと同じである。例外は、深さの上限から実行系のサービスのフレーム1つ分の内まで積んだrunだけである (7節のQ1の(c))。スケジュールによる欄 (workerが2つ以上のときの`peak_objects`など) は比べない

### 前提とのずれ
「変えるのは`eml_native`と`docs/spec/native.md`だけ」は、振る舞いを変えるコードと規範の文については正しい。ほかに次を直す [V: 読んで確かめた]。
- コメントだけ: `eml_runtime/src/services.rs`、`eml_steps/src/limit.rs`、`eml_native/tests/placement.rs`、`eml_jit/tests/common/native.rs`
- 規範の文の言い回し: `docs/spec/lir.md`の1229行
- 文書: `docs/future/native.md`、`docs/future/roadmap.md`、`docs/implementation/`の`benchmarks.md`、`testing.md`、`architecture.md`
- テスト: `eml_jit/tests/`、`eml_aot/tests/clif.rs`のスナップショット1つと、`eml_cli/tests/depth/shapes/`の行1つ

**利用者に見える違い**: スタックを深さの上限の間際まで積んだループは、mainでは「the call depth limit is exceeded」で止まり、この段の後は成功することがある (7節のQ1)。上限の値は変わらない。フレームの大きさはコードの作り方で決まるので、上限までに積める段の数は、どのコード生成の変更でも少し動く [I]。

`eml_heap`は触らない (コメントも。触ると専用の門がかかる)。`CLAUDE.md`も変えない。

## 2. 決めたこと
### D1. 形
対象は、`TermKind::TailCall(Call::Direct(c, _))`で`callees.id(c) == self.id`であるものを1つでも持つ関数 (以下「ループの関数」) である。EPの補助の関数も含む。ほかの関数のCLIFは、単位1の`volatile`の印のほかは1バイトも変えない。互いに呼び合う末尾呼び出し、`apply`、節の呼び出しの末尾呼び出しは`return_call`と`return_call_indirect`のままである。

```
entry(ctx, p...):   sp < stack_limit          → brif slow, head(p...)
slow (cold):        eml$raise(ctx, self, ENTRY_AT) → brif leave, head(p...)
                    失敗を起こさない入口では eml_rt_safepoint(ctx, self); jump head(p...)
leave (cold):       入口の引数pを手放して関数の終わりへ
head(p'...):        時計を1減らしてストア          → brif poll, stop
stop:               止める語                    → brif poll, body
poll (cold):        eml_rt_safepoint(ctx, self); jump body
body:               LIRの入口のブロック。以後、引数はp'を読む
自分への末尾呼び出し:  jump head(引数)
```

- スタックは入口で1回だけ確かめる。フレームは周の間に大きさも位置も変わらない
- 時計と止める語は、頭で、入るときに1回、回るたびに1回確かめる。数える回数の合計は今と同じである。例外は、入口で深さの上限の失敗を上げて戻るときで、頭に着かないので数えない。昇格前のforkがある間の類は`Stops`で、そういう入口はrunを止めるので、違いは見えない
- `poll`は失敗を起こさない (`Site::Defers`)。だから巻き戻しの地点も後始末も持たない
- `jump`は、末尾呼び出しの文の出どころと役割`Call`に置く。入口と頭の安全点は、入口の安全点と同じ`At::unplaced(ScopeId::ROOT)`と役割`Check`に置く
- 引数は、呼ぶ先の引数のReprで作る (今の`return_call`と同じ補助を使う)

### D2. 変数の表
入口の冷たい側 (`slow`と`leave`) を出し終えた後で、`rebind_params(head)`が、引数の変数の表の値を`head`の引数に置き換える。1度束縛した変数を束縛し直すのはここだけで、`FnLower::bind`のpanicはそのまま残す。入口の値を読むのは、先に出し終えた`leave`だけである。だから本体と巻き戻しの鎖が読む値は、変数ごとに1つのままである。**順序を守ること**: `entry_slow`より先に束縛し直すと、後始末が`head`の引数を読み、支配の規則が崩れる (5節のM3が落とす)。

### D3. Craneliftのループの移動を切る
`abi::isa`のフラグに`("enable_licm", "false")`を足す。理由: CLIFに後ろ向きの辺ができると、CraneliftのLICMが、ループの中の引数のない命令を`head`の前へ出す。整数と浮動小数の定数は、Craneliftが使う所で作り直すので害がない。アドレス (`symbol_value`と`func_addr`) には作り直す規則がないので、周の間レジスタかスタックに残る。1つのループが違うアドレスをたくさん持つと、regalloc2の仕事が大きさの2乗を超えて伸びる。整数の定数だけの同じ形は、LICMを付けても伸びない (1,000の腕で、mainの1,075 Mに対し1,064 M [S])。

読み込みの命令の数とRSS [V]。プログラムは、腕ごとに違う文字列の定数を積んで自分を呼ぶ`match`である (4節のT7の形)。

| 腕 | main | LICMあり | LICMなし (採用) |
|---:|---:|---:|---:|
| 500 | 552 M、36 MiB | 1,804 M、66 MiB | 554 M、36 MiB |
| 1,000 | 1,123 M、55 MiB | 9,179 M、181 MiB | 1,121 M、56 MiB |
| 2,000 | 2,389 M、95 MiB | 63,704 M、595 MiB | 2,353 M、96 MiB |

ほかの関数にはCLIFのループがないので、フラグはそのコードを変えない。`nbody`、`rbtree`、`std_map`では、ループを持たない関数の機械語がどれも同じだった [S]。

**切る代償** (`bench/`の59行の実行の分。LICMを付けたときを、切ったときと比べた [S]):
- 切って損をする行 (付ければ減る): `spectral_norm` 8.5% (28.01 M対25.64 M)、`vec_mut` 5.0%、`byte_loop`と`bytes_loop` 2.9%、`sieve_var` 2.5%、`std_list` 1.1%
- 切って得をする行 (付けると増える): `par_tabulate_float` 2.8%、`words_loop` 1.9%、`fannkuch_var`と`records` 1.8%、`uf_poly` 1.3%、`uf`と`records_wide` 1.0%
- 損をする行も、mainよりは速い (`spectral_norm`はmainの39.37 M)

フラグはISAに1つで、関数ごとには選べない。だからこの段では切る。取り戻す道は9節の後に回す項目にある。

切るのはコンパイルの時間のためで、安全のためではない。`eml_native`が出すロードは、どれも`readonly`も`can_move`も持たないので、LICMを付けても切っても、Craneliftはロードを見張りより前へ動かさない。2つの印を付けない規則は、LICMの値によらない。`readonly`のロードは、ストアや呼び出しをまたいで前のロードの値に置き換わる。2つがそろったロードは、使う所まで遅れ、LICMを付ければ見張りより前へも動く。emlは物体を解放して番地を使い直すので、どちらも正しくない。

### D4. `hoist`の根を増やす
`hoist::hoist(func, roots: &[Block])`とする。`roots`は、ループの関数では`[entry, head]`、ほかのプログラムの関数では`[entry]`、補助の関数では空である。純粋な命令を、どの引数も定義してある最も浅い根へ移す。すでにその根か、それより浅い根にある命令は動かさない。`Placed.hoists: bool`は`roots: Vec<Block>`に替え、`function::lower`が根を返す。

理由: 本体の値はどれも`head`の引数に依るので、入口だけを根にすると、長い本体で何も移らず、「入りのブロックへの移動」が防いでいたGVNの費用が戻る。本体に`acc + x*c`を2,000個並べたループの読み込みは、mainの905 Mに対し、`head`を根にしないと975 M (+7.8%)、根にすると919 M (+1.6%) だった [V]。

### D5. LOOPの案からの違い
LOOPのN案は、入口に今の安全点を全部残し、回る辺に共有のブロックを置いた。それも試した。読み込みは+2.3%から+2.8%で [V]、その案の上限+2%を超えた。D1の形は、ほとんどの行で+1%以内に収まる。時計と止める語の確かめが1か所だけになり、`mem::tick`の呼び出しの所も1つのままである。代わりに、いちばん小さいループの1周は数命令多い (`bench/loop.em`の実行の分は11.05 Mに対し12.06 M。mainは21.05 M) [V]。

### D6. 止める語のロードに`volatile`を付ける
`mem::stop_bits`が語を読むロードを`MemFlagsData::trusted().with_volatile(true)`にする。語へのポインタ (`CTX_STOP`) のロードは変えない。語はほかのスレッドが書くので、Craneliftの印でそのことを言う。Cranelift 0.138.1は、この印のあるロードを消さず、ほかの読みとまとめない。入口の安全点とループの頭の両方に効く。印を付けても機械語は変わらない: `loop`、`sum_loop`、`nbody`、`spectral_norm`のロードで作る関数は、どれも印のないときと同じだった [V]。

## 3. 振る舞い
| 事柄 | 決めたこと |
|---|---|
| 割り込み、止める語 | 周ごとに頭で読む。確保も関数の呼び出しもしないループも、次の周で止まる。誤りは今と同じ``interrupted in `f` ``で、位置を持たない。止める語のロードは`volatile`なので、どの周もその語を読み直す (D6)。呼び出しのないループでこれを見るのは、T8と、`workers.rs`の`an_interrupt_ends_a_run_with_idle_workers`と`an_interrupt_stops_a_child_on_another_worker`、`cli.rs`の`an_interrupt_stops_a_par_program_with_130`である。T2の本体は呼び出しを持つので、次の周で止まることだけを固定する |
| `BEAT`と昇格 | 時計が数える回数も、拍の打たれる回目も今と同じ。だから昇格の集合と`RunStats.promotions`は変わらない [V: `par.rs`の`latent`が変えずに通る]。拍は`eml$raise`でなく`eml_rt_safepoint`を通るが、判断のコードは同じ`decide`である |
| `eml_rt_safepoint`の前提 | 頭での`ctx`の状態 (`evv`、`yielding`、fault、jmp) は、今、自分への`return_call`が入口に入り直すときの状態と同じである [I]。yieldの途中なら、今と同じく拍を見送る |
| 上限とスタック | 入口で1回。ループの関数のフレームは1つで、周ではスタックが増えない。違いは7節のQ1とQ2 |
| メモリの上限 | 止める語で届くので、割り込みと同じく次の周の頭で止まる。確保するループも、ほかのworkerが上限を超えたときの確保しないループも止まる [V: `calls.rs`の`a_growing_heap_hits_the_memory_limit`とT8] |
| 取り消し | 止める語を使わない。待たないループは取り消されても最後の周まで回り、次の待ちで`Cancelled`を投げる。今と同じである [V: T9をmainと試作で流し、同じ出力だった] |
| 巻き戻し | 周の中で所有する値は、今の鎖がそのまま手放す。途中の周の失敗は、その周の引数を手放す [V: T11]。頭は巻き戻しの地点を持たない。止まるときは今と同じくヒープごと捨てる |
| 明示的なスタックの枠 (`par`の記録、`out`) | 周ごとに同じ枠を使い直す。`par`はLIRの1つの文で、その中で`eml_rt_fork`から`eml_rt_join`までを終える。末尾呼び出しはブロックの終端なので、生きた記録を上書きしない [V: T10。Q3] |
| バックトレース | ループの関数のフレームは1つで、今と同じ (末尾呼び出しはもともとフレームを残さない) |
| 出どころの表 | `jump`は呼び出しの地点を持たないので、末尾呼び出しの行から入る先なしの呼び出しが1つ減る。点の種類と役割は増えない。`poll`の呼び出しは`Callee::Entry("eml_rt_safepoint")`である |
| デバッグモード | 同じ下ろしに監査が付くだけ。別の形を作らない |
| プロファイラ | 形式は変わらない。ループの関数の前置きと後始末 (行のないオフセット) と`call`の採取が減る。文書に割合の約束はないので、直す文はない |
| REPL | 対象かどうかは、関数自身のLIRだけで決まる。「同じ名前、同じコード」は保たれる。自分を呼ぶ関数を入力し直したときは、新しい関数が自分へ跳ぶ。今の`return_call`も同じ関数へ行く |
| AOT | 下ろしもフラグも同じ。別の作業はない |

## 4. テスト
**成否の変更**: なし。**期待値の変更** (範囲): 安全点を持つCLIFのスナップショットで、止める語のロードの行に`volatile`が加わる。`v8 = load.i32 notrap aligned v7`が`v8 = load.i32 notrap aligned volatile v7`になる。試作では76行で、`eml_jit`の`clif.rs`が41、`guarded.rs`が24、`cell.rs`が5、`atomic.rs`が4、`par.rs`が1、`eml_aot`の`clif.rs`が1である。差はこの1語だけである [V]。ほかの期待値は変わらない。この範囲の外が変わったら、止まって報告する (8節)。**機械的な追随**: `hoist.rs`の単体テストの呼び出しを`hoist(&mut func, &[entry])`にする。

新しいテスト。T7のほかは試作にあり、どれも通る。T2、T3、T4、T8、T9、T10、T11は、今の下ろしでも通る。T1とT5は落ちる [V]。

| | 場所と名前 | 固定すること |
|---|---|---|
| T1 | `eml_jit/tests/clif.rs` `a_self_tail_call_jumps_to_the_head` | D1の形のCLIF。`return_call`を含まない。スナップショットは2つで、2つ目は失敗を起こさない入口の形 (EPの補助の関数`mask$`) である。`slow`は`eml_rt_safepoint`を呼んで頭へ進み、`leave`がない。2つの道で回る形はT3が持つ |
| T2 | `machine.rs` `fatal::an_interrupt_in_a_loop_stops_it_at_the_next_round` | 3周で終わるループの1周目の`println`でHostが割り込みを立てる。``interrupted in `f` ``で終わり、出力は`3\n`だけ。両方のモード |
| T3 | `calls.rs` `a_loop_swaps_its_parameters_each_round` | 2つの自分への末尾呼び出しが、`int`と`float`の引数を入れ替える (`jump`の引数が同時に代入される) |
| T4 | `tasks.rs` `a_loop_that_hits_the_depth_limit_at_its_entry_releases_its_arguments` | ループの関数の入口が`ResourceLimit`を上げ、引数を手放す (`leave`)。両方のモード、8 MiBのスタック |
| T5 | `origins.rs` `the_head_of_a_loop_is_check_and_its_round_is_the_tail_call` | 安全点の役割は`Check`、`jump`の位置の役割は`Call`で入る先なし |
| T6 | `hoist.rs` `a_value_of_the_head_moves_to_the_head` | 根`[entry, head]`で、`head`の引数に依る命令は`head`の終端の前へ、引数を持たない命令は`entry`の終端の前へ移る。動かないのは、`entry`にある命令と、`head`の引数に依る`head`の命令である。`head`にある引数のない命令は`entry`へ移る |
| T7 | 深さのコーパスの平らな形`loop_literals` (`shapes/flat.rs`と`shapes/mod.rs`) | 下のプログラム。`Shape { small: 512, growth: Some(Gated(2_048)), ..Shape::flat(...) }`。`small`は、2,048では1つの場合がdevで1.26秒かかり、1秒の規則を超えるので、512にする。D3のフラグを外すと`cat_loop_literals`が門で落ちる |
| T8 | `workers.rs` `the_memory_limit_of_another_worker_stops_a_loop_without_calls` | 左の子は確保も呼び出しもせずに回り続け、worker 1が取った右の子がヒープの上限を超える。runは「the memory limit is exceeded」で終わる。両方のモード |
| T9 | `tasks.rs` `a_cancelled_loop_stops_at_its_next_wait` | 取り消されたタスクの待たないループは最後の周まで回り、待ちを持つループは次の待ちで`Cancelled`になる |
| T10 | `par.rs` `latent::a_loop_that_forks_each_round_reuses_its_record` | 周ごとに`par`を持ち、2つの道で自分を呼ぶループ。昇格はworkerの数が1、2、4のどれでも10回で、出力も同じ |
| T11 | `raise.rs` `a_failure_in_a_later_round_releases_the_arguments_of_that_round` | 持つ引数2つを周ごとに新しい物体に置き換えるループが、5周目に失敗する。失敗は0の割り算、桁あふれ、呼び出し先の`panic`の3つで、それぞれ捕まえる場合と捕まえない場合がある。捕まえる場合は、2回続けて出力が合い、終わりのcensusに漏れがない。捕まえない場合は、誤りの文が合い、検査モードの監査が何も見つけない (censusは取らない)。両方のモード。`calls.rs`でなく`raise.rs`に置くのは、両方を比べる補助`agree_prints`と`agree_fails`がそこにあるからである |

T7の形 (`n`個の腕):
```
step : Int -> List String -> Int -> <IO, Panic> Int
step n out acc =
  if n == 0 then acc
  else match acc with
    | {3*i} -> step (n - 1) ("word{i}" :: out) (acc + {i % 5 + 1})
    | _ -> step (n - 1) out (acc % 7)

main : Unit -> <IO, Panic> Unit
main () = println (show (step 100 [] 1))
```
倍ごとの読み込みの比は、512、1,024、2,048で2.01と2.10、増分の比は2.19だった (門は2.3)。RSSの増分の比は、500、1,000、2,000で1.96だった (門は3.0) [V]。門を落とすときは、大きさを下げずに8節に従う。守りの大きさ (`GUARD`) で長すぎるなら、`many_arms`と同じく`small`と`guard`だけを下げてよい。

すでにあるテストで、変えずに通ることが完了の証拠になるもの: `par.rs`の`latent` (回るループの間の昇格。拍の回目は`a_beat_in_an_abort_promotes_nothing`が見る)、`workers.rs`の`an_interrupt_stops_a_child_on_another_worker`、`an_interrupt_ends_a_run_with_idle_workers`、`calls.rs`の`a_self_tail_call_runs_in_constant_stack`と`a_growing_heap_hits_the_memory_limit`、`io.rs`の`a_cancelled_fast_path_loop_stops_at_its_next_wait`、`signal.rs`、`cli.rs`の`an_interrupt_stops_a_par_program_with_130`。

## 5. 単位
どのコマンドもflakeのdevShellの中で、リポジトリのルートから流す。ほかの作業と並ぶときは、cargoのジョブを3つまでにする。手で流す`.em`は`timeout 20 prlimit --as=8000000000 -- <eml> run --workers 1 … <file.em>`で流す (workerごとに1 GiBを予約するので、workerの数を決めないとこの上限では始められない [V])。

### 単位0: 計画
この計画を`docs/plans/2027-01-02-self-tail-jump.md`に置き、7節の裁定を書き込んでコミットする。

### 単位1: `Mark the load of the stop word volatile`
- `mem.rs`の`stop_bits`: D6。コメントも試作のとおりに書き直す (ほかのスレッドが書く語なので`volatile`を付ける。Craneliftはこのロードを消さず、ほかの読みとまとめない。命令はどの対象でも普通のロードである)
- `native.md`の628行: 「そろった32ビットの普通のロードは`Relaxed`のロードと同じ命令である」を残し、ロードに`volatile`の印を付けることと、印が禁じることを足す
- スナップショットは`cargo insta test --accept -p eml_jit -p eml_aot`で直す。新しい期待値が`volatile`の1語のほかに違わないことを、差分で見る
- 確かめ:
  - `cargo test --workspace -q`が通る
  - releaseの`eml`で、`bench/loop.em`、`bench/sum_loop.em`、`bench/nbody.em`の`run --manifest none --workers 1`の命令の数 (cachegrind) がmainの±0.2%に入り、実行の分が同じである
- 外れたとき (ロードを比較に畳まなくなったとき): この単位を捨て、普通の`trusted`のロードのまま進み、数を報告する。そのときの根拠は、`readonly`を持たないロードをCraneliftが動かさず、周をまたいでまとめないことと、M1の表のテストである。試作では機械語が同じだったので、起きない見込みである

### 単位2: `Turn off loop-invariant motion and let hoist take its roots`
- `abi.rs`: D3のフラグとその理由のコメント。ロードに`readonly`と`can_move`を付けない規則がフラグの値によらないことも書く
- `hoist.rs`、`function.rs`、`mod.rs`: D4。この単位では、根はいつも`[entry]`か空である。T6を先に書く
- `native.md`: 110行 (フラグと、上の条件)、「入りのブロックへの移動」(506から514行) を根の規則に書き直す
- 確かめ:
  - `cargo test -p eml_native -q`と`cargo test -p eml_jit -q`が、期待値を変えずに通る
  - releaseの`eml`で、`bench/sum_loop.em`、`bench/nbody.em`の`run --load-only --manifest none --workers 1`の命令の数 (cachegrind) が、mainの±0.2%に入る

### 単位3: `Jump to the head of a function that tail-calls itself`
1. T1からT5とT8からT11を写す。今の下ろしで流し、T1とT5だけが落ちることを見る [V]
2. `safepoint.rs`: `clock_and_stop` (`mem::tick`のただ1つの呼び出し)、`safepoint_service`、`entry_slow`、`raises_at_entry`、`loop_safepoint`。`entry_safepoint`は同じ補助から組み、ブロックを作る順 (slow、leave、body、stop、stack) を保つ。今の冷たい側の定数と`RAISE_NONE`のコメントは、移した先に残す
3. `function.rs`: `head`、`loops()`、`rebind_params`。根に`head`を足す。`call.rs`: `arguments`と`jump`
4. T1のスナップショットをD1の図と読み合わせる
5. 変異を1つずつ入れて流し、戻す。コマンドは`INSTA_UPDATE=no timeout 60 cargo test -p eml_jit --test integration -- <テストの名前>`で、先に`--no-run`で組んでおく。M1とM4では、名前を1つずつ渡す。M1では、止まらないテストとヒープを食い続けるテストがあるので、`prlimit --as=8000000000 --`も付ける

| | 変異 | 落ちるべきテスト (試作で落ちた [V]) |
|---|---|---|
| M1 | 頭で止める語を読まない | T2、`a_growing_heap_hits_the_memory_limit`、T8 (確保の失敗で落ちる)。`an_interrupt_ends_a_run_with_idle_workers`と`an_interrupt_stops_a_child_on_another_worker`は時間切れになる |
| M2 | 頭で時計を数えない | `par::latent::`の5本 (T10を含む) |
| M3 | `rebind_params`を`entry_slow`より前に呼ぶ | T4ほか (Craneliftのverifier) |
| M4 | `fill_chains`の前に、引数の変数の表を入口の値に戻す (巻き戻しの鎖が最初の周の引数を手放す) | T11、T4、T1。T11は、捕まえる場合でプロセスごと落ちる (SIGILL)。捕まえる方の確かめを外して流すと、捕まえない場合も検査モードが`use of a freed object`を出して落ちる。プロセスが落ちるとほかのテストの結果が見えないので、名前を1つずつ渡す |

M1は、止める語を読むことを4本のテストが見ている証拠である。D6の印が付いても要る。

T9は、どの変異でも落ちない。取り消しが頭を通らないことを示すテストである。

6. 同じコミットで文を直す
   - `native.md`: 488行 (止まりに当たる所)、498行 (自分への直接の末尾呼び出しは、ループの頭への`jump`)、547から548行 (引数の変数だけは、入口の後始末の後に頭の引数に置き換わる。入口の後始末が読むのは入口の値)、570から586行 (頭と`jump`の役割。`jump`は呼び出しの地点でない)、「安全点」(624から640行。入口と頭の2つの形、632行の書き直し)、「時計」(644から652行)。646行の「ほかの確かめより先に時計を1減らす」は、ループの関数では、スタックの確かめの後の頭で数え、失敗を上げる入口では数えない、と直す
   - 「安全点」に足す: 頭は`stack_limit`を比べない。冷たいコードは`Defers`の地点の`eml_rt_safepoint`を呼ぶので、頭は上限の失敗を起こさず、後始末も持たない。サービスは今と同じく自分のフレームの中で測るので、`Stops`では、`stack_limit`からサービスのフレーム1つ分の内にある頭はrunを止める
   - 「タスクの上限」の`Aborting`の項 (664行) の後に足す: `real`と`hard`の間で回るループは、類が`Task`に戻っても、次に関数に入るまで回り続ける。フレームは伸びないので、`real`より下にあるのは、入口の確かめを通ったフレームだけである
   - 「時計」の節の初めに「入口」を定める: 関数に入ることと、自分への末尾呼び出しで頭に戻ることを、どちらも入口1回と数える。この定義は時計と止める語だけに当てる。深さの上限でいう入口は関数に入ることで、頭に戻ることは入らない。こうすれば`scheduler.md`、`stdlib.md`、`status.md`、`multicore.md`の「`BEAT`回の入口」は、どれも直さずに正しい。`lir.md`の1229行 (「左の子の中のどの関数の入口でも」forkは昇格しうる) は下ろしの前提を述べるので、ループの頭を指すように「どの入口でも ([ネイティブの実行系](native.md)の「時計」)」と直す
   - コメント: `mem.rs`の`tick`、`services.rs`の`eml_rt_safepoint`と`beat`と`decide`の前提 (「関数の入口かループの頭の状態」)、`limit.rs`の17行と43行 (`Defers`は、EPの補助の関数の入口、プログラムのエントリ、ループの頭)、`placement.rs`と`common/native.rs`の「入口の安全点」
   - `testing.md`の335行 (時計のストアは「入口かループの頭の安全点」の1つ) と、T2、T4、T8、T9、T10、T11の説明、`architecture.md`の`lower/`の項 (`safepoint.rs`と`hoist.rs`)
7. 確かめ: `cargo test --workspace -q`が通る。`git diff`に、T1のほかのスナップショットの変更がない (単位1の`volatile`は前のコミットにある)。`limit.rs`のコメントは`verus!`の中にあるので、`cargo verus verify -p eml_steps`と``verusfmt --verus-only --check $(git ls-files 'crates/eml_steps/src/*.rs')``も通す

### 単位4: `Watch the load of a loop with many literals`
T7を足す。`bash bench/compile.sh --only '^cat_loop_literals$'`が0で終わる。`cargo test -p eml_cli --test integration -- depth::`が通る。守りの大きさは`cargo nextest run -p eml_cli --release --run-ignored only -E 'test(/^depth::/) & test(/loop_literals/)'`で流す。`abi.rs`のフラグを`true`にすると同じコマンドが1で終わることを見て、戻す。

### Close
6節の門の後、roadmapの「進め方」の順に1つのコミットにする。消すのはこの計画だけである。
- `docs/future/native.md`の61行 (ループの後ろ向きの辺の安全点は、もう入っている) と82行 (`return_call`でなくループの頭)
- `docs/future/roadmap.md`の394から399行と745行 (「機械語ではすでにループである」を「下ろしが関数の中のループにする」に直す)。mainのroadmapには、この段の項目がまだない。項目は枝`plan/heap-regions`が足す (53行) [V]。この段が先にmergeされるときは、`heap-regions`の枝で項目と3節の前提の名前を消してもらうよう、mergeのメッセージに書く。後ならこの段のCloseで消す
- `benchmarks.md`の所見のうち、1995、2007、2051行のループの命令の数を測り直す

## 6. 計測と門
Closeの前に、コードの最後のコミットで流す。

| コマンド | 求めること |
|---|---|
| `cargo test --workspace -q`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` | 通る |
| `cargo test --config .cargo/prof.toml --target-dir target/prof -p eml_prof -p eml_sched -p eml_runtime -p eml_native -p eml_jit -p eml_cli -p eml_test_support -q` | 通る |
| `cargo nextest run -j 1` | 通る。新しいテストは、単独でどれも1秒以内 |
| `cargo verus verify -p eml_steps -- --time-expanded --output-json > cost.json`の後に`python3 nix/verus-cost.py cost.json`と、`verusfmt`の検査 (単位3の7) | 通る |
| `cargo nextest run -p eml_cli --test integration --run-ignored only -E 'test(=bench::origins_do_not_change_the_code)'` | 通る (出どころの表がコードを変えない) |
| `cargo run --profile fuzz -p eml_fuzz -- run --seed 1 --seconds 600` | 0で終わる |
| `bash nix/recursion.sh --check`、`bash nix/crate-graph.sh --check` | 0で終わる |
| `bash bench/run-gate.sh 9cce63ab9` (`pfib_cos`か`nbody`が落ちたときだけ、下の選択肢を付ける) | 0で終わる |
| `bash bench/compile.sh` | 0で終わる。表を入れ替える |
| `bash bench/compiler.sh` | 0で終わる。表を入れ替える |
| `bash nix/runtime.sh`の後に`cargo nextest run -p eml_cli --run-ignored only --no-tests fail -E 'test(/^aot::/)'` | 通る |
| `bash bench/aot.sh` | 0で終わる。表と、組んだアプリの大きさの表を入れ替える |
| `bash bench/scripts.sh`、`bash bench/run.sh` | 表を入れ替える。次の大きな段の基準になる。`bench/heap.sh`は`eml_heap`が変わらないので流さない |
| CIの4つの対象 | 緑。aarch64、macOS、Windowsはここでだけ確かめる |

期待する数 [V: 別の木で組んだ`eml-v5`とmainを1回ずつ、`bench/`の59行。同じ木で組む門の数は下]:
- 実行の分: 中央値で-14%。大きいものは`loop`、`sum_loop`、`state_loop`などの-43%。増える行は`pfib_cos` (+2.5%。下)、`pfib` (+0.2%)、`empty` (下) だけ
- ロード: ほとんどが+0.1%から+0.9%。最大は`fannkuch_var`の+1.13%と`std_list`の+1.03%
- プロセス全体: -19%から+0.6%。+0.5%に近いか超えるのは2行だけで、どちらも門の下では+0.5%に届かなかった
  - `nbody`: +0.50%。実行の分は-3.6%、ロードは+0.79%。門で落ちたときは`--run-share 'nbody=1.8'`を付ける。上限は測ったロードの増加より1ポイント高い値である
  - `pfib_cos`: +0.60%。この行に自分への末尾呼び出しはない。下の手順で決める
- `empty`の実行の分は数万命令動く。アロケータの揺れで、仕事の差ではない

**`pfib_cos`が門で落ちたときの手順** (`benchmarks.md`の「命令の数の測り方」の配置の差の条件に当てる)。落ちなければ何もしない。別の木で組んだ2つのバイナリでは+0.60%だったが、門が同じ木で組むと+0.07%だった [V]。つまり、差は組み方しだいで現れたり消えたりする。落ちたときは、門が組む2つのコミットを同じ木で組んで比べる。
1. それぞれをふつうのreleaseで組み、`run --manifest none --workers 1 bench/pfib_cos.em`をcallgrindで流す。`Heap::transfer_back`と`heap::transfer::transfer_walk`の自分の命令の数を足し、2つの側の差を`<純増>`とする。`transfer_walk`は片方の側で呼び手に畳まれるので、2つの関数の和で比べる。1つだけの数 (569,140) を使わない
2. 2つの側で、この道に入った回数が同じことを見る (`transfer_back`が`transfer_walk`を呼ぶ回数と、畳まれた側の呼び手の回数。どちらも10,945 [S])
3. それぞれを`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`で、別のtargetに組み、同じプログラムのプロセス全体の命令の数を比べる。差が+0.5%以内に消えれば、規則の「別の裏付け」になる (レビューの測りでは+0.15% [S])
4. 3つがそろえば`--displaced 'pfib_cos=<純増>'`で門を流す。`<純増>`はその組み方で測った値だけを使う。レビューが別の組み方で測った+503,093 [S] は使わない。試作の門に渡したら、測った差 (+69,383) より大きく、引きすぎになった [V]
5. 単位を1つにしても差が+0.5%を超えて残るか、`<純増>`がBASEの1.0%を超えるか、回数が違えば、仕事の差である。止まって報告する

試作での門の結果 [V]:
- `bench/compile.sh`は0で終わった。ロードを測った113の行のうち、`benchmarks.md`の表 (04ccdb2) よりロードが+1.5%を超えて増えたのは`cat_fuse_chain`だけで、3つの大きさとも+6.0%である。小さなループの関数だけを`n`個並べた形なので、ループの関数1つ分の頭の費用がそのまま出る。倍ごとの比は1.98で、伸びは線形のままである。利用者が受け入れた (7節)
- `bench/compiler.sh`は0で終わった。実行の分は、1,600単位で表より`compiler` -5.3%、`compiler_eff` -5.1%、`compiler_par` -5.0%。スタックは36、36、44 KiBで変わらない
- どれも`volatile`を付ける前の試作 (dae0f3fd1か、その前の木) で流した。付けた後の機械語は同じなので (D6)、流し直していない
- `bench/run-gate.sh`は0で終わった (1組)。引く前の差は59行とも+0.5%以下で、最大は`nbody`の+0.31%、次は`par_tabulate_float`の+0.25%、`pfib_cos`は+0.07%。だから、選択肢なしでも通る数である。流したときは`--displaced 'pfib_cos=503093' --run-share 'nbody=1.8'`を付けていた

`RunStats`がmainと同じことは、`tests/`のスナップショットと`par.rs`が確かめる。レビューは、`par`を入れ子にしたループ (`promotions=10720`) と、値を持ったまま途中の周から巻き戻るループで、workerの数が1と4のときに同じであることを見た [S]。

## 7. 裁定
強い助言者が、試作のコードとCranelift 0.138.1のソースを読んで裁定した。D1からD4はこのまま進めてよい。Q1、Q2、Q3は受ける。Q4は`volatile`に替える。T11とT1の2つ目のスナップショットを足す。

- **Q1. 頭が上限の失敗を起こさないこと。** ループの関数が入口を通った後は、周では`stack_limit`を比べない。今は周ごとに比べる。フレームは動かず、スタックもそれ以上使わないので、メモリの安全には関わらない [I]。違うのは上限の間際だけで、3つの場合がある。どれも、mainで失敗するrunが成功するか、失敗が後の関数の入口へ移る向きである
  - (a) `Task`で、フレームが`real`のすぐ上 (サービスのフレームの内) にある。今は、止める語の知らせが届いた周で`ResourceLimit`が上がりうる。新しい形では上がらない。今の方が、知らせの届く時点で決まる揺れである [I、レビューも読んで同じ]
  - (b) `real`と`hard`の間のフレームで動くループが失敗を捕まえ、類が`Aborting`から`Task`へ戻る。今は次の周で上がる。新しい形では、ループが次に関数を呼ぶ入口で上がる。何も呼ばないループは、そのまま回り終える [I、レビューも読んで同じ]
  - (c) `Stops`でも、`real`の数フレーム上の帯では答えが変わる。拍と止める語のサービスは、スタックを自分のフレームの中で測る。mainは`eml$raise`と`eml_rt_failed`を通って測り、頭は`eml_rt_safepoint`を直に呼ぶので、フレーム1つ分だけ浅く測るからである。レビューの測り [S]: `d`段積んだタスクで、`spin`を2つ`par`で1億周回す (worker 2つ)。`d0` = 7,427,393は、10周なら成功するいちばん深い段で、2つのバイナリで同じ

    | 深さ | main | 新しい形 |
    |---|---|---|
    | d0-14からd0-4 | 成功 | 成功 |
    | d0-3からd0-1 | `the call depth limit is exceeded in spin` | 成功、`promotions=1` |
    | d0 | 同じ誤り | 同じ誤り |

    動くのは補助の関数のフレーム1つ分より小さい幅で、`native.md`の「安全点」と「時計」は、サービスのフレームの分の幅をもう認めている
  - **裁定**: 3つとも受ける。`native.md`の幅の文 (637行と647行) は、フレーム1つ分として頭にもそのまま当たる
  - `stack_limit`より下で、上限の表が`Stay`を返し、拍も打たない道では、負の時計が負のまま残り、毎周サービスを呼ぶことになる。これはループでは起きない。`Task`と`Aborting`では輪が空なので時計は`BEAT`より大きく、`Stops`では同じ道がrunを止めるからである
- **Q2. 測っていないworker** (`stack_limit`が`usize::MAX`)。入口が必ず冷たい側へ行って止まるので、頭に着く前にrunが終わる。**裁定**: 正しい。`limit_hit`は、類と地点を見る前に`Stop`を返す
- **Q3. 周をまたぐ枠と`ctx`。** `poll`から呼ぶ`eml_rt_safepoint`の前提は、どの周の頭でも成り立つ。**裁定**: 正しい。`jump head`と頭の間に何もないので、頭の`ctx`は、mainの`return_call`が入口に入るときの`ctx`である。`par`は1つの文の中で`eml_rt_join`まで終えるので、このフレームの記録が輪にもほかのworkerの手にも残らない
- **Q4. 止める語のロード。** **裁定**: 普通のロードでも`atomic_load`でもなく、`volatile`の印を付ける (D6)。今の普通のロードも、Craneliftが`readonly`のないロードを動かさないので正しく動くが、Craneliftの最適化の振る舞いに頼らずに済む
- ループの頭で起こりうる最悪の誤りは2つある。止める語を読み直さないこと (Ctrl-Cもメモリの上限も効かなくなる) と、巻き戻しが最初の周の引数を手放すこと (解放した物体に触れる) である。前者はD6とM1の表のテスト、後者はT11とM4が見る

**利用者の合意**: 小さなループの関数ばかりを並べたプログラムでは、読み込みの命令が6%増える (`cat_fuse_chain`。3,152 Mが3,343 M)。まとまった大きさのプログラムでは+1%前後で、いちばん長い直線のループの本体 (検査付きの整数の`let`が4,000個) では+2.7%である [S]。利用者は2027-01-02にこれを受け入れた。伸びは線形のままで、実行の分は中央値で14%減る

## 8. 止まる条件
次のどれかが起きたら、そこで止まり、測った値を添えて報告する。
- 4節の「期待値の変更」の範囲の外のスナップショット、`RunStats`、出力、診断のどれかが変わる
- M1からM4のどれかで、表のテストが落ちない
- `cat_`の行か`bench/compiler.sh`の門が落ち、mainでは落ちない
- `run-gate.sh`が落ちる。`pfib_cos`と`nbody`だけなら、6節の選択肢と手順を先に試す
- ロードが+2%を超える`bench/`の行がある (`cat_`の行は門だけで見る)
- `cat_fuse_chain`の読み込みの増加が+7%を超える
- どれかの対象でだけ落ちるテストがある
- メモリ安全、割り込み、上限、巻き戻しに関わる新しい問題が見つかる。自分で直さず、Fableに渡す

`heap-regions`とは並んで進む。その枝は今のHEAD (48eddc753) まで、`eml_native`、`eml_jit`、`eml_runtime`、`native.md`を触っていない [V]。重なるのは`benchmarks.md`の表と`roadmap.md`だけである。後からmergeする側がrebaseし、表を測り直す。大きな段の費用の基準は、両方が入ったmainで取った表とする。

## 9. `ir-loops`が来たとき
残るもの:
- LIRの`tail call`と、それを`jump head`に下ろすこと。IRのループにする必要はない
- 「時計と止める語を読み、冷たい側は失敗を起こさない`eml_rt_safepoint`」という頭の形。IRのループの頭も、同じ補助 (`clock_and_stop`、`safepoint_service`) を出す。スタックは関数の入口だけで確かめる
- `enable_licm = false`と、`hoist`の根の並び。IRのループの頭は根に足せる。根が1本の鎖でなくなる (並んだループを持つ) ときは、`root_of`の「最も浅い根」を支配の関係で決め直す
- 止める語のロードの`volatile` (D6)
- T1からT11と、「入口」の数え方の定義

変わるもの:
- `loops()`が`head`を1つだけ作ることと、`rebind_params`が引数だけを扱うこと。IRのループの頭はLIRのブロックで、その引数は初めから頭で束縛されるので、置き換えは要らない
- 呼び出し元へ写したループは、呼び出しを1回失う。そのループに入る辺でも時計を数えれば、昇格の集合は変わらない。ここは`ir-loops`の計画で決める

後に回すもの (roadmapの「その後の項目」へ、Closeで書く):
- 止める語を拍のときだけ読むこと。周あたり約2割減るが (`sum`: 26 Mから21 M [I])、止まる位置が変わる
- 確かめを回る辺へ写すこと (D5の形)。いちばん小さいループで数%から15%減り、ロードが+2%を超える [V]
- ループの中で動かない計算を外へ出すこと。CraneliftのLICMを付けたままにできれば、実行の分が`spectral_norm`で8.5%、`vec_mut`で5.0%、`1.0 / x`を含むループで27% (37 Mから27 M) 減る [V、S]
  - 後に回した理由: LICMを付けると、アドレスをたくさん持つループで、レジスタ割り当ての仕事が大きさの2乗を超えて伸びる。Craneliftは`symbol_value`と`func_addr`を使う所で作り直さない
  - 見直す条件: Craneliftを上げた版が2つの命令を作り直すようになったとき。または、アドレスを周の間持ち続けない下ろし方が見つかったとき。フラグを付けて`cat_loop_literals`の行が門を通れば、付け直してよい。`eml_native`のロードに`readonly`と`can_move`を付けない規則は、付け直しても変わらない (D3)。Craneliftに自分たちの直しを当てることは前提にしない

## 10. 追加で確かめたこと
- 最後の試作の木 (902d5d295): `cargo test --workspace`が`INSTA_UPDATE=no`で全部通る (39のテストのバイナリ、失敗0)。`cargo clippy -p eml_native -p eml_jit -p eml_aot --all-targets -- -D warnings`と`cargo fmt --check`も通る [V]
- M1、M2、M4は環境変数を読む行を消した後の試作で、M3は消す前の木で流した。結果は5節の表のとおり [V]
- `volatile`を付けたときと付けないときの機械語を、`loop`、`sum_loop`、`nbody`、`spectral_norm`で比べた (5、5、44、14の関数)。どれも同じ。プロセス全体の命令の数は0.01%以内で同じだった。`volatile`を付けた試作の、mainに対する実行の分は`loop` -42.6%、`sum_loop` -43.2%、`nbody` -3.9%で、付ける前と変わらない [V]
- `eml_native`のソースに、`readonly`や`can_move`を付けるロードがないことを`grep`で見た [V]
- T11はmainの下ろしでも通る [V]
- `bench/`の59行の命令の数を、mainと試作で1回ずつ測った。`pfib_cos`と`nbody`は2回ずつ測って同じ差だった。`pfib_cos`の内訳はcallgrindで見た [V]
- 実時間 (1回の目安): 10億周の`sum`はmainの2.02秒が約1.2秒、バイトを数えるループは0.61秒が0.39秒、入れ子のループは0.31秒が0.23秒 [V]
- 2つ目の写し`~/.cache/eml-stj-v2`を作った (briefingが名指す`~/.cache/eml-stj`は、D5で退けた形の木である)
- 流していないもの: ほかのcrateのclippy、プロファイル用のビルドのテスト、`eml_fuzz`、`bench/aot.sh`、`bench/scripts.sh`、`eml_steps`の証明 (コメントを直していない)、T7のテストとしての登録、x86_64のLinuxのほかの対象
