# タスク

位置づけ: 規範。ツールチェーンの群に属する。

## 範囲

この文書は、`eml_sched::cells`が持つものを定める。タスクのセルと登録表、操作の記録、待ち、タイマー、channel、取り消しの届け方である。タスクを動かすworkerのループとrunの手順は[スケジューラ](scheduler.md)が、driverとその操作は[I/O](io.md)が、タスクのエントリは[ネイティブの実行系](native.md)が定める。

### 用語

この文書が定める用語:

- 登録表: runに1つの`Registry`。タスク、スコープ、channel、操作の記録、仕事、ゲートのセルを添字で持つ
- セル: 登録表の1つの欄。番号`CellRef`は添字とgenerationの組で、放したセルの古い番号を見分ける
- 操作の記録: driverに出した操作を追う登録表のセル。操作に貸した記憶の物体を持つ

ほかの文書から借りる用語:

- worker: OSのスレッド1つと、それが持つ`Ctx`、ヒープ、受け箱、準備のできた列、開いた一覧、deckと、本物の時計ではI/Oのdriverの組 ([スケジューラ](scheduler.md))
- タスク: `Async`のタスク。登録表のセルと、待つ間はその継続である ([スケジューラ](scheduler.md))
- driver: trait `IoDriver`を実装し、I/Oの操作を受け付けて完了を返すもの。`Word`にも`Ctx`にもRCにも触れず、記憶には`RawBuf`を通してだけ届く ([I/O](io.md))

## `Async` のタスク

`std.Async`のタスク ([標準ライブラリ](stdlib.md)の「`std.Async`」) は、`start`のときにworkerに置き、終わるまでそこで動く。worker 1..N-1を作ったrun (`Workers`が`Started`か`Peer`) では、`start_raw`と`start_in_raw`がrunの表の数`next_place`に1を足し、足す前の値をworker 0を除く作ったworkerの数 (live − 1) で割った余りに1を足したworkerに置く。workerは1、2、…、N−1、1、…の順に回る。`main`を動かすworker 0には`start`でタスクを置かない (例外は合わせたrunの固定したタスクで、worker 0がメインのworkerを兼ねる) ので、`main`の同期の読み込みの間もそれらのタスクは動く。ただし、worker 0のdriverが受け持つI/O (`main`が作ったソケットと`std.Stream`のファイル、仮想の時計ではすべてのI/O) は待つ。worker 0はそれらの完了を自分の集める地点でだけ拾うためである ([I/O](io.md)の「時計とdriver」)。workerを作らないrunでは、呼んだworkerを持ち主にする。根のタスクは、いつも`root_start`を呼んだworkerに置く。`start_main_raw`はタスクをメインのworkerに置き、固定したものとして印を付ける。固定したタスクが`start_raw`と`start_in_raw`で始めるタスクも固定し、輪を回らずにメインのworker (合わせたrunではworker 0) に置く。`par`の子と`compute`の仕事は固定しない。`start_off_main_raw`は固定したタスクからでも輪に置き、新しいタスクを固定しない。そのタスクが始めるタスクも固定しない。固定して始めたタスクの数は`Finished.pinned_tasks`に数える (`start_off_main_raw`で始めたタスクは数えない) ([スケジューラ](scheduler.md)の「メインのworker」)。持ち主を`start`を実行したworkerと違うworkerにしたタスクの数は`Finished.placed_tasks`に数える ([スケジューラ](scheduler.md)の「runの手順」)。どのworkerがどのタスクを持つかはスケジュールで決まるので、N = 2以上のrunの出力の順と`RunStats`はseedでは再現しない。タスクとスコープの意味は`eml_sched`の`cells.rs`の核が持ち、`std.Async`の行のエントリは核を呼んで、返った仕事を積む ([ネイティブの実行系](native.md)の「タスク」)。

### 核と実行系

- `eml_sched`の`cells.rs`は、`std`と`eml_heap`だけをimportする。実行系のフレームを知らず、走らせる仕事を`Runnable`で返す。`Runnable`は、タスクを始める`Start { cell, closure }`、待っていたタスクを再開する`Resume { cell, k, wake }`、driverの操作を待っていたタスクを再開する`ResumeIo { cell, k, wake, op }`の3つである。実行系が核を`extern "C"`のエントリから呼べるようにするためである。importの制限はテスト (`crates/eml_sched/tests/imports.rs`) で確かめる

### セルと登録表

- 登録表`Registry`はタスクのセル、スコープのセル、channelのセル、操作の記録、仕事のセル、ゲートのセルを添字で持つ。添字を使い回すので、セルの番号`CellRef`は添字とgenerationの組にし、放したセルの古い番号を見分ける。登録表はrunに1つで、`sequence::run`がrunごとに作って`Shared`のlock (`Mutex`)の下に置き、runのすべてのworkerの核に配る。時間の輪とdriverに出した操作の数は、物理的なworkerごとの区画`parts[k]`に分けて同じlockの下に置く
- 登録表の lock の下では `Ctx` も `Heap` も driver も呼ばない。例外は、`start` の `fork_worker` と `share`、操作の結果を当てる `settle_op` が `with_worker` の下で行う確保と書き込みである。channel の行は、預かり先の操作を lock の外で行う (下の「channel」)。lock を放してから行うことは、捨てる語と退かせる ID の列 `Discards`、driver に出す操作と頼む取り消しの列 `IoWork` に並べ、並べた順に行う。1回の集める地点は、最初の区間で受け箱の `Async` の知らせ (host として受けた `Submit` と `CancelIo`、持ち主として受けた `Completion` を含む) を処理し、自分の区画の操作の数と期限と聞く者のいなかったシグナルを読み、見張りの語を書く。何もない集める地点が lock を取るのはこの1回だけである。lock を放してから、host として取り出した操作を driver に出す。続いて、mail の項ごと、完了を当てる間、満期と見張りの語の、短い区間に分けて lock を取る。区間は、driver の呼び出しと語の破棄の順を保つように分ける。mail の項の取り消しの `cancel` は完了を読む前に頼み、受け付けでその場で終わった出し直しは次の完了より先に当てる。この順が実行待ちの列に積む順と `RunStats` を決めるためである。登録表の lock はほかの lock より外側で、持つ間に取るのは mail、ハンドルの bin などの葉の lock だけである。mail に積む側 (ハンドルの `Drop` と監視のスレッド) は登録表の lock を取らない
- emlの値やエントリの引数にする番号は、`(generation << 32) | index`の64ビットの語である。この番号を値に持つ型(`std.Async.Cell`、`Scope`、`Job a`、`OpId`、`std.Chan.Chan a`)のReprは`int`で、生の語なのでRCを持たない。`tobj`の位置では、ほかの`int`と同じく、63ビットに収まる間は即値で、収まらなければ箱にする([オブジェクトモデル](object-model.md)の「語」)。generationが2^30以上で2^32 - 2^30より小さい番号は63ビットに収まらない(それより大きいgenerationの番号は、絶対値の小さい負の数になってまた収まる)。長く動くプログラムは2^30に届くので、番号が即値であることに頼らない
- generationは32ビットで、セルを放すたびに1つ進め、一周させない。進めたgenerationが`u32::MAX`になった添字は空けずに退かせ、後のrunでも使わない。そのため、放したセルの古い番号と前のrunの値は、どれも新しいセルを指さない。一周させると、古い`Chan a`の値が別の型の品物を持つchannelを指し、品物を別の型の値として読み書きさせうるからである。退いた添字は登録表の列に残る
- `Registry::new`は、添字ごとに最初に出すgenerationを受け取る。セッションを続けるrunは、前のrunが返した`Registry::next_generations`から始まり、ほかのrunは何も受け取らない ([スケジューラ](scheduler.md)の「runの手順」)。`next_generations`は、添字ごとに、そのrunまでに出したどのgenerationよりも大きい値で、誤りで止まったrunが残したセルのgenerationも1つ進める。退いた添字は退いたままである。そのため、前のrunの`Scope`と`Chan a`の値は、後のrunのセルを指さない ([モジュールと名前解決](modules.md)の「REPL のセッション」)
- タスクのセルは、持ち主のworker (`owner`。タスクを動かす物理的なworkerで、`start`だけが登録表のlockの下で書く)、状態 (置いた、動いている、待っている、終わった)、終わり方、加わったスコープとその一覧の中の位置、今のスコープ、論理的なworker ID、始めたタスクのID、待ち手、待っている間の継続、持ち手がないか、取り消しのビット、待ちの登録 (セルの待ち、実行待ち、時間の待ち、操作の待ちのどれか1つ)、`shield`の深さ、操作の予算を持つ。操作の予算は、速い道と操作の待ちが使う残りの回数で、タスクが始まるときと、操作の待ちでない再開のときと、予算を使い切った操作の待ちからの再開 (`resume_io`) のときと、予算を使い切った終わった操作の待ちが譲らずに続けるときに128に戻す。`Seeded`が強いる切り替えと、予算の残る操作の待ちからの再開では戻さない ([標準ライブラリ](stdlib.md)の「操作の予算」)。終わり方は、`finish_ok`が預けた語そのもの (即値のこともある)、IOの失敗の種類と文言、`Panic`の文言のどれかである。失敗の文言はRustの文字列で持つので、失敗の語は持ち主をまたがない。ランタイムは預かった語を写さず、中身も見ない。
- 受け手の決まらない値の預かり先の操作は`Depot`にまとめる。`open` (`fork_worker`)、`publish` (`Ctx::reclaim_if_due`の後に`share`)、`receive` (`transfer_back`)、`discard` (預かるIDの下の`decref`)、`close` (`retire_worker`) で、タスクの結果とchannelの品物が同じ道を通る
- 登録表は channel のセルも持つ。channel のセルは、容量、閉じたか、積んだ品物 (数えた参照の語)、送りの予約の数、予約で取り出してまだ受け取っていない品物の数、待っている送り手と受け手の列 (FIFO)、品物の預かり先 (`Depot`) を持つ。待ち手の列の項はいつも生きていて、`wait` がその channel のセルを指すタスクである。閉じた後に列に待ち手がいるのは、送りの予約が残っていて受け手が待つときだけである (下の「channel」)
- スコープのセルは、親のスコープ、開いたタスク (`scope`が開くスコープではそのタスク、根ではなし)、取り消しの旗、閉じかけか、属するタスクの一覧、入れ子のスコープの一覧と親の一覧の中の位置、終わった順で最初の失敗、待ち手、閉じたか、開いたときの開いたタスクの`shield`の深さ、`shield`の境目の印、加わるタスクを取り消す印を持つ。終わっていないタスクの数は、属するタスクの一覧の長さである。根は親を持たず、`scope`が開くスコープは、開いたタスクの今のスコープを親にする。タスクは終わるときに一覧から外れる。一覧が空になると、閉じかけのスコープは閉じ、加わるタスクを取り消す印を下ろし、スコープの待ち手をすべて起こす。閉じかけでないスコープの待ち手は、`park_drain`で属するタスクがなくなるのを待つタスクである。根は開くときから閉じかけで、`scope`が開くスコープは本体が終わってから閉じかけになる。一覧の項はいつも生きているセルを指す
- 仕事のセルは、仕事の論理的なID、仕事を出したタスクのセル (`submitter`)、終わり (値か、仕事の中で捕まえなかったpanicのメッセージと位置)、待ち手 (高々1つのタスク) を持つ ([スケジューラ](scheduler.md)の「`compute`の仕事」)。受け箱の番号を持たないので、終わりの起こしは、出したタスクのセルの持ち主へrouteする。仕事を待てるのは出したタスクだけである。`park`と`take_job`は、ほかのタスクなら内部の誤りにする。`job_cell`を公開するか、ほかのタスクが仕事を待てるようにするときは、待ち手を列にする。終わりの語は仕事のIDの物体で、出したタスクがlockの外で`transfer_back`してからIDを退かせる。終わりを置く仕事の側と取り出す側は、登録表のlockで順序付ける
- ゲートのセルは、旗と高々1つの待ち手 (タスクのセル) を持つ。`std.Gui`のGUIを開くときに`want_gui_raw`が作る ([標準ライブラリ](stdlib.md)の「`std.Gui`」)。知らせ (`poke_raw`の行と`Pending::poke`。どのworkerからでもよい) は、待ち手がいればそれを`Woke`で起こし (持ち主がほかのworkerなら`Route::Forward`で送る)、いなければ旗を立てる。もう放したゲートと古い番号への知らせは何もしない。`park`は、取り消しの地点を先に見て`Cancelled`で再開し (旗はそのまま残す)、旗が立っていれば下ろしてすぐ`Woke`で再開し、そうでなければただ1つの待ち手になる。2つ目の待ち手は内部の誤りである。取り消しで待ちを外す`unpark`は待ち手も外す。放すのは、GUIの`Park`の回収、`abandon_raw`、作るのに失敗した`open_ui_raw`と`sweep_all`で、待ち手のいるゲートを放すのは内部の誤りである。放したゲートで待つのは、ほかのセルと同じく内部の誤りである。stdはそうしない。`Ui`はどれも自分のゲートを持ち、`abandon_raw`は開かなかったゲートを放し、runより長く残るゲートの値は`Sink`の中のものだけで、それを使うのは知らせと`is_gui_task_raw`だけで、`is_gui_task_raw`は登録表に触れないからである。成功したrunの終わりに残ったゲートは、残ったタスクに数えない。ゲートで待つタスクはデッドロックの判定に数えないので、GUIの`Park`は開きかけのゲートがある間、runの外の待ちの印を立てておく ([ネイティブの実行系](native.md)の「GUIのPark」)
- 仕事のセルを放すのは、`take_job` と `drop_job` の行と、run の終わりの `sweep_all` だけである。この形では、出したタスクは仕事を必ず取るか落とす。park した継続を途中で捨てる仕組みを足すときは、捨てるタスクを `submitter` に持つ仕事のセルを、`with_worker(仕事の ID)` の下で終わりの語を落とし、`retire_worker` で ID を退かせてから放さなければならない
- `std.Atomic.Counter`の表は登録表の外にあり、プロセスに1つである ([スケジューラ](scheduler.md)の「`std.Atomic`の数の表」)。`add`、`load`、`store`はlockを取らない。誤りや`exit`で終わったrunが書いた値も残る。`Counter`は放さない。登録表の項目にしないのは、REPLの入力をまたいで使え、どのworkerのタスクも登録表のlockを取らずに読み書きできるようにするためである
- 持ち主だけが行うのは、始める仕事と再開の仕事から実行系のタスクを作ること、起こしから継続を取り出すこと (`take_wake`)、取り消しで待ちを外すこと (`unpark`)、自分の区画の満期 (`expire`)、自分のタスクの操作の記録の段階を進めること (`settle_op`、`advance`) である。どのworkerも登録表のlockの下で行ってよいのは、取り消しの印付け (`mark`)、待ち手の列から項を外すこと、スコープを終えること、待ちを外して起こしを作ること (`wake_cell`) である
- 起こしは2段で行う。起こす側は`wake_cell`で待ちの登録を空にし、継続をセルに残したまま、起こし`Woken`を作る。タスクの起こしは宛先の番号を持たない。起こしを受け取るworkerは`take_wake`で、持ち主が自分なら走らせる仕事に替え (`Route::Run`。継続をセルから取り出す)、持ち主がほかのworkerならその番号を返し (`Route::Forward`)、セルがもう待っていなければ捨てる (`Route::Stale`)。`Forward`なら、同じ区間で持ち主の受け箱に`Wake`の知らせで送る ([スケジューラ](scheduler.md)の「眠りと起こし」)。受け箱から取った起こしは、いつも受けたworkerのタスクを名指す。送る側は持ち主に送り、持ち主は`start`の後に変わらないためである。`Stale`になる起こしは、同じ区間で作ったものも受け箱に届いたものも内部の誤りである。継続を取り出すのは持ち主の`take_wake`だけで、待ちを外す道は待ちの登録が空のセルに触れないためである。runの終わりの最後の見直しだけは、`Stale`の起こしを数えずに捨てる ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」)
- 論理的な worker ID の下で動く `Ctx` は、同時に1つだけである。ID の持ち手の受け渡しは登録表の lock で順序付ける。タスクの ID の下で動くのは、タスクが動く間と、持ち主がそのタスクの記録の段階を進める間の、持ち主の `Ctx` だけである。タスクが終わった後に mail の処理がその ID の値を落とすときは、持ち主が最後にその ID を使った `finish` の区間より後になる ([オブジェクトモデル](object-model.md) の「論理的な worker ID」)
- 登録表の worker ごとの区画は、時間の輪 `timers` と、次に登録するタイマーの番号 `timer_seq` を持つ。輪は期限と番号の組からタスクのセルの番号への順序付きの表で、語を持たない (下の「時間の待ち」)。タスクの項はそのタスクの持ち主の区画に、予定した仮想のシグナルは worker 0 の区画に置き、集める地点は自分の区画だけを満期にする
- `Task a` の値は、セルの番号と run の `Shared` (登録表と mail) を持つ `TaskHandle` を中身にした、`lin` ビットの立つ `Foreign` である
- mail `Mail`はrunに1つの項の列で、`Shared`が持ち、葉のlockで守る。項は、落ちたハンドル、持ち主が自分のタスクに付けた取り消し、監視のスレッドが中継したシグナルの3つである。取り消しの項は積んだworker (タスクの持ち主) の番号を持つ。項があることをlockなしで読む旗`pending`も持つ。ハンドルの`Drop`は、`take`が受け取っていなければ項を積むだけで、セルにも登録表のlockにも触れない。破棄処理はヒープの`decref`の中で走り、そのとき登録表のlockを持っていることがあるためである。mailの処理 (`drain`) では、mailのlockの下で、自分が取り出してよい項を積んだ順に取り出し、項ごとに登録表のlockを取って処理し、lockを放してからその項のdriverへの取り消しと語の破棄を行う。落ちたハンドルの項では、終わったセルはその場で放し、終わっていないセルには、終わったときにすぐ放す印と取り消しの印を付ける。取り消しの項では、下の「取り消しの届け方」のとおりに待ちを外す。項の処理と語の破棄が新しい項を積むので、mailの処理は項がなくなるまで繰り返す。mailを処理するのは、どのworkerでも、ループが受け箱を取る所である ([スケジューラ](scheduler.md)の「workerのループ」)。落ちたハンドルのセルとタスクのIDを、runの終わりまで残さないためである。落ちたハンドルとシグナルの項は最初に集めたworkerが処理し (シグナルの項はworker 0..N-1だけが取り出し、分かれたrunのメインのworkerは取り出さない)、終わったタスクの値を落とすときは、そのworkerの`Ctx`で`with_worker`を使う。取り消しの項はその持ち主だけが取り出し、ほかのworkerは順を保って残す。待ちを外すことは持ち主だけが行い、持ち主が次に集めるまで、そのほかのタスクを動かさないためである。項が残る間は`pending`が立ったままである。取り消しの項は持ち主が動いている間に積み、持ち主は眠る前に集めるので、眠っているworkerの取り消しの項がmailに残ることはない
- セルが持つ語は数えた参照で、実行系が1回入れて1回出す。登録表の`Drop`はヒープに触れない。誤りで止まったrunと、`exit`が捨てたrunでは、runの登録表を、すべてのworkerをjoinした後にヒープに触れずに捨てる
- ほかのタスクのIDの値を放すときは、`Ctx::switch_task((), ID)`でそのIDに替えて`decref`し、もう一度`switch_task`で元の`evv`とworkerに戻す(`with_worker`)。RCには触れない

