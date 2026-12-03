`program`を`engine`で1回流す。ネイティブは既定の`Options`で、分かれた席で流す。呼ぶスレッドはメインのworkerに
なる (docs/implementation/architecture.mdの「CLI と lib API」)。
`with_driver`が渡したworker 0のdriver。次のrunが持っていく。
分かれた席でrunするマシン。呼ぶスレッドはメインのworkerで、worker 0は`Options.stack`のスレッドで動く
(docs/spec/native.mdの「実行の始めと終わり」)。
次のrunでworker 0のdriverを`driver`にするマシン。そのrunは合わせた席でworkerを1つ持ち、呼ぶスレッドがworker 0で
ある。呼ぶスレッドのスタックは、`base`と`top`の間に4 MiBより多く持たなければならず、そうでなければrunは何も
動かさずに誤りで終わる (docs/spec/native.mdの「実行の始めと終わり」)。

# Safety

`driver`はR-3の全体を守る。自分がしたことだけを報告し、貸されたbufferにはその操作の間だけ触れる
(docs/spec/lir.mdの「エンジンの約束」)。
席を決めるただ1つの所。渡したdriverのあるマシンだけが合わせた席で動く。
`NativeMachine::with_driver`の公開のシグネチャの型。`eml_rt`を名指すのはこのmoduleだけである
`eml_enter`で`thunk`に入り、返った語を`Fatal::entered`で読む。

# Safety
`eml_enter`と同じ。
SAFETY: 呼ぶ側の約束
代役はマシンと同じ分かれた席で、runが始めるworker 0のスレッドで動く
止めるビットはrunの始めでも下りない。ループは根の項を開く前にそれを読んで止まりを記録するので、どのコードも
動かず、誤りはコードのアドレスを持たない`<native code>`を名指す (docs/spec/native.mdの「VMとの違い」)
書いたバイトを持ち、最初の書き込みでrunに割り込む出力。
表示の書き込みが割り込みを立てる。次の関数の入口の安全点がそれを読み、その関数を名指してrunを止める。
分かれた席では、メインのworkerのループが先に止めるビットを読んで止まりを記録しうるので、ループが1つだけの
合わせた席で流す。合わせた席はdriverを渡したマシンのもので、呼ぶスレッドに大きさを与える
SAFETY: R-3: `TestDriver`は自分がしたことだけを報告し、貸されたbufferにはその操作の間だけ触れる
`eml_nrt`の1つのファイルのテストでないコード。
`Exec`を実装するファイルは、workerの持ち主への参照を作らない。持ち主にはrunのcallbackが受け取った生のポインタの
欄の場所を通してだけ届くので、エントリをまたぐ参照がないことを文字の検索で確かめられる (docs/spec/native.mdの
「`eml_enter`」)。
`eml_enter`を呼ぶのは、テストでないコードでは`exec.rs`の1か所だけである (docs/spec/native.mdの「`eml_enter`」)。
`ctx.runtime`を置くのは`exec.rs`の1か所、下ろすのも`exec.rs`の1か所だけである (docs/spec/native.mdの「`eml_enter`」)。
`eml_nrt`のrunはスレッドを始めず、ENDを下ろさない。どちらも`eml_sched`のrunの手順のものである (docs/spec/native.mdの
「実行の始めと終わり」)。テストのmoduleはスレッドを始めてよい。
`stack.rs`のテストは自分の大きさのスレッドを始める。走査はそれを見て、テストのmoduleとして除く
`NativeMachine`のrunの席 (docs/spec/native.mdの「実行の始めと終わり」)。JITしたコードにエントリのstubを通して入るので、
Miriでは流さない。
`stack`バイトのスタックを持つスレッドで、`HELLO`を流す。`driver`なら`with_driver`のマシン、そうでなければ`new`の
マシンである。標準出力と結果を返す。
SAFETY: R-3: `TestDriver`は自分がしたことだけを報告し、貸されたbufferにはその操作の間だけ触れる
`workers`個のworkerのrunの設定。
渡したdriverのマシンは、呼ぶスレッドをworker 0とする合わせた席で、workerを1つ流す。だから2 MiBの呼ぶスレッドでは
runは何も動かさずに断り、同じスレッドの`new`のマシン (分かれた席) は流れる。
渡したdriverのrunは、workerが2つなら何も始めずに断る (docs/spec/runtime.mdの「I/Oの受け持ち」)。
`eml_enter`が返した語を読む。0はthunkが戻ったことで`Ok(())`、ほかは`eml_fatal`が渡した符号とsiteである
(docs/spec/native.mdの「`eml_enter`」)。runと、runの外でエントリを試すテストが、同じこの関数で読む。
SAFETY: テストは生きている`Ctx`を渡す
SAFETY: 上と同じ
(docs/spec/native.mdの「実行の始めと終わり」)。`eml_enter`を通らないのでMiriでも流せる。
SAFETY: テストは生きている`Ctx`を渡す
SAFETY: 上と同じ
致命的な誤りの道を通らず、`eml_enter`の中でなくてよい。呼び出しは`callee`と引数の参照を受け取り、PAPの参照を返す
SAFETY: `eml_enter`は生きている`Ctx`を渡し、`argv`はテストの語を指す。エントリは戻らない
SAFETY: `runtime`は`run`と同じく、`eml_enter`の間だけ生きているworkerの構造体を指す。`ctx`と`worker`への
参照をエントリをまたいで持たない。エントリは致命的な誤りの道を通るので、`eml_enter`の中で呼ぶ
SAFETY: `eml_enter`は生きている`Ctx`を渡す。エントリは戻らない
SAFETY: `eml_enter`の間は`raw`だけを通す。エントリは致命的な誤りの道を通るので、`eml_enter`の中で呼ぶ
SAFETY: `eml_enter`は生きている`Ctx`を渡し、`argv`はテストの4つの語を指す。エントリは致命的な誤りの道を通る
SAFETY: `runtime`は`run`と同じく、`eml_enter`の間だけ生きているworkerの構造体を指す。`ctx`と`worker`への参照を
エントリをまたいで持たない。エントリは致命的な誤りの道を通るので、`eml_enter`の中で呼ぶ
呼び出しは致命的な誤りの道を通らないので、`eml_enter`の中でなくてよい
致命的な誤りの道を通らないので、`eml_enter`の中でなくてよい。置いたメッセージの参照は取り出して手放す
致命的な誤りの道を通らないので、`eml_enter`の中でなくてよい。エントリは名前を借りるだけなので、テストが手放す
スケジューラのループが項を動かす`Exec`の実装と、`eml_enter`のただ1つの呼び手 (docs/spec/native.mdの「`eml_enter`」)。

