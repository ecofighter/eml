## 実行の始めと終わり

`eml_nrt::run::run::<M>(image, entrances, config, host, options, driver) -> Result<Finished, RuntimeError>`がプログラムをモード`M` (`eml_nrt::mode::Engine`を実装する`Fast`か`Checked`) で、スケジューラのrunの手順 (`eml_sched::sequence::run`。[スケジューラ](runtime.md)の「runの手順」) の上で走らせる。これは`unsafe fn`で、呼ぶ側は、`entrances`のthunkとそれが呼ぶエントリ (`entries::<M>()`) がどれもモード`M`のものであること、`image`の表が呼び出しの間生きていること、どのslotもほかの誰も使わない、その種類の大きさの書ける領域であること (同じ`image`のほかのrunと重ならないことを含む)、`entrances.main`を`entrances.argv`で呼ぶことが`image`のためにコンパイルしたコードへの正しい呼び出しであること、`driver`を渡すならそれがR-3の全体を守ること ([LIR](lir.md)の「エンジンの約束」) を約束する。手順は次のとおりである。

1. どのスレッドも始まる前に、呼ぶスレッドのスタックを1回だけ測り (`stack::caller`。下の「安全点」)、`image`を引く表 (コードのアドレスから関数を、`rest`からPAPのアダプタを、アドレスからエントリの署名の語を引く表) を作り、読み込み時の値を作ってslotを書く (上の「`Image`」)。だからworkerのfactoryは、項のループの外で失敗することをしない
2. 席は`config.seat`で、runはなぜその席かで分かれない。`NativeMachine::new`は分かれた席を選ぶ。呼ぶスレッドがメインのworkerで、worker 0は`options.stack`を予約したrunのスレッドで動く。`NativeMachine::with_driver`は合わせた席を選ぶ。呼ぶスレッドがworker 0で、渡したdriverがworker 0のdriverになる。そのrunはworkerを1つ持ち、Nが2以上なら、`sequence::run`が何も始めずに内部の誤り`an injected driver runs one worker`で断る。合わせた席のrunは、呼ぶスレッドのスタックが`base`と`top`の間に4 MiBより多くを持たないか、それを測れなければ、`sequence::run`の前に内部の誤り`the calling thread's stack is too small for main-thread tasks`で終わる。分かれた席のメインのworkerはコードを動かさないので、呼ぶスレッドが小さくても流れる
3. 各workerのスレッドで、factory (`NativeWorkers::on_worker`) は、runの所有者の表の上に`Ctx::for_worker`で`Ctx`を作り、作ったときから`ManuallyDrop`に入れて持つ。巻き戻しが、ほかのworkerの動く間にヒープを落とさないためである ([スケジューラ](runtime.md)の「panic」)。`stack_limit`を1回だけ置き (下の「安全点」)、読み込み時の値の塊をヒープに付け、workerの核を取ってworkerの構造体を作り、`NativeExec`でループを動かす (「`eml_enter`」)。検査モードでは、runごとに新しい所有者の表を作るので、同じ`Control`の前のrunが所有者の数に何を残しても、0から数える ([オブジェクトモデル](object-model.md)の「論理的なworker ID」)。リークか失敗の手順で終わったrunの後でも、`NativeMachine::run`と`call`はもう一度呼んでよく、`RunConfig`の写しで別のrunを流してもよい。そうしたrunが立てたままにした止めるビットは、呼ぶ側が下ろす (`Control::clear`)
4. ループが入るのは根の項だけである。タスクと仕事の項は、コード生成器がコンパイルのときに断る (「断る形」) ので現れない。`NativeExec`はそれに内部の誤りで答える。`Item::Root(Root::Main)`は`entrances.main`を呼ぶ。`entrances.root_result`があれば`main`は始めの関数で、その結果の根の`Task`はworker 0のworkerの構造体が持ち、`Item::Root(Root::Result)`がそれを`argv[0]`に入れて`root_result`を呼ぶ。エントリがふつうに戻ったときは次のとおりである
   - 中断の途中 (`ctx.yielding() != 0`) で、workerの構造体が`exit`の終了コードを持っていれば、巻き戻しがどのフレームも片付けてある。`yield_finish`で中断を終え、`evv`を空に戻し、`control.exit(code)`で終了コードを書き、workerを`Halt::Stopped`で止める。先に書いた者がいれば、その終了コードが勝つ (VMと同じ)。終了コードのない中断は内部の誤り`an abort reached the bottom of the task`である。中断の途中でなく、`entrances.result_rc`が真なら、エントリの結果 (`argv[0]`) を手放す
   - 続けて`check_finished`が偽なら、項を内部の誤り`the evidence list or a yield is left at the end`で止める