### 操作の記録

`std.Net`、`std.Stream`、`std.Exec` の待つ関数 ([標準ライブラリ](stdlib.md) の「`std.Net`」、[標準ライブラリ](stdlib.md) の「`std.Stream`」、[標準ライブラリ](stdlib.md) の「`std.Exec`」) は、driver に出した操作を登録表の記録で追う。driver は語を見ないので ([I/O](io.md)の「時計と driver」)、操作に貸した記憶の物体は記録が持つ。

- 記録は登録表のセルの4つ目の種類で、同じ添字とgenerationの表に入る。driverの鍵は記録の番号 (`(generation << 32) | index`) そのもので、記録は受け付けから取り出しまで1つの番号を持つ。generationは記録を放すときにだけ進むので、保留の鍵は互いに違い、放した記録の古い鍵は新しい記録に当たらない。記録は、操作の種類 (読み、行の読み、書き、待ち受け、受け、接続、書く側の閉じ、no-delayの設定、ファイルを開くこと、子の待ち、プールの仕事 (`OpKind::Job`) のどれか。待ち受けと接続は誤りの文言のprefixを、読み、行の読み、書きは受け付けたストリームから決めたprefixの元を、開くことは開くパスと書き手かを、子の待ちは段のプログラムを、プールの仕事は仕事の出どころとプールが返した箱を持つ)、段階 (端が読めるようになるのを読みが待つ`Probe`、driverが記憶を使っている`Transfer`、完了が届いた`Done(結果, 取り消しだけで終わったか)`のどれか)、受け付けたタスクの論理的なworker ID、bufferとストリーム (受けではリスナー) と完了から作ったハンドルの語、待っているタスク、待ちの期限の輪の鍵、取り消しを頼んだか、期限が来たかを持つ。記録は、受け付けたタスクの持ち主のworker (`owner`)、driverを持つworker (`host`)、持ち主が作ってまだdriverに出していない操作 (`pending_op`)、hostがdriverに出してまだ結果を受け取っていない印 (`submitted`)、hostが受け取ってまだ当てていない結果 (`arrival`) も持つ。記録の状態は、操作のない`Idle`、操作を置いた`Queued`、driverに出した`InDriver`、結果を置いた`Arrived`で、持ち主が結果を当てて段階を進め、次の操作があればまた`Queued`に戻る。登録表は鍵から記録への表を持たず、workerごとの区画に、そのworkerがhostで`InDriver`にある記録の数`in_flight`を持つ。完了を受ける使い回しの列は`Scheduler`が持つ
- 記録の語は `Depot` で公開しない。`Heap::share` は届く `Unr` の物体を共有にするので、公開すると driver に貸す物体の一意さが崩れるためである。語は受け付けたタスクの ID の物体のまま記録が持ち、そのタスクの外で記録の語に触れるときは `with_worker(記録の worker ID)` の下で行う
- `std.Async.OpId`の値は記録の番号そのもので、ヒープの物体を指さない(「セルと登録表」)。受け付けの行が返し、待ちと取り出しの行が読む。tokenを受ける行(`op_ready`、`park_io`、`park_io_until`、`op_listener`、`op_stream`、`op_outcome`、`op_done`、取り出しの行)はどれも、同じ手順でtokenから記録を引く。生きた記録のセルでなければ内部の誤り`an op names no record`にする。放した記録の古いtokenと前のrunのtokenはgenerationで見分ける。記録のworker IDが呼んだタスクの論理的なworker IDと違えば、内部の誤り`an op is used by another task`にする。速いモードではworker IDがいつも0なので、この比べは検査モードでだけ効く。取り出さずに終わった記録はrunの終わりの`sweep_all`が放し、残ったtokenの確かめはしない。`exit`と誤りで終わるrunは記録を残して正当なためである
- `std.Net.TcpListener`の値は、driverのハンドルと待ち受けるポートと`HandleBin`を持つ`NetListener`を中身にした、`lin`ビットの立つ`Foreign`である。`std.Net.TcpStream`、`std.Stream.Reader`、`std.Stream.Writer`の値は、ハンドルと、何を開いたか (`Origin`。ソケットなら相手の番地、ファイルなら開いたパス、子のpipeならプログラムの名前とどちらの向きか) と`HandleBin`を持つ`IoStream`を中身にした、同じ形の`Foreign`である。emlの型は3つで別々だが、Rustの中身は同じである。受けたまままだ縛っていないストリームは、ハンドルと`HandleBin`の代わりに`RawSocket`を持つ ([I/O](io.md)の「時計とdriver」)。どちらの`Drop`もdriverに触れず、ハンドルを`HandleBin`に積むだけである。縛っていないストリームの`Drop`は、`RawSocket`をその場で落として閉じる。どのdriverのハンドルでもないためである。driverは次の待ちか完了の取り出しか`quiesce`で閉じる。落としたスレッドがhostのスレッドでなければ、`Drop`が葉のlockで積んだ後に、binの印をlockを取らずに立てる。印は、ストリームとリスナーが`Arc`で持つhostのbin (`HostBin`) にあり、比べるのは落としたスレッドとbinを作ったhostのスレッドである。hostが自分のdriverの待ちか条件変数で眠っていると、binを空にする時が来ないためである。印はそのworkerの集める地点の終わりで見て、まだ誰も起こしていなければ、どのlockも持たずにhostを起こす。hostは集める地点で印を下ろし、`in_flight`が0でもdriverの`completions`を呼んでbinを空にさせる。本物の時計でworkerが2つ以上あるrunでは、hostのスレッドで落としたときも、誰も起こさない別の印を立てる。相手のストリームがほかのworkerのdriverでEOFを待つ間、hostがdriverに出した操作のないタスクだけを走らせると、hostはdriverで眠らず、印がなければ集める地点もbinを空にしないためである。ほかのrunではhostのスレッドで落としても印を立てないので、workerが1つのrunでは何も変わらない。仮想の時計のrunでは、どのworkerの操作もworker 0のdriverに出すので、相手の待ちがworker 0の`in_flight`に数えられ、集める地点がbinを空にする。印を見るworkerは、runの表の欄に置いたhostのbinを読む。binはrunごとに作り直すので、runが終わった後にハンドルを落としても、その印は誰も見ず、誰も起こさない
- 書きの受け付け (`submit_write`) は、bufferとストリームを記録に移す。bufferは写さず、共有の`Bytes`もそのまま貸す。記録は受け付けから取り出しまでbufferの参照を1つ持ち、その間に別の参照から書き換える操作はどれも一意を求めて写すので、貸した中身は変わらない ([オブジェクトモデル](object-model.md)のT10の行)。driverには`Heap::bytes`の位置から作った`RawBuf`で`Op::Write`を出し、段階を`Transfer`にする。取り出しの`take_bytes`は同じbufferを返す。どの受け付けも、bufferを貸して操作を作るところまでを登録表のlockの外で行い、lockの下で記録を表に入れて番号を決め、操作を記録に置く。hostがほかのworkerなら、同じ区間でhostへ`Submit`を送る ([スケジューラ](scheduler.md)の「I/Oの受け持ち」)。hostは、記録に`submitted`を立てて`in_flight`を1つ足すのと同じ区間で、取り消しの印 (`cancelling`か`timed_out`) を読んで操作を取り出し、lockを放してからdriverに出す。印が立っていれば、出した後に取り消しを頼む。取り消す側は、同じくlockの下で印を立ててから`submitted`を読み、立っていれば、hostが自分なら自分のdriverに頼み、ほかのworkerなら同じ区間でhostへ`CancelIo`を送る。立っていなければ何も頼まない。2つの区間はlockで順に並ぶので、どちらかが必ず相手の印を見る。driverが`Submit::Done`を返せば、短いlockの区間で結果を置き、集める地点の完了と同じく記録に当てる。誤りで終わっても記録は終わった記録として残り、取り出しの行が放す。読みの受け付け (`submit_read`) も同じくbufferとストリームを移し、ここでは写さない。bufferが一意 (`Heap::is_unique`) で、長さの後ろの空きが8バイト以上あれば、その空きを`Heap::bytes_lend`で65 536バイトまで貸し、`Op::Read`を出して段階を`Transfer`にする。一意でないか空きが8バイトより少なければ、容量を足さずに、端が読めるようになるのを待つ`Op::Readable`を出して段階を`Probe`にする。何も来ない端の読みは、呼び手が空きを渡さない限り記憶を持たない。8バイトの下限は、確保器が長さを語に切り上げた余り (0〜7バイト) に読む量を決めさせないためである。受け付けの行は預かる印のない普通の消費の行である
- 書く側の閉じと no-delay の設定の受け付け (`submit_shutdown_write`、`submit_set_nodelay`) は、ストリームを記録に移して `Op::ShutdownWrite` か `Op::SetNodelay` を出し、段階を `Transfer` にする。driver はどちらも受け付けで終えるので、持ち主が host なら受け付けの中で記録が終わる。host でなければ、ほかの操作と同じく `Submit` で host に送り、host の結果を持ち主が当てる
- ファイルを開く受け付け (`std.Stream.submit_open`) は、パスを写して手放し、呼んだworkerの上でHostの`open_raw`にファイルを開かせる ([オブジェクトモデル](object-model.md)の「Host」)。開けなければ記録を作らずに、`FileIn.open`と同じ種類と文言のIOの失敗を`failed`に渡す。開けたファイルは`RawFile`のまま`Op::Adopt`で出し、hostは呼んだタスクの持ち主のI/Oを受け付けるworker (`Run::io_worker(k)`) である。`Adopt`はhostのdriverが受け付けで終えるので、hostが自分なら受け付けの中で決着する。hostがほかのworker (仮想の時計のworker `k` ≥ 1) なら、持ち主は`Submit`と`Completion`の往復の間だけ待つ。結果の`Done::Handle`は、`connect`の`Done::Stream`と同じく、集める地点でhostに縛った`IoStream`にする。取り消しを頼んだ記録でも作るので、待つ間に取り消されたタスクの包みは`finish`でそれを落とし、ハンドルはhostのbinに積まれて閉じる。取り出さずにrunが終われば、`sweep_all`が記録と一緒に落とす
- `std.Exec.Child` の値は、段ごとのプログラムの名前と Host の `Process` と回収した終了コード、まだ取り出していない標準入力、標準出力、標準エラーの pipe の親の端を持つ `ExecChild` を中身にした、`lin` ビットの立つ `Foreign` である。親の端は受けたソケットと同じく縛らずに持ち (`RawResource::PipeWrite` と `RawResource::PipeRead`)、`Exec.stdin`、`Exec.stdout`、`Exec.stderr` が、子の pipe を `Origin` にした縛らない `IoStream` にして返す。それから後は受けたストリームと同じく、最初にハンドルを引く受け付けが、受け付けた worker の driver に取り込む (下の項)。`ExecChild` の `Drop` は、取り出していない端を閉じ、まだ回収していない段の子をすべて kill してから、先頭から Host の `wait` で待ち、誤りを捨てる
- 子の待ちの受け付け (`std.Exec.submit_wait`) は、子を記録に移し、先に取り出していない標準入力の端を閉じる。段がまだ回収しておらず、Host がその段の `RawProcess` を渡せば (`Process::raw`。[オブジェクトモデル](object-model.md) の「子のプロセス」)、`Op::Wait` を出して段階を `Transfer` にする。回収した段と、`raw` が `None` の段の記録は、driver に何も出さずに受け付けの時点で終わった `Done(Ok(0))` にする。記録の持ち主と host は、どちらも呼んだタスクの worker である。本物の時計の run では各 worker が自分の I/O を受け付け、仮想の時計の run では起動の行が子を作らないので、ほかの worker を host にする道はない。起きれば内部の誤り `a wait is submitted on a worker that hosts no I/O` にする。待ちの完了は `Ok(0)` で、`op_outcome` は書きと同じ規則で番号を決める。`std.Exec.op_child` は終わった記録から子を移し出し、`op_prefix` は ``cannot wait for `<program>` `` を返す。回収 (`reap`) は記録の外で、知らせの後に Host の `Process::wait` を呼び、終了コードを段に覚える。1つの `Child` の段は1つのタスクが順に待つので、1つの driver に出す保留の `Wait` は子ごとに1つまでである ([I/O](io.md)の「時計と driver」の `Wait`)
- `blocking`のCの呼び出しの受け付け (`eml_x_c_submit`) は、ヒープの語を記録に移さない。記録は語を持たず、仕事の出どころ (Cの関数の番号) とプールが返した箱だけを持つ。引数の物体は、待つタスクの継続が取り出しまで生かす。記録のhostは、ストリームを持たない記録と同じく呼んだworkerのI/Oのhostで、仕事はほかの操作と同じ受け付けと完了の道でhostのdriverに届く ([ネイティブの実行系](native.md)の「`blocking`の呼び出し」)
- 待ち受けと接続の受け付け (`submit_listen`、`submit_connect`) は `host` の中身を写して手放し、`host` とポートを確かめてから `Op::Listen` か `Op::Connect` を出す。確かめに落ちれば操作を出さず、種類 `Other` の IO の失敗を `failed` に渡す。受けの受け付け (`submit_accept`) はリスナーを記録に移して `Op::Accept` を出す。どれも buffer を持たず、driver は記憶を使わないので、段階を `Transfer` にする
- ストリームのハンドルを引く受け付け (`submit_read`、`submit_read_line`、`submit_write`、`submit_shutdown_write`、`submit_set_nodelay`) は、ストリームが受けたまままだ縛っていなければ、記録を作る前に持ち主の worker の driver に `adopt` で取り込み、持ち主の worker に縛る ([I/O](io.md)の「時計と driver」)。持ち主の worker にまだ driver がなければ先に作る。取り込みは持ち主のスレッドの上で行い、それから後のそのストリームの操作の host は持ち主の worker である。driver が取り込みを断れば、ソケットはそこで閉じ、ストリームは `Bind::Lost` になる。その受け付けは driver に操作を出さず、断った誤りの `Done` の記録を作る。それから後の受け付けも、driver に出さずに種類 `NotConnected` の誤りの `Done` の記録を作る。縛っていないストリームを、自分の I/O を受け付けない worker で使うことはない。本物の時計の run では各 worker が自分の I/O を受け付け、仮想の時計の run のテストの driver は `Done::Accepted` を返さないためである。起きれば内部の誤り `an unbound stream is used on a worker that hosts no I/O` にする
- 待ち (`park_io`、`park_io_until`) は、token から記録を引き、すでに待つタスクがいれば内部の誤り `an op is awaited twice` にする。待つ間はタスクのセルが継続を持つ。待ちの登録はその記録の操作の待ちである。`park_io_until` の期限は待ちの属性で、記録が輪の鍵を持つ (「時間の待ち」)
- driver の操作の結果は、受け付けの `Submit::Done` か、集める地点 ([I/O](io.md)の「時計と driver」) の `completions` から届く。どちらも同じ決着で記録に当てる。集める地点は、`in_flight` が 0 なら driver に触れない。そうでなければ `completions` を呼び、driver の順に、鍵を記録の番号として引く。driver に出した生きた記録を指さなければ (generation の古い鍵を含む)、内部の誤り `a completion names no op` にする。結果を記録に置いたら `in_flight` を1つ減らし、持ち主が当てる。host が持ち主なら同じ区間で当てる。持ち主がほかの worker なら、host は記録の語に触れず、待つタスクがいるときだけ同じ区間で持ち主へ `Completion` を送る。いなければ、持ち主が次に `op_ready` か待ち (`park_io`、`park_io_until`) の区間で、決める前に当てる。どちらも登録表の lock の下で待つタスクを読むので、結果を置いた記録を待つタスクが知らせを受けずに止まることはない。当てた結果が次の操作を出すとき (`Probe` の後の `Read` など) は、受け付けと同じ道で host に出す。決着は段階を `Done(結果, 完了の cancelled)` にし、期限の輪の項があれば外す。待つタスクがあれば、待ちの登録を空にし、継続を取り出して、記録の番号を token にした再開の仕事 `ResumeIo` を列の後ろに積む。渡す `Wake` は、取り消しを頼んだ記録なら `Cancelled`、ほかは `Woke` である
- 空きの足りない読みが読めるようになるのを待つのは、ソケットのストリームだけである。ファイルと子の pipe のストリームの読みと行の読みは、空きがなければ受け付けで、行の連鎖の次の周では周の終わりで、ソケットの `Probe` の完了と同じ規則で広げて貸し、`Readable` を出さずに段階を `Transfer` から始める。ファイルの読みはプールの仕事で、読めるかを問う操作がないためである ([標準ライブラリ](stdlib.md) の「`std.Stream`」)。pipe にも読めるかを問う操作を作らず、ファイルと同じ道で読む。一意でない buffer は広げるときの1回だけ写す
- 空きの足りないソケットの読みは、1つの記録で driver の操作を2つ使う。`Probe` の完了は、取り消しを頼んだ記録か期限が来た記録なら buffer を貸さずに、取り消しだけで終わった `Done(誤り)` にし、誤りなら `Done(その誤り)` にする。`Ok` なら、端が読めるようになった (データか EOF) ので、buffer を広げる。容量が `長さ + max(長さ, 65 536)` 以上の新しい `Bytes` を作って中身を写し、記録の buffer をそれに替えて元を手放す。その空きのちょうど 65 536 バイトを `Heap::bytes_lend` で貸し、段階を `Transfer` にして `Op::Read` を同じ鍵で出す。待つタスクはそのまま待つ。`Readable` が受け付けで `Submit::Done` になれば、受け付けの中で続けて広げて貸す。続けて出した操作も driver がその場で終えれば、同じ記録で続けて決着させる。容量を長さだけで決めるので、足し続ける読みの写しは合わせて線形に収まり、一意でない buffer の写しも広げるときの1回だけである。どちらの道でも、1回の読みが足すのは 65 536 バイトまでである ([標準ライブラリ](stdlib.md) の「`std.Net`」)。`Readable` は EOF でも終わるので、その後の読みが `Ok(0)` を返すことが EOF のただ1つの知らせである
- 読みの `Transfer` の完了が `Ok(n)` なら、外が書いた `n` バイトを `Heap::bytes_commit` で buffer の長さに確定してから `Done(Ok(n))` にする。取り消しを頼んだ記録でも確定する。読んだバイトを捨てずに buffer を返すためである。buffer の操作 (`bytes_extend`、`decref`、`bytes_lend`、`bytes_commit`) は記録の語に触れるので、`with_worker(記録の worker ID)` の下で行う。その誤りは検査モードの前提の違反で、壊れた run にする。driver に出す前に返すので、貸したままの記憶は残らない。確保量の上限は誤りにせず、`MEMORY` のビットで次の安全点に止まり、run の後の `quiesce` が読みを取り消す
- `IoStream` は、`read_line` が読んでまだ返していないバイトの buffer (`Vec<u8>`) と、そのうち返した長さを持つ。`read_line` で読まないストリームでは buffer は空で、確保も持たない。残りがなくなれば確保を放す
- `std.Net` の `submit_read` は、ストリームの buffer に残りがあれば、その先頭の 65 536 バイトまでを記録の buffer の後ろに足して返したことにし、driver の操作を出さずに `Done(Ok(足したバイト数))` の記録を作る。`submit_read_line` は、buffer の残りに改行があれば、行を切り出して同じく終わった記録にする。受け付けの時点で終わった記録は driver に操作を出さないので、`in_flight` に数えない。待ちは下の速い道で続け、完了は数えない
- 行の読み (`submit_read_line`) は、ストリームを記録に移し、記録の buffer を持たない。残りに改行があれば、受け付けの時点で終わった記録にする (上の項。行の中身が上限を超えていれば、下の上限の誤りの `Done` にする)。なければ `Op::Readable` を出して段階を `Probe` にし、行の連鎖を始める。ただし、ストリームの buffer の返したバイトを詰めた後の空き (`Vec` の容量と長さの差) が 8 バイト以上あれば、`Op::Readable` を出さずに、その空きを 65 536 バイトまで貸して `Op::Read` を出し、段階を `Transfer` にする。どの周の始めも同じ規則で決める。`Probe` の完了の扱いは読みと同じだが、`Ok` なら、返したバイトを詰め、`reserve_exact(max(長さ, 65 536))` で広げて、空きの 65 536 バイトを貸し、`Op::Read` を同じ鍵で出す。貸す空きは未初期化のままで、0 で埋めない。`Transfer` の完了は、`Ok(n)` なら空きのうち `n` バイトを長さに確定し、誤りなら何も確定しない。確定の前に長さを書き換えない。続けて次のように決める。誤りなら `Done(その誤り)` である。`n == 0` (EOF) か、新しく読んだバイトに改行があれば、残りの最初の行 (EOF では改行のない残りすべて) を決める。行の中身 (終わりの `\n` か `\r\n` を除いたバイト、EOF では残りのすべて) が 1 048 576 バイトを超えれば `Done(誤り a line is longer than 1048576 bytes)` にし、そうでなければ行を切り出し、UTF-8 なら新しい文字列に、UTF-8 でなければ新しい `Bytes` に1回だけ写して記録に持たせ、どちらに写したかを記録に印して `Done(Ok(0))` にする。受け付けの時点で切り出す行も同じである。取り消しを頼んだ記録か期限が来た記録なら、取り消しだけで終わった `Done(誤り)` にする。残りの長さが 1 048 576 バイトを超えれば同じ上限の誤りの `Done` にする。ただし最後のバイトが `\r` なら、`\r\n` の始まりかもしれないので、それを除いた長さで比べる。どれでもなければ、次の周を上の規則で始める。空きが残っていれば同じ鍵で `Op::Read` を出し、なければ段階を `Probe` に戻して `Op::Readable` を同じ鍵で出す。待つタスクはそのまま待つ。期限は行の連鎖の全体に付き、止めたときも読んだバイトはストリームの buffer に残る。ストリームの buffer の操作は記録の語に触れるので、`with_worker(記録の worker ID)` の下で行う
- 完了の中身の `Done::Listener` と `Done::Stream` は、集める地点で `with_worker(記録の worker ID)` の下で `NetListener` か `IoStream` の `Foreign` にし、記録に持たせる。受けの `Done::Accepted` は、ソケットを縛らずに持つ `IoStream` にする。開くことの `Done::Handle` は、開いたパスを持つ `IoStream` にする。結果は `Ok(0)` にする。取り消しを頼んだ記録でも作り、`finish` が落とす。記録の種類と中身の種類が合わなければ、内部の誤り `an op completes with another kind of result` にする
- `op_outcome` は終わった記録の結果の番号を返す。成功なら 0、期限が来ていて完了が取り消しだけで終わった誤りなら 1、誤りの種類が ConnectionReset、BrokenPipe、ConnectionAborted なら 2、ConnectionRefused なら 3、AddrInUse なら 4、TimedOut なら 5、ほかの誤りなら 6 である。書く側の閉じと no-delay の設定の記録は、誤りの種類によらず 6 である。取り消しを頼んだ記録も同じに決める。包みはその番号を見ない。`op_done` は記録の段階が `Done` かを返す。予算を使わず、取り消しの地点も読まず、何も数えない。host が置いてまだ当てていない結果 (`arrival`) も当てない。当てると、答えが host の進み具合で変わるためである。そのため、受け付けで終わる操作の `op_done` は、持ち主が host のときだけ真になり、どこに置いたタスクかだけで決まる
- `op_stream` (`std.Net` の `op_listener` と、`std.Stream` の `op_reader` と `op_writer` も同じ) は終わった記録からストリームかリスナーを移し出す。`std.Stream` の `op_prefix` は、終わった記録の誤りの文言の前に付ける語 (`finish` が番号 6 の失敗に付けるものと同じ) を新しい文字列で返す。取り出し (`take_bytes`、`take_listener`、`take_stream`、`take_reader`、`take_writer`、`take_line`、`take_line_bytes`、`finish`) は、終わった記録と受け付けたタスクを確かめ、残ったストリームを手放して記録を放し、結果と buffer を返す。終わっていなければ内部の誤り `an op is taken before its completion` にする
- 終わった操作の速い道 (`op_ready`) は、stdの`io_wait`と`io_wait_until`が待つ前に呼ぶ ([内部の機能](internal.md)の「stdのモジュールをまたぐ面」)。tokenから記録を引き、すでに待つタスクがいれば内部の誤り`an op is awaited twice`にする。続けて、記録の段階によらず操作の予算を使う。書きの記録は、1に書く長さを512で割った商を足した数を使い、残りより多ければ残りをすべて使う。ほかの記録は1つ使う。記録の段階が`Done`でなければ1 (待つ) を返し、何も数えない。待つ側の`park_io`か`park_io_until`が数えるためである。`Done`でも、今のタスクの取り消しの地点が投げるなら1を返す。地点を読むだけで、`cancels`は数えない。`Done`で地点が投げなければ、`ms`が正なら`timers`を1つ数える。予算が残れば`parks`を1つ数えて0 (続ける) を返す。切れれば`parks`を数えずに、タスクに譲るところの印を付ける。続けて`op_ready`の行が集める地点になり、OSを見てから集める ([I/O](io.md)の「時計とdriver」)。集めた後に実行待ちの列が空でなければ2 (先に譲る) を返す。空なら印を下ろし、予算を128に戻し、`parks`を1つ数えて0を返す。2の待ちは続く`reschedule`の`ready`が数え、印のある再開 (`resumed`) は取り消しを数えない。stdの包みはその`Wake`を見ず、次の取り消しの地点が数えて投げるためである。予算を使い切った待ちはparkするか、譲るか、続けるので、その再開か続けるときに予算を戻す。そのため`parks`は`io_wait`と`io_wait_until`の呼び出しの数、`timers`は地点で取り消されなかった正の期限の数で、予算の切れる位置もあわせて、操作が受け付けで終わったかによらない
- 1つの token に記録は1つで、1つのタスクの待ちの登録は1つである。driver の `cancel` を呼ぶのは、待つ前の取り消しと過ぎた期限 (`park_io`、`park_io_until`)、満ちた期限 (`expire`)、mail の処理の取り消し (`unpark`)、取り出す区間で取り消しの印を読んだ host が `Submit::Pending` の後に頼む取り消し、`quiesce` だけである。どれも、まだ driver に出していない記録には頼まず、印を立てるだけにする。記録を放すのは、受け付けたタスクの取り出しと、run の終わりの `sweep_all` だけである