このファイルは、workerの持ち主`NativeExec`への参照を作らない。`Worker`、その核、`Ctx`へは、runのcallbackが受け
取った1つの`*mut NativeExec`から導いた欄の場所を通してだけ届く。`ctx.runtime`を置くのは`Published::new`だけで、
下ろすのはその`Drop`だけである。
1つのworkerの`Exec`。factoryのフレームの中にあり、runの間は動かない。`Worker`は`Ctx`を持たず、`Ctx`も`Worker`を
持たないので、エントリが`ctx.runtime`から作る`&mut Worker`と、エントリの`&mut Ctx`は重ならない。
持ち主のフレームの巻き戻しは`Ctx`を落とさずにリークする (SM-9)
`run`に自分へのポインタを1つ渡して呼び、その間`ctx.runtime`にworkerを置く。返すときにはもう置いていない。
`Ctx`は`ManuallyDrop`のまま返すので、受け取った側の巻き戻しもそれを落とさない。
SAFETY: `this`は上の局所変数を指し、`run`が戻るまで、このフレームはそれに名前で触れない
`ctx.runtime`にworkerを置いている間。落とすと下ろす。
# Safety
`this`は生きている`NativeExec`を指し、これを落とすまで動かず落ちない。その間、持ち主はそれへの参照を作らない。
SAFETY: 呼ぶ側の約束。workerの場所は`this`から導き、参照を通らない
`Halt::Panicked`の後も、`Ctx`に許すただ1つの書き込みである (docs/spec/native.mdの「`eml_enter`」)
SAFETY: `new`の約束により`Ctx`はまだ生きていて、ほかに借りるものはない
`this`の`Ctx`の場所。`ManuallyDrop`は`#[repr(transparent)]`なので、その場所は`Ctx`の場所でもある。
SAFETY: 場所を作るだけで、読み書きしない
`this`のworkerの場所。
SAFETY: 場所を作るだけで、読み書きしない
SAFETY: `Exec::with`の約束 (SM-5)。核と`Ctx`は互いに重ならない欄の場所で、2つの借用は`f`が戻ると終わる
SAFETY: `Exec::enter`の約束。`entrances`はrunの間生きている
SAFETY: 上と同じ。この借用はこの文で終わる
SAFETY: `argv`は根の項の引数と結果の場所で、根の項はworker 0だけが動かす
語の参照は、失敗したrunのヒープとともに捨てる
SAFETY: `run`の約束。`ctx`は`this`から導いた場所で、この呼び出しをまたいで参照を持たない
SAFETY: エントリは戻り、`this`から導いた借用はどれも生きていない。この借用は`ended`の間だけである
SAFETY: 上と同じ
エントリが戻った後の終わり方。
根の項のエントリが戻った後。`exit`の中断か、結果の始末である (docs/spec/native.mdの「実行の始めと終わり」)。

