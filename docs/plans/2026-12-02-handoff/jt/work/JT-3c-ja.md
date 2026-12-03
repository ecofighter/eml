+- `src/exec.rs`の単体テスト`exec::an_entry_is_opened_and_finished_through_cells`は、タスクの項の`cells`の務めを、本物の`NativeExec`の上でstubなしに行う。`with`がタスクを置いてそのIDに切り替え、`opened`が`Registry::started`を呼んで閉包を移し戻し、テストがstubの代わりに閉包を手放して終わり方を預け、`returned`が`cells::finish`を呼ぶ。Miriは`exec::`の行でこれを両方のモデルで流す。module `exec::tasks`は、タスクの項と仕事の項を、代役のstubで`run`に通す。代役は、タスクの行の代わりに`cells`を呼ぶRustの関数である。`eml_enter`を通るので、Miriでは流さない。`a_started_closure_is_not_left_shared`は、`enter`が閉包を移し戻さなければ落ち、`a_cancelled_task_resumed_from_the_queue_receives_cancelled`は、`enter`が`Registry::resumed`の返す起こしでなく項の起こしを渡せば落ちる。`run::policy::a_seed_reaches_the_policy`は、seedのrunで、worker 0が準備のできた2つのタスクを、`Standard::of`がそのseedで作る方針の順に取ることを確かめる
+- `tests/end.rs` (module `end`) は、runの結果を決める表の残りの行を代役のrunで確かめる ([ネイティブの実行系](../spec/native.md)の「実行の始めと終わり」)。`end::fatal::an_entry_panic_reads_nothing`は、エントリがpanicしたworkerについて、runがHostを1回だけ書き出し、そのヒープの`Foreign`の物体の破棄処理を走らせないことを数で確かめる。`tests/hooks.rs`の`the_frame_chain_reaches_eml_enter`は、どちらの席でも、thunkの位置のフレームポインタが、`ctx.jmp`の指すバッファのすぐ上かその中にある`eml_enter`のフレームの記録を指すことを確かめる
+  3. `with`は、核と`Ctx`への2つの`&mut`を欄の場所から作り、2つは閉包が戻ると終わる。`enter`は`eml_enter`をまたいで参照を持たない。タスクの項を開く`cells`の呼び出しは`eml_enter`の前に、`cells::finish`と`WorkerCore::set_end`は後に、それぞれ別に作った借用で行う
+- `Entrances { main, argv, result_rc, root_result, start, resume, job }`は、runがコードに入る所である。`Door { thunk, code }`は`eml_enter`が呼ぶ関数1つで、`thunk`を`code`と項の`argv`で呼ぶ。`main`と`argv`はrunの`eml_enter`の引数で、`result_rc`はエントリの結果がrunの手放す数える語かどうかである。そのエントリは、`root_result`があればそれで、なければ`main`である。`root_result`があれば、`main`は始めの関数で、`root_result`は根の`Task`を受け取るエントリである。runは、`root_result`があれば、`main`の後の結果の項でそれを呼ぶ。`NativeMachine`は`root_result`に`None`を渡す。`start`、`resume`、`job`は、タスクの項と仕事の項に入るstubである。`start`は`argv[0]`のタスクの閉包を`()`に適用し、`resume`は`argv[0]`の継続を`argv[1]`の起こしに適用する。`ResumeIo`の項では、`argv[2]`に操作の番号がある。`job`は`argv[0]`の仕事の閉包を`()`に適用し、結果を`argv[0]`に書く。タスクを再開するrunの`argv`は、少なくとも`ARGV_WORDS` (3) 語を持つ。`NativeMachine`は3つのstubを、マシンごとに1回、プログラムのmoduleに定義する (`thunk::define_stub`)。どれも型`Thunk`の関数で、`code`はそのmoduleの`eml$apply$1`である
+`eml_nrt::run::run::<M>(image, entrances, config, host, options, driver) -> Result<Finished, RuntimeError>`がプログラムをモード`M` (`eml_nrt::mode::Engine`を実装する`Fast`か`Checked`) で、スケジューラのrunの手順 (`eml_sched::sequence::run`。[スケジューラ](runtime.md)の「runの手順」) の上で走らせる。これは`unsafe fn`で、呼ぶ側は、`entrances`のthunkとそれが呼ぶエントリ (`entries::<M>()`) がどれもモード`M`のものであること、`image`の表が呼び出しの間生きていること、どのslotもほかの誰も使わない、その種類の大きさの書ける領域であること (同じ`image`のほかのrunと重ならないことを含む)、`entrances.main`を`entrances.argv`で呼ぶことが`image`のためにコンパイルしたコードへの正しい呼び出しであること、`start`、`resume`、`job`を「`Image`」の`argv`で項のIDの下で呼ぶことも同じであること、`entrances.argv`がエントリの結果の数によらず少なくとも1語の、読めて初期化された場所を指し、タスクを再開するrunでは`ARGV_WORDS`語を指すこと、`driver`を渡すならそれがR-3の全体を守ること ([LIR](lir.md)の「エンジンの約束」) を約束する。手順は次のとおりである。
+2. 席は`config.seat`で、runはなぜその席かで分かれない。`NativeMachine`は、runごとに、そのrunが持っていくdriverで席を決め、渡された設定の席は使わない。driverを持っていかないrunは分かれた席で、呼ぶスレッドがメインのworkerで、worker 0は`options.stack`を予約したrunのスレッドで動く。`NativeMachine::with_driver`に渡したdriverを持っていく次のrunは合わせた席で、呼ぶスレッドがworker 0で、そのdriverがworker 0のdriverになる。そのマシンのその後のrunは、設定の時計で分かれた席で流れる。合わせた席のrunはworkerを1つ持ち、Nが2以上なら、`sequence::run`が何も始めずに内部の誤り`an injected driver runs one worker`で断る。合わせた席のrunは、呼ぶスレッドのスタックが`base`と`top`の間に4 MiBより多くを持たないか、それを測れなければ、`sequence::run`の前に内部の誤り`the calling thread's stack is too small for main-thread tasks`で終わる。こうして断られたrunもdriverを持っていくので、その後のrunは分かれた席で流れる。分かれた席では呼ぶスレッドを測らない。メインのworkerがコードを動かすのは固定したタスクのためだけで、コード生成器はタスクの行をコンパイルのときに断る (「断る形」) ので、下ろしたコードはタスクを作らないためである。メインのworkerの上限は、どのコードも動かさない値のまま (下の「安全点」) で、runは呼ぶスレッドが小さくても流れる
+4. `NativeExec::enter`は項をその種類で開き、入口を1つ呼ぶ (「`eml_enter`」)。`Item::Root(Root::Main)`は`entrances.main`を呼ぶ。`entrances.root_result`があれば`main`は始めの関数で、その結果の根の`Task`はworker 0のworkerの構造体が持ち、`Item::Root(Root::Result)`がそれを`argv[0]`に入れて`root_result`を呼ぶ。タスクの項 (`Item::Entry`) は`cells`で開く ([スケジューラ](runtime.md)の「workerのループ」)。`EntryKind::Start`では、`enter`は`Registry::started`を呼び、その呼び出しが返すIDから、タスクのIDの下で閉包を移し戻して (`Heap::transfer_back`) から、`start`を呼ぶ。再開では`Registry::resumed`を呼び、その呼び出しが返す起こしを`resume`に渡す。取り消したタスクでは、それは項の起こしと違う。仕事の項 (`Item::Job`) は、仕事の閉包を`job`に渡す。`Job.site`は読まない。下ろしたコードは、まだタスクの項も仕事の項も作らない。コード生成器がタスクの行と`par`をコンパイルのときに断る (「断る形」) からで、stubを呼ぶのは代役のテストだけである。エントリがふつうに戻ったときは次のとおりである
+   - 中断の途中 (`ctx.yielding() != 0`) で、workerの構造体が`exit`の終了コードを持っていれば、巻き戻しがどのフレームも片付けてある。`yield_finish`で中断を終え、`evv`を空に戻し、`control.exit(code)`で終了コードを書き、workerを`Halt::Stopped`で止める。先に書いた者がいれば、その終了コードが勝つ (VMと同じ)。終了コードのない中断は内部の誤り`an abort reached the bottom of the task`である。中断の途中でなく、根の項で`entrances.result_rc`が真なら、エントリの結果 (`argv[0]`) を手放す
+   - タスクの項は、タスクの行がworkerの構造体の`Current`に預けた終わり方を`cells::finish`に渡し、それが起こすタスクを`WorkerCore::schedule`で準備のできた列に積む。何も預けずに戻ったタスクの項は、待ちに入ったので終えない。仕事の項は、`argv[0]`の結果を`WorkerCore::set_end`で仕事の終わりとして置く
+| なし。それ以外 | - | どれでも | 内部の誤り`a run ended with no stop but not every worker ended cleanly`。どのヒープでも解放を取り込まず、確かめず、どの`Ctx`も読まず、書き出さない |
+`sequence::run`を呼んだrunは、どの終わり方でもHostを1回だけ書き出し、書き出しの誤りは成功の行でだけrunの誤りになり、エントリがpanicしたworkerの`Ctx`は使わない。合わせた席で呼ぶスレッドが小さすぎるときと、読み込み時の値を作れなかったときは、`sequence::run`の前にrunを断る。そのrunは何も動かしていないので、何も書き出さない。
+workerの構造体 (`eml_nrt::worker::Worker`) は、workerが`Ctx`の外に持つものである。workerの核 (`WorkerCore<Standard>`)、根の`Task`、動いている項の冷たい状態 (`Current`)、`exit`の終了コード、エンジンが持つpanicのメッセージの語、記録した誤り、検査モードの数、runの表への参照を持つ。`eml_nrt`の中で`ctx.runtime`を置くのは`NativeExec`だけで、置くのはworkerのループの間である。
+- `Current`は、項の種類と、タスクの項ではそのセルと、タスクの行が預けた終わり方を持つ。`enter`は項を開くときにそれを書き、エントリが戻った後に終わり方を取る
+- runが始めたスレッドでは、スタックの最も低いアドレス`base`を、スレッドの始めのスタックポインタから予約の大きさを引いた値とし、`hard = base + STACK_HARD_MARGIN` (1 MiB) とする。合わせた席のworker 0は呼ぶスレッドで動き、`base`はrunの始めに`stack::caller`が測った値で、`hard = base + CALLER_HARD_MARGIN` (2 MiB) とする。どちらも`real = hard + LIMIT_HEADROOM_BYTES` (2 MiB。VMの余白の2^18語をバイトにしたもの) である。分かれた席のメインのworkerも呼ぶスレッドで動くが、その`stack_limit`は測らずに`usize::MAX`とする。どのスタックポインタもそれより下にあるので、どの安全点も冷たいコードへ分岐し、runを止める。サービスは先に止める語を見るので、待っている止まりがあればその止まりを報告し、なければ深さの上限の誤りになる。4つの定数は`crates/eml_nrt/src/run.rs`で1回だけ定める。始めたスレッドのスタックポインタはスタックの最も高い所より少し下にあるので、求めた`base`は本当の値より、その上にあるフレームの分だけ低いことがある。その差は余白に収まる。局所変数のアドレスでなくスタックポインタを読むのは、アドレスを外に出す局所変数がAddressSanitizerの偽のスタックに移りうるためで、安全点が比べるのも同じスタックポインタである
/// タスクと仕事のstub。`load`が定義する。
/// タスクの項と仕事の項に入る`Door`。thunkは`thunk::define_stub`のstubで、コードは`eml$apply$1`である。
// タスクと仕事のstubは、プログラムと同じmoduleに1回だけ定義し、1回のfinalizeで一緒にコンパイルする
// どのmoduleも`eml$apply$1`を定義する。stubはそれを`Door.code`として受け取る
// SAFETY: `define_stub`は`address`を、既定の呼び出し規約で引数`(ctx, entry, argv)`を取り結果を持たない
// 関数、つまり型`Thunk`の関数として定義し、moduleはfinalizeしてある
// `eml_nrt::run::run`は、結果のない入口でも`argv`に1語を、タスクを再開するrunでは`ARGV_WORDS`語を求める
// 渡した引数で関数が前提を満たすことを約束する。`argv`はその関数の引数と結果ごとにslotを持ち、少なくとも
// `ARGV_WORDS`語で、引数を入れてある。stubは`load`がこのmoduleに定義した`define_stub`のもので、コードはこの
// moduleの`eml$apply$1`である。stubを呼ぶ項は、まだ下ろしたコードからは生まれない (docs/spec/native.mdの「断る形」)
/// タスクの項と仕事の項に入るstub。どれも型`Thunk`の関数で、`Door.code`として`eml$apply$1`を受け取る
/// (docs/spec/native.mdの「`Image`」)。
/// `argv[0]`のタスクの閉包を`()`に適用する。
/// `argv[0]`の継続を、`argv[1]`の起こしに適用する。
/// `argv[0]`の仕事の閉包を`()`に適用し、結果を`argv[0]`に書く。
/// moduleの記号の名前。
/// `stub(ctx, apply, argv)`。`argv[0]`の値を、`Stub::Resume`では`argv[1]`に、ほかでは`()`に、`tail`の関数`apply`
/// (`eml$apply$1`) で適用し、結果を`argv[0]`に書く。マシンは3つを1回ずつ、プログラムと同じmoduleに定義する。
/// `define_thunk`と同じく、コードのバイト数も返す。`clif`なら、コンパイルの前のCLIFも返す。
/// 結果`i`を`argv[i]`に書く。thunkとstubが書くのは、エントリのstubが渡した引数の列`argv`だけである。
/// タスクと仕事のstub。マシンはどのプログラムでも3つを定義する。どれも`argv[0]`の値を`eml$apply$1`で適用し、結果を
/// `argv[0]`に書く。適用の引数は、`resume`では`argv[1]`の起こしで、ほかでは`()`の即値である。下ろしたコードはまだ
/// stubを呼ばないので、形はここで固定する (docs/spec/native.mdの「`Image`」)。
// タスクと仕事のstubは、どのプログラムでも3つ定義する
// SAFETY: 呼ぶ側の約束。`this`は生きていて動かない
/// `this`の`Ctx`の場所。`ManuallyDrop`は`#[repr(transparent)]`なので、その場所は`Ctx`の場所でもある。場所を作るだけで、
/// 読み書きしない。
///
/// # Safety
/// `this`は、runのcallbackが受け取った`*mut NativeExec`か、それから導いたポインタで、生きている`NativeExec`をその場所の
/// まま指す。
// SAFETY: 呼ぶ側の約束。欄の場所を作るだけである
/// `this`のworkerの場所。場所を作るだけで、読み書きしない。
///
/// # Safety
/// `ctx_of`と同じ。
// SAFETY: 呼ぶ側の約束。欄の場所を作るだけである
// SAFETY: `Exec::enter`の約束。`opened`が作る借用は、それが戻るときに終わる
// SAFETY: `Exec::enter`の約束。`this`から導いた借用はどれも生きていない
// SAFETY: `Exec::enter`の約束。エントリは戻り、`this`から導いた借用はどれも生きていない
// SAFETY: エントリは戻り、`this`から導いた借用はどれも生きていない。この借用は`returned`の間だけである
// SAFETY: 上と同じ
/// 項を開く。`Current`に項を書き、`argv`に引数を置き、エントリを返す。タスクの項は`cells`で開く。始めるタスクでは
/// 閉包を始めたタスクのIDから移し戻し、再開するタスクでは`Registry::resumed`が返す起こしを渡す
/// (docs/spec/runtime.mdの「workerのループ」)。
///
/// # Safety
/// `this`は`Exec::enter`が受け取ったポインタで、`this`から導いた借用はどれも生きていない。ループは`item`を、その項の
/// IDの下で開いた。`entrances`は`run`に渡したもので、`argv`は少なくとも`ARGV_WORDS`語の書ける場所を指す。
// SAFETY: 呼ぶ側の約束。この2つの借用は、この関数が戻ると終わる
// SAFETY: `argv`は根の項の引数と結果の場所で、根の項はworker 0だけが動かす
// SAFETY: 呼ぶ側の約束
// 仕事の閉包は仕事のIDへの印を持ち、項はそのIDの下で動くので、移し戻さない。`Job.site`は読まない
// SAFETY: 呼ぶ側の約束。仕事はその参照を1つ持ち、それをstubに渡す
/// タスクの項を`cells`で開き、stubの引数を`argv`に置く。
///
/// # Safety
/// `ctx`と`worker`は`Exec::enter`の`this`から導いたこのworkerのものである。ループは`entry`を、タスクのID
/// (`entry.worker`) の下で開いた。`entry`は`WorkerCore::schedule`が`cells`の`Runnable`から作ったもので、その語の参照を
/// 1つ持つ。`argv`は少なくとも`ARGV_WORDS`語の書ける場所を指す。
// 登録表のlockは、この文が終わると放す。lockを持つ間は核のメソッドを呼ばない
// 閉包は、始めたタスクが`Registry::start`でこのタスクのIDへ`share`した参照で、この項だけが持つ。動かす前に
// 今のID、つまりこのタスクのIDの局所の値に戻す (docs/spec/runtime.mdの「workerのループ」)
// SAFETY: `heap_mut`と`transfer_back`の約束は、呼ぶ側の約束とC2による。`word`は`cells`が置いた閉包で、
// 項がその参照を1つ持ち、そこから届く物体は生きている。裏返すrc -1の物体を指す参照は、この閉包の中にしかない
// SAFETY: 呼ぶ側の約束
// 取り消したタスクの起こしは`CANCELLED`に替わるので、エントリの起こしでなく、`resumed`が返したものを渡す
// SAFETY: 呼ぶ側の約束。継続はその参照を1つ持ち、それをstubに渡す
/// エントリが戻った後。`exit`の中断か、項の種類ごとの始末である。根の項は結果を始末し、タスクの項は預けた終わり方を
/// `cells::finish`に渡してそれが起こすタスクを積み、仕事の項は結果を`WorkerCore::set_end`で置く
/// (docs/spec/native.mdの「実行の始めと終わり」)。
/// `ctx`と`worker`は`Exec::enter`の`this`から導いたこのworkerのもので、ループが開いた項の中にある。
/// `entrances.result_rc`が真なら、根の項の結果は`decref`の`# Safety`を満たす。つまり即値か、`ctx`のヒープか付けた塊の
/// 生きている物体を指す数える語で、runがその参照を1つ持つ (`run`の約束)。仕事の項の結果は、`run`の約束により、仕事の
/// IDの物体か即値で、項がその参照を1つ持つ。タスクの項の預けた終わり方は、タスクの行がC2の下で預けたものである。
// 始めの関数の結果は根の`Task`で、workerの構造体が結果の項まで持つ (docs/spec/native.mdの「実行の始めと終わり」)
// SAFETY: 呼ぶ側の約束。結果はrunが持つ参照である
// タスクのstubの結果は`()`で、終わり方は行が`Current`に預けてある
// SAFETY: 呼ぶ側の約束
// `Done::Join`の仕事の終わりは値で、退いたevidenceにしか届かないので、ループが仕事のIDへ`share`できる
// (docs/spec/object-model.mdの「evidence の3つの物体」)。項は参照を1つ核へ渡し、その後は持たない
/// 戻ったタスクの項の始末。行が預けた終わり方があれば、それで`cells::finish`を呼び、起こしたタスクを準備のできた列に
/// 積む。なければ、タスクは待ちに入って戻った。
///
/// # Safety
/// `returned`と同じ。`cell`は動いている項のタスクのセルで、`ctx`はまだそのタスクのIDの下にある。
// SAFETY: `Here`は`cells::finish`にだけ渡す (SM-7)
// SAFETY: C1: `ctx`はこのworkerのスレッドの`Ctx`で、`here`はこのworkerの核のもので、ヒープの今のworkerは
// タスクのIDである。C2: 終わり方の語は、タスクの行が預けたときに参照を1つ渡したものである。C3: 登録表は
// このrunのもので、`cells`の関数と、C1からC4を守る呼び手だけが動かしてきた。登録表のlockは`finish`の中で
// 取って放し、その間に核のメソッドを呼ばない
///
/// # Safety
/// `this`は`Exec::enter`が受け取ったポインタで、エントリは戻り、`this`から導いた借用はどれも生きていない。この
/// workerのスレッドで呼ぶ。`FATAL_FAULT`のときだけ`Ctx`の置いた失敗を取り、ほかの符号では`Ctx`を読まない。
// SAFETY: 呼ぶ側の約束。この借用はこの文で終わる
// SAFETY: 呼ぶ側の約束
// SAFETY: 呼ぶ側の約束
///
/// # Safety
/// `this`は`Exec::enter`が受け取ったポインタで、`this`から導いた借用はどれも生きていない。このworkerのスレッドで
/// 呼び、項は`Halt::Panicked`で終わっていない。`Worker.error`に書き、`Ctx`を書き出す。
// SAFETY: 呼ぶ側の約束。どちらの借用もこの文で終わる
/// タスクの項の`cells`の務めを、stubなしで本物の`NativeExec`の上で行う。ループの代わりに`with`でタスクを置いて
/// そのIDに切り替え、`opened`が`Registry::started`と閉包の`transfer_back`を行い、stubの代わりに閉包を手放して
/// 終わり方を預け、`returned`が`cells::finish`を呼ぶ。どれも`run`のcallbackが受け取ったポインタから導いた場所を
/// 通るので、Miriがどちらの借用のモデルでも見る (docs/spec/native.mdの「`eml_enter`」)。
// SAFETY: `image`の表は空で、テストの間生きている
// SAFETY: `this`はrunのcallbackが受け取ったポインタで、呼び出しをまたいでそれから導いた参照を持たない。
// `cells`には`with`が貸した核と`Ctx`だけを渡し、閉包はその`Ctx`に作った物体である
/// タスクの項と仕事の項を、代役のstubで`run`に通すテスト。代役はRustの関数で、`Door.code`が指す閉包を、項の`Ctx`と、
/// `ctx.runtime`の後ろのworkerの構造体で呼ぶ。タスクを始め、待ち、終わり方を預けることは、タスクの行の代わりに代役が
/// `cells`を呼んで行う。`eml_enter`を通るので、Miriでは流さない (docs/implementation/testing.mdの「`eml_nrt`の検証」)。
/// 代役の本体。項の`Ctx`、workerの構造体、`argv`を受け取る。
/// 代役1つと、それがpanicしたときのメッセージ。panicは`extern "C"`の境を越えないので、ここで捕まえて残す。
/// 何もしない代役。
/// `entry`の`Stand`を、runの`Ctx`とworkerの構造体で呼ぶ。
// SAFETY: `Stand::door`が`entry`に`Stand`を置き、runの間それは生きている。`ctx`はrunが`eml_enter`に渡した
// `Ctx`で、その`runtime`はこのworkerの構造体を指す。2つは重ならない (docs/spec/native.mdの「`eml_enter`」)
/// runの5つの入口の代役。
// SAFETY: runの`argv`は少なくとも1語である
/// 分かれた席で`workers`個のworkerのrunを、`sched`の方針で流す。`result`の代役は何もしない。runはcensusで終わる。
/// 代役がpanicしたら、そのメッセージで失敗する。
///
/// # Safety
/// 代役はタスクの行の規則を守る。`cells`と`WorkerCore`には、自分の項の`Ctx`と核と、C2を満たす語だけを渡し、
/// `argv`は`Entrances`の文書のとおりに読み書きする (`run`の約束)。
// SAFETY: 呼ぶ側の約束。`trampoline`は代役を呼ぶだけである
/// `run_stands`と同じだが、入口は`doors`の`[main, start, resume, job]`である。
///
/// # Safety
/// どの`Door`も、`run_stands`の代役の約束を守るthunkとそのコードである。
// SAFETY: `image`の表は空でこの呼び出しの間生きている。代役は呼ぶ側の約束によりタスクの行の規則を守る。`argv`は
// `ARGV_WORDS`語である
/// 根のスコープを開いて核に置き、`main`の結果の根の`Task`として即値を置く。スコープを返す。
///
/// # Safety
/// `main`の代役の中で呼び、`argv`はrunの`argv`である。
// SAFETY: runの`argv`は少なくとも1語である
/// `scope`に、このworkerが持つタスクを閉包`closure`で置き、その始まりを準備のできた列に積む。タスクの行と同じく、
/// `Registry::start`の前に解放を取り込む。
///
/// # Safety
/// 代役の中で呼び、`ctx`と`worker`はその項のものである。`closure`は即値か`ctx`のヒープの生きている物体で、呼ぶ側は
/// その参照を1つ渡す。
// SAFETY: 呼ぶ側の約束
/// `spawn`と同じだが、タスクの持ち主はworker `owner`である。ほかのworkerなら、`cells`がその受け箱に`Place`を送る。
///
/// # Safety
/// `spawn`と同じ。
// SAFETY: `here`は`Registry::start`にだけ渡す
// SAFETY: 呼ぶ側の約束によりC1からC3が成り立つ。`ctx`はこのworkerの項の`Ctx`で、`closure`はC2の下で渡す
/// 動いているタスクの終わり方を`()`の値として預ける。タスクの行の`finish_ok`の代わりである。
/// 動いているタスクのセル。
/// `main`が根のスコープを開き、閉包`closure`のタスクを1つ置く代役。
// SAFETY: `main`の代役の中で、`argv`はrunのものである
// SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
/// 始めたタスクの閉包は、エンジンが`Registry::started`の返すIDから移し戻すので、rcが1のタスクの局所の値として
/// 届く。代役はそれを手放し、censusは何も残っていないことを確かめる (docs/spec/runtime.mdの「workerのループ」)。
// SAFETY: 作った物体の参照はタスクの閉包として渡す
// SAFETY: `start`のstubの`argv[0]`はタスクの閉包で、項がその参照を1つ持つ
// SAFETY: 閉包はこのタスクのIDの局所の物体で、その参照を手放す。共有のままなら`is_unique`は偽を返す
// SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
/// ほかのworkerに置いたタスクの閉包も、そのworkerのエンジンが始めたタスクのIDから移し戻すので、rcが1の局所の値と
/// して届く。閉包は、置いたworker 0のヒープの物体である。
// SAFETY: `main`の代役の中で、`argv`はrunのものである
// SAFETY: 作った物体の参照はタスクの閉包として渡す
// SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
// SAFETY: `start`のstubの`argv[0]`はタスクの閉包で、項がその参照を1つ持つ。共有のままなら`is_unique`は
// 偽を返す
// SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
/// 取り消したタスクが実行待ちの列から再開するとき、エンジンはエントリの起こしでなく、`Registry::resumed`が返した
/// `CANCELLED`を継続に渡す (docs/spec/runtime.mdの「workerのループ」)。
// SAFETY: `main`の代役の中で、`argv`はrunのものである
// SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
// SAFETY: `here`は`cancel_scope`にだけ渡す
// SAFETY: `resume`のstubの`argv`は、継続と起こしを持つ
// SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
/// 待っていたタスクを再開する項は、継続と`cells`が積んだ起こしをstubに渡す。
// SAFETY: `resume`のstubの`argv`は、継続と起こしを持つ
// SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
/// 預けた終わり方は`cells::finish`に届き、それが起こしたタスクは準備のできた列に入る。`a`は`b`が終わるのを待ち、
/// `b`が終わると再開する。
// SAFETY: `main`の代役の中で、`argv`はrunのものである
// SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
// SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
// SAFETY: `start`のstubの`argv[0]`はタスクの閉包で、即値である
// SAFETY: `resume`のstubの`argv[0]`は継続で、即値である
// SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
/// 仕事の項はstubに仕事の閉包を渡し、stubの結果を`WorkerCore::set_end`で置く。出したタスクは、終わりを待って再開し、
/// その終わりを取り戻す。
// SAFETY: `ctx`はこのworkerの項の`Ctx`で、出すタスクのIDの下にある。閉包は即値である
// SAFETY: 終わりは仕事のIDの物体で、この行がその参照を受けた
// SAFETY: `job`のstubの`argv[0]`は仕事の閉包で、結果をそこに書く
// SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
/// 終わりを置かずに預けた終わり方のないタスクの項は待ちに入ったので、`cells::finish`を呼ばない。根のスコープは
/// 閉じず、判定がrunを止める。
// SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
/// エントリが戻った後に誤りで終わるrun。
/// 内部の誤りを記録して`eml_fatal`へ進む。
// SAFETY: runの`eml_enter`の中で、`ctx.runtime`はworkerの構造体を指す
/// `eml_t_record`を呼ぶstub。
// SAFETY: runの`eml_enter`の中である
/// 始めたタスクのstubが`eml_fatal`で切られたら、runはその誤りで止まる。
// SAFETY: `records`は`eml_enter`の中で記録の行を呼ぶだけである
/// 仕事のstubが`eml_fatal`で切られたら、runはその誤りで止まる。
// SAFETY: `ctx`はこのworkerの項の`Ctx`で、出すタスクのIDの下にある。閉包は即値である
// SAFETY: `records`は`eml_enter`の中で記録の行を呼ぶだけである
/// 始まっていないタスクの始まりは`Registry::started`が断り、runは内部の誤りで止まる。始めたタスクが自分の始まりを
/// もう1度積む。
// SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
/// 待っていないタスクの再開は`Registry::resumed`が断り、runは内部の誤りで止まる。
// SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
/// `root_result`があれば、`main`は始めの関数で、`root_result`は根の`Task`を受け取るエントリである。`start`、`resume`、
/// `job`は、タスクの項と仕事の項に入るstubである。
/// タスクを始めるstub。`argv[0]`のタスクの閉包を`()`に適用する。
/// 待っていたタスクを再開するstub。`argv[0]`の継続を、`argv[1]`の起こしで再開する。`argv[2]`は操作の番号である。
/// 仕事を動かすstub。`argv[0]`の仕事の閉包を`()`に適用し、結果を`argv[0]`に書く。
/// `Entrances.argv`が少なくとも持つ語の数。`resume`のstubが3語を読むためである。
/// デストラクタを持つ値を生かしておかない。emlのコードが残しうる状態の`ctx`で戻る。`entrances.start`、`resume`、
/// `job`を、`Entrances`の文書のとおりの`argv`で、タスクの項か仕事の項のIDの下で呼ぶことも同じである。`start`と
/// `resume`は、タスクが終わるなら、その終わり方を`Current`に預けて戻る。`job`が`argv[0]`に置く結果は、仕事のIDの物体か
/// 即値で、その参照を1つ持つ。`entrances.argv`は引数と結果の場所を持ち、エントリの結果の数によらず、少なくとも1語の、
/// 読めて初期化された場所を指す。タスクを再開するrunでは、少なくとも`ARGV_WORDS`語を指す。`entrances.result_rc`が真
/// なら、エントリ (`root_result`があればそれ、なければ`main`) が`argv[0]`に置く結果は、runが持って手放す数える語で
/// ある。`root_result`があれば、`main`が`argv[0]`に置く結果は、runが持つ根の`Task`の参照である。
/// 成功の行では、書き出しの誤りが、ほかのworkerのヒープの漏れより先に報告される。書き出しは終わりの検査の前に
/// あるからである。
/// workerの方針が`RunConfig.sched`から来ること。`eml_enter`を通るので、Miriでは流さない
/// (docs/implementation/testing.mdの「`eml_nrt`の検証」)。
/// seedのrunでは、worker 0は準備のできた2つのタスクを、`Standard::of`がそのseedで作る方針の順に取る。最初の
/// 取り出しはworker 0の方針の最初の引きなので、同じseedの`Seeded`から言える。
// SAFETY: `main`の代役の中で、`argv`はrunのものである
// SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
// SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
// SAFETY: `start`のstubの`argv[0]`はタスクの閉包で、即値である
// SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
// 調べたseedには、どちらの順もある
/// 動いている項の冷たい状態。`NativeExec::enter`が項を開くときに書く。
/// 動いている項の冷たい状態。項の種類と、タスクの項ではそのセルと、タスクの行が預けた終わり方である
/// (docs/spec/native.mdの「`eml_enter`」)。
/// タスクの行が預けた終わり方。`enter`はエントリが戻った後にそれを取り、`cells::finish`に渡す。`None`のまま戻った
/// タスクの項は、待ちに入ったタスクである。
/// 動いている項の種類。
/// タスクの項と、そのタスクのセルである。