### 待ちの2種類

- 継続の待ち (`Waiter::Task`): `Async`の操作で待つタスクはスタックを持たず、継続のクロージャだけになる。継続は待つタスクのセルが持ち、待つ相手のセルの待ち手はタスクのセルの番号だけを持つ。起こす側は待ちの登録を空にして起こし (`Woken`) を作るだけで、継続はセルに残す。持ち主のworkerが`take_wake`でセルから継続を取り出して再開の仕事を作る (「セルと登録表」)。再開は、新しいタスクの項で`resume_task`に入る。この待ちは動かせて、取り消せる。節は継続を預けて戻り、エントリも戻る。シグナルの待ちもこの待ちで、登録表がシグナルの種類ごとに待ち手の列を持ち、待ち始めた順に並べる。列の項はいつも、そのシグナルを待っている生きたタスクを指す。届けると列のタスクをすべて起こして列を空にし、取り消しは列から項を外し、runの終わりの`sweep_all`は列を空にする。`compute`の仕事を待つタスクもこの待ちで、仕事のセルの待ち手になる。ただし仕事の待ちは取り消しで外れない (「取り消しの届け方」)
- `par`のjoinの待ち: `par`の親は、スタックを持ったまま自分の欄の区間で子の終わりを待つ。登録表を通らず、取り消しの地点でもない ([スケジューラ](scheduler.md)の「`par`のforkとjoin」)。根のスコープは待たれない。`main`の項は根を置いて戻り、ループは根のスコープが閉じてから結果の項を開く ([ネイティブの実行系](native.md)の「タスク」)