# Safety
`entrances.argv[0]`はエントリの結果を持つ。
途中のフレームは巻き戻しで片付けてある。エントリの結果は仮の値なので手放さない。中断の途中の`evv`には意味が
ないので、空に戻す (docs/spec/vm.md の「extern の中断」)
SAFETY: 中断の途中で、`Ctx`がevidenceの列を持つ
先に書いた者がいても、その終了コードが勝つだけなので、結果は見ない (docs/spec/vm.md の「`Async` のタスク」)
SAFETY: 呼ぶ側の約束
始めの関数の結果は根の`Task`で、workerの構造体が結果の項まで持つ (docs/spec/native.mdの「実行の始めと終わり」)
SAFETY: 呼ぶ側の約束。結果はrunが持つ参照である
ループは`evv`が空でyieldの途中でない項だけを閉じるので、そうでない終わりはここで誤りにする
`eml_fatal`で切った項。`FATAL_PANICKED`では`Ctx`から何も読まない。
SAFETY: エントリは戻り、`this`から導いた借用はどれも生きていない。この借用はこの文で終わる
SAFETY: 上と同じ
項を`error`で止める。誤りはworkerの構造体に持ち、出力を書き出す。失敗したrunも出力と誤りの順を保つためである。
SAFETY: `enter`の中で、`this`から導いた借用はどれも生きていない。どちらの借用もこの文で終わる
workerの数え0に1を足す。
SAFETY: テストは、runのworkerを`ctx.runtime`に置いた`Ctx`を渡す
workerの数え1に1を足し、ヒープに物体を作って手放す。
SAFETY: 上と同じ
SAFETY: 作った物体の参照は1つで、ここで手放す
本物の`NativeExec`の上で、ループの`with`、`eml_enter`が渡す`Ctx`のポインタでの2つのエントリ、また`with`、もう
1つのエントリを順に行う。`with`の閉包は核に書き、エントリは`ctx.runtime`から届いたworkerに書く。互いが書いた所を
相手が次に読むので、どちらかが持ち主か`Worker`への参照を通ると、Miriがどちらの借用のモデルでもそれを見つける
(docs/spec/native.mdの「`eml_enter`」)。
SAFETY: `image`の表は空で、テストの間生きている
SAFETY: `this`はrunのcallbackが受け取ったポインタで、呼び出しをまたいでそれから導いた参照を持たない
成功したrunの後の検査。runのすべてのworkerのヒープの上で1回行う。どのヒープも、ほかのスレッドからの解放を取り込み
終えている。
SAFETY: `eml_enter`は生きている`Ctx`を渡し、`argv`はテストの語を指す。エントリは戻らない
SAFETY: `runtime`は`run`と同じく、`eml_enter`の間だけ生きているworkerの構造体を指す。`ctx`と`worker`への参照を
エントリをまたいで持たないので、エントリの間ほかの誰もworkerに触れない。エントリは致命的な誤りの道を通るので、
`eml_enter`の中で呼ぶ
実行の駆動。runの始めと終わり (docs/spec/native.md の「実行の始めと終わり」)、workerのfactoryと、スタックの形
(docs/spec/native.md の「安全点」) を持つ。ループとworkerのスレッドは`eml_sched::sequence::run`のものである。
runが始めたスレッドで、スタックの最も低いアドレス (`base`) から`hard`までのバイト数。
呼ぶスレッドで、`base`から`hard`までのバイト数。OSが報告する`base`の誤差を、始めたスレッドより広く取る
(docs/spec/native.mdの「安全点」)。
呼ぶスレッドのスタックが`base`と`top`の間にこれだけしか持たなければ、そのスレッドではコードを動かさない。
呼ぶスレッドでコードを動かせないときの誤り (docs/spec/native.mdの「実行の始めと終わり」)。
`image`のプログラムを、スケジューラのrunの手順 (`eml_sched::sequence::run`) で走らせる。`config.seat`の席で動き、
合わせた席では呼ぶスレッドがworker 0である。`driver`は、渡せばworker 0のdriverになる。
`entrances`のthunkと、それが呼ぶエントリ (`entries::<M>()`) は、どれもモード`M`のものである。
コードへの正しい呼び出しであるか、そのコードの規則を守る代役を走らせる。`entrances.root_result`があれば、それを
根の`Task`を`argv[0]`に入れて呼ぶことも同じである。代役は`ctx`を呼ばれたスレッドの上でだけ使い、emlのコードか
エントリの呼び出しをまたいでそれへの参照を持たない。panicで巻き戻らない。`eml_fatal`で終わりうる呼び出しをまたいで、
デストラクタを持つ値を生かしておかない。emlのコードが残しうる状態の`ctx`で戻る。`entrances.argv`は引数と結果の
場所を持つ。`entrances.result_rc`が真なら、エントリ (`root_result`があればそれ、なければ`main`) が`argv[0]`に
置く結果は、runが持って手放す数える語である。`root_result`があれば、`main`が`argv[0]`に置く結果は、runが持つ
根の`Task`の参照である。
`driver`は、渡すなら、R-3の全体を守る (docs/spec/lir.mdの「エンジンの約束」)。
呼ぶスレッドのスタックを、どのスレッドも始まる前に1回だけ測る。合わせた席ではそこでworker 0が動き、分かれた
席ではメインのworkerが動く (docs/spec/native.mdの「実行の始めと終わり」)
表と読み込み時の値は、どのfactoryより前に作る。factoryはrunの外で失敗しない
SAFETY: 呼ぶ側の約束
SAFETY: 呼ぶ側の約束
SAFETY: `NativeWorkers`と`NativeExec`はSM-5とSM-9を守り、エンジンは`WorkerCore`を通して`cells`に何も渡さない。
`owners`はrunのすべての`Ctx`の表で、`driver`は呼ぶ側の約束によりR-3を守る
runのworkerのfactory。
読み込み時の値の凍結した塊。どのworkerのヒープもコードを動かす前にこれを付ける。
呼ぶスレッドのスタックの`base`と`top`。測れないか小さすぎれば`None`である。
workerの数N。メインのworkerの止める語と方針の番号である。
`place`の止める語の番号。
呼ぶスレッドで動くworkerの場所。
`place`のworkerのスタックの上限`real`。始めたスレッドは`top`から予約の大きさを引いて`base`とし、呼ぶスレッドは
測った`base`を使う。始めたスレッドの`top`は、本当のスタックの上端よりこのフレームまでの分だけ低いことがある。
その差は余白に収まる (docs/spec/native.md の「安全点」)。
呼ぶスレッドを測れなかった分かれた席では、メインのworkerはどのコードも上限の上で動かせない
作ったときから`ManuallyDrop`に入れる。`NativeExec`を組むまでの巻き戻しも、ほかのworkerが動く間にヒープを
落とさない (docs/spec/runtime.mdの「panic」)
上限を置くのはここの1回だけである (docs/spec/native.md の「安全点」)
SAFETY: 塊を付けても、`Ctx`の持つ語は変わらない
worker 0のほかのヒープは、作ったときの仕事を数えない。VMがほかのworkerのヒープを数えるのと同じである
(docs/spec/native.mdの「実行の始めと終わり」)
panicしたworkerの`Ctx`は読まない (docs/spec/native.mdの「実行の始めと終わり」)
核はこのスレッドで落とす
終わったworkerが残すもの。`Ctx`は切り離してあり、`ManuallyDrop`の中にあるので、誰かが落とすまで生きる。
`outcome`からrunの結果を決める (docs/spec/native.mdの「実行の始めと終わり」の表)。最初に記録した止まりが決める。
その後、どのworkerもpanicしておらず、どのdriverも保留を残していなければ、どの`Ctx`も落とす。そうでなければ
panicしたworkerの`Ctx`か、すべての`Ctx`を漏らす。
読み込み時の値を作り、`sequence::run`の前にどのslotも書く (docs/spec/native.mdの「`Image`」)。ヒープの種類の値は
物体を持つ凍結した塊を返し、どのworkerのヒープもコードを動かす前にそれを付ける。
runのどのworkerのスレッドも始まる前に走る。1つの`Image`のrunは重ならない (`run`の約束) ので、書く間にslotを読む
コードはない。workerのスレッドを始めることが、書いたslotをそのスレッドに見せる。
`place`の止める語の番号。メインのworkerはworker 0..N-1の後のN番目である。
止まりのない (成功か`exit`で終わった) runの終わり。どのヒープでもほかのスレッドからの解放を取り込み、呼ぶスレッドの
ヒープを最後にする。出力を書き出し、終わりの確かめとcensusをすべてのヒープの上で1回行う
(docs/spec/runtime.mdの「runの終わり」)。
workerの数を足した`Finished`。VMだけが数える欄は0である。
`other`の数を`stats`に足す。回数は足し、最大は大きい方を取る。
`base`からの`now`の仕事。回数は引き、最大はそのまま残す。
`stats`の各欄を、回数は`count`で、最大は`peak`で`other`と合わせる。
`settle`の中でだけ起こる、表の行と、ほかのworkerのヒープの漏れ (docs/spec/native.mdの「実行の始めと終わり」)。
`Outcome`をテストが組むので、どのスレッドも始めない。
worker 0とメインのworkerの2つの`Ctx`を、1つの所有者の表の上に作る。
worker 0と、分かれた席のメインのworkerのrun。
メインのworkerのヒープに、数える物体を1つ残す。
SAFETY: 作った物体の参照は捨て、ヒープとともに落とす
終わりの検査はrunのすべてのヒープを見るので、呼ぶスレッドでないworkerのヒープの漏れも報告する。
表の4行目: 誤りを持たずに止まったworkerと、終了コードのないrunは内部の誤りである。
漏らすヒープを持つテスト。LeakSanitizerを持つジョブは`fatal::`を飛ばす。
破棄処理で`DROPS`に1を足す`Foreign`の値。
表の6行目: どれかのworkerがdriverを残したrunは、止まりのとおりに終わり、どのヒープも落とさない。
SAFETY: 物体の参照は捨て、ヒープとともに残す
知らせではrunを止めない。知らせが立っている間に立った止めるビットを見落とさないよう、もう1度確かめる。
下ろすのは、このworkerの核の番号の語である。`Heap::worker()`は論理的なworker IDで、止める語の添字では
ない (docs/spec/object-model.mdの「論理的なworker ID」)。ここでは何も集めず、知らせは次の`Inbox`の
手順が受け取る (docs/spec/native.mdの「安全点」)
SAFETY: 呼ぶ側の約束。この借用はこの文で終わる
代役の入口。呼ばれたら`argv[0]`に1を書く。
SAFETY: `argv`はテストの語を指す
合わせた席のrunを、4 MiBより小さいスタックの呼ぶスレッドから始める。runはどのコードも動かさずに断る。
glibcは求めた大きさの4倍までのスタックを渡すので、1 MiBを求めれば4 MiBを超えない
SAFETY: `image`の表は空で、代役は`argv`だけを書く
runの間変わらない、関数とPAPとエントリを引く表。runは`sequence::run`の前に1回作り、どのworkerもそれを読む
(docs/spec/native.mdの「実行の始めと終わり」)。
# Safety
`image`の表は`'i`の間生きていて変わらない。
SAFETY: 呼ぶ側の約束
SAFETY: 呼ぶ側の約束
SAFETY: 呼ぶ側の約束
1つのworkerが、`Ctx`の外に持つもの。workerの核と、動いている項の冷たい状態である。`Ctx`はこれを持たず、これも
`Ctx`を持たない。項の間は`ctx.runtime`の後ろにあり、エントリはそこから届く (docs/spec/native.mdの「`eml_enter`」)。
根の`Task`。`Item::Root(Root::Main)`の始めの関数が返し、`Item::Root(Root::Result)`がエントリに渡す。workerの
構造体がその参照を1つ持つ。
SAFETY: `Tables::new`の約束
SAFETY: `Tables::new`の約束
SAFETY: `Tables::new`の約束
SAFETY: `Tables::new`の約束
SAFETY: `Tables::new`の約束
`ctx.runtime()`は生きている`Worker`を指す。それは`Worker::new`で作り、その`Tables`がまだ生きているもので、
書き込めるポインタを通して置いてある。返した借用が生きている間、ほかの誰もその`Worker`を読み書きしない。ほかの
参照はなく、持ち主もそれに触れない。呼ぶ側は、返した借用を通して`tables`を置き換えない。借用の寿命は呼ぶ側が
選ぶので、置き換えると、より短く生きる`Tables`を残しうる。`NativeExec`は、`run`の間だけworkerを置き、置いている間は持ち主への参照を
作らないことでこれを満たす (docs/spec/native.mdの「`eml_enter`」)。`Ctx::set_runtime`は安全な関数で、ほかの
コードも任意のポインタを置けるので、この前提は型では守れない。
核を1つだけ貸すfactory。`body`は`Option<F>`を指し、`call`はその`F`の型の呼び方である。`run`を呼ばないので、
どの項も動かない。
`body`の`Option<F>`から`F`を取り出して`core`で呼ぶ。

