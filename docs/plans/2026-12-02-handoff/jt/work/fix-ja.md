動かさずに誤りで終わる (docs/spec/native.mdの「実行の始めと終わり」)。driverを持っていったrunの後のrunは、設定の
時計で、分かれた席で流れる。
`eml_nrt::run::run`は、結果のない入口でも`argv`に1語を求める
席を決めるただ1つの所。runごとに、そのrunが持っていくdriverで決め、渡された設定の席は使わない。`RunConfig`の
既定は合わせた席なので、driverのないrunも毎回分かれた席に置く (docs/spec/native.mdの「実行の始めと終わり」)
渡した引数で関数が前提を満たすことを約束する。`argv`はその関数の引数と結果ごとにslotを持ち、少なくとも1語で、引数を入れてある
`eml run --native`と同じ分かれた席で流す。メインのworkerのループが先に止まりを記録しても、誤りは安全点で
止まったworkerの関数を名指す (docs/spec/native.mdの「実行の始めと終わり」)
別の名前に写したポインタは走査から逃れるので、`this`を写すことも断る
`enter`は`eml_enter`をまたいで参照を持たない。`eml_enter`を呼ぶまでの`enter`のコードに`&`がなければ、またぐ参照も
ない (docs/spec/native.mdの「`eml_enter`」)。
`run_on`と同じ1つのマシンで、読み込んだ`HELLO`を`runs`回流す。最後の標準出力と、各runの結果を返す。
小さい呼ぶスレッドのスタックのバイト数。glibcは終わったスレッドのスタックを取っておき、求めた大きさの4倍までの
ものを渡すので、2 MiBを求めると4 MiBより大きいスタックを受けうる。1 MiBを求めれば4 MiBを超えない。
渡したdriverのマシンは、呼ぶスレッドをworker 0とする合わせた席で、workerを1つ流す。だから小さい呼ぶスレッドでは
席はrunごとに、そのrunが持っていくdriverで決まる。driverを最初のrunが持っていった後の`with_driver`のマシンの
runは、分かれた席で流れるので、小さい呼ぶスレッドでも流れる (docs/spec/native.mdの「実行の始めと終わり」)。
`entrances.argv[0]`は読めて初期化された語で、エントリの結果を持つ。`main`の結果を根の`Task`として持つときを除き、
`entrances.result_rc`が真なら、その語は`decref`の`# Safety`を満たす。つまり即値か、`ctx`のヒープか付けた塊の
生きている物体を指す数える語で、runがその参照を1つ持つ (`run`の約束)。
SAFETY: 安全なAPIはどれも`Image`のポインタの先を読み書きしない。読み書きするのは`unsafe fn`の`run`だけである。
slotに`DatumRow.slot`を通して書くのは呼ぶスレッドで、runごとに1回、そのrunのどのworkerのスレッドも始まる前に書く。
その後、呼ぶ側が待っている間に、workerのスレッドが表とslotを読む。1つの`Image`のrunは重ならない (`run`の約束で、JITの
ホストの`run`と`call`は`&mut self`を取る) ので、書く間にslotを読むコードはなく、workerのスレッドを始めることが、書いた
slotをそのスレッドに見せる。書く大きさは、ヒープの種類とエフェクトと署名の語では1語、マスクでは`mask_bytes(items.len)`
バイトである。ほかはどれも読むだけである。コードはslotとその指す定数を同期なしに読むので、runのコードを動かすどの
workerのヒープも、コードを動かす前にそのrunの塊を付ける
`config.control`は、その間にほかのrunかスレッドが使うことがある (docs/spec/lir.mdの「エンジンの約束」のR-1)。
このrunは、`Control`から読んだ値でどの`unsafe`の操作も守らず、ヒープを読むか落とすかは、`settle`が`Retired.ran`と
`driver_kept`だけで決める。
場所を持ち、エントリの結果の数によらず、少なくとも1語の、読めて初期化された場所を指す。`entrances.result_rc`が真なら、エントリ (`root_result`があればそれ、なければ`main`) が`argv[0]`に
`owners`はrunのすべての`Ctx`の表で、`driver`は呼ぶ側の約束によりR-3を守る。`config.control`は、その間にほかの
runかスレッドが使うことがある (R-1)。このrunは、`Control`から読んだ値でどの`unsafe`の操作も守らず、ヒープを
読むか落とすかは、`settle`が`Retired.ran`と`driver_kept`だけで決める
`Ctx`は`Retired`に入って呼ぶスレッドへ移るので、どのエントリの外にもない (docs/spec/object-model.mdの
「`unsafe` の核」のT18)。panicしたworkerの`Ctx`は読まない
`outcome`からrunの結果を決める (docs/spec/native.mdの「実行の始めと終わり」の表)。最初に記録した止まりが決め、
止めるビットの止まりでは、コードの中で同じ止まりに当たったworkerのうち番号のいちばん小さいものが場所を名指す。
ヒープを読むか落とすかは、`Retired.ran`と`driver_kept`だけで決める。driverが保留を残せばどの`Ctx`も漏らし、
そうでなければpanicしたworkerの`Ctx`を漏らして、ほかを落とす。止まりのある行では、落とす前に書き出す。
`Outcome`は、止まりがなければどのworkerもきれいに終わったとは約束しない。成功の行は自分でそれを確かめる
runの誤りが残るので、書き出しの誤りは捨てる
runの誤り`error`の、報告する形。止めるビットの止まりなら、コードの中で同じ止まりに当たったworkerのうち、番号の
いちばん小さいもの (メインのworkerは最後) の誤りである。止めるビットはどのworkerの語にも同時に立つので、どの
ループかworkerが先に記録するかはスケジュールで決まる。番号で選べば、それによらない
(docs/spec/native.mdの「実行の始めと終わり」)。読むのは`Retired.error`だけで、ヒープは読まない。
`error`が止めるビットの止まり (割り込み、終了の求め、確保量の上限) なら、その止まり。`extern`の中で当たったものも
同じ止まりである。
`n`個のworkerのrunの、worker 0..N-1とメインのworkerの`Ctx`を、1つの所有者の表の上に作る。
worker 0とメインのworkerの2つの`Ctx`。
関数`function`で`stop`により止まったworkerの誤り。
誤りを持たずに止まったworkerと、終了コードのないrunは内部の誤りである。
2つのworkerとメインのworkerのrun。Outcomeには、workerの番号の順でない並びで入れる。
メインのworkerのループが割り込みを先に記録しても、コードの中で同じ止まりに当たったworkerのうち、番号のいちばん
小さいものの誤りが場所を名指す (docs/spec/native.mdの「実行の始めと終わり」)。
どのworkerもコードの中で同じ止まりに当たっていなければ、`<native code>`を名指す
最初の記録が、止めるビットで止まったworkerの`Halt`でも同じである。`extern`の中で当たった止まりも同じ止まりと
数える。
止めるビットの止まりでなければ、止めたworkerの誤りのままである
書いたバイトを共有の列に足す`Write`。
失敗したテストの巻き戻しがhostを落として書き出すときも、もう1度panicしない
ループが記録した止まりで終わるrunでも、落とす`Ctx`の出力は、誤りを返す前に書き出す。
破棄処理で数えを1つ足す`Foreign`の値。
`flush`の回数を数え、ほかには何もしないhost。
`Foreign`の物体を1つ持たせる。
SAFETY: 物体の参照は捨て、ヒープとともに残す
どれかのworkerがdriverを残したrunは、止まりのとおりに終わり、どのヒープも落とさない。
止まりのないrunを、`flush`を数えるhostの上で組む。
止まりがなくても、driverを残したworkerがあれば、runは内部の誤りで終わり、どのヒープも書き出さず、確かめず、
落とさない。
止まりがなくても、エントリがpanicしたworkerがあれば、runは内部の誤りで終わり、どのヒープも書き出さず、
確かめない。panicしたworkerのヒープは落とさない。
核は`Send`でないので、`R: Send`は核を結果として返すことを断る。`f`が捕らえた場所に核を書き出すことは断らず、
核とそれを持つworkerの構造体を`f`の中で落とすのは、使うテストの決まりである。
`run_f_here`を`config`の席で走らせる。
`argv[1]`の`AtomicBool`を立ててから、止めるビットが立つまで安全点を回る。安全点は止めるビットを読むと、
致命的な誤りで戻らない。
分かれた席では、ほかのスレッドが立てた割り込みを、メインのworkerのループが先に記録しうる。それでも誤りは、
安全点で止まったworker 0の関数を名指す (docs/spec/native.mdの「実行の始めと終わり」)。
このrunが動く間に、ほかのrunかほかのスレッドが`start.config.control`を使うことはありうる (docs/spec/lir.mdの
「エンジンの約束」のR-1)。そのときは止まり、終了コード、END、`NOTICE`が狂い、runは早く終わるか、違う誤りで止まるか、
終わらないことがある。`Control`をそう使わせないのは呼ぶ側の振る舞いの務めで、安全の約束には入らない。スケジューラの
どの`unsafe`の操作も、`Control`から読んだ値では守っていない。
貸す`Ctx`の表も含む。`start.driver`は、渡されたなら、
- ThreadSanitizerの下でも、`tests/`の結合テストは`fatal::`を含めて通る (`-p eml_nrt --test integration`をLinuxのx86_64の開発機で流した。「よく使うコマンド」のThreadSanitizerの行)。だから、runの結果を決める表の行は、ThreadSanitizerの下でも流れる。コードを動かすのは1つのworkerだけなので、Nのworkerを`eml_fatal`で止める道を通るテストはない
`eml_nrt::run::run::<M>(image, entrances, config, host, options, driver) -> Result<Finished, RuntimeError>`がプログラムをモード`M` (`eml_nrt::mode::Engine`を実装する`Fast`か`Checked`) で、スケジューラのrunの手順 (`eml_sched::sequence::run`。[スケジューラ](runtime.md)の「runの手順」) の上で走らせる。これは`unsafe fn`で、呼ぶ側は、`entrances`のthunkとそれが呼ぶエントリ (`entries::<M>()`) がどれもモード`M`のものであること、`image`の表が呼び出しの間生きていること、どのslotもほかの誰も使わない、その種類の大きさの書ける領域であること (同じ`image`のほかのrunと重ならないことを含む)、`entrances.main`を`entrances.argv`で呼ぶことが`image`のためにコンパイルしたコードへの正しい呼び出しであること、`entrances.argv`がエントリの結果の数によらず少なくとも1語の、読めて初期化された場所を指すこと、`driver`を渡すならそれがR-3の全体を守ること ([LIR](lir.md)の「エンジンの約束」) を約束する。手順は次のとおりである。
2. 席は`config.seat`で、runはなぜその席かで分かれない。`NativeMachine`は、runごとに、そのrunが持っていくdriverで席を決め、渡された設定の席は使わない。driverを持っていかないrunは分かれた席で、呼ぶスレッドがメインのworkerで、worker 0は`options.stack`を予約したrunのスレッドで動く。`NativeMachine::with_driver`に渡したdriverを持っていく次のrunは合わせた席で、呼ぶスレッドがworker 0で、そのdriverがworker 0のdriverになる。そのマシンのその後のrunは、設定の時計で分かれた席で流れる。合わせた席のrunはworkerを1つ持ち、Nが2以上なら、`sequence::run`が何も始めずに内部の誤り`an injected driver runs one worker`で断る。合わせた席のrunは、呼ぶスレッドのスタックが`base`と`top`の間に4 MiBより多くを持たないか、それを測れなければ、`sequence::run`の前に内部の誤り`the calling thread's stack is too small for main-thread tasks`で終わる。分かれた席のメインのworkerはコードを動かさないので、呼ぶスレッドが小さくても流れる
`sequence::run`が戻ったときには、すべてのスレッドをjoinしてある。runの結果は、最初に記録した止まり (`Outcome.stop`)、止めたworkerの持つ誤り、終了コード (`Outcome.exit`) から、次の表で決める。
| なし。どのworkerも`ran == Ok(())`で、どのdriverも保留を残していない | - | どれでも | 成功 (下)。終わりの確かめをする |
| なし。それ以外 | - | どれでも | 内部の誤り`a run ended with no stop but not every worker ended cleanly`。どのヒープでも解放を取り込まず、出力を書き出さず、確かめない |
| `Cause::Halt` | あり | どれでも | その誤り (止めるビットの止まりなら、場所は下の文のとおり)。確かめはしない |
| `Cause::Fault(f)` | - | どれでも | `<native code>`を名指す`f` (止めるビットの止まりなら、場所は下の文のとおり) |
最初に記録した止まりが、runを終える止まりを決める。ほかのworkerが後で記録した誤りは報告せず、先に記録した誤りは後の`exit`に勝つ。例外が1つあり、それは場所だけを変える。その止まりが止めるビットの止まり (割り込み、終了の求め、確保量の上限) なら、同じ止まりでコードの中で止まったworkerのうち番号のいちばん小さいもの (メインのworkerは最後) の誤りを報告し、そういうworkerがなければ`<native code>`を名指す。最初の記録が`Cause::Fault(RunFault::Stopped(s))`のときも、止めたworkerの誤りが`Stopped(s)`かその`Extern`の形である`Cause::Halt`のときも同じである。止めるビットはどのworkerの語にも同時に立つので、どのループかworkerが先に記録するかはスケジュールで決まるが、報告する誤りはそれによらない。このためにrunが読むのは各workerの誤りだけで、ヒープは読まない。
どれかのworkerの`Retiree.driver_kept`が真なら、結果はヒープを読まずに決めた表の行のとおりで、runはすべての`Ctx`を漏らす ([スケジューラ](runtime.md)の「runの終わり」)。ヒープを読むか落とすかは、`Retired.ran`と`driver_kept`だけで決め、`Outcome.stop`や`Outcome.exit`だけからは決めない。
どのworkerの出力も、runの終わりに書き出す。ただし、エントリがpanicしたworkerと、driverが保留を残したrunのどのworkerも書き出さない。止まりのある行では、runの終わりは、落とす`Ctx`をどれも誤りを返す前に書き出し、書き出しの誤りは捨てる。成功の行は、終わりの確かめの中で書き出す。止まりがなく、きれいに終わらなかったrunは、どの`Ctx`も書き出さない。
- サービスは止める語を`Ctx::poll`で読む。知らせ (`Stop::Notice`) ではrunを止めない。サービスは自分のworkerの語 (核の番号`WorkerCore::index`の止める語) の`NOTICE`を下ろし、もう1度確かめる。何も集めず、知らせはそのworkerの次の`Inbox`の手順が受け取る ([スケジューラ](runtime.md)の「workerのループ」)。ほかの止める理由は、関数の入口での`RunFault::Stopped(stop)`として記録し、致命的な誤りでrunを終える。止めるビットの止まりでは、ほかのworkerのループが同じ止まりを先に記録していても、runの誤りは、コードの中で止まったworkerのうち番号のいちばん小さいものの関数を名指す (「実行の始めと終わり」)。止める理由の優先順位は`eml_rt`のもの (`stop_reason`) で、VMと同じである
4. 位置のないfaultは、ランタイムがコードのアドレスを知る所 (安全点、算術のfault) ではそのアドレスから関数を名指し、ほかでは`<native code>`を名指す。`<native code>`を名指すのは、runの終わりに駆動が作る誤りと、どのworkerもコードの中で当たらなかった止めるビットの止まりと、ランタイムのエントリか検査モードの監査が報告するfaultである (「実行の始めと終わり」「externの失敗」)。VMは、走っていた関数を名指す。runの終わりに途中のまま残ったyieldは、駆動の内部の誤り`an abort reached the bottom of the task`である。VMはそこで`the evidence list or a yield is left at the end`を報告する
この文書は、`eml_sched`のスケジューラを定める。ネイティブのコードはこのスケジューラの上で動き、根の項にだけ入る ([ネイティブの実行系](native.md)の「実行の始めと終わり」)。テストは、項がRustの閉包である`Exec`、`Script`を通してこれを動かす。VMは自分のスケジューラを動かし、それは[VM](vm.md)が定める。
`sequence::run`は、runのただ1つの手順である。`drive`を呼ぶのはmodule `sequence`の中だけで、このmoduleには`sequence::run`を通してだけ届く。`sequence::run`はただ1つの`Control::clear_end`を持つ。エンジンは、自分のworkerのfactory (`Workers`) と`Start`を渡してこれを呼ぶ。`Start`は、runのすべての`Ctx`の所有者の表、host、`RunConfig`で、`RunConfig`の`control`がrunの`Control`であり、workerの数Nはその`Control`のものである。合わせた席では呼ぶスレッドがworker 0である。分かれた席では呼ぶスレッドがメインのworkerで、worker 0はrunが始めるスレッドで動く (「メインのworker」)。worker 1..N-1は、runが始めるスレッドで動く。runの間にほかのrunかスレッドがrunの`Control`を使うと、止まり、終了コード、END、`NOTICE`が狂うが、それを避けるのは呼ぶ側の振る舞いの務めで、スケジューラのどの`unsafe`の操作も`Control`から読んだ値では守らないので、`sequence::run`の安全の約束には入らない ([LIR](lir.md)の「エンジンの約束」のR-1)。