### 命令

`std.Async`の行は、行ごとに次のとおりに動く。行の中に安全点を置かない。語の引数は、LIRの所有の規則により呼ぶ側が持つ参照で、行がそれを預かる。

- `start_raw g`: 今のタスクのセルの今のスコープに、新しいタスクを置く。登録表のlockを取る前に`Ctx::reclaim_if_due`を呼ぶ。スコープの旗か、加わるタスクを取り消す印が立っていれば、新しいタスクのビットを立てる。核の`start`を呼ぶ前に、行はまだ印のない根に印を付ける ([オブジェクトモデル](object-model.md)の「セッションの根」)。核の`start`は、`fork_worker`で新しいIDを出し、`g`に`share(.., 新しいID)`で印を付け ([スケジューラ](scheduler.md)の「`par`のforkとjoin」と同じ)、`Placed`のセルを作り、スコープの属するタスクの一覧に加え、ハンドルを作る。行はハンドルを返し、持ち主が自分なら始める仕事を列の後ろに積む
- `start_main_raw g`: `start_raw`と同じく新しいタスクを置くが、タスクを固定し、持ち主をメインのworkerにする。今のタスクが固定したタスクなら、`start_raw`と`start_in_raw`の新しいタスクも同じく固定する
- `start_off_main_raw g`: `start_raw`と同じく新しいタスクを置くが、固定しない。今のタスクが固定したタスクでも同じである
- `root_start g`: `main`の項の中でだけ動き、ほかでは内部の誤り (`a root starts outside the main item`) にする。親も開いたタスクも持たない根のスコープを開き (写す旗はないので、旗は立たない)、`start_raw`と同じくそこにタスクを固定せずに置き、ハンドルを返す。根のタスクは呼んだworkerに置き、根は核に置く。`main`はそのまま戻り、ループは根のスコープが閉じてから結果の項を開く ([ネイティブの実行系](native.md)の「タスク」)
- `finish_ok x`: 先に x を今のタスクの ID に預ける (`share(x, 今のタスクの ID)`)。受け手が今の ID なので所有は動かず、`Unr` の物体に印が付くだけである。タスクの ID が結果の預かる ID になる ([オブジェクトモデル](object-model.md) の「論理的な worker ID」)
- `finish_ok x`、`finish_io k m`、`finish_panic m`: 終わり方を動いている項に預ける。文言はRustの文字列に写して手放す。核に渡すのは、項が戻った後の`enter`である (下の「終わり」)
- `task_cell t`: ハンドルを借りて、そのセルの番号を`std.Async.Cell`の値として返す。ハンドルを消費するのは、組を作る後の`con`である([Core IR](core-ir.md)の「組を返すextern」)
- `park c k`: 今のタスクのセルの状態を「待っている」にし、継続`k`でセル`c`を待つ。待つ前に下の「取り消しの届け方」の規則を確かめる。`c`がもう終わっているか閉じていれば、すぐ再開する仕事を列の後ろに積む。そうでなければ`k`を今のタスクのセルに置き、そのセルを`c`の待ち手に積み、`c`が終わるか閉じたときに再開する仕事にする。終わったセルにも近道をせず、いつも継続を渡す。`c`が仕事のセルなら、取り消しの規則を先に確かめない。今のタスクが仕事を出したタスクでなければ内部の誤り`a task waits for the job of another task`にする。仕事が終わっていれば待ち手を登録せずにすぐ再開の項を列の後ろに積み、そうでなければ今のタスクを仕事のセルの待ち手にする (「取り消しの届け方」)。行は`()`を返し、`start_task`のhandlerの節がそのまま戻るので、タスクの項が終わる
- `ready k`: 今のタスクのセルの状態を「待っている」にし、待ちの登録を実行待ちにして、`k`を再開する仕事を列の後ろに積む。`yield_now`が使う
- `park_time ms k`: `ms`が正なら今の時刻を切り上げたミリ秒で読み、今のタスクのセルを継続`k`で`ms`ミリ秒眠らせる (下の「時間の待ち」)。すぐ再開する仕事ができれば列の後ろに積む。行は`park`と同じく`()`を返して終わる。`sleep_ms`が使う
- `park_drain s k`: 今のタスクのセルの状態を「待っている」にし、継続`k`でスコープ`s`に属するタスクがなくなるまで待つ。`s`を閉じない。待つ前に「取り消しの届け方」の規則を確かめる。`s`が閉じているか、放したセルか前のrunの値か、属するタスクがなければ、すぐ再開する仕事を列の後ろに積む。そうでなければ`k`を今のタスクのセルに置き、`s`の待ち手に積む。積む前に、もう`s`を待っていない待ち手の項と、今のタスクの古い項を除く。閉じないスコープは何度も待たれるので、取り消しで外れた項が残り続けないようにするためである。行は`park`と同じく`()`を返して終わる。`drain_within`が使う
- `park_send c k`と`park_recv c k`: `park`と同じく、今のタスクのセルの状態を「待っている」にして`parks`と`channel_waits`を数え、「取り消しの届け方」の規則を確かめる。すぐ戻れるなら`Woke`で再開する仕事を列の後ろに積み、そうでなければ継続`k`でchannel `c`の送り手か受け手の列に登録する。`park_recv`は登録の後、積めるようになれば送り手を1つ起こす (下の「channel」)。`c`が生きたchannelのセルでなければ (放したセル、前のrunの値、タスクかスコープのセル)、閉じて空のchannelと同じく、すぐ`Woke`で再開する。行は`park`と同じく`()`を返して終わる。`std.Chan`の`send`と`recv`が`std.Async`の`chan_wait_send`と`chan_wait_recv`を通して使う
- `park_io op k`: token `op`の記録を待つ (「操作の記録」)。今のタスクのセルの状態を「待っている」にして`parks`を数え、「取り消しの届け方」の規則を確かめる。取り消しの地点なら`cancels`を数え、記録に取り消しを頼んだ印を付ける。記録が終わっていれば`Cancelled`で再開する仕事を列の後ろに積み、終わっていなければdriverに取り消しを頼んで待つ。driverがbufferを使い終わるまで返せないためである。印があるので、取り出しの行は終わった操作の誤りを投げず、包みが結果によらず`Cancelled`を投げる。取り消しの地点でなく、記録が終わっていれば`Woke`で再開する仕事を積む。待つときは、継続をセルに置く。行は`park`と同じく`()`を返して終わる
- `park_io_until op ms k`: `park_io`に`ms`ミリ秒の期限を付けた待ちである。`ms`が正なら今の時刻を切り上げたミリ秒で読む。取り消しの地点の規則と記録が終わっていたときの道は`park_io`と同じで、そのときは期限を付けない。`ms`が正で取り消しの地点でなければ、記録が終わっていても`timers`を数える。実際に待つときは、`ms`が0以下ならdriverに取り消しを頼んで記録に期限が来た印を付け、正なら輪に期限を載せる (「時間の待ち」)。行は`park`と同じく`()`を返して終わる。`Net.accept_within`、`Net.read_chunk_within`、`Net.read_line_within`が`std.Async`の`io_wait_until`を通して使う
- `op_ready op ms`: token `op`の記録が終わっていて、待たずに続けてよいかを返す (「操作の記録」)。tokenは借りるだけで、組を作る後の`con`が返す。待ちの登録も継続も作らない。`std.Async`の`io_wait`と`io_wait_until`が使う
- `park_signal s k`: 今のタスクのセルの状態を「待っている」にして`parks`を数え、「取り消しの届け方」の規則を確かめる。取り消しの地点なら`cancels`を数え、`Cancelled`で再開する仕事を列の後ろに積む。そうでなければ継続`k`をセルに置き、シグナル`s` (0が`Interrupt`、1が`Terminate`) の待ち手の列の後ろに積む。`s`がほかの値なら内部の誤り (`a signal number is out of range`) にする。`std.Async`の`signal_wait`が番号を確かめるので、検査を通ったプログラムからは届かない。行は`park`と同じく`()`を返して終わる。`Signal.wait`が`signal_wait`を通して使う
- `submit_listen host port`と`submit_connect host port`: 今のタスクのworker IDで記録を作って待ち受けか接続を出し、tokenを返す。`host`かポートが確かめに落ちれば、種類`Other`のIOの失敗を`failed`に渡す (「操作の記録」)
- `submit_accept l`: 今のタスクのworker IDで、リスナー`l`を移した記録を作って受けを出し、tokenを返す
- `submit_write b s`: 今のタスクのworker IDで記録を作り、`b`を写さずに貸して書きを出し、tokenを返す (「操作の記録」)
- `submit_read b s`: 今のタスクのworker IDで記録を作る。bufferが一意で空きが8バイト以上あれば空きを貸して読みを出し、そうでなければ容量を足さずに、ストリームが読めるようになるのを待つ操作を出す。ストリームのbufferに残りがあれば、操作を出さずに終わった記録を作る。tokenを返す (「操作の記録」)
- `op_listener op`と`op_stream op`: 借りたtokenの記録からリスナーかストリームを移し出して返す。tokenを消費するのは、組を作る後の`con`である
- `op_outcome op`: 借りたtokenの終わった記録の結果の番号 (「操作の記録」) を返す。終わっていなければ内部の誤り`an op is taken before its completion`にする。tokenを消費するのは、組を作る後の`con`である
- `take_listener op`と`take_stream op`: tokenを消費して記録を放し、完了から作ったリスナーかストリームを返す。番号が0でなければ内部の誤り`an op is taken after it failed`にし、`take_listener`が待ち受けでない記録を受けたときと、`take_stream`が受けでも接続でもない記録を受けたときは、内部の誤り`an op is taken as another kind of op`にする
- `take_bytes op`: tokenを消費して記録を放し、記録のbufferを返す。読みの記録なら読んだバイトを確定したbuffer、書きの記録なら受け付けに渡したbufferそのものである。番号が0でなければ内部の誤り`an op is taken after it failed`にし、読みでも書きでもない記録を受けたときは内部の誤り`an op is taken as another kind of op`にする
- `submit_read_line s`: 今のタスクのworker IDで、ストリーム`s`を移した記録を作り、行の読みを始めてtokenを返す (「操作の記録」)
- `take_line op`: tokenを消費して記録を放し、記録が完了の時点で写した行の文字列 (終わりの改行を含む) を返す。残りのないEOFでは空の文字列を書く。記録はUTF-8でない行を文字列でなく`Bytes`に写して持つ。そのときは`Bytes`を落とし、種類`NotUtf8`のIOの失敗`{prefix}: the line is not valid UTF-8`を`failed`に渡す。番号が0でなければ内部の誤り`an op is taken after it failed`にし、行の読みでない記録を受けたときは内部の誤り`an op is taken as another kind of op`にする
- `take_line_bytes op` (`std.Stream`だけ): `take_line`と同じ記録から、行を`Bytes`で返す。記録が文字列を持っていれば`Bytes`に変え、`Bytes`を持っていればそのまま書く。UTF-8でない行も失敗にしない
- `finish op`: token を消費して記録を放し、記録がまだ持つ buffer とハンドルを手放す。番号が 6 で、取り消しを頼んだ記録でなければ、driver の誤りの種類を `IOErrorKind` に写した IO の失敗 `{prefix}: …` を `failed` に渡す。そうでなければ `()` を書く
- `local_port l`と`peer_addr s`: 借りたリスナーのポートを即値で、借りたストリームの相手の番地を新しい文字列で返す。引数を消費するのは、組を作る後の`con`である
- `submit_shutdown_write s`と`submit_set_nodelay on s`: 今のタスクのworker IDで、ストリーム`s`を移した記録を作り、`Op::ShutdownWrite`か`Op::SetNodelay`を出してtokenを返す (「操作の記録」)。誤りの文言のprefixは`cannot shut down the stream`と`cannot set the no-delay option`である
- `op_done op`: 借りたtokenの記録が終わっていれば真を返す。tokenを消費するのは、組を作る後の`con`である
- `submit_client host ca`、`submit_push b conn`と`take_conn op w` (`std.Tls`): プールの仕事の行である ([スケジューラ](scheduler.md)の「プールの仕事」)。`submit_client`は借りた`host`と`ca`を写し、runのdriverの種類 (runの時間の基準から決まり、どのworkerでも同じである) で根を選んで、クライアントの`Conn`を作る仕事を出す。`submit_push`は消費した`conn`の中身を`foreign_take`で取り出して箱を手放し、借りた`b`を写して、その中身に暗号文を押し込む仕事を出す。`take_conn`はどちらの仕事の`Conn`も新しい`Foreign`にして返す。設定の誤りは種類`Other`のIOの失敗 (`tls`のない処理系では`NotAvailable`) として、走らせられなかった仕事は`cannot run TLS: {e}`として`failed`に渡す ([内部の機能](internal.md)の「`std.Tls`の行」、[I/O](io.md)の「時計とdriver」)
- 再開する仕事は、待ったタスクのセルを持つ`resume_task`のタスクの項になり、そのタスクのIDで動く。動き始めるときにセルの状態を「動いている」に戻し、`k`に`Woke`か`Cancelled`を渡す。実行待ちから再開するときは、核の`resumed`が渡す値を決める。操作の待ちの再開は`resume_io`のタスクの項になり、`k`に`Wake`とtokenを渡す
- `detach t`: ハンドルを消費し、受け取った印を付けて手放す。タスクが終わっていればセルを放し、終わっていなければ持ち手のないタスクにする
- `cancel_raw t`: `detach` と同じく手放し、終わっていないタスクには取り消しの印を付ける
- `detach` と `cancel_raw` も、`take_result` と同じくハンドルの run を確かめ、前の run のハンドルなら内部の誤り (`a task handle outlived its run`) にする
- `start_in_raw s g`: `s`が生きていて閉じていないスコープなら、`start_raw`と同じくそこに新しいタスクを置く。閉じたスコープ、放したセル、前のrunの値なら、預かった`g`を呼ばずに手放してから、`Panic` `the scope is closed`を起こす
- `open_scope ()`: 今のタスクの今のスコープの下にスコープを開き(開いたタスクは今のタスクである。旗は開くときに親の旗と今のタスクのビットから写す。`shield`の境目は何も写さず、ビットは`shield`の深さ0で開くときだけ写す。「取り消しの届け方」)、今のタスクの今のスコープにして、その番号を`std.Async.Scope`の値として返す
- `close_scope s`: `s`に閉じかけの印を付け、`s`を`Cell`の値として返す。一覧が空ならすぐ閉じるので、続く`await_cell`は`park`ですぐ再開する
- `leave_scope s`: `s`が閉じていて、今のタスクの今のスコープであることを確かめ (違えば内部の誤り)、今のスコープを親に戻し、最初の失敗を取り出してスコープを放す。失敗があれば`root_result`と同じく今のタスクで起こし直す
- `cancel_scope_raw s`: `s` が生きていて閉じていないスコープなら、取り消しの印を付ける。そうでなければ何もしない
- `cancel_members s`: `s` が生きていて閉じていないスコープなら、加わるタスクを取り消す印を、属するタスクがあれば立て、なければ下ろす。印を立ててから一覧を読み、属するタスクごとに取り消しの印を付ける。`s` の旗は立てない。そうでなければ何もしない。`drain_within` が期限の後に呼ぶ。印を立てたタスクは、`s` が空になって印が下りるまで待つ
- `claim_scope s`: 今のタスクのビットか今のスコープの旗が立っていれば、取り消しが届いたものとして`cancels`を数えて偽を返す。`shield`は見ない。そうでなければ`cancel_scope_raw s`と同じく旗を立て、真を返す。確かめることと旗を立てることを1つの行で行うので、`race`の勝ちはタスクがどこで切り替わっても1つである
- `fail_scope_io s k m` と `fail_scope_panic s m`: 文言を `Ctx::copy_string` で写して手放す。種類 `Cancelled` でなければスコープの最初の失敗に書く (2つ目からは書かずに `dropped_failures` に数える)。種類によらず、スコープに取り消しの印を付ける
- `new_raw n`: `Depot::open`で預かるIDを出してから、登録表のlockの下で、容量`n`を`0..=u32::MAX`に収めてchannelのセルを作る。セルの番号を`std.Chan.Chan`の値として返す
- `reserve_send c yields`と`reserve_recv c yields`: タスクの中なら操作の予算を1つ使い、`yields`が真で予算が0になれば3 (先に譲る) を返す。そうでなければ、`reserve_send`は、`c`が放したセルか前のrunの値か閉じたchannelなら2を書く。積めれば送りの予約を1つ数え、channelの番号と預かるIDをworkerのholdに置いて0を書く。ほかは1を書く。`reserve_recv`は、放したセルか前のrunの値なら2を書く。品物があれば先頭を列から取ってholdに置き、取り出した数を1つ数え、積めるようになれば送り手の先頭を1つ起こして0を書く。閉じていて送りの予約がなければ2、ほかは1を書く
- `push_raw x c`: 品物 `x` を hold の預かる ID に lock の外で `publish` で預け、lock の下で送りの予約を1つ下ろして品物の列の後ろに積み、`channel_ops` を数える。閉じていて送りの予約が 0 になれば待っている受け手をすべて、そうでなければ先頭を1つ起こす。hold に `c` の送りの予約がないか、セルの予約の数が 0 なら内部の誤り (`an item is pushed without a reserved send`) にする
- `pop_raw c`: holdの品物をlockの外で`receive`で受け取って返す。lockの下で取り出した数を1つ下ろし、`channel_ops`を数えて`settle`を呼ぶ。放したchannelの預かるIDは、lockを放してから`close`で退かせる。holdに`c`の受け取りの予約がないか、セルの取り出した数が0なら内部の誤り (`an item is popped without a reserved receive`) にする
- `close_raw c`: 放したセル、前のrunの値、閉じたchannelには何もしない。そうでなければ閉じて、待ち手をすべて起こし、`settle`を呼ぶ。放すときの`close`はlockの外で行う (下の「channel」)
- `push_raw` と `pop_raw` は、`reserve_*` が 0 を書いた直後に標準ライブラリが呼ぶ。処理系が確かめるのは hold に予約があることだけである
- `chan_cell c`はタスクの行でなく、インラインの移しに下ろし、番号の語をそのまま写す
- `fork_job g`: 閉包`g`を消費して仕事を作り、空いているworkerの受け箱か呼んだworkerの実行待ちに置き、仕事のtokenを返す ([スケジューラ](scheduler.md)の「`compute`の仕事」)
- `take_job j`と`drop_job j`: tokenを消費して終わった仕事のセルを放す。`take_job`は結果を返し、`drop_job`は終わりを落とす (同じ節)
- `job_cell j`も`chan_cell`と同じく、タスクの行でなく、インラインの移しに下ろし、番号の語をそのまま写す
- `std.Atomic`の4行はプロセスの数の表を読み書きし、登録表のlockを取らない。`new n`は表に欄を作ってその欄に`n`を置き、欄の番地を`Counter`の語として返す。`add n c`は足した後の値を返す。`load c`は値を返し、`store n c`は書く。どれも`SeqCst`で、`add`は64ビットで巻き戻る ([ネイティブの実行系](native.md)の「行の下ろし方」)
- `std.Chan`と`std.Atomic`の行と、`std.Net`の`local_port`、`peer_addr`は今のタスクのセルを使わないので、タスクの外でも動く。`std.Net`のほかの行と`std.Tls`の`take_conn`も今のタスクのセルを使わないが、`Async`を持つ包みからしか呼ばれない。`std.Tls`の`submit_client`と`submit_push`は今のタスクのセルが要り、タスクの外では内部の誤り (`an Async operation runs outside a task`) にするが、これも`Async`を持つ包みからしか呼ばれない。タスクの外では予算を使わない。`park_send`と`park_recv`は`std.Async`の行で、下の残りの行と同じく今のタスクのセルが要る
- `root_start`と`root_result`は、根の項の中、つまりタスクの外で動く (下の項)。`task_cell`、`take_result`、`detach`、`cancel_raw`、`close_scope`、`cancel_scope_raw`、`fail_scope_io`、`fail_scope_panic`、`cancel_members`も今のタスクのセルを使わないので、タスクの外でも動く。`cancel_point`はタスクの外で偽を返す。`finish_ok`、`finish_io`、`finish_panic`はタスクの外では内部の誤り (`a task finishes twice or outside a task`) にする。残りの行 (`start_raw`、`start_in_raw`、`park`、`park_time`、`park_drain`、`park_send`、`park_recv`、`park_io`、`park_io_until`、`park_signal`、`ready`、`open_scope`、`leave_scope`、`shield_enter`、`shield_leave`、`spend_budget`、`claim_scope`) は今のタスクのセルが要り、タスクの外では内部の誤り (`an Async operation runs outside a task`) にする。`root_start`と`root_result`のほかの行は`Async`を持つ包みからしか呼ばれず、`root_start`は始めの関数からしか呼ばれないので、これらの誤りは検査を通ったプログラムからは届かない
- rowに`Async`を持つ`main`では、始めの関数が`root_start`を呼び、エントリの関数が始めの関数の返したハンドルで`root_result`を呼ぶ。runは始めの関数を先に実行する ([標準ライブラリ](stdlib.md)の「`std.Async`」)。どちらもセルを持たない根の項の中で動くので、根は親を持たない。`main`のコードは根のタスク、つまり`start_task`から始まるタスクの項の中で、タスクの上限の状態`Task`で動く。そのため、その中の深さの超過は捕まえられる`ResourceLimit`の失敗である ([ネイティブの実行系](native.md)の「タスクの上限」)
- `shield_enter ()`と`shield_leave ()`: 今のタスクのセルの`shield`の深さを1つ増やすか減らす。深さが0のときに減らせば内部の誤りにする
- `cancel_point ()`: 今のタスクが取り消しの地点で投げるかを真偽で返す。規則は「取り消しの届け方」の取り消しの地点の規則と同じである。真を返したときは`cancels`を数える。タスクの外では偽を返す
- `spend_budget ()`: 今のタスクの操作の予算を1つ減らし、0になったら真を返す。予算を戻す再開まで0のままである
- `root_result t`と`take_result t`: 核の`take`でハンドルを消費する。ハンドルの持つ`Shared`がrunのものと違えば、前のrunのハンドルで、内部の誤り(`a task handle outlived its run`)にする。`task_cell`も同じに確かめる。`Task a`のハンドルは、前のrunのものを`Shared`で見分ける。`Scope`の値はgenerationで見分ける(「セルと登録表」)。`Task a`は`Lin`なのでREPLは入力をまたいで残さず、検査を通ったプログラムではこの確かめは誤りにならない。セルは終わっていなければならない(終わっていなければ内部の誤り`awaiting an unfinished task`)。`root_result`は、根のスコープの最初の失敗を本体の値より先にし、根のスコープを放す。値なら、登録表のlockを放してから`transfer_back(値, タスクのID)`で今のworkerの局所の値に戻して返す。続けてハンドルに受け取った印を付けて手放し、セルを放す。タスクのIDを退かせるのは受け取った後である
- 受け取ったのが失敗なら、今のタスクで起こし直す。`Panic`は`panic`のexternと同じく最も近い`Panic`のhandlerの`panicked`に届け、なければ実行時エラー`panicked: …`にする。IOの失敗は、種類と文言を持つ`Fault::Raised`を失敗したexternと同じく置き、`try_io`に届けるか実行時エラーにする ([ネイティブの実行系](native.md)の「externの失敗」)。文言はセルがRustの文字列で持っていたので、今のworkerで新しい文字列を作る。位置は行の位置で、stdの中の呼び出しになる
- `Async` は抽象エフェクトで、9つの操作 `await_cell`、`reschedule`、`await_time`、`await_drain`、`await_send`、`await_recv`、`await_io`、`await_io_until`、`await_signal` は `std.Async` の外から perform も handle もできない ([エフェクトと handler](effects.md) の「抽象エフェクト」)。操作を処理するのは `start_task` の handler だけで、その節は継続を `park`、`ready`、`park_time`、`park_drain`、`park_send`、`park_recv`、`park_io`、`park_io_until`、`park_signal` のどれかに渡す。そのため、利用者の handler が待たずに継続を再開する道はなく、終わっていないセルの `take` は検査を通ったプログラムからは届かない

