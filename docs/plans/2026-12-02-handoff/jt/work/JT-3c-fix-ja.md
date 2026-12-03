workerのスレッドの間で共有する記憶 (eml_rtのremote解放、VMの起こしの語、runの表と登録表、mail、操作の転送、Counterのatomic、channel、CCall、eml_schedの欄と眠りとCounterの表、ネイティブの実行系がworkerごとに入るタスクの項と仕事の項) と、
`eml_nrt::run::run`は、結果のない入口でも`argv`に1語を求める
`eml$pap$<r>`、タスクと仕事のstub`eml$stub$start`、`eml$stub$resume`、`eml$stub$job`の、コンパイルの前のCLIF。
`new_with_clif`で作ったマシンだけが持つ。
渡した引数で関数が前提を満たすことを約束する。`argv`はその関数の引数と結果ごとにslotを持ち、少なくとも1語で、
引数を入れてある。stubは`load`がこのmoduleに定義した`define_stub`のもので、コードはこのmoduleの`eml$apply$1`
である。stubを呼ぶ項は、まだ下ろしたコードからは生まれない。だからこのマシンは、`run`の約束のうちstubとK-1から
K-4にかかわる所を、それを呼ぶ項がないことで守る。`resume`のstubが正しい呼び出しにならない`ResumeIo`の項に
ついての約束も、その項がないことで守る。下ろし (`lower::program`) は、`rows::lowering`が`None`を返すタスクの
行と`Par`に出会うとpanicするので、`load`を終えたmoduleのコードはタスクも仕事も作らない (docs/spec/native.mdの
「断る形」)
`argv[0]`の継続を、`argv[1]`の起こしに適用する。`argv[2]`は読まない。`Resume`の項だけの入口で、継続が組を取る
`ResumeIo`の項の正しい入口ではない。
`argv[0]`に書く。適用の引数は、`resume`では`argv[1]`の起こしで、ほかでは`()`の即値である。`resume`は`argv[2]`を
読まないので、`ResumeIo`の項の入口にならない。下ろしたコードはまだstubを呼ばないので、形はここで固定する
(docs/spec/native.mdの「`Image`」)。
タスクの項と仕事の項に入るときの`argv`の語の数。`Entry`の腕は3語まで書く。`argv[0]`に閉包か継続を書き、再開では
`argv[1]`に起こしを、`argv[2]`に操作の番号を書く。`Job`の腕は`argv[0]`に閉包を書く。生成した`start`と`job`のstubは
`argv[0]`を読み、`resume`のstubは`argv[0]`と`argv[1]`を読み、どれも結果を`argv[0]`に書く。
SAFETY: SM-5と`sequence::run`の`# Safety`により、`this`はrunのcallbackが受け取ったポインタで、`this`から
導いた借用はどれも生きていない。`entrances`は`run`に渡したもので、runの間生きている
タスクの項と仕事の項は、このフレームの語で入る。どのworkerも同時にそうした項に入るからである。runの`argv`は
根の項だけのもので、それを使うのは根の項を動かすworker 0のスレッドだけである (docs/spec/native.mdの「`Image`」)。
場所はここで1回だけ取り、この後は配列を名前で使わない
SAFETY: SM-5と`sequence::run`の`# Safety`により、ループは`item`をその項のIDの下で開き、`Entry`も`Job`も
ループが作るか取ったものである。`argv`は上で選んだもので、`opened`の約束のとおりである。`opened`が作る借用は、
それが戻るときに終わる
SAFETY: SM-5。`this`から導いた借用はどれも生きていない
SAFETY: `run`の約束 (`Door`を`argv`で呼ぶことと、K-2)。`ctx`は`this`から導いた場所で、この呼び出しを
またいで参照を持たない。`argv`は、根の項では`entrances.argv`で、ほかの項ではこのフレームの`ARGV_WORDS`語で
あり、どちらもこのworkerのスレッドだけが使う
SAFETY: SM-5。エントリは戻り、`this`から導いた借用はどれも生きていない
SAFETY: エントリは戻り、`this`から導いた借用はどれも生きていない。この借用は`returned`の間だけである。
`argv`は項が入った場所で、`argv[0]`は初期化されている (`run`の約束とK-2)
IDの下で開いた。`item`が`Entry`なら、ループが`WorkerCore::schedule`で`cells`の`Runnable`から作ったもので、その語の
参照を1つ持つ。`Job`なら、ループが取った仕事で、その閉包の参照を1つ持つ。`entrances`は`run`に渡したものである。
`argv`は、根の項では`entrances.argv`で、ほかの項では、ほかのスレッドが届かない`ARGV_WORDS`語の書ける場所を指す。
SAFETY: 呼ぶ側の約束により、根の項の`argv`は`entrances.argv`で、`run`の約束により少なくとも1語の
書ける場所である。根の項はworker 0だけが動かし、ほかの項はそれぞれのフレームの語で入るので、この場所を
使うのはworker 0のスレッドだけである
SAFETY: 呼ぶ側の約束。`entry`はループが`cells`の`Runnable`から作り、その語の参照を1つ持つ。`argv`は
このworkerだけが届く`ARGV_WORDS`語である
SAFETY: 呼ぶ側の約束。`argv`はこのworkerだけが届く`ARGV_WORDS`語である。ループが取った仕事は閉包の
参照を1つ持ち、それをstubに渡す
`ctx`と`worker`は`Exec::enter`の`this`から導いたこのworkerのもので、ループが開いた項の中にある。`argv`はその項が
入った場所 (`opened`の約束) で、`argv[0]`は読めて初期化された語で、エントリの結果を持つ (根の項では`run`の約束、
ほかの項ではK-2)。`main`の結果を根の`Task`として持つときを除き、`entrances.result_rc`が真なら、根の項の結果は
`decref`の`# Safety`を満たす。つまり即値か、`ctx`のヒープか付けた塊の生きている物体を指す数える語で、runがその参照を
1つ持つ (`run`の約束)。仕事の項の結果は、`run`の約束のK-4の両方を満たす。仕事のIDの下で即値か生きている物体で、
runがその参照を1つ受け取り、`Heap::share`の`# Safety`を満たして、`Ctx::heap_mut`の`# Safety`が`share`から除く物体に
届かない。タスクの項の預けた終わり方は、K-3によりタスクのIDの下で`cells::finish`のC2を守る。`cells`と核はK-1の
とおりにだけ動いてきた。
呼ぶ側の約束 (`run`の約束のK-4) により、結果は仕事のIDの下で参照を1つ持ち、ループが仕事のIDへ`share`
できる。下ろしたコードがそれを守るのは、`Done::Join`の仕事の終わりが値で、退いたevidenceにしか届かない
ためである (docs/spec/object-model.mdの「evidence の3つの物体」)。項は参照を1つ核へ渡し、その後は持たない
タスクのIDである。C2: 終わり方の語は、呼ぶ側の約束 (`run`の約束のK-3) により、タスクの行がタスクのIDの下で
預け、参照を1つ渡したものである。C3: 登録表はこのrunのもので、`cells`の関数と、K-1を守る呼び手だけが
動かしてきた。登録表のlockは`finish`の中で取って放し、その間に核のメソッドを呼ばない
通るので、Miriがどちらの借用のモデルでも見る (docs/spec/native.mdの「`eml_enter`」)。項は`enter`と同じく、
runの`argv`でなく自分の語で入る。
開くまで待たせる門。ほかのworkerの代役との順を決める。
落とすときに`latches`を開くguard。代役がどの出口から出ても、それを待つほかのworkerの代役を放すためにある。
SAFETY: 根の項の`argv`は少なくとも1語である
根の`Task`を受け取り、`()`を結果に書くエントリ。
代役は`run`の約束のK-1からK-4を守る。`cells`と`WorkerCore`には、自分の項の`Ctx`と核と、C2を満たす語だけを渡し、
`argv`は`Entrances`の文書のとおりに読み書きし、戻った後にそれへのポインタを持たない。
`run_stands`と同じだが、根の`Task`を受け取るエントリは`result`の代役である。
`run_stands`と同じ。
SAFETY: 呼ぶ側の約束。`trampoline`は代役を呼ぶだけである
`run_stands`と同じだが、入口は`doors`の`[main, start, resume, job]`で、根の`Task`を受け取るエントリは`result`
である。
SAFETY: `image`の表は空でこの呼び出しの間生きている。代役は呼ぶ側の約束により`run`の約束のK-1からK-4を守る。
`argv`は根の項の1語である
その終わりを取り戻す。仕事の項の`argv`は、runの`argv`でない。
2つのworkerが、門で止められて同時にタスクの項の中にいる。どちらの項も自分の閉包を`argv`から読み、自分の語を
書いて読み戻す。2つの`argv`は互いに違い、根の項のものであるrunの`argv`とも違う
(docs/spec/native.mdの「`Image`」)。
SAFETY: `main`の代役の中で、`argv`はrunのものである
SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値である
SAFETY: `start`のstubの`argv[0]`はタスクの閉包で、即値である
SAFETY: タスクの項の`argv`は3語である
SAFETY: 上と同じ
SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
worker 0で`main`の項が動いている間に、worker 1のタスクの項が自分の`argv`に書く。`main`が残した根の`Task`は、
変わらずに`root_result`に届く。
SAFETY: `main`の代役の中で、`argv`はrunのものである
SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値である
SAFETY: runの`argv`は少なくとも1語である
SAFETY: タスクの項の`argv`は3語である
SAFETY: 結果の項の`argv[0]`は根の`Task`で、結果をそこに書く
SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
操作の待ちからタスクを再開する項は、`argv[0]`に継続を、`argv[1]`に`Registry::resumed`が返した起こしを、
`argv[2]`に操作の番号を置いてstubに渡す。driverの操作なしに`ResumeIo`の仕事を作る`cells`の道はないので、
タスクは`ready`が返す`Resume`を手で`ResumeIo`に替えて積む。
SAFETY: `ResumeIo`の項の`argv`は、継続と起こしと操作の番号を持つ
SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
タスクの項の中の`exit`は、その終了コードでrunを終える。
SAFETY: 項の`Ctx`は中断の途中でない
SAFETY: 代役は`cells`と核に何も渡さない
仕事の項の中の`exit`は、仕事の終わりを置かずに、その終了コードでrunを終える。だから仕事を待つタスクは再開しない。
SAFETY: `ctx`はこのworkerの項の`Ctx`で、出すタスクのIDの下にある。閉包は即値である
SAFETY: 項の`Ctx`は中断の途中でない
SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
閉じず、判定がrunを止める。runを止めるのはエントリの誤りでなく判定なので、`fatal::`の下に置かない。
runがコードに入る所である (docs/spec/native.mdの「`Image`」)。`main`と`argv`は、根の項の`eml_enter`の引数である。
タスクの項と仕事の項は、workerの自分の語で入る。`root_result`があれば、`main`は始めの関数で、`root_result`は根の
`Task`を受け取るエントリである。`start`、`resume`、`job`は、タスクの項と仕事の項に入るstubである。
待っていたタスクを再開するstub。`argv[0]`は継続で、`argv[1]`は起こしである。`ResumeIo`の項では、`argv[2]`は
操作の番号で、継続は`Std.Async.resume_io`が作るのと同じ、起こしと操作の組を取る。`Resume`の項では、`argv[2]`は
`()`で、継続は起こしを取る。
`job`を、`Entrances`の文書のとおりの`argv`で、タスクの項か仕事の項のIDの下で呼ぶことも同じである。
K-1. `entrances`のどのthunkも、それが呼ぶものも、runの`cells`の関数とworkerの`WorkerCore`を、
docs/spec/runtime.mdの「信頼の一覧」のSM-7のとおりにだけ使う。つまり、呼ばれたスレッドの上で、受け取った`Ctx`と、
その`Ctx`の`runtime`の後ろのworkerの核で使う。`cells`の関数に渡す語と、`WorkerCore::schedule`で置く語はどれも、
項が動くIDの下で、その`Ctx`の上で`eml_sched::cells`のC2を守る。`Ctx`はC1を守る。`Here`は`cells`の関数にだけ渡す。
runの登録表は、C3が許すとおりにだけ動かす。
K-2. `start`は`argv[0]`の閉包の参照を1つ取る。閉包はタスクのIDの局所の値である。`resume`は`argv[0]`の継続の参照を
1つ取り、`job`は`argv[0]`の仕事の閉包の参照を1つ取る。どれも`argv[0]`を初期化したまま残す。
K-3. `start`か`resume`が戻ったとき、タスクは`cells`を通して待ちに入ったか、ランタイムのエントリで終わり方をworkerに
残した (docs/spec/native.mdの「実行の始めと終わり」)。終わり方として残す値は、`finish_ok`の行が残す語で、タスクの
IDの下で`cells::finish`のC2を守り、タスクはその参照を1つ渡す。
K-4. `job`が`argv[0]`に残す語は仕事の終わりで、即値か、その`Ctx`の上の仕事のIDの生きている物体であり、runがその参照を
1つ受け取る。それはその`Ctx`の上で`Heap::share`の`# Safety`を満たし、`Ctx::heap_mut`の`# Safety`が`share`から除く
物体に届かない (docs/spec/runtime.mdのSM-5)。下ろしたコードでは、これはdocs/spec/object-model.mdの「evidence の3つの
物体」による。値は退いたevidenceにしか届かない。
`entrances.argv`は根の項の引数と結果の場所である。`main`の引数と結果ごとにslotを持ち (`root_result`の引数と結果には
1語)、結果の数によらず、少なくとも1語の、読めて初期化された場所を指す。runはそれをworker 0のスレッドの上で、根の
項が動く間だけ読み書きし、呼び出しの間ほかのスレッドはそれに触れない。タスクの項と仕事の項を呼ぶ`argv`は
`entrances.argv`でなく、その1回の呼び出しの間だけ生きる、workerの自分の3語である。`start`、`resume`、`job`は、
戻った後にも切られた後にも、それへのポインタを持たない。`entrances.result_rc`が真なら、エントリ (`root_result`が
あればそれ、なければ`main`) が`argv[0]`に置く結果は、runが持って手放す数える語である。`root_result`があれば、
`main`が`argv[0]`に置く結果は、runが持つ根の`Task`の参照である。
SAFETY: `NativeWorkers`と`NativeExec`はSM-5とSM-9を守る。エンジンが`WorkerCore`を通して行うのは4つである
(SM-7)。ループが`enter`に渡したエントリでの`Registry::started`と`resumed`、このworkerの`Ctx`と`Here`とタスクが
残した終わり方での`cells::finish` (C1はエンジンが守り、C2はその終わり方についての呼ぶ側の約束K-3による)、
`finish`が返したものの`schedule`、仕事の結果の`set_end`である。仕事の結果は、呼ぶ側の約束K-4により、仕事のIDの
下で参照を1つ持ち、`share`してよい (SM-5)。ほかに`cells`か核に届くものは、どれも呼ぶ側のthunkの中で動き、呼ぶ
側の約束K-1による。`owners`はrunのすべての`Ctx`の表で、`driver`は呼ぶ側の約束によりR-3を守る。`config.control`は、その間にほかの
- `tsan`のジョブは、workerのスレッドの間で共有する記憶にdata raceがないことを`-Zsanitizer=thread`で確かめる。流すのは`eml_rt`の`trusted::`と、`eml_vm`の`workers::`、`signal::`、`io::`、`chan::`、`ffi::`、`ffi_abandon::`、`seat::`、`pinned::`、`eml_vm`のlibの`counters::`、`eml_io`のlibの`driver::tests::`、`eml_sched`の結合テスト (フィルタなし)、`eml_sched`のlibの`counters::`、`eml_nrt`のlibの`exec::tasks::`の7手順で、対象は`x86_64-unknown-linux-gnu`だけである。Miriは複数のスレッドのinterleavingを網羅しないので、スレッドをまたぐ`unsafe`の核 (`eml_rt`のremote解放の経路と、`eml_vm`の起こしの語、runの表、ほかのworkerへの操作の転送、`Counter`のatomic、workerの間で共有する`CCall`と、`eml_sched`の`cells.rs`のrunの登録表とmail、workerをまたぐchannelと、`eml_sched`の`Counter`の表の欄と、`eml_io`のdriverのプールのスレッドが貸された記憶に書くファイルの仕事と、ネイティブの実行系でworkerがそれぞれ自分の`argv`で入るタスクの項と仕事の項) は、実際に走るスレッドの上でThreadSanitizerが見る。`eml_sched`のrunそのもの (workerの欄、空きの手順の数、門と始まりの柵、workerの間の知らせ) は自分の結合テストで走り、`cells.rs`の核は`eml_vm`の結合テストの中でも走る
- `src/exec.rs`の単体テスト`exec::tests::with_then_an_entry_then_with`は、本物の`NativeExec`の上で、ループの`with`、`eml_enter`が渡すのと同じ`Ctx`のポインタでの2つのエントリ (`plain`と`shim`)、また`with`、もう1つのエントリを順に動かす。`with`の閉包は核に書き、エントリは`ctx.runtime`から届いたworkerの構造体に書く。ポインタの規則 ([ネイティブの実行系](../spec/native.md)の「`eml_enter`」) を破る2つの変異は、どちらの借用のモデルでもMiriが未定義の動作として止める。参照を通して作ったポインタを`ctx.runtime`に置くことと、`&mut self`から作ったポインタを渡し、置いている間に持ち主を名前で書くことである。Miriは`eml_enter`を動かせないので、テストはstubを通さずにエントリを呼ぶ。stubの代わりをMiriのためだけに置くことはしない
- `src/exec.rs`の単体テスト`exec::tests::an_entry_is_opened_and_finished_through_cells`は、タスクの項の`cells`の務めを、本物の`NativeExec`の上でstubなしに行う。`with`がタスクを置いてそのIDに切り替え、`opened`が`Registry::started`を呼んで閉包を移し戻し、テストがstubの代わりに閉包を手放して終わり方を預け、`returned`が`cells::finish`を呼ぶ。Miriは`exec::`の行でこれを両方のモデルで流す。module `exec::tasks`は、タスクの項と仕事の項を、代役のstubで`run`に通す。代役は、タスクの行の代わりに`cells`を呼ぶRustの関数である。`eml_enter`を通るので、Miriでは流さない。`a_started_closure_is_not_left_shared`は、`enter`が閉包を移し戻さなければ落ち、`a_cancelled_task_resumed_from_the_queue_receives_cancelled`は、`enter`が`Registry::resumed`の返す起こしでなく項の起こしを渡せば落ちる。`two_workers_enter_task_items_at_once`は、2つのworkerを門で止めて同時にタスクの項の中に置き、どちらの項も自分の`argv`で入ることを確かめる。2つの`argv`が同じ場所なら、場所の比較と読み戻しで落ち、ThreadSanitizerの下ではdata raceとして止まる。`a_task_on_another_worker_leaves_the_roots_word`は、ほかのworkerのタスクの項が`main`の残した根の`Task`を変えないことを確かめる。`run::policy::a_seed_reaches_the_policy`は、seedのrunで、worker 0が準備のできた2つのタスクを、`Standard::of`がそのseedで作る方針の順に取ることを確かめる
- ThreadSanitizerの下でも、`tests/`の結合テストは`fatal::`を含めて通る (`-p eml_nrt --test integration`をLinuxのx86_64の開発機で流した。「よく使うコマンド」のThreadSanitizerの行)。だから、runの結果を決める表の行は、ThreadSanitizerの下でも流れる。結合テストでコードを動かすのは1つのworkerだけである。2つのworkerで代役のタスクの項を動かすのはlibの`exec::tasks::`で、CIの`tsan`のジョブが`fatal::`を含めて流す (「ThreadSanitizer」)。`exec::tasks::fatal::`のrunはどれも1つのworkerなので、Nのworkerを`eml_fatal`で止める道を通るテストはない
nix develop .#miri -c env RUSTFLAGS=-Zsanitizer=thread TSAN_OPTIONS=halt_on_error=1 CARGO_TARGET_DIR=target/tsan cargo test -Zbuild-std --target $(rustc -vV | sed -n 's/^host: //p') -p eml_rt trusted::   # ThreadSanitizer (eml_vmは-p eml_vm --test integration -- workers:: signal:: io:: chan:: ffi:: ffi_abandon:: seat:: pinned::と-p eml_vm --lib counters::、eml_ioは-p eml_io --lib -- driver::tests::、eml_schedは-p eml_sched --test integration (aarch64-darwinでは`-- --test-threads=1`) と-p eml_sched --lib -- counters::、eml_nrtは-p eml_nrt --lib -- exec::tasks::。ThreadSanitizer)
- ポインタの規則が守るもの: エントリは`ctx.runtime`からworkerの構造体全体への`&mut`を作る。だから、持ち主から作った参照とエントリをまたいで持った参照は、その後で使うとRustのどちらの借用のモデルでも未定義の動作になる。参照を通して作ったポインタを`ctx.runtime`に置いたときも同じである。Miriは`exec::tests::with_then_an_entry_then_with`を両方のモデルで流す ([テスト戦略](../implementation/testing.md)の「`eml_nrt`の検証」)。`with`の中で`this`から作って`with`の中で終わる借用は、どちらのモデルでも未定義の動作ではない。それでも5は、エントリをまたぐ参照がないことを文字の検索で確かめられるように、それを禁じる。Miriは`eml_enter`を動かせないので、`enter`の側の3はplacementのテストとレビューが守る。`Halt::Panicked`の後は`Ctx`を読まず、guardが`ctx.runtime`を下ろすことが、それへのただ1つの書き込みである
- `Entrances { main, argv, result_rc, root_result, start, resume, job }`は、runがコードに入る所である。`Door { thunk, code }`は`eml_enter`が呼ぶ関数1つで、`thunk`を`code`と項の`argv`で呼ぶ。`main`と`argv`は根の項の`eml_enter`の引数で、`result_rc`はエントリの結果がrunの手放す数える語かどうかである。そのエントリは、`root_result`があればそれで、なければ`main`である。`root_result`があれば、`main`は始めの関数で、`root_result`は根の`Task`を受け取るエントリである。runは、`root_result`があれば、`main`の後の結果の項でそれを呼ぶ。`NativeMachine`は`root_result`に`None`を渡す。`start`、`resume`、`job`は、タスクの項と仕事の項に入るstubである。そうした項は`argv`でなく、workerの自分の3語で入る (「実行の始めと終わり」)。`start`は`argv[0]`のタスクの閉包を`()`に適用する。`resume`は待っていたタスクを再開するstubで、`argv[0]`は継続、`argv[1]`は起こしである。`ResumeIo`の項では、`argv[2]`は操作の番号で、継続は`Std.Async.resume_io`が作るのと同じ、起こしと操作の組を取る。`Resume`の項では、`argv[2]`は`()`で、継続は起こしを取る。`job`は`argv[0]`の仕事の閉包を`()`に適用し、結果を`argv[0]`に書く。`NativeMachine`は3つのstubを、マシンごとに1回、プログラムのmoduleに定義する (`thunk::define_stub`)。どれも型`Thunk`の関数で、`code`はそのmoduleの`eml$apply$1`である。コード生成器が作る`resume`のstubは、継続を起こしだけに適用する。下ろしたコードは`ResumeIo`の項を作らない (「断る形」)
`eml_nrt::run::run::<M>(image, entrances, config, host, options, driver) -> Result<Finished, RuntimeError>`がプログラムをモード`M` (`eml_nrt::mode::Engine`を実装する`Fast`か`Checked`) で、スケジューラのrunの手順 (`eml_sched::sequence::run`。[スケジューラ](runtime.md)の「runの手順」) の上で走らせる。これは`unsafe fn`で、呼ぶ側は、`entrances`のthunkとそれが呼ぶエントリ (`entries::<M>()`) がどれもモード`M`のものであること、`image`の表が呼び出しの間生きていること、どのslotもほかの誰も使わない、その種類の大きさの書ける領域であること (同じ`image`のほかのrunと重ならないことを含む)、`entrances.main`を`entrances.argv`で呼ぶことが`image`のためにコンパイルしたコードへの正しい呼び出しであること、`start`、`resume`、`job`を「`Image`」の`argv`で項のIDの下で呼ぶことも同じであること、それらのthunkが`cells`と核を[スケジューラ](runtime.md)の「信頼の一覧」のSM-7のとおりにだけ使い、`argv[0]`の参照を取り、タスクの終わり方と仕事の終わりを決めたとおりに残すこと (`run`の`# Safety`のK-1からK-4)、`entrances.argv`が根の項の引数と結果の場所で、エントリの結果の数によらず少なくとも1語の、読めて初期化された場所を指し、runがworker 0のスレッドの上で根の項の間だけそれを使い、その間ほかのスレッドがそれに触れないこと、`start`、`resume`、`job`が、workerの自分の`argv`へのポインタを、戻った後にも切られた後にも持たないこと、`driver`を渡すならそれがR-3の全体を守ること ([LIR](lir.md)の「エンジンの約束」) を約束する。手順は次のとおりである。
4. `NativeExec::enter`は項をその種類で開き、入口を1つ呼ぶ (「`eml_enter`」)。`Item::Root(Root::Main)`は`entrances.main`を呼ぶ。`entrances.root_result`があれば`main`は始めの関数で、その結果の根の`Task`はworker 0のworkerの構造体が持ち、`Item::Root(Root::Result)`がそれを`argv[0]`に入れて`root_result`を呼ぶ。根の項は`entrances.argv`で入り、それを使うのは根の項を動かすworker 0のスレッドだけである。タスクの項と仕事の項は、`enter`のフレームの3語を`argv`として入る。どのworkerも同時にそうした項に入るからである。タスクの項 (`Item::Entry`) は`cells`で開く ([スケジューラ](runtime.md)の「workerのループ」)。`EntryKind::Start`では、`enter`は`Registry::started`を呼び、その呼び出しが返すIDから、タスクのIDの下で閉包を移し戻して (`Heap::transfer_back`) から、`start`を呼ぶ。再開では`Registry::resumed`を呼び、その呼び出しが返す起こしを`resume`に渡す。取り消したタスクでは、それは項の起こしと違う。仕事の項 (`Item::Job`) は、仕事の閉包を`job`に渡す。`Job.site`は読まない。下ろしたコードは、まだタスクの項も仕事の項も作らない。コード生成器がタスクの行と`par`をコンパイルのときに断る (「断る形」) からである。生成したstubはどのテストも動かさず、その形はCLIFのテストが固定する。代役のテストは、stubの代わりに自分のRustの関数を渡す。エントリがふつうに戻ったときは次のとおりである
