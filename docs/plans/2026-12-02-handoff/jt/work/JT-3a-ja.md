runの入口のthunkが`Door.code`として受け取るもの。
どの代役にも共通の入口のthunk。`Door.code`を`Stand<V>`に戻すのはここだけで、`V`は`run_stand_in`が置いたものと
`eml_enter`が呼ぶ関数1つ。`thunk`を`code`と項ごとの`argv`で呼ぶ。
runがコードに入る所。`main`の`eml_enter`の引数と、エントリの結果が数える語かどうかと、項の種類ごとの入口である
(docs/spec/native.mdの「`Image`」)。`root_result`があれば、`main`は始めの関数で、`root_result`は根の`Task`を
受け取るエントリである。`start`、`resume`、`job`は、タスクを始める、再開する、仕事を動かすstubである。
SAFETY: 安全なAPIはどれも`Entrances`のポインタの先を読み書きしない。ポインタを使うのは`unsafe fn`の`run`だけで、
呼ぶ側が待っている間のworkerのスレッドから使う
`image`のプログラムを、新しいworkerのスレッドで`entrances.main`から走らせ、終わるのを待つ。
`entrances.main.thunk`と、それが呼ぶエントリ (`entries::<M>()`) は、どれもモード`M`のものである。
`entrances.main.thunk`を`entrances.main.code`と`entrances.argv`で呼ぶことは、`image`のためにコンパイルしたemlの
コードへの正しい呼び出しであるか、そのコードの規則を守る代役を走らせる。代役は`ctx`をworkerのスレッドの上でだけ使い、emlのコードかエントリの
持つ値を生かしておかない。emlのコードが残しうる状態の`ctx`で戻る。`entrances.argv`は引数と結果の場所を持つ。
`entrances.argv[0]`はエントリの結果を持つ。
呼ぶスレッドのスタックの範囲 (docs/spec/native.md の「安全点」)。
呼ぶスレッドのスタックの最も低いアドレス`base`と、今のスタックポインタ`top`の組。OSが答えないときと、`base`が`top`より
下にないときは`None`である。
プロセスの最初のスレッドで、`base`を`top`からこれより下に置かない。glibcはこのスレッドの大きさにスタックのrlimitを
報告し、その`base`はスタックが伸びられる所より下にありうるためである。8 MiBはrlimitの既定の値である。
SAFETY: `pthread_self`は呼ぶスレッドのもので、`attr`は書ける場所を指す。`pthread_getattr_np`は0を返したときだけ
`attr`を初期化する
SAFETY: `attr`は上の呼び出しが初期化し、まだ落としていない。2つの出力のポインタは、この関数の局所変数を指す
SAFETY: `attr`は初期化してあり、落とすのはここの1回だけで、この後は読まない
SAFETY: どちらも引数を取らず、呼ぶ側に何も求めない
SAFETY: どちらも呼ぶスレッドの`pthread_self`を取り、そのスレッドの記録を読むだけである。スタックの最も高い
アドレスと大きさを返す
SAFETY: 2つの出力のポインタは、この関数の局所変数を指す。呼び出しは呼ぶスレッドのスタックの範囲を書くだけである
ほかのOSでは範囲を求めない。
`caller`の組が、呼んだ所のスタックポインタを挟むことを確かめ、組の幅を返す。
workerがほかのworkerの開いた一覧から取った仕事の数、`fork::wait_join`の呼び出しの数、頭でない項の選びと128より
短い予算が切れた数の和。スケジューラが`Outcome.counts`に数える。VMはどれも0を報告する
(docs/spec/runtime.mdの「runの手順」)。
ネイティブのテストの実行は、どれもこれを通る。runは`NATIVE_CALLER_STACK`のスタックを持つスレッドで呼ぶ。テストの
スレッドのスタックの大きさはテストの道具が決めるので、呼ぶスレッドを使うrunが頼れる大きさをここで1つに決める。
`execute_native`がrunを呼ぶスレッドのスタックのバイト数。
`Entrances { main, argv, result_rc, root_result, start, resume, job }`は、runがコードに入る所である。`Door { thunk, code }`は`eml_enter`が呼ぶ関数1つで、`thunk`を`code`と項の`argv`で呼ぶ。`main`と`argv`はrunの`eml_enter`の引数で、`result_rc`はエントリの結果がrunの手放す数える語かどうかである。`root_result`があれば、`main`は始めの関数で、`root_result`は根の`Task`を受け取るエントリである。`start`、`resume`、`job`は、タスクを始めるstub、再開するstub、仕事を動かすstubである。runが読むのは`main`、`argv`、`result_rc`だけで、`NativeMachine`が渡すほかの4つは`None`である
`eml_nrt::run::run::<M>(image, entrances, config, host, options) -> Result<Finished, RuntimeError>`がプログラムをモード`M` (`eml_nrt::mode::Engine`を実装する`Fast`か`Checked`) で走らせる。これは`unsafe fn`で、呼ぶ側は、`entrances.main.thunk`とそれが呼ぶエントリ (`entries::<M>()`) がどれもモード`M`のものであること、`image`の表が呼び出しの間生きていること、どのslotもほかの誰も使わない、その種類の大きさの書ける領域であること (同じ`image`のほかのrunと重ならないことを含む)、`entrances.main`を`entrances.argv`で呼ぶことが`image`のためにコンパイルしたコードへの正しい呼び出しであることを約束する。手順は次のとおりである。
3. そのスレッドの上で、`Ctx::<M>::new(control, host)`で`Ctx`を作り、`stack_limit`を置き (下の「安全点」)、読み込み時の値を作ってslotを書き (上の「`Image`」)、workerの構造体を`ctx.runtime`の後ろに置く。それから`Ctx`への生のポインタだけを持って`enter(ctx, entrances.main.thunk, entrances.main.code, entrances.argv)`を呼ぶ (「`eml_enter`」の入り直しの規則)。戻ったら`ctx.runtime`をnullに戻すので、`Ctx`はどの`eml_enter`の外にもある。検査モードでは、runは`Ctx::new`で新しい所有者の表の上に`Ctx`を作るので、同じ`Control`の前のrunが所有者の数に何を残しても、0から数える ([オブジェクトモデル](object-model.md)の「論理的なworker ID」)。リークか失敗の手順で終わったrunの後でも、`NativeMachine::run`と`call`はもう一度呼んでよく、`RunConfig`の写しで別のrunを流してもよい。そうしたrunが立てたままにした止めるビットは、呼ぶ側が下ろす (`Control::clear`)
   - 中断の途中 (`ctx.yielding() != 0`) で、workerの構造体が`exit`の終了コードを持っていれば、巻き戻しがどのフレームも片付けてある。`yield_finish`で中断を終え、`evv`を空に戻し、`control.exit(code)`で終了コードを書く。先に書いた者がいれば、その終了コードが勝つ (VMと同じ)。終了コードのない中断は内部の誤り`an abort reached the bottom of the task`である。中断の途中でなく、`entrances.result_rc`が真なら、`argv[0]`の結果を手放す
6. `sequence::run`は`Outcome { stop, exit, counts, retired }`を返す。`counts`は、runがworker 1..N-1のために始めたスレッドの数 (`workers`。分かれた席のworker 0のスレッドは数えない) と、始めたworkerとは別のworkerに置いたタスクの数 (`placed_tasks`)、ほかのworkerの一覧から取った仕事の数 (`claims`)、`wait_join`の呼び出しの数 (`join_waits`)、頭でない項の選びの数と128より短い予算が切れた数 (エントリごとに1回) の和 (`reorders`)、runが始めた固定したタスクの数 (`pinned_tasks`)、`holds`を立てた数と下ろした数 (`holds_raised`、`holds_lowered`) である。`Finished`の`claims`、`join_waits`、`reorders`は、同じ名前のこの数の欄で、VMはどれも0を報告する。`retired`は、factoryを動かしたすべてのworkerの`Retired`をその場所とともに欄の順に持ち、worker 0のものが先で、メインのworkerのものが最後である