### 時間の待ち

- `park_time(now_ms, ms, me, k)` は、核の中で次の順に進む。`now_ms` は登録で読む切り上げた今の時刻で、`ms` が 0 以下なら読まない ([I/O](io.md)の「時計と driver」)
  1. `me` の状態を「待っている」にし、`parks` を数える
  2. 下の「取り消しの届け方」の取り消しの地点の規則を満たせば、`cancels` を数え、`Cancelled` で再開する仕事を返す。`park` が待つ前に確かめるのと同じである
  3. `ms` が 0 以下なら、`ready` と同じく待ちの登録を実行待ちにし、`Woke` で再開する仕事を返す。輪には載せない
  4. ほかは、期限を `now_ms + ms` (`u64` で飽和させる) とし、鍵を期限とタスクの持ち主の区画の `timer_seq` の組にして `timer_seq` を1つ進め、その区画の輪に鍵とセルの番号 (`Due::Task`) を載せて `timers` を数える。`k` をセルに置き、待ちの登録をその鍵の時間の待ちにして、仕事を返さない
- 0 以下を譲りにするので、`sleep_ms 0` は `yield_now ()` と同じ意味になり、時計を読む費用も次に集める地点までの遅れもない
- どんな `ms` も誤りにしない。仮想の時計が `u64` の最大に着いた後は、どの期限も今の時刻と等しくなり、次の空きで満ちる
- `park_io_until(now_ms, ms, op, me, k)` は、`park_io` と同じく止めて数え、取り消しの地点の規則を確かめる。`ms` が正で取り消しの地点の規則を満たさなければ、`timers` を数える。記録が終わっていても数えるのは、待ち始める前に操作が終わるかがスケジュールで変わり、数をプログラムだけで決めるためである。記録が終わっていれば期限を付けずに再開する仕事を返す。実際に待つときで、取り消しの地点の規則を満たさなければ、期限を次のとおり付ける
  1. `ms` が 0 以下なら、過ぎた期限である。輪に載せず、driver に取り消しを頼み、記録に期限が来た印を付ける。結果は待ち始める前に操作が終わったかで決まるので、操作が終わりうるときはスケジュールで変わる
  2. ほかは `park_time` と同じ鍵を作って輪に載せ、記録に鍵を覚える。輪の項の値は待つタスクのセルの番号 (`Due::Task`) で、待ちの登録は時間の待ちでなく操作の待ちのままである