5. エントリが`eml_fatal`で切られたときは、誤りを符号が決める場所から読み (「`eml_fatal`」の表)、workerを`Halt::Stopped`で止める。`FATAL_RECORDED`ならworkerの構造体に記録した誤り、`FATAL_FAULT`なら`ctx.take_fault()`のfaultを持つ`RunFault::Extern(fault)`である。`FATAL_PANICKED`なら内部の誤り`a runtime entry panicked`をworkerの構造体に記録し、`Ctx`から何も読まずに`Halt::Panicked`を返す

書き出しの規則: `Halt::Stopped`でworkerを止める項は、戻る前にそのworkerの出力を書き出し、書き出しの誤りは捨てる。失敗したrunでも、出力と誤りの順を保つためである。エントリがpanicしたworkerは書き出さない。

`sequence::run`が戻ったときには、すべてのスレッドをjoinしてある。runの結果は、最初に記録した止まり (`Outcome.stop`)、止めたworkerの持つ誤り、終了コード (`Outcome.exit`) から、次の表で決める。最初に記録した止まりが決めるので、ほかのworkerが後で記録した誤りは報告せず、先に記録した誤りは後の`exit`に勝つ。

| `Outcome.stop` | 止めたworkerの誤り | `Outcome.exit` | 結果 |
|---|---|---|---|
| なし | - | どれでも | 成功 (下)。終わりの確かめをする |
| `Cause::Halt` | あり | どれでも | その誤り。確かめはしない |
| `Cause::Halt` | なし | `Some(n)` | `Finished { exit: Some(n), .. }`。終わりの確かめも片付けもしない |
| `Cause::Halt` | なし | `None` | 内部の誤り`a worker halted without an error` |
| `Cause::Fault(f)` | - | どれでも | `<native code>`を名指す`f` |

どれかのworkerの`Retiree.driver_kept`が真なら、結果は表のとおりで、runはすべての`Ctx`を漏らす ([スケジューラ](runtime.md)の「runの終わり」)。

止まりのないrunは、どのヒープでもほかのスレッドから受けた解放を取り込み (`Ctx::reclaim`。呼ぶスレッドのworkerのヒープを最後にする)、次の順で終わりを確かめる。どのヒープでも`flush` (誤りはそのfaultになる)、`check_finished` (偽なら内部の誤り`the evidence list or a yield is left at the end`)、置いたままのfaultの確かめ (置いたpanicも含む。あれば内部の誤り`a fault is left parked at the end`) をし、最後にすべてのヒープの上で1回、モードごとの終わりの検査 (`Engine::end`) をする。速いモードでは`Census::Check`ならcensus、検査モードでは各ヒープの`Ctx::check_invariants`、runのすべてのヒープについての`Owners::check`、`Ctx::leaks`で、`Ctx::leaks`が空でなければ`RuntimeError::Leak`である。

エントリがpanicしたworkerは、自分の`Ctx`をrunの終わりに任せ、runの終わりはそれを漏らす。落とさず、たどらず、確かめない。ヒープを落とすとそのブロックをたどるが、panicはヒープの操作を途中で止めたかもしれないからである ([スケジューラ](runtime.md)の「panic」)。そのヒープの`Foreign`の物体の破棄処理は走らず、その記憶はプロセスが終わるまで残る。ほかのworkerのヒープは、すべてのスレッドをjoinした後で落とす。

結果の`Finished`の`stats`はworkerごとの数の和で、回数は足し、最大は大きい方を取る。`exit`は`Outcome.exit`である。`workers`、`placed_tasks`、`pinned_tasks`、`holds_raised`、`holds_lowered`、`claims`、`join_waits`、`reorders`は、スケジューラが数えたもの (`Outcome.counts`。[スケジューラ](runtime.md)の「runの手順」) である。VMだけが数える`preemptions`、`placed`、`placed_jobs`は0である。速いモードでは`stats`は`RunStats::default()`である。検査モードでは、`Ctx::stats`の`evidence_steps`、`yields`、`yield_frames`、`string_bytes_copied`と、`Heap::stats`の`rc_increments`、`rc_decrements`、`allocations`、`peak_objects`、`shared_objects`と、検査モードのコードが`eml_rt_audit_count`で数える、workerの構造体の`boxes`、`unboxes`、`unwound_frames`、`reuses`を持つ。worker 0のほかのworkerの数は、factoryがそのヒープを作った後の仕事だけである。VMがほかのworkerのヒープを数えるのと同じである。`peak_stack`は0である。

駆動が自分で作る誤りは、関数の名前を`<native code>`とし、位置を持たない。

workerの構造体 (`eml_nrt::worker::Worker`) は、workerが`Ctx`の外に持つものである。workerの核 (`WorkerCore<Standard>`)、根の`Task`、`exit`の終了コード、エンジンが持つpanicのメッセージの語、記録した誤り、検査モードの数、runの表への参照を持つ。`eml_nrt`の中で`ctx.runtime`を置くのは`NativeExec`だけで、置くのはworkerのループの間である。