# Safety
`body`は、生きている`Option<F>`を指し、ほかに借りるものはない。
SAFETY: 呼ぶ側の約束
SAFETY: `with_core`は、`sequence::run`が戻るまで生きている`Option<F>`を置き、取り出すのはここの1回だけである
runの手順から借りた核で`f`を呼ぶ。核は`sequence::run`の中でしか作れないので、エントリのテストはworkerの構造体を
これで作る。runはworkerを1つ持ち、どの項も動かさない。
SAFETY: factoryは`run`を呼ばず、`Exec`は動かない。`cells`に何も渡さない
runの終わり方。止まりと、止めたworkerの誤りと、終了コードから結果を決める表の1行に1つのテスト
(docs/spec/native.mdの「実行の始めと終わり」)。表の2行 (誤りのない`Halt`、残したdriver) は`settle`の中でだけ
起こるので、`src/run.rs`のテストのmodule `end`が確かめる。
`thunk`を入口にして、`config`の席で`host`へ書くrunを、`SIZED`の呼ぶスレッドから流す。runは censusで終わる。
SAFETY: `image`の表は空でこの呼び出しの間生きていて、代役のthunkは`argv`の中と自分の`Ctx`だけを読み書きする
数える物体を1つ作り、手放さずに残す。

# Safety
`ctx`は、runが`eml_enter`に渡した`Ctx<Fast>`である。
SAFETY: 呼ぶ側の約束。作った物体の参照は捨てる
SAFETY: runの`eml_enter`の中である
表の1行目: 止まりのないrunは成功で、終わりの検査はworkerのヒープを見る。分かれた席のworker 0のヒープに残した
物体も漏れとして報告する。
物体を残してから、`exit 3`の行で中断を始めて戻る。
SAFETY: 記述子の行は、その関数のアドレスと、`ctx`と終了コードを取る型を持つ。runの`eml_enter`の中である
表の3行目: 誤りなく止まったworkerと終了コードのrunは、その終了コードで成功し、終わりの検査をしない。
表の5行目: スケジューラ自身の理由の止まりは、`<native code>`を名指す誤りである。runの前に立てた止めるビットは、
ループが根の項を開く前に読む。
項を誤りで止めるrun。`fatal::`の下に置く (docs/implementation/testing.mdの「`eml_nrt`の検証」)。
`exit`の終了コードを置かずに中断を始めて戻る。物体も1つ残す。
SAFETY: runの`eml_enter`の中である
表の2行目: 止めたworkerの誤りがrunの誤りで、終わりの検査はしない。残した物体は漏れとして報告しない。
破棄処理で`DROPS`に1を足す`Foreign`の値。
`flush`の回数を数え、ほかには何もしないhost。
`Foreign`の物体を1つヒープに残してから、panicするエントリを呼ぶ。
SAFETY: runの`eml_enter`の中で、物体の語はデストラクタを持たない。エントリは`eml_fatal`で切る
エントリがpanicしたworkerの`Ctx`は、runの終わりが漏らす。何も書き出さず、ヒープを落とさないので、その中の
`Foreign`の物体の破棄処理は走らない (docs/spec/native.mdの「実行の始めと終わり」)。
後の段のプロファイラが頼るフック (docs/spec/native.mdの「`eml_enter`」のフレームの記録)。
`fp`はthunkが入ったときのフレームポインタで、thunkを呼んだ`eml_enter`のフレームの記録を指す。それと、その記録の
戻り番地と、`ctx.jmp`を`argv[0..3]`に書く。
SAFETY: `fp`は`eml_enter`のフレームの記録で、呼び出し元のフレームポインタと戻り番地の組を指す。`argv`は3語を持つ
自分のフレームポインタのレジスタを4つ目の引数にして`note_frame`へ飛ぶthunk。
自分のフレームポインタのレジスタを4つ目の引数にして`note_frame`へ飛ぶthunk。
自分のフレームポインタのレジスタを4つ目の引数にして`note_frame`へ飛ぶthunk。
`seat`のrunの入口を`fp_thunk`にし、それが書いた3語を返す。
SAFETY: `image`の表は空でこの呼び出しの間生きていて、代役のthunkは`argv`の3語だけを書く
生成したコードの場所から、フレームポインタの鎖は`eml_enter`のフレームの記録に着く。その記録はstubのバッファの
すぐ上かその中にあり (`ctx.jmp`が指す`JmpBuf`)、戻り番地を持つ。どちらの席のworkerでも同じである。
呼ぶスレッドのスタックのバイト数。合わせた席のrunは、呼ぶスレッドでworker 0を動かす。
`SIZED`のスタックを持つスレッドで`f`を動かす。テストのスレッドのスタックの大きさはテストの道具が決めるので、runを
呼ぶスレッドの大きさはここで決める。
`thunk`を入口にして`image`を、合わせた席で`SIZED`のスレッドから走らせる。`argv`は代役との受け渡しに使う。
`thunk`を入口にして`image`を`config`の席で、呼んだスレッドから走らせる。
分かれた席の設定。worker 0はrunが始めるスレッドで動く。
runが始めたスレッドのworkerの上限は、`base`の3 MiB上にある。
呼ぶスレッドで動くworkerの上限は、測った`base`の4 MiB上にある。
上限は始めたスレッドのような1 GiBの予約からでなく、呼ぶスレッドの`SIZED`から決まる。glibcは終わったスレッドの
スタックを使い回し、求めた大きさの4倍までのものを渡すので、上の限りは`4 * SIZED`である
worker 0は分かれた席のrunが始めるスレッドである。
入ったコードからだけ呼べるためである (docs/spec/native.md の「安全点」)。`eml_enter`を通るので、Miriでは流さない
入れ子の`eml_enter`の中でpanicを上げ、戻った後のfaultの語を`argv[2]`に、生きている物体の数を`argv[5]`に書いてから、
`eml_enter`で`thunk`に入り、返った語を`Fatal::entered`で読む。

# Safety
`eml_enter`と同じ。
SAFETY: 呼ぶ側の約束
`eml_vm`の`lib.rs`でworker 0を待つスレッドと、`eml_cli`の`main.rs`のCのライブラリのつなぎがそれである。
ネイティブのrunの呼ぶスレッドは、`eml_sched`のrunの手順が自分で塞ぐ。`Unmasked::new`は、Hostが子を作る間、呼んだスレッドの塞ぎを外す。`eml_vm`の`hosts.rs`の1つは`CaptureHost`の呼び出しで、