- 満ちた操作の待ちの期限は、記録の鍵を空にし、期限が来た印を付けて、driver に取り消しを頼む。待つタスクは再開しない。driver が buffer を使い終わるまで返せないためで、再開は取り消した操作の完了を当てるときに `Woke` で行う。印は記録に残り、`op_outcome` と取り出しの行が読む。期限が来た後に待つタスクが取り消されると、`Cancelled` で再開する
- 操作の待ちの期限の項は完了を当てたときと、mail の処理が待ちを外さずに取り消しを頼んだときにも外す。満期に、終わった記録か取り消した記録に期限が来た印を付けないためである
- 輪をdriverでも実行系でもなく核に置くのは、待ちを外す側がdriverを往復せずに輪の項を外せるためである。満期は集める地点で見る ([I/O](io.md)の「時計とdriver」)。満ちた時間の待ちのタイマーは、待ちの登録を空にし、継続を取り出して`Woke`で再開する
- 輪の項の値 (`Due`) は、待つタスクのセルの番号 (`Due::Task`) か、予定した仮想のシグナルのビット (`Due::Signal`) で、どちらも語を持たない
- 仮想のシグナルは`RunConfig::with_signals`の予定で起こす。予定の項は期限`at_ms`とシグナルの組で、runの始め、最初のコードの前に並びの順で輪へ載せる。期限はrunの時間の基準の始まりからのミリ秒で、runの時計で数える ([I/O](io.md)の「時計とdriver」)。runはどれも自分の時間の基準を持つので、runの始めから数える ([スケジューラ](scheduler.md)の「時計」)。どのタイマーよりも先に登録するので、同じ期限ではプログラムのタイマーより先に満ちる。輪の項なので、予定が残る間は空きのループがデッドロックにせず、時計をその期限へ進める。満ちると、mailのシグナルと同じく待つタスクを起こすか、待つタスクがなければrunを止める ([スケジューラ](scheduler.md)の「シグナルと監視のスレッド」)。仮想の時計はすべてのタスクが待つときにだけ進むので、満ちるときにどのタスクが待っているかはスケジュールによらない。本物のdriverでも同じに扱い、シグナルのハンドラと監視のスレッドを通らない。本物の時計では期限を壁時計で数えるので、満ちるときにどのタスクが待っているかは機械の速さによる。決まるのは、どのタスクも待たないシグナルの結果のように、それによらない結果だけである。runの終わりまでに満ちなかった予定は捨てる。`timers`には数えない
- タスクの待ちの登録はいつも高々1つで、待ちを外す側はその1つだけを外す。継続をセルが持つことと、待ちの登録がセルの待ちか時間の待ちか操作の待ちかシグナルの待ちであることは同値である。輪の項 `鍵 → Due::Task(タスク)` があるのは、そのタスクの待ちの登録がその鍵の時間の待ちのときか、記録が鍵を覚えている操作の待ちのときだけで、時間の待ちの登録と記録が覚えた鍵には、いつも項がある。満期と取り消しのうち、先に待ちの登録を下ろした側が勝つ
- `shield` の中の眠りは、外の取り消しで外れない。待ちを外す mail の処理が、取り消しの地点の規則を確かめるためである
- runの終わりの`sweep_all`は、輪を空にする。すべての種類を覆うための道である。成功したrunの終わりには眠ったタスクが残らないので (下の終わりの確かめ)、輪が空であることは確かめない ([スケジューラ](scheduler.md)の「runの終わり」)

