`eml$pap$<r>`の、コンパイルの前のCLIF。`new_with_clif`で作ったマシンだけが持つ。
引数を入れてある。マシンは`start`、`resume`、`job`の`Door`を渡さないので、`run`の約束のうちそれらに
かかわる所は、呼ぶものがないことで成り立つ。下ろし (`lower::program`) は、`rows::lowering`が`None`を返す
タスクの行と`Par`に出会うとpanicするので、`load`を終えたmoduleのコードはタスクも仕事も作らない
(docs/spec/native.mdの「断る形」)
`argv[1]`に起こしを、`argv[2]`に操作の番号を書く。`Job`の腕は`argv[0]`に閉包を書く。どの`Door`も結果を`argv[0]`に
残す。
`Entrances`の文書とdocs/spec/native.mdの「`Image`」は3語と書くので、数を変えたらそれらも見直す
`schedule`が作ったもので、`Job`はループが取ったものである。`Entry`のもとの`Runnable`は、`run`のK-1が
許すものか、エンジンかループが`cells`の関数から受け取ってそのまま積んだものである。`argv`は上で
選んだものである。SM-5により、`this`から導いた借用はどれも生きていない。`opened`が作る借用は、それが
戻るときに終わる
項を開く。`Current`に項を書き、`argv`に引数を置き、エントリを返す。タスクの項は`cells`で開く。始めるタスクでは閉包を
始めたタスクのIDから移し戻し、再開するタスクでは`Registry::resumed`が返す起こしを渡す (docs/spec/runtime.mdの
「workerのループ」)。入る所の`Door`がない項は、`cells`もヒープも使う前に内部の誤りで断る。
`run`のK-1が許す`Runnable`か、エンジンかループが`cells`の関数から受け取ってそのまま積んだ`Runnable`から
作ったもので、その語の参照を1つ持つ。`Job`なら、ループが取った仕事で、その閉包の参照を1つ持つ。`entrances`は`run`に
渡したものである。`argv`は、根の項では`entrances.argv`で、ほかの項では、ほかのスレッドが届かない`ARGV_WORDS`語の
書ける場所を指す。
入る所の`Door`がなければ、`cells`もヒープも使う前に断るので、どのタスクの状態も変わらない。項の語は
ヒープに残り、`Registry::started`と`Registry::resumed`が断ったときと同じく、失敗したrunがヒープとともに
捨てる
SAFETY: 呼ぶ側の約束。`entry`はループが、K-1の許す`Runnable`か、エンジンかループが`cells`の関数から
受け取ってそのまま積んだ`Runnable`から作り、その語の参照を1つ持つ。`argv`はこのworkerだけが届く
`ARGV_WORDS`語である
入る所の`Door`がなければ、タスクの項と同じく、何もする前に断る
SAFETY: 呼ぶ側の約束。`argv`はこのworkerだけが届く`ARGV_WORDS`語である。ループが取った仕事は閉包の参照を
1つ持ち、それを`door`に渡す
タスクの項を`cells`で開き、項が入る`Door`の引数を`argv`に置く。
ループ」)、`run`のK-1が許す`Runnable`か、エンジンかループが`cells`の関数から受け取ってそのまま積んだ`Runnable`から
作ったもので、その語の参照を1つ持つ。`argv`は`opened`の約束のとおりである。
SAFETY: `heap_mut`と`transfer_back`の約束は、呼ぶ側の約束と、閉包を渡した側が守ったC2 (`run`の約束のK-1)
による。`word`は、K-1か、`cells`の関数が返した`Runnable`をそのまま積んだことにより、
`Registry::start`がこのタスクのIDへ`share`した閉包か即値である。項がその参照を1つ持ち、そこから届く物体は
生きていて、そこから届くrc -1の物体を指す参照は、この閉包の外にない
SAFETY: 呼ぶ側の約束。継続はその参照を1つ持ち、それを`Door`に渡す
タスクの項の結果は`()`で、終わり方は、あれば項が`Current`に預けてある (K-3)
戻ったタスクの項の始末。項が`Current`に預けた終わり方があれば、それで`cells::finish`を呼び、起こしたタスクを
準備のできた列に積む。なければ、タスクは待ちに入って戻った。
タスクのIDである。C2: 終わり方の語は、呼ぶ側の約束 (`run`の約束のK-3) により、項が入った`Door`かそれが
呼ぶものがタスクのIDの下で預け、参照を1つ渡したものである。K-3のとおり、預けるランタイムの
エントリはまだないので、今預けるのはこのcrateの代役だけである。C3: 登録表はこのrunのもので、`cells`の関数と、
K-1を守る呼び手だけが動かしてきた。登録表のlockは`finish`の中で取って放し、その間に核のメソッドを呼ばない
タスクの項の`cells`の務めを、`Door`なしで本物の`NativeExec`の上で行う。ループの代わりに`with`でタスクを
置いてそのIDに切り替え、`opened`が`Registry::started`と閉包の`transfer_back`を行い、`Door`の代わりに閉包を
手放して終わり方を預け、`returned`が`cells::finish`を呼ぶ。どれも`run`のcallbackが受け取ったポインタから導いた
場所を通るので、Miriがどちらの借用のモデルでも見る (docs/spec/native.mdの「`eml_enter`」)。項は`enter`と同じく、
`cells`には`with`が貸した核と`Ctx`だけを渡し、閉包はその`Ctx`に作った物体である。テストはループと
`Door`の代わりをして、`opened`と`returned`の`# Safety`を満たす。`Entry`の欄は、`Registry::start`が
返した`Runnable`から`schedule`が作るものと同じで (`run`の約束のK-1の1つ目の場合)、`opened`の前に
`Ctx`をそのIDに切り替える。`cur.outcome`には、`Door`が書く所でテストが書く
タスクの項と仕事の項を、代役の`Door`で`run`に通すテスト。代役はRustの関数で、`Door.code`が指す閉包を、項の`Ctx`と、
SAFETY: 呼ぶ側の約束
`run_doors`と同じだが、`start`、`resume`、`job`の`Door`は`doors`の順で、`None`のものはrunに渡さない。
`run_doors`と同じ。
`run_stands`と同じだが、workerは1つで、`absent`が真の入口 (`[start, resume, job]`の順) の`Door`はrunに渡さない。
runの結果によらず、代役がpanicしたらそのメッセージで失敗する。
`run_stands`と同じ。
SAFETY: 呼ぶ側の約束。`trampoline`は代役を呼ぶだけである
入る所の`Door`がない項。runは内部の誤りで止まり、項の語は失敗したrunのヒープとともに捨てる。
`start`の`Door`がなければ、タスクを始める項は内部の誤りでrunを止める。閉包はヒープの物体である。
SAFETY: 作った物体の参照はタスクの閉包として渡す
SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と自分が作った物体だけを渡す
`resume`の`Door`がなければ、タスクを再開する項は内部の誤りでrunを止める。`start`の代役は1回だけ動くので、
再開の項がほかの`Door`に入れば、止まらずに落ちる。
SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
`job`の`Door`がなければ、仕事の項は内部の誤りでrunを止める。`start`の代役は1回だけ動くので、仕事の項が
`start`の`Door`に入れば、止まらずに落ちる。
SAFETY: `ctx`はこのworkerの項の`Ctx`で、出すタスクのIDの下にある。閉包は即値である
SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
`Task`を受け取るエントリである。`start`、`resume`、`job`は、タスクの項と仕事の項がコードに入る所である。どれも、
入る先のコードをプログラムが持つときだけあり、ないものに入る項は、runが内部の誤りで断る。`argv`が何をどのReprで
持つかは、それぞれの欄に書く。
仕事の項が入る所。`argv[0]`は仕事の閉包で、`Door`は仕事の終わりを`argv[0]`に残す。
`job`のうちあるものを、`Entrances`の文書のとおりの`argv`で、タスクの項か仕事の項のIDの下で呼ぶことも同じである。
`argv`の語はその文書が書くReprで、起こしは`Wake`の生のタグ、操作は生の番号であり、どちらも箱に入れた語ではない。
K-1. `entrances`にあるどのthunkも、それが呼ぶものも、runの`cells`の関数とworkerの`WorkerCore`を、
K-2. `start`があれば、それは`argv[0]`の閉包の参照を1つ取る。閉包はタスクのIDの局所の値である。`resume`があれば、
それは`argv[0]`の継続の参照を1つ取り、`job`があれば、それは`argv[0]`の仕事の閉包の参照を1つ取る。どれも`argv[0]`を
初期化したまま残す。
K-3. `start`か`resume`があってそれが戻ったとき、タスクは`cells`を通して待ちに入ったか、ランタイムのエントリで
終わり方をworkerに残した (docs/spec/native.mdの「実行の始めと終わり」)。終わり方として残す値は、`finish_ok`の行が
残す語で、タスクのIDの下で`cells::finish`のC2を守り、タスクはその参照を1つ渡す。そのようなランタイムのエントリは
まだなく、タスクの行とともに入る。それまでは終わり方を残すのはこのcrateの代役だけで、crateの外からの`start`や
`resume`はタスクを終えられない。
K-4. `job`があれば、それが`argv[0]`に残す語は仕事の終わりで、即値か、その`Ctx`の上の仕事のIDの生きている物体であり、
runがその参照を1つ受け取る。それはその`Ctx`の上で`Heap::share`の`# Safety`を満たし、`Ctx::heap_mut`の`# Safety`が
`share`から除く物体に届かない (docs/spec/runtime.mdのSM-5)。下ろしたコードでは、これはdocs/spec/object-model.mdの
「evidence の3つの物体」による。値は退いたevidenceにしか届かない。
1語)、結果の数によらず、少なくとも1語の、読めて初期化された場所を指す。runはそれをworker 0のスレッドの上で、根の項が
動く間だけ読み書きし、呼び出しの間ほかのスレッドはそれに触れない。タスクの項と仕事の項を呼ぶ`argv`は
`entrances.argv`でなく、その1回の呼び出しの間だけ生きる、workerの自分の3語である。`start`、`resume`、
`job`のうちあるものは、戻った後にも切られた後にも、それへのポインタを持たない。`entrances.result_rc`が真なら、
エントリ (`root_result`があればそれ、なければ`main`) が`argv[0]`に置く結果は、runが持って手放す数える語である。
`root_result`があれば、`main`が`argv[0]`に置く結果は、runが持つ根の`Task`の参照である。
動いている項の冷たい状態。項の種類と、タスクの項ではそのセルと、項が預けた終わり方である
項が預けた終わり方。`enter`はエントリが戻った後にそれを取り、`cells::finish`に渡す。`None`のまま戻ったタスクの
項は、待ちに入ったタスクである。
- `src/exec.rs`の単体テスト`exec::tests::an_entry_is_opened_and_finished_through_cells`は、タスクの項の`cells`の務めを、本物の`NativeExec`の上で`Door`なしに行う。`with`がタスクを置いてそのIDに切り替え、`opened`が`Registry::started`を呼んで閉包を移し戻し、テストが`Door`の代わりに閉包を手放して終わり方を預け、`returned`が`cells::finish`を呼ぶ。Miriは`exec::`の行でこれを両方のモデルで流す。module `exec::tasks`は、タスクの項と仕事の項を、代役の`Door`で`run`に通す。代役は、タスクの行の代わりに`cells`を呼ぶRustの関数である。`eml_enter`を通るので、Miriでは流さない。`a_started_closure_is_not_left_shared`は、`enter`が閉包を移し戻さなければ落ち、`a_cancelled_task_resumed_from_the_queue_receives_cancelled`は、`enter`が`Registry::resumed`の返す起こしでなく項の起こしを渡せば落ちる。`two_workers_enter_task_items_at_once`は、2つのworkerを門で止めて同時にタスクの項の中に置き、どちらの項も自分の`argv`で入ることを確かめる。2つの`argv`が同じ場所なら、場所の比較と読み戻しで落ち、ThreadSanitizerの下ではdata raceとして止まる。`a_task_on_another_worker_leaves_the_roots_word`は、ほかのworkerのタスクの項が`main`の残した根の`Task`を変えないことを確かめる。module `exec::tasks::absent`の3つのテストは、`start`、`resume`、`job`のどれか1つの`Door`がないrunで、その`Door`に入る項が内部の誤りでrunを止めることを確かめる。`run::policy::a_seed_reaches_the_policy`は、seedのrunで、worker 0が準備のできた2つのタスクを、`Standard::of`がそのseedで作る方針の順に取ることを確かめる
- `Entrances { main, argv, result_rc, root_result, start, resume, job }`は、runがコードに入る所である。`Door { thunk, code }`は`eml_enter`が呼ぶ関数1つで、`thunk`を`code`と項の`argv`で呼ぶ。`main`と`argv`は根の項の`eml_enter`の引数で、`result_rc`はエントリの結果がrunの手放す数える語かどうかである。そのエントリは、`root_result`があればそれで、なければ`main`である。`root_result`があれば、`main`は始めの関数で、`root_result`は根の`Task`を受け取るエントリである。runは、`root_result`があれば、`main`の後の結果の項でそれを呼ぶ。`NativeMachine`は`root_result`に`None`を渡す。`start`、`resume`、`job`は、タスクの項と仕事の項がコードに入る所である。どれも、入る先のコードをプログラムが持つときだけあり、`NativeMachine`は3つとも`None`を渡す。runは、`Door`のない入る所に入る項を、`cells`もヒープも使う前に内部の誤りで止める (「実行の始めと終わり」)。そうした項は`argv`でなく、workerの自分の3語で入る (「実行の始めと終わり」)。`start`は、タスクを始めるときに入る所である。`argv[0]`はタスクの閉包で、始める行が`Registry::start`に渡した語を、タスクのIDへ移し戻したものである。`std/Async.em`では、これは`Std.Async.start_task`の引数で、型は`Unit -> <IO, Async> Unit`なので、動かすには`Async`のハンドラが要る。`resume`は、待っていたタスクを再開するときに入る所である。`argv[0]`は継続である。`argv[1]`は起こしで、`Wake`の生のタグ (`cells::WOKE`、`cells::CANCELLED`) を`enum`のReprで持つ。これは箱に入れた語ではない。継続は関数の値なので、引数を箱に入れて受け取る。`ResumeIo`の項では、`argv[2]`は操作の番号を生の`int` (`OpId`のRepr) で持ち、継続は`Std.Async.resume_io`が作る、起こしと操作の組を取る。`Resume`の項では、`argv[2]`は`()`で、継続は起こしを取る。これらは`Std.Async.resume_task`と`Std.Async.resume_io`の引数を、その仮引数のReprで並べたものである。`job`は、仕事の項が入る所である。`argv[0]`は仕事の閉包で、`Door`は仕事の終わりを`argv[0]`に残す。下ろしたコードはタスクの項も仕事の項も作らない (「断る形」)
`eml_nrt::run::run::<M>(image, entrances, config, host, options, driver) -> Result<Finished, RuntimeError>`がプログラムをモード`M` (`eml_nrt::mode::Engine`を実装する`Fast`か`Checked`) で、スケジューラのrunの手順 (`eml_sched::sequence::run`。[スケジューラ](runtime.md)の「runの手順」) の上で走らせる。これは`unsafe fn`で、呼ぶ側は、`entrances`のthunkとそれが呼ぶエントリ (`entries::<M>()`) がどれもモード`M`のものであること、`image`の表が呼び出しの間生きていること、どのslotもほかの誰も使わない、その種類の大きさの書ける領域であること (同じ`image`のほかのrunと重ならないことを含む)、`entrances.main`を`entrances.argv`で呼ぶことが`image`のためにコンパイルしたコードへの正しい呼び出しであること、`start`、`resume`、`job`のうちあるものを「`Image`」の`argv`で、そこに書くReprで項のIDの下で呼ぶことも同じであること、それらのthunkが`cells`と核を[スケジューラ](runtime.md)の「信頼の一覧」のSM-7のとおりにだけ使い、`WorkerCore::schedule`には`cells`の関数が返した`Runnable`をそのまま1回だけ渡すか、自分のセルとIDで語が即値の`Runnable`だけを渡し、渡した語の物体と、それだけが生かす物体への数えないポインタを持たず、`argv[0]`の参照を取り、タスクの終わり方と仕事の終わりを決めたとおりに残すこと (`run`の`# Safety`のK-1からK-4)、`entrances.argv`が根の項の引数と結果の場所で、エントリの結果の数によらず少なくとも1語の、読めて初期化された場所を指し、runがworker 0のスレッドの上で根の項の間だけそれを使い、その間ほかのスレッドがそれに触れないこと、`start`、`resume`、`job`のうちあるものが、workerの自分の`argv`へのポインタを、戻った後にも切られた後にも持たないこと、`driver`を渡すならそれがR-3の全体を守ること ([LIR](lir.md)の「エンジンの約束」) を約束する。手順は次のとおりである。
4. `NativeExec::enter`は項をその種類で開き、入口を1つ呼ぶ (「`eml_enter`」)。`Item::Root(Root::Main)`は`entrances.main`を呼ぶ。`entrances.root_result`があれば`main`は始めの関数で、その結果の根の`Task`はworker 0のworkerの構造体が持ち、`Item::Root(Root::Result)`がそれを`argv[0]`に入れて`root_result`を呼ぶ。根の項は`entrances.argv`で入り、それを使うのは根の項を動かすworker 0のスレッドだけである。タスクの項と仕事の項は、`enter`のフレームの3語を`argv`として入る。workerどうしは同時にそうした項に入りうるからである。タスクの項 (`Item::Entry`) は`cells`で開く ([スケジューラ](runtime.md)の「workerのループ」)。`EntryKind::Start`では、`enter`は`Registry::started`を呼び、その呼び出しが返すIDから、タスクのIDの下で閉包を移し戻して (`Heap::transfer_back`) から、`start`を呼ぶ。再開では`Registry::resumed`を呼び、その呼び出しが返す起こしを`resume`に渡す。取り消したタスクでは、それは項の起こしと違う。仕事の項 (`Item::Job`) は、仕事の閉包を`job`に渡す。`Job.site`は読まない。下ろしたコードは、まだタスクの項も仕事の項も作らない。コード生成器がタスクの行と`par`をコンパイルのときに断る (「断る形」) からである。`enter`は、項が入る所の`Door`がなければ、`cells`もヒープも使う前に内部の誤りでrunを止める。項の語は、失敗したrunのヒープとともに捨てる。`NativeMachine`は3つとも渡さず、代役のテストは自分のRustの関数を渡す。エントリがふつうに戻ったときは次のとおりである
- `Current`は、項の種類と、タスクの項ではそのセルと、項が預けた終わり方を持つ。`enter`は項を開くときにそれを書き、エントリが戻った後に終わり方を取る