### channel

`std.Chan`のchannel ([標準ライブラリ](stdlib.md)の「`std.Chan`」) は、登録表のセルの3つ目の種類で、`eml_sched`の`cells.rs`の核が持つ。待ちの種類は足さず、channelを待つタスクの待ちの登録は、ほかのセルと同じセルの待ちである。

- 積めるかは、積んだ品物の数と送りの予約の数の和が、容量と待っている受け手の数の和より少ないかで決める (`items.len() + sends < cap + receivers.len()`)。待っている受け手1人につき枠が1つ開くので、容量 0 の channel でも、受け手が待っていれば1つ積める (待ち合わせ)
- 予約とhold: `reserve_*`は0を書くと予約を数え、確定に要るもの (channelの番号、預かるID、受け取りでは列から取った品物) を、動いている項のhold (`Current`の`hold`) に置く。続く`push_raw`か`pop_raw`がholdから取り出して確定する。予約から確定までのコードには安全点も切り替えも捕まえる失敗もないので、holdは項に1つで足り、ほかのタスクに渡らず、安全点ではいつも空である。予約は確定までchannelを放させないので、`publish`と`receive`をlockの外で行っても、`settle`の後の`retire_worker`はそれらすべての後に起きる。どのchannelの行も、登録表のlockを1区間だけ取る
- 起こすこと (`wake`) は、列から外した待ち手の `wait` を空にし、そのタスクのセルの持ち主の worker へ `Woken` を送ることである。自分が持ち主なら、その場で継続を取り出して `Woke` で再開する仕事を積む (「セルと登録表」)。待ち手は生きていて、止まっていて、`wait` がその channel のセルを指していなければならず、そうでなければ内部の誤り (`a channel waiter is not waiting`) にする。起こす側は枠も品物も取っておかない。起こされたタスクは、取り消しを確かめず、譲らずに速い道をやり直す。積めないか空なら、もう一度待つ。待つときには取り消しを確かめる
- 起こしを取りこぼさないのは、次の不変条件のためである。品物があるか、閉じていて送りの予約がないのに受け手が待っている状態は、受け手への `Woken` が届く途中か、受け手を起こす仕事が実行待ちにあるときにだけありうる。積めるのに送り手が待っている状態も同じである。代わりに公平さは弱く、起こされたタスクより先に速い道のタスクが品物や枠を取ることがある。そのときは列の後ろで待ち直す
- `park_send` と `park_recv` は、止めて数え、取り消しの地点の規則を確かめる (「命令」)。`c` が生きた channel のセルでなければ、また送りでは閉じているか積めるとき、受け取りでは品物があるか閉じていて送りの予約がないとき、`Woke` で再開する仕事を返す。ほかの worker が速い道と `park_*` の間に channel を変えうるので、この道で確かめ直す。worker が1つなら、速い道が確かめたときの状態のまま待ちに来るので届かない。そうでなければ継続をタスクのセルに置き、待ちの登録をその channel のセルの待ちにして、送り手か受け手の列の後ろに積む。`park_recv` は、登録の後に積めるようになれば送り手の先頭を1つ起こす
- mail の処理が channel を待つタスクの待ちを取り消しで外すとき (`unpark`)、そのタスクを列から外す。タスクとスコープの待ち手の項は残すが (「取り消しの届け方」)、channel の列の項はいつも生きていなければならないためである
- `close_raw` は channel を閉じ、待っている受け手をすべて起こし、次に送り手をすべて起こし、`settle` を呼ぶ。送りの予約がなければ同じ channel で受け手と送り手が同時に待つことはないので (待っている受け手がいれば積めるので、送り手は待たない)、起こす順は列ごとの FIFO だけで決まる
- 閉じる前に予約した送りは、閉じた後に積まれる。その間、受け手は閉じて空とせずに待ち、送りの予約が 0 になる `push_raw` が待っている受け手をすべて起こす
- 待っている受け手が開いた枠を送りが予約した後に、その受け手が取り消されると、品物は積まれて次の受け手が取るまで残る。容量によらず、その間 channel は容量と待っている受け手の数の和を超えて品物を持つことがあり、ほかの送りは積めない
- `settle` は、閉じて空で、送りの予約も取り出した数もない channel のセルを放す。預かり先は呼ぶ側が lock を放してから `close` で閉じる。`pop_raw` と `close_raw` の後に呼ぶ
- タスクが送り手か受け手の列にあるのは、そのタスクが止まっていて、`wait` がその channel のセルを指すときだけで、1回だけ現れる。閉じた後に列に待ち手がいるのは、送りの予約が残っていて受け手が待つときだけである。channel のセルを放すのは `settle` と `sweep_all` だけで、予約の残る channel は放さない

経路ごとに変わるものと起こすものは次のとおりである。

| 経路 | 変わるもの | 起こすもの |
|---|---|---|
| `reserve_send` が 0 | 送りの予約が1つ増える | なし |
| `reserve_recv` が 0 | 品物が1つ減り、取り出した数が1つ増える | 積めるなら送り手の先頭を1つ |
| `push_raw` | 送りの予約が1つ減り、品物が1つ増える | 受け手の先頭を1つ。閉じていて予約が 0 になれば全員 |
| `pop_raw` | 取り出した数が1つ減る | なし。続けて `settle` |
| `park_recv` の登録 | 受け手が1つ増える | 積めるなら送り手の先頭を1つ |
| `park_send` の登録 | 送り手が1つ増える | なし |
| 待っている間の取り消し (`unpark`) | その項を列から外す | 自分を `Cancelled` で |
| 起こされた後の取り消し | なし (項はもう外れている) | 速い道をやり直す。空なら `park_*` が `Cancelled` で再開する |
| `close_raw` | 閉じて、両方の列を空にする | 全員を `Woke` で。続けて `settle` |
| `settle` | 閉じて空で予約がなければセルを放す。預かり先は lock の外で閉じる | なし |
| タスクの終わり | なし (待つタスクは終われない) | なし |
| `sweep_all` | 品物を落とし、預かり先を閉じてセルを放す。`channels_swept` を1つ数える | なし |

受け手の決まらない値の預かり先 (`Depot`。「セルと登録表」) は、次の所で呼ぶ。

| 呼ぶ所 | 呼ぶもの | 今の worker |
|---|---|---|
| `finish_ok` | タスクの ID の `publish` (預ける前に) | 終わるタスク |
| `take` | タスクの ID の `receive` | 受け取るタスク |
| `take` の投げる道と、タスクのセルを放すとき | タスクの ID の `discard`。放すときは続けて `close` | どれでも |
| `new_raw` | `open` (lock の外) | 作るタスク |
| `push_raw` | `publish` (lock の外)。続けて lock の下で品物の列に積む | 送り手 |
| `pop_raw` | `reserve_recv` が列から取った品物の `receive` (lock の外) | 受け手 |
| `sweep_all` が放す channel の、残った品物ごと | `discard` | どれでも |
| `settle` と、`sweep_all` が channel を放す終わり | `close` (lock の外) | どれでも |
| `reserve_*` が 1、2、3 を返したとき、`close_raw`、待っている間に取り消された送り手 | 呼ばない (値は channel に入っていない) | — |

- 預かる ID の下で動くのは `sweep_all` の `discard` だけである。`publish` と `receive` は送り手と受け手が自分の ID のまま行うので、同じ預かる ID へ複数の worker が同時に預けたり受け取ったりしてよい ([オブジェクトモデル](object-model.md) の「論理的な worker ID」)
- 預けた値は、`receive` か `discard` を呼ぶまで預かる ID の持ち物である。構造が値をタスクの局所の値に渡さずに手放す道は、どれも `discard` を通る。その道は、タスクのセルを放すときと、`sweep_all` が channel を放すときだけである
- 誤りと `exit` で捨てた run では何もしない。登録表はヒープに触れずに落とし、回復が新しい ID の表のヒープを作る ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」)

### 終わり

- タスクの項が戻ると、`enter`は、預けた終わり方があれば核の`finish`に渡し、返った仕事を列の後ろに積む ([ネイティブの実行系](native.md)の「実行の始めと終わり」)
- `exit`の中断がタスクの底に着くと、`enter`は終わりの欄に終了コードを書き、workerを止めて、ほかのタスクを動かさずにrunを捨てる ([ネイティブの実行系](native.md)の「実行の始めと終わり」、[スケジューラ](scheduler.md)の「runの終わり」)。`Control::exit`の結果は見ない。先に書いた者がいれば、その終了コードが勝つだけだからである。タスクのセルにもスコープにも書かない
- 核の `finish` は次の順に進む。タスクをスコープの属するタスクの一覧から外し、セルを終わったにし、セルの待ち手を起こす。失敗なら、スコープの最初の失敗に書き (2つ目からは書かない)、スコープに取り消しの印を付ける。種類 `Cancelled` の IO の失敗は失敗に数えない。一覧が空なら、閉じかけのスコープを閉じ、加わるタスクを取り消す印を下ろし、スコープの待ち手を起こす。最後に、持ち手がなければセルをすぐ放す
- 終わり方を`finish_*`の行で核に渡さず、項が戻った後に`enter`が渡すのは、待ち手が起きる前に、タスクのIDの物体を終わり方の値のほかすべて片付けるためである。`finish_*`の後にも、タスクは底の`try_all`と`start_task`のhandlerのフレームを外す。その間にほかのworkerで動いた待ち手がセルを放すと、`retire_worker`がまだ生きている物体で`TransferLeak`を返す
- セルを放すときは、受け取られなかった値をタスクの ID の下で `Depot::discard` で落とし、`Depot::close` で ID を退かせ、generation を進めて添字を空ける (進めた generation が `u32::MAX` なら空けない。「セルと登録表」)。`retire_worker` の `TransferLeak` は、`par` の join と同じくヒープの誤りになる
- `sweep_all` は channel のセルも放す。残った品物を channel の預かり先の下で落とし、ID を退かせ、`channels_swept` を1つ数える
- `sweep_all`は仕事のセルも放す。終わりがあれば、その語を仕事のIDの下で`Depot::discard`で落とし、IDを退かせる。成功したrunの終わりには仕事のセルが残らないので (下の終わりの確かめ)、すべての種類を覆うための道で、通ることはない
- `sweep_all`は、終わっていないタスクのセルも放す。待つタスクのセルが持つ継続は、セルが持つ唯一の参照なので、受け取られなかった値の後、IDを退かせる前に、タスクのIDの下で`Depot::discard`で落とす。セルのほかの欄は語を持たない。正しいプログラムの成功したrunでは、終わりの確かめのとおり終わっていないタスクは残らない。runの外から`Control`でENDを立てられたrunも片付けないので ([スケジューラ](scheduler.md)の「runの終わり」)、これはすべての種類を覆うための道である。実行待ちの列の項が持つ語は登録表の外にあるので、`sweep_all`は落とさない
- `sweep_all`はタスクのセルを放す前に、操作の記録を先に回って放す。記録のbuffer、ストリーム、tokenの語は受け付けたタスクのIDの物体なので、そのIDの下で`Depot::discard`で落とす。`Depot::close`は呼ばない。IDはタスクのセルか`main`のもので、`free_task`が退かせるためである。先に回るのは、タスクのセルがIDを退かせるときに記録の物体が残っていると`TransferLeak`になるためである。前提はdriverが保留の操作を持たないことで、`sweep_all`の前に、どのworkerも抜ける前に自分のdriverを`quiesce`する ([スケジューラ](scheduler.md)の「runの手順」)。記録は`RunStats`に数えない
- セルを放すのは、ハンドルを持つ側の`take`、ハンドルを落とした知らせの処理、runの終わりの`sweep_all`の3つだけである。待つ側はハンドルを持つので、待つ相手のセルはその`take`の前に放されない。スコープのセルを放すのは閉じた後だけで、`root_result`の`take`、`leave_scope`、`sweep_all`が放す。`take`と`leave_scope`は親の一覧から外してから放す
- 終わりの確かめは、runの最後の根の項の終わりの`Registry::left_at_end`で、終わっていないタスクか、driverに出したままか置いたままの操作の記録か、生きた仕事のセルがあれば内部の誤り`a task is left at the end`にする ([ネイティブの実行系](native.md)の「実行の始めと終わり」)。driverの保留の操作の確かめ (残れば`RunFault::Driver`で終わる。[I/O](io.md)の「時計とdriver」) と、残ったセルをすべて放す`sweep_all` (その間に積まれた項はmailごと捨てる) は、workerをjoinした後に呼ぶスレッドのworkerが行い、`check_finished`、検査モードの不変条件とリークの確かめが続く ([スケジューラ](scheduler.md)の「runの手順」)
- タスクの項の中の実行時エラーのうち、底の`try_all`が捕まえないものは、`main`の誤りと同じくrunの誤りにする

### 取り消しの届け方

- 取り消しは、印を付けることと届けることの2つに分けて行う。印を付けるのは、タスクの取り消しのビットとスコープの取り消しの旗を立て、スコープの属するタスクと入れ子のスコープへたどることである。どちらも一度立てたら下ろさないので、2度目は何もしない。たどる道は作業の列で持ち、Rust の再帰を使わない
- 印を付けるのは、核の `finish` (失敗したタスクのスコープ)、`cancel_raw`、落ちたハンドルの知らせの処理、`cancel_scope_raw`、`fail_scope_io`、`fail_scope_panic`、`cancel_members` である
- `cancel_members` は、スコープの属するタスクごとに、ビットを立てることから印付けを始める。スコープの旗は立てず、スコープを開いたタスクにも届けない。そのため、スコープの本体は取り消されない。スコープにタスクが残る間に加わるタスクは、加わるタスクを取り消す印で、作るときにビットを立てる
- タスクにビットを立てると、そのタスクが開いているスコープ (今のスコープから親へ、加わったスコープの手前まで) にも旗を立てる。ただし、これらのうち`shield`の境目とその内側のスコープには立てない。スコープに旗を立てると、入れ子のスコープへたどるが、入れ子の`shield`の境目には入らない。旗を立てたスコープを開いたタスクには届ける (ビットは立てない)。待ちを外すかは、mailの処理が持ち主の側で取り消しの地点の規則を確かめて決める。そのため、今のスコープでないスコープの旗が届いても、何も起きない
- 届けることは、タスクのセルの番号を持つ取り消しを持ち主に渡すことである。印を付けた worker が持ち主なら mail に積み、ほかの worker なら持ち主の受け箱に `Cancel` の知らせで送る。待ちを外すのは、持ち主の mail の処理と知らせの処理だけである。待ちを外すときは、継続を取り出し、待ちの登録を空にする。時間の待ちなら、輪の項も外す。満期に、待たないタスクを名指す項が残らないようにするためである。操作の待ちは例外で、driver が buffer を使い終わるまで再開できないので、待ちを外さない。取り消しの地点の規則を満たし、まだ頼んでいなければ、driver に取り消しを頼み (期限がもう頼んでいれば頼み直さない)、記録に取り消しを頼んだ印を付け、期限の輪の項があれば外して、`cancels` を数える。再開は完了を当てるときに `Cancelled` で行う (「操作の記録」)。待つ相手の待ち手の項は残し、相手が終わるか閉じたときに、まだそのセルを待つタスクだけを起こす。取り消しで項を探して消さないので、1回の取り消しは待ち手の数によらず O(1) で済む。スコープの待ち手だけは、`park_drain` が登録するときに、もう待っていない項を除く。channel の待ちは例外で、待ち手の列の項がいつも生きているように、取り消しがその channel の列から項を探して外す。そのため、channel の待ちの取り消しはその channel の待ち手の数に比例する (「channel」)。シグナルの待ちも同じく、取り消しがそのシグナルの待ち手の列から項を探して外す。もう起こされていれば何もしない
- mailと知らせを処理するのは、ループが受け箱を取る所である。取り消しの項は持ち主だけがmailから取り出し、ほかのworkerが付けた印は付けた区間で持ち主の受け箱に届くので、印を付けてから待ちを外すまでに、持ち主のworkerのほかのタスクは動かない。runの終わりに再開の仕事が残っていれば、内部の誤り (`a task is left at the end`) にする ([スケジューラ](scheduler.md)の「runの手順」)
- 取り消しの地点の規則は、`shield` の深さが 0 なら、タスクのビットか今のスコープの旗が立っていることである。深さが k (k > 0) なら、今のスコープの旗が立ち、今のスコープをそのタスクが深さ k で開いたことである。ビットと、`shield` の外で開いたスコープの旗は、`shield` の外からの取り消しなので見ない ([標準ライブラリ](stdlib.md) の「取り消し」)。`park`、`park_time`、`park_drain`、`park_send`、`park_recv`、`park_signal` は待つ前にこれを確かめ、満たせば待ち手にも輪にも積まずに `Cancelled` で再開する仕事を返す。`park_io` と `park_io_until` は、記録が終わっていなければ取り消しを頼んで待つ。相手がもう終わっていても `Cancelled` である。`ready` は待ちの登録を実行待ちにし、再開する仕事が動き始めるときに `resumed` がこれを確かめて、渡す値を `Cancelled` に替える。実行待ちの再開は品物も結果も運ばないので、替えても失うものはない。終わったタスクか閉じたスコープが起こした `Woke` は替えず、次の取り消しの地点が投げる
- 終わった操作の速い道 (`op_ready`) は待つ前にこの規則を読み、満たせば待つ道 (`park_io`、`park_io_until`) に回す。予算が切れて先に譲った `reschedule` の `Wake` は、std の包みが見ない。その再開は取り消しを数えず、取り消しは次の地点で1回だけ数える。譲る間に取り消されたタスクは、その操作の結果を受け取って続け、次の取り消しの地点で投げる。そのため、速い道だけで回るループでも、取り消しの後に終える操作は高々1つである
- 継続はいつも待つタスクのセルが持ち、待ち手はタスクのセルの番号だけを持つ。起こす側も外す側もタスクのセルから継続を取り出すので、先に取り出した側が勝ち、両方が起きることもどちらも起きないこともない
- セルの状態は3つに分かれる。共有 (ビット、旗、スコープの一覧、閉じかけ、閉じた、最初の失敗) は、どのタスクの操作からも読み書きする。公開 (今のスコープ) は、持ち主だけが書き、印を付ける操作が読む。持ち主だけ (状態、継続、待ちの登録、`shield`の深さ、予算、待ち手) は、そのタスクを動かすかmailを処理する持ち主だけが読み書きする。スコープの`shield`の深さと`shield`の境目の印は、開くときに1回書き、後は読むだけである
- 加わるタスクを取り消す印は共有である。`cancel_members` は印を立ててから一覧を読み、`finish` は一覧が空になったのと同じ操作の中で印を下ろす。印と一覧を読み書きする順がこう決まっているので、間に加わるタスクも取り消される。どちらも run の登録表の lock の下で行う
- 開く側と印を付ける側の順は決まっている。開くときは、新しいスコープを親の一覧と今のスコープに載せてから、親の旗とタスクのビットを読んで写す。`shield`の境目は何も写さず、タスクのビットは`shield`の深さ0で開くスコープだけが写す。印を付けるときは、ビットと旗を立ててから、一覧と今のスコープを読む。どちらが先でも、開いたスコープは旗を写すか、たどられる
- 仕事の待ち (`Wait::Job`) は、待つ前に取り消しの地点の規則を確かめず、mail の処理 (`unpark`) も外さない。仕事は取り消せないので、取り消しは仕事が終わってから届く。仕事の終わりが待つタスクを起こすときと、終わった仕事への `park` がすぐ再開の項を返すときに、タスクのセルに印 (`woke_from_job`) を立てる。再開の項からタスクが動き始めるとき、`resumed` はこの印を取り、実行待ちからの再開と同じく、取り消しの地点の規則を満たせば渡す値を `Cancelled` に替えて `cancels` を数える。std の `compute` は、`Cancelled` なら `drop_job` で終わりを落としてから投げる。印を立てるのはこの2か所で、取るのは `resumed` だけである
- ネイティブのコードも同じ核のエントリを呼び、`Cancelled` の再開は `Woke` と同じ `resume_task` か `resume_io` のエントリを通る
