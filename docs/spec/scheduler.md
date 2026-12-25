# スケジューラ

位置づけ: 規範。ツールチェーンの群に属する。

## 範囲

この文書は、`eml_sched`のスケジューラを定める。ネイティブのコードはこのスケジューラの上で動き、根の項にだけ入る ([ネイティブの実行系](native.md)の「実行の始めと終わり」)。テストは、項がRustの閉包である`Exec`、`Script`を通してこれを動かす。タスクのセル、登録表、操作の記録、待ちは[タスク](tasks.md)が、driverとそれぞれの時計が何であるかは[I/O](io.md)が、`Ctx`とヒープは[オブジェクトモデル](object-model.md)が、エントリとタスクのエントリは[ネイティブの実行系](native.md)が定める。`eml_io`のシグナルのハンドラ (`interrupt`)、自己パイプ`Doorbell`、物理メモリの大きさ`physical_memory`の規則と、`eml_runtime::process`の上限、ハンドラの設置、runの結果の終了コードの規則も、この文書が定める (「シグナルと監視のスレッド」、「上限と割り込み」)。

スケジューラの判断は`eml_steps`の関数で、Verusで証明してある ([アーキテクチャ](../implementation/architecture.md)の「`eml_steps`の内部」)。この文書は、スケジューラがそれをどう行うかを述べる。runの手順は、2つの席でN個のworkerを動かす。合わせた席では呼ぶスレッドがworker 0で、`main`と根のスコープとそのタスクを動かし、ほかのworkerはそれぞれ自分のスレッドで、そこに置いたタスクと、取った仕事を動かす。分かれた席では呼ぶスレッドはメインのworkerで、固定したタスクを`Park`を通して動かし、worker 0は自分のスレッドで動く。各節は、今あるものを述べる。

### 用語

この文書が定める用語:

- worker: OSのスレッド1つと、それが持つ`Ctx`、ヒープ、受け箱、準備のできた列、開いた一覧、deckと、本物の時計ではI/Oのdriverの組
- タスク: `Async`のタスク。登録表のセルと、待つ間はその継続である
- 仕事: まだ始めていない`Job`。開いた一覧か、forkしたworkerのdeckのセルの中にだけある
- 項: `Exec::enter`が終わりか次の待ちまで動かすもの。`main`、タスクのエントリ、結果の項、取った仕事である
- メインのworker: 分かれた席のrunが呼ぶスレッドの上に持つ、追加のworker。固定したタスクだけを動かす

ほかの文書から借りる用語:

- `Ctx`: 実行文脈`Ctx<M>`。workerごとに1つあり、ヒープと、`evv`とyieldの状態を持つ ([オブジェクトモデル](object-model.md))
- 登録表: runに1つの`Registry`。タスク、スコープ、channel、操作の記録、仕事、ゲートのセルを添字で持つ ([タスク](tasks.md))
- driver: trait `IoDriver`を実装し、I/Oの操作を受け付けて完了を返すもの。`Word`にも`Ctx`にもRCにも触れず、記憶には`RawBuf`を通してだけ届く ([I/O](io.md))

## もの

worker、タスク、仕事、項、メインのworkerの定義は上の「用語」にある。表は、それに加える事実を書く。

| もの | 定義 | workerの間を移るか |
|---|---|---|
| worker | 上の「用語」。worker 0は`main`を動かし、時計、判定、ENDを持つ。メインのworkerは、取り替えられる`Park`を持つ。workerの番号`k`は、その欄と止める語を指す。論理的なworker IDではない | - |
| タスク | 上の「用語」 | 置いた後は移らない |
| 根のタスク | `main`の行が`Async`を持つとき、`main`を動かすタスク | 移らない |
| 仕事 | 上の「用語」。`Job`は`Job { g: Marked, id, site, done }`である | 始まるまで。取られるだけで、送られない |
| 子 | 始めた仕事か、親のフレームの中で動く`par`の子 (左の子はいつも、右の子は誰も取らなかったとき) | 移らない |
| 項 | 上の「用語」。`main`は`Item::Root(Root::Main)`、タスクのエントリは`Item::Entry`、結果の項は`Item::Root(Root::Result)`である | 移らない |

スケジューラ自身の型は次のとおりである。

- `WorkerCore`は、workerが自分で持つスケジューラの部分で、workerの番号、方針、準備のできた列、`main`が置いた根のスコープ、動いている仕事の項が置いた終わり、workerの手 (`eml_steps::hand::Hand`) を持つ。手はforkとjoinの速い道がkitを持ち上げるのに使う (「`par`のforkとjoin」)。workerのI/Oのdriverも持ち、workerはそれを自分のスレッドで作り、そこで落とす (「I/Oの受け持ち」)。`Send`ではなく、workerのスレッドだけが持つ。`Env`がfactoryに渡し、`Exec::with`が項の間に貸す。公開の作り方はない
- `Entry`はタスクの項で、タスクのセル、タスクの論理的なID、始め方 (`EntryKind`。始める、再開する、操作の後に再開する)、項が参照を1つ持つ語 (閉包か継続) を持つ
- `Job`は、まだ始めていない仕事である。閉包`g`を`Marked`として持ち、論理的なID、エンジンの`site`、ループが仕事の終わりをどうするかを表す`Done`を持つ。`fork::fork`と`fork::fork_cell`が作る (「仕事の一覧」「`par`のforkとjoin」)
- `Signs`は、各workerのフックの値を持つ (「フック」)
- `Run`は、1つのrunのworkerが分け合う状態で、カーネルの`Board` (空きの手順の4つの数、`holds`、各workerの席に休むkit、一覧の仕事の数、deckの語)、workerごとの欄、眠りの集合 (カーネルの`Set`)、止まりの記録を持つ (「眠りと起こし」「ゲート」)。`Run`は手を持たない。各欄は、カーネルの`Slot` (知らせの受け箱、開いた一覧、取られた段のセル、眠った形、joinの待ち) をシェルのlockの下に持ち、条件変数と、そのworkerのdriverのwakerとbinも持つ。wakerとbinはdriverを作るときに1回だけ書く。分かれた席のrunでは、メインのworkerの欄も持つ。runのスレッドは`Arc`を通してこれを分け合う
- `Notice`は、workerがほかのworkerに送る知らせで、`Place`、`Wake`、`Cancel`、`Joined`と、I/Oの受け持ちの3つの知らせ`Submit`、`CancelIo`、`Completion`のどれかである (「眠りと起こし」「I/Oの受け持ち」)。運ぶ語は`Marked`と`Moved`だけである
- `Exec`はエンジンの、1つのworkerの項を動かすものである。`Workers`はrunのworkerのfactoryである (「runの手順」)
- `Halt`は、workerが止まる理由を表す (「runの手順」)

## workerのループ

`drive`はworkerのループで、`eml_steps::plan::next`のただ1つのインタプリタである。繰り返しのたびに事実 (`plan::Facts`) を集め、`next`に手順を尋ね、それを行う。`Exec::enter`を呼ぶのは`drive`だけで、`drive`を呼ぶのは`sequence`のmoduleだけである。ループは手順を行う前に、それを`Point::Kernel(Label::Loop(step))`として方針に知らせる (「フック」)。

ループは次の事実を自分で持つ。根の状態 (「根」)、今の準備のできた列の通りに残る項の数、最後の`Inbox`の手順かループの始めの後に、それぞれの源 (切り離した仕事、ほかのworkerの仕事、driver) を見たかである。`WorkerCore`は、何も取らなかった最後の`Detached`の後に、workerがセルの仕事を積んだかを持つ。ループが`next`に渡す事実はどれも、ループが読んだものか、ループが行った手順が書いたものである。例外は1つで、メインのworkerの待ちからの起き上がりと、静かでなかったそのparkは「driverを見たか」を下ろすので、その次の番は戻る前に自分のdriverを見る。下ろした事実は、ループにその手順をもう1回行わせるだけである。

workerはループの始めに、自分のIDを1回だけ読む。ヒープの論理的なworker IDで、新しいヒープでは0、前のrunから続く`Ctx`ではセッションの今のIDである。workerは項の間をこのIDで過ごす。

ループの手順は次のとおりである。

- `Stop`: workerの止める語に止めるビット (`INTERRUPT`、`TERMINATE`、`MEMORY`、`END`のどれか。`NOTICE`は含まない) が立っているか、このworkerが止まりを記録した。項の`Halt`はすぐにループを出る。ループが続く間にこのworkerが記録したスケジューラの誤りは、次の手順であるこの手順でループを出る。止まりがまだ記録されていなければ、ループはこの手順のために読んだ語で、`INTERRUPT`、`TERMINATE`、`MEMORY`のうちこの順で最初に立っているものの`RunFault::Stopped`を記録し、戻る。ENDだけでは何も記録しない。ENDは理由にならない。立てた者が理由を記録したか、runが成功したか、runの外から立ったかのどれかで、最後のものは`finish`が内部の誤りにするからである (「runの終わり」)
- `Root(Main)`: worker 0が`Item::Root(Root::Main)`に1回だけ入る。`main`が`WorkerCore::set_root`で根のスコープを置いていれば根は開き、置いていなければループは`main`の後で戻る。`enter`が`Err(halt)`を返すと、ループはどの`Halt`でも`Cause::Halt`を記録し、同じ`halt`を返す。どの項でも同じである。`enter`が`Halt`を返すとき、エンジンはその誤りをそのworkerの`Retired`のために持つ
- `Root(Result)`: 判定が根のスコープの閉じたことを読んだ後、worker 0が`Item::Root(Root::Result)`に1回だけ入り、その後でループは戻る
- `Inbox`: 通りが終わり、源を見た後で、受け箱に知らせがあるか、知らせを集めるよう求められているか、mailを見る借りがあってmailに項があるか、準備のできた列が空でないか、何も取らなかった最後の`Detached`の後にセルの仕事を積んだ。workerは`NOTICE`を下ろし、受け箱の知らせを取って届いた順に1つの登録表の区間で処理し、自分が取ってよいmailの項を処理し (`cells::drain`)、それらが再開するタスクを準備のできた列に積み、そのときの列の項の数だけを動かす通りを始める。知らせとmailの項は、その前の集めがもう取っていることがある。受け箱の`Joined`の知らせは内部の誤りである (「`par`のforkとjoin」)。この手順は、源を見たことの3つの事実を消す
- `Ready`: 通りに項が残っている。workerは、方針が通りに残る項から選ぶ項 (`Policy::pick`。`InOrder`では頭の項) を準備のできた列から取り、動かす。通りの間に積んだ項は、次の通りで動く。頭でない選びは`Counts.reorders`に数え、残る項の数以上の位置の選びは内部の誤り`the policy picks past the ready pass`である
- `Detached`: workerは自分の一覧の仕事を取って動かす (「仕事の一覧」)。なければ、自分の一覧を見る借りはもうない
- `Foreign`: 準備のできた列が空のときだけ、workerはほかのworkerの一覧かdeckの仕事を取って動かす (「仕事の一覧」)
- `Look`: workerは、自分のdriverに出した操作があれば、まず今の時刻を期限としてOSを1回見る。次に、受け箱に知らせがあるか、mailを見る借りがあってmailに項があれば、`Inbox`と同じ手順で受け箱を取る。`NOTICE`を下ろし、知らせを届いた順に取り、自分が取ってよいmailの項を処理する (`cells::drain`)。完了を適用するのはその後である。だから、操作を完了させる出来事より前に送った取り消しは、このworkerのタスクが通りの中で積んだものも、ほかのworkerが知らせで送ったものも、その完了より先に取る。取り消しはタスクの操作に印を付け、その完了はタスクを`Cancelled`で再開する。前の`Look`が当てた完了は、もうタスクを`Woke`で再開している。driverに出した操作があるか、ほかのworkerがこのworkerのbinにハンドルを落としていれば、workerは完了を集める。完了をその記録に置き、自分が持ち主のものを適用してそれが再開するタスクを準備のできた列に積み、ほかのworkerの記録は持ち主に`Completion`で知らせる。その後で、自分の区画の期限の来たタイマーを外す (「時計」)。最後に、このworkerがbinを満たしたhostを起こす (「I/Oの受け持ち」)。driverを持たないworkerも、同じ条件で先に受け箱を取り、その後は期限の来たタイマーを外し、binを満たしたhostを起こすだけである
- `Idle`: 準備のできた項がなく、受け箱は空で、mailと自分の一覧を見る借りがなく、知らせを集めるよう求められておらず、どの源も見た。workerは空きの手順を動かす (「眠りと起こし」)。worker 0の眠りは判定である (「判定」)
- `Return`: 根が終わったか、`main`が根のスコープを置かず、worker 0のループが`Ok(())`を返す。メインのworkerのループは、どの源も見た後で準備のできた列が空のときにも何も書かずに戻り、`Park`へ行く (「メインのworker」)。worker 1..N-1のループは、`Stop`でだけ戻る

workerは項を動かすか完了を集めると、mailを見る借りを負う。借りは、mailに項を見つけた`Look`か、次に受け箱を取るとき (`Inbox`か集め) に返す。workerがmailの旗を読むのは、この借りがある間だけである。ほかのworkerの`Cancel`は旗を立てたままにし、それを取るのは持ち主だけなので、毎回旗を読むworkerは、持ち主が項の中にいる間、空きにならない。1つのworkerだけが取ってよい項 (持ち主が自分の項から積む`Cancel`) と、どのworkerにも知らせない項 (workerのヒープが包みを落とす所で積む`HandleDropped`) は、項を開いてからそのworkerの次の`Inbox`までの間に、そのworkerのスレッドで積まれるので、積んだworkerが集める。`Park`はmailを読まず、判定の`Own`は旗そのものを読む。

項は安全点で自分のworkerの`NOTICE`を下ろしてよく、何も集めない。ループは項の後にこのビットを要らない。知らせはビットが立つ前に受け箱にあり、項を動かしたworkerはmailを見るからである。1つの項の中では、完了を集めず、ほかのworkerがこのworkerに回した操作をdriverに出さず、中継したシグナルをこのworkerは届けない。どれも、そのworkerの次の`Look`か`Inbox`を待つ。だから長い項は、そのworkerが受け持つI/Oを遅らせる。

項を開くときは、どのビルドでも、`evv`が`()`であること、yieldの途中でないこと、置いた失敗がないことを確かめる。速いモードの`switch_task`は、`Ctx`の持つ語を新しいIDが持つことを求め、これらがそれを満たすからである。その後でループは、項を`current`に書き、phaseに`Run`を書き、`switch_task`で項のIDに切り替える。タスクのエントリはタスクのID (`Entry.worker`) の下で、取った仕事は`Job.id`の下で、根の項はworkerのIDの下で動く。`Ok`を返した項を閉じるときは、`evv`とyieldについて同じ2つを確かめ、`current`に`NO_CELL`を書き、workerのIDに戻り、ほかのスレッドから受けた解放を取り込む (`reclaim_if_due`)。仕事の項なら、その後で仕事の終わりを渡す (「仕事の一覧」)。`Halt`を返した項は閉じない。`Halt::Stopped`の後はヒープが操作の間にあるので、ループは`switch_task((), ID, 0)`でworkerのIDに戻り、戻ってくる語、つまり止まった項の`evv`を放さずに捨てる。タスクのIDの節をworkerのIDの下で放すと検査モードでは`WrongOwner`になり、止まったrunのヒープは回復が取り替えるか落とすからである。したがって、panicしなかったrunの後、workerの`Ctx`はループの始めのIDの下にあり、新しいヒープに古いヒープのworker IDを与える回復は、セッションのIDを保つ。`Halt::Panicked`の後は、ループは`Ctx`にもヒープにも触れない。

準備のできた列は、積んだ順にエントリを持つ。`WorkerCore::schedule`は、`cells`の`Runnable`を`Entry`にする。エントリは語の参照を持ち、動かなかったエントリは語に触れずに`WorkerCore`と一緒に落とす。

タスクの項を`cells`で開くのは、ループではなくエンジンである。`EntryKind::Start`では、`enter`は`Registry::started(entry.cell)`を呼び、それはこのタスクを始めたタスクの論理的なIDを返す。`enter`は閉包を動かす前に、タスクのIDの下で、`Heap::transfer_back`でそのIDから閉包を移し戻す。`EntryKind::Resume`と`ResumeIo`では、`enter`は`Registry::resumed(entry.cell, wake, io)`を呼び (`io`は`ResumeIo`で真)、その呼び出しが返す起こしをタスクに渡す。それはエントリのものと違うことがある (取り消したタスクは`Cancelled`を受ける)。

`enter`をまたいで、ループは`Exec`のポインタから導いたものを何も持たない。核を読むのは項の間に`Exec::with`を通してだけである (「信頼の一覧」のSM-5)。

## 根

`main`の行が`Async`を持つとき、`main`の項は根のスコープを開き、根のタスクをそこに置き、そのスコープを`WorkerCore::set_root`に渡す。ループは`main`が戻ったときに根のスコープを1回だけ読み、後の`set_root`は何も変えない。worker 0のループの根は、次の状態を順にたどる。

- `Main`: ループは最初に`main`を動かす
- `None`: `main`は根のスコープを置かなかった。worker 0のループは`main`の後で戻る
- `Open`: `main`が根のスコープを置いた。スコープは、最後のタスクが終わったときに閉じる
- `Closed`: 判定の登録表の区間が、`Registry::closed`でスコープの閉じたことを読んだ。その後で結果の項`Item::Root(Root::Result)`が動く
- `Done`: 結果の項が動き、worker 0のループは戻る

ほかのworkerのループの根は初めから`Open`で、閉じない。`main`と結果の項を動かすのはworker 0だけだからである。

閉じた根は、判定をほかの何よりも先に終わらせる。ほかのworkerが`running`に数えられておらず、一覧に何もなく、worker自身の事実が静かなとき、判定は期限、操作、シグナルを待つタスク、`holds`を見ずに`RootClosed`に決める。閉じた根は、静かでない自分の事実 (判定はやり直す) にも、止まりにも勝たない。

## 眠りと起こし

動かすもののないworkerは、空きの手順`eml_steps::idle::step`を行う。空きの手順には4つの入口がある。`Publish`、`Idle`、`Search`、`MainPark`である。取る側は、ほかのworkerから取った仕事 (ループの`Foreign`か、空きの手順の`Scan`が取ったもの) を動かし終えた後の最初の空きの手順で、入口`Search`から入る。そのとき最初の効果は`IncSearching`で、眠りの集合に入る前に探す。そうでなければ、取る側は入口`Idle`から入り、最初の効果は`IncSleepers`である。どちらの入口かは、ループが自分で持つ事実から決め、ほかのスレッドはその事実を書かない。メインのworkerは入口`MainPark`から入る。空きの手順の効果を行うのは`eml_steps`のカーネルの関数 (`Board`、`Slot`、`Set`) で、カーネルはプロトコルの状態を持ち、その読み書きをすべて行う。シェルはlockを取ってカーネルを呼び、区間の後で鳴らす。効果を行うカーネルの各呼び出しは、それがカーネルの最後に答えた効果であることを確かめ、それを行い、次の効果を答える。シェルは手順の関数の位置を持たない。シェルは効果を行う前に、それを`Point::Kernel(Label::Idle(effect))`として方針に知らせ、それが動く間、phaseは`Idle`である。各効果は1回のアトミックな操作か1つのlockの区間で、カーネルはそこで読んだものだけで次の効果を決める。例外は`Seen.other`で、シェルが`Delist`より前に読んだ事実を`Delist`の呼び出しに渡し、区間の後にworker自身だけが変えるものも含む (下)。何も見つけなかったworkerは眠った形になる。眠りの集合に入り、走査し、`Park`する。走査は、ほかの欄を巡る順に1つずつ訪れる呼び出し (`Slot::scan_visit`) と、何も取らずにすべての欄を訪れた後の`Board::scan_end`からなる。worker 0の眠りは判定である (「判定」)。worker 1..N-1のうち、driverを持つもの (本物の時計) は、wakerが鳴るかdriverが自分で戻るまで、自分の区画のいちばん早い期限を期限として、期限がなければ期限なしに、driverの中で眠る (「時計」)。driverを持たないものは、誰かが起こすまで自分の欄の条件変数で待ち、起きた後はdriverの待ちの後と同じく集める。仮想の時計では、worker 0のほかのworkerは`Sleep`の後に効果`Gate` (`Label::Idle(Gate)`) を行う。worker 0の欄でカーネルの門 (`Slot::pass`) を呼び、答えが`Held`の間はその欄の条件変数で待つ。集めるのは門を通った後である (「時計」)。仮想の時計でそれに期限の来たタイマーを運ぶのは、時計を進めたworker 0の起こしだけである。自分で戻ったdriverの待ちは、worker自身の欄の区間で眠った形を終え、workerはカーネルの次の効果の前に完了を集める。driverの待ちの後の答え (`Seen.other`) を読むのは`Delist`である。シェルは`Delist`で、`Park`か眠りの出口でカーネルが答えたものと、その後の集めが見つけたものの論理和を渡す。この答えが真になるのは、待ちが自分で戻ったとき、受け箱に知らせがあるとき、止まりの途中のとき、集めた後で準備のできた列が空でないかループの受け箱の事実が立つときである。この答えは片側の事実で、理由なく真と答えても、ループが1周するだけである。ほかのworkerのただの起こしで終わった待ちも完了を集めることがあり、`Park`は準備のできた列もmailも読まないので、これがなければworkerはタスクが準備できたまままた眠る。静かでなかった`Park`は`woken`を下ろした。ただの起こしが運ぶのは`woken`だけである。driverは次の`wait`、`completions`、`quiesce`とdropのときにもbinのハンドルを閉じるので、driverの中で待ち続けるhostはそこで閉じる。集めることがそれを閉じるのは、driverの外で眠るhost (判定の条件変数の`Wait`にいるworker 0や、自分の`Park`にいるメインのworker) のためである。静かでなかった`Park`の後、workerはdriverの待ちの後と同じく集め、カーネルへの答えも同じように読む。その集めの失敗は記録し、答えは真である。メインのworkerの眠りは`Park`の待ちである (「メインのworkerの待ち」)。

シェル (`eml_sched`) とカーネルの境は、次のシェルの規則である。

1. シェルはプロトコルの状態を持たず、その写しもキャッシュも持たず、`idle::step`と`verdict::step`の位置も持たない。シェルは最後のカーネルの呼び出しが答えた効果を行い、入口では`idle::first`か`verdict::first`が与える効果を行う。カーネルは次の呼び出しでほかの効果を断る。ループの`Roam` (項と項の間で、何も出しておらず何も持たず、ほかの一覧から取るか空きの手順に入るところ) も、ほかと同じカーネルの位置である。ループは、ほかのworkerの一覧から取る (`Foreign`) 前と空きの手順に入る前に`Roam`に移り (`Slot::roam`)、仕事を取るか、`Board::unroam`か、空きの手順で`Roam`を出る
2. シェルがプロトコルの状態を読み書きするのは、カーネルの関数を呼ぶことによってだけである
3. ほかのworkerの眠りを終えるには、`Slot::wake`か`Slot::send`を呼ぶ。どのスレッドもいつでもそれを呼んでよい
4. カーネルのどの関数も、検証されていない呼び手に対して全域である。誤用への答えは`RunFault::Internal`として記録し、runを止める
5. `idle::step`、`verdict::step`、`plan::next`の各効果の前に、lockを持たずに`Policy::at(Point::Kernel(label))`を呼ぶ。forkの`Hand::offer`は効果`Push`である。効果でないカーネルの呼び出し (`rise`、`Hand::lift`、`Hand::lay`、`Hand::take`、`grow`、`take_detached`、`take_notices`、`join_begin`、`join_take`、`join_stop`、`raise_holds`、`lower_holds`、`Slot::wake`、`Slot::send`、`roam`、`unroam`、`send_joined`、`close`、`leave`、`scan_end`、`hold`、`free`、`woke`、`sleep_exit`、`rest`、`after_wait`、`Board::retire`) と、状態を変えない読み (`Slot::sleeps`、`notices`、`open_len`、`Board::pending`、`Board::shows_work`、`Board::holds`、`Board::n`) は知らせない。呼び出しの後の5つは、知らせた効果の一部である。時計の門は効果`Gate`なので、この規則に例外はない
6. 「信頼の一覧」のST-1とST-2を守る
7. workerの位置、ほかのworkerのために持つ仕事、deckの深さ、forkの通し番号の数、deckのセルの持ち手は、そのworkerのkitである。kitは席に休むか、workerの手が持ち上げている。forkとjoinをするのは持ち上げたkitだけで、ほかのどのカーネルの呼び出しも席のkitを選び、そこになければ誤用と答える。シェルは、workerのスレッドからカーネルの欄の関数に届くどの呼び出しも、手のkitを席に戻す`WorkerCore`の関数を通して行う。手は`WorkerCore`だけが持ち、ほかのスレッドと分け合わない

各workerは、順位2のlockの下に欄を1つ持つ。lockの中身はカーネルの`Slot`で、知らせの受け箱、workerが眠った形にあるか (`sleeping`)、誰かが起こしたか (`woken`)、`wait_join`で待つか (`joining`)、worker 0が仮想の時計を進めているか (`advancing`)、workerがループを出たか (`left`)、欄が終わったか (`ended`)、開いた一覧を持つ。欄はほかに条件変数を持つ。`advancing`を使うのはworker 0の欄だけである (「時計」)。開いた一覧の仕事の数 (`listed`)、各workerの席とdeckの語はカーネルの`Board`にあり、`listed`を書くのはその欄の区間の中だけである。`Board`はrunの4つの数もアトミックな語として持ち、どれも`SeqCst`で読み書きする (「証明すること」)。4つの数は`running`、`sleepers`、`searching`、`owed`である。`running`は眠った形にないworkerの数で、欄の数 (Nで、分かれた席のrunではN+1) から始まる。`owed`は、`running`を0にしてまだworker 0を起こしていない`Park`の数である。`sleepers`と`searching`は1つのアトミックな語を分け合い、出すことはその`Push`の呼び出しの中で2つを1回の読みで読む。カーネルのモデルは2つを1つの遷移で読むからである。

知らせ (`Notice`) は、タスクの持ち主のworkerに届く。`Place`は、`cells::Registry::start`がこのworkerを持ち主にしたタスクで、その閉包はタスクの論理的なIDへ共有にした`Marked`である (SM-6)。`Wake`は持ち主のタスクの起こし、`Cancel`は持ち主のタスクの取り消しで、受けたworkerがタスクを待ちから外す。`cells`は登録表を持ったまま`Mailer`を通してこれらを送るので、相手の欄のlockは登録表の下の順位2のlockである。持ち主は受け箱を取るとき (`Inbox`か集め) にこれらを処理する。`Joined`は取られた右の子の終わりを親のworkerに運び、それを取るのは`wait_join`だけである (「`par`のforkとjoin」)。runにないworkerへの知らせは内部の誤りである。`Submit`と`CancelIo`は操作のhostに届き、hostは操作を自分のdriverに出すか、driverに取り消しを求める。`Completion`は記録の持ち主に届き、持ち主はhostがそこに置いた結果を適用する (「I/Oの受け持ち」)。

4つの規則がこの手順を支える。

- 送ること (`Slot::send`) は、相手の欄の1つの区間である。知らせを積み、相手が眠った形なら`woken`を立て、形を終えて相手を`running`にまた数える。相手の`NOTICE`のビットと条件変数を鳴らすのは区間の後である。眠った形を終えるのは眠る側ではなく起こす側なので、起こされたworkerは、何かを動かす前の、起こされた瞬間から`running`に数えられる。眠りの集合の起こし (`Wake`、`Slot::carry_wake`) とworker 0の起こし (`WakeZero`) も同じ区間である。`wait_join`で待つworkerは眠った形になく、`running`に数えられたままである。送ることや起こしの相手がそのようなworker (`joining`) なら、区間の後にその欄の条件変数だけを鳴らし、何も数えない。送ることはその`woken`をそのままにし、起こしは、眠っていないどのworkerとも同じくそれを立てる
- `Park` (`Slot::park`) は、worker自身の欄の1つの区間である。受け箱、`woken`、止まりを読み直し、どれかがあれば`woken`を下ろして眠らない。そうでなければworkerは眠った形になり、`running`から抜ける。worker 0のほかのworkerは、`running`を減らす前に`owed`を上げ、減らしても0にならなかったら`owed`を下げ直す。取る側 (メインのworkerでないworker) が`Park`するのは、自分の開いた一覧が空のときだけである。取る側が仕事を載せたまま`Park`するのは内部の誤りである。メインのworkerは自分のセルの仕事を載せたまま眠ってよい。どのworkerも、メインのworkerも、deckにforkを残しているか取られたforkを負っている間は、`Roam`に移らず、`Park`せず、worker 0は判定に入らない。カーネルはそれを誤用として断る
- `Park`で`running`を0にしたworkerは、worker 0の欄の1つの区間で、まずworker 0を起こし (`WakeZero`、`Slot::wake_zero`)、それから`owed`を下げる。判定の`Own`は`running`、次に`owed`を読むので、worker 0がまだ起こされていないのに両方が0であるのを見ることはない
- 眠りを抜けたworkerは眠りの集合から自分を出し (`Set::delist`)、そこでまだ集合にいたかを読む。起こしを渡す (眠りの集合からworkerを1つ取って起こす。`Set::pass_on`、次に`Slot::carry_wake`) のは、仕事を取ったときか、ほかのworkerの受け渡しが自分を集合から取り出していたときだけである。起こしを決めるのは出すこと (その`Push`の中の読み) と仕事を取ったworkerだけで、集合から取り出されたworkerはその起こしを渡されている。知らせ、`WakeZero`、`wake_all`、`close`、自分で戻った待ちで起き、まだ集合にいたworkerは何も渡されておらず、何も渡さない。ほかの仕事なしに起きたworkerは仕事を探し、何も見つけなかったworkerはまた眠る。起こしは失われない。誰も取り出さなかった受け渡しは集合が空なのを見ており、集合の外のworkerはどれも、動いているか、受け渡しが決めた起こしが届く途中の眠りにあるか、`Park`する前に集合に入って走査する

入口`Search`から入った取る側は、`IncSearching`の後、`Scan`の前に1回だけ居残る。`Point::Shell(ShellPoint::Linger)`を知らせ、自分の止める語と、ほかの各workerについての`Board::shows_work`を、lockなしで最大`LINGER / PACE`回読み、何も見なかった読みの後に`PACE` (16) 個のpause命令を置く。`LINGER`は1,000である。workerが仕事を見せるのは、そのdeckに誰も取っていない段があるときか、その開いた一覧が空でないときである。居残るworkerは、自分の止める語が0でないか、仕事を見せるworkerがあるのを最初に読んだところで、そうでなければ最後の読みの後で、`Scan`に進む。時計は読まない。上限はpause命令の数で、時間ではない。pauseの長さは機械ごとに違うので居残りの長さも違い、その長さに頼るものはない。起こしの後には居残らない。起こしの後に探すworkerは、`PassOn`が渡した起こしの後も含め、そのまま`Scan`に進む。居残る間、workerは`running`にも`searching`にも数えられる。そのため、それを読む`Push`は起こしを渡さず、判定がそれを待つのは長くて居残り1回分である。OSがスレッドを切り替えるとこの待ちは延びうる。その間に積まれた仕事は、その後の`Scan`か、ほかのworkerか、`Enlist`の後の走査が取るので、起こしは遅れることがあっても失われない (上の4つ目の規則、「証明すること」の`claims::no_listed_job_is_stranded`)。居残るworkerは自分のdriverを見ない。driverの完了は長くて居残り1回分待ち、その後の`Sleep`は前と同じくdriverの中で待つ。居残りは何も決めない。その後の`Scan`は、どの探索とも同じく各欄をその欄のlockの下で訪れ、何も取らなかったworkerは集合に入り、また走査して`Park`する。居残りは2つの効果の間の時間で、プロトコルはそれをどのworkerにも許すので、遷移は増えない (「証明すること」)。phaseは`Idle`のままである。

止めるビットが立つと、眠った形のworkerは起こされて止まりを読み、ループを出る。ループを出るworkerは、すべての欄を順に、それぞれの欄の区間で終える (`Slot::close`)。欄を終えると、その欄の眠った形もjoinの待ちも終わり、欄はそれから終わったままである。終わった欄は`Park`しても眠った形にならず、joinでも待たない。カーネルは、欄を順に終えた数 (`swept`) を数える。欄`0..swept`は終わっていて、前の欄より先に終えた欄は数に入らない。その後でworkerは`Slot::leave`を呼ぶ。答えは次のどれかである。`Left`は、workerが項と項の間の位置 (`Work`) にいて、`swept`が欄の数に達していることで、workerは`running`から抜ける。`Stranded`は、`swept`が欄の数に達しているが、workerが手順の中にいることで、workerはその位置に留まり、`running`に数えられたままである。`Unswept`は、`swept`が欄の数に達していないことである。残りは誤用である。`Left`のほかの答えは内部の誤りとして記録する。workerは`leave`を呼ぶ前にすべての欄を順に終えているので、シェルが`Unswept`を受け取ることはなく、どの答えでも眠った形のworkerはみな起こされている。カーネルが誤用と答えたworkerと、続けるための事実のない誤り (根のスコープがないこと、登録表かdriverの失敗) を記録したworkerは、その位置で止まる。その位置が`Work`でなければ、`leave`は`Left`と答えない。カーネルの最初の手順より前の誤り (driverの失敗など) では、workerは`Work`から出て、`leave`は`Left`と答える。どちらでも最初に記録した止まりが勝つ。`Push`は出す側の効果で、1回のカーネルの呼び出しで仕事を積み、眠ったworkerを読む (「仕事の一覧」)。空きの手順がほかの所でそれを求めたら内部の誤りである。runの外で立てた止めるビットは、すべてのworkerを起こす監視のスレッドを通して、眠ったworkerに届く (「シグナルと監視のスレッド」)。

## 仕事の一覧

`compute`の仕事は、それを出すタスクが自分のworkerの開いた一覧に出し、それを取ったworkerの上で項として動く。この仕事をセルの仕事と呼ぶ。`par`の右の子はjoinの仕事で、昇格したときにforkしたworkerのdeckに載る (「`par`のforkとjoin」)。仕事を運ぶ知らせはない。仕事はworkerが取るまで開いた一覧かdeckの中にだけあり、`Job`は`Clone`でないので1回だけ動く。

- `fork::fork_cell`は、タスク`submitter`のために仕事を出す。タスクのIDの下で`Heap::fork_worker`から新しい論理的なID`c`を取り、閉包`g`に`c`への印を付け (`fork::mark`。`reclaim_if_due`の後に`Heap::share`)、`Registry::new_job`で`c`と出したタスクを仕事のセルに記録し、`Job { g, id: c, site, done: Done::Cell(cell) }`を出す。`site`は仕事を動かすコードをエンジンに伝えるもので、スケジューラは読まない
- 各workerの欄は開いた一覧 (`eml_steps::open::Open`) を持ち、一覧はセルの仕事を通し番号の順に持つ。一覧のどの操作も、その欄のlockの1つの区間でのカーネルの呼び出し (`Slot`の関数) である。一覧の長さ`listed`は、長さを変えた呼び出しだけが同じ区間で書く。だから`listed`はいつも一覧の長さに等しい
- 各workerはdeckを持つ。deckは、`top`と`bottom`を持つ1つの語 (`top`×2^32+`bottom`) と、段ごとに1つのセルである。`bottom`はworkerの残したforkの数で、持ち主だけが変える。`top`はそのうち取られてまだ片付いていないものの数である。段`top..bottom`のforkが載っていて、ほかのworkerが取れる。語を読み書きするのはカーネルの`SeqCst`の操作だけである。段のセルは、workerがその段に初めて着いたとき、そのworkerの欄の区間で作り (`Slot::grow`)、runの状態が落ちるまで残す。deckの段は多くて2^30である。セルはemlのヒープの外にあって`max_bytes`に数えず、workerが同時に残したことのある段ごとに約80バイトである
- セルの仕事を出すことは項の中で、`Publish`から始まる空きの手順として動く。`Push`は自分の欄の1つの区間での1回のカーネルの呼び出し (`Slot::publish`) で、仕事を積み、`listed`を書き、次に、眠ったworkerがいて探すworkerがいないかを1回のアトミックな読みで読む。そうなら、出す側は起こしを渡す (`PassOn`、次に`Wake`)。セルの仕事を積んだworkerは、何も取らない`Detached`まで、自分の一覧を見る借りがある (`plan::Facts.own`)。forkは同じ空きの手順を、lockを取らずにdeckの上で行う (「`par`のforkとjoin」)
- workerが仕事を取る所は3つある。`Detached`は自分の一覧の最も古いセルの仕事を取る。準備のできた列が空のときだけの`Foreign`と、空きの手順の`Scan`は、ほかのworkerの欄を訪れて仕事を取る。どちらも、走査のたびに1つずつ進む始めの欄から、ほかのworkerの欄をそれぞれその欄の1つの区間で1回ずつ訪れ、仕事のある最初の欄から取る。1回の訪れは、その欄の一覧の最も古いセルの仕事を取り、一覧が空なら、そのworkerのdeckの語を読み、`top < bottom`なら1回の比較交換で`top`に1を足して段`top`のforkを取る。だから欄にセルの仕事が絶えなければ、そのworkerのforkはほかのworkerに取られず、持ち主がjoinで取り戻す。比較交換が失敗した訪れは何も変えておらず (`Visit::Raced`)、シェルは同じ欄を新しい区間でまた訪れる。走査の位置は進んでいないので、`scan_end`も`Park`も、その欄が答えるまで断られる。繰り返しに上限はない。持ち主が動くたびに語が変わるからである。ほかのworkerの欄から取った仕事は数える (「runの手順」の`claims`)。ほかのworkerの欄から仕事を取ったworkerは、その仕事の通し番号も一緒に受け取る
- 取った仕事は項`Item::Job(job)`である。ループはそれを`Job.id`の下で開き、`current`に仕事の印を書く (「フック」)。項は戻る前に、`WorkerCore::set_end`で終わり (`End`) を置く。`End`は、値の語か、panicのメッセージの語とその位置 (`CodeAt`) とバックトレースのどちらかで、どちらの変種も語を1つだけ持つ。この語を終わりの語と呼ぶ。バックトレースはdebugモードでだけ記録するRustの値で、語ではない ([ネイティブの実行系](native.md)の「バックトレース」)。ループは項を閉じるとき、workerのIDに戻り、ほかのスレッドから受けた解放を取り込み (`reclaim_if_due`)、その後で終わりを渡す。`Done::Cell`では、`cells::finish_job`が終わりを仕事のセルに置き、終わりを待つ、仕事を出したタスクを起こす。終わりには印を付けない。終わりは移り、取ったworkerはその参照を持たないからである。出したタスクは、自分のIDの下で`Registry::take_job`、`Heap::transfer_back`、`Heap::retire_worker`によってそれを取り戻す。`Done::Join`の仕事の閉じ方は「`par`のforkとjoin」が定める。`set_end`は、終わりがまだ置かれていないことをどのビルドでも確かめる。終わりを置かずに戻った仕事の項と、終わりを置いたほかの項は、内部の誤りである。`Halt`の後、終わりは核に残り、放されないまま核とともに落ちる
- runが終わると、一覧は仕事とともに落ち、その仕事の語には触れない。deckのセルは、中身を落とさずにrunの終わりに解放される。席に休むkitは`Board`と一緒には落ちないので、`Run`は落ちるときに`Board::retire`を呼び、それが休むkitをすべて席から取り出して落とす。セルは、kitの持ち手と欄の持ち手の両方がなくなると解放される。`retire`の後はどの席も空で、workerを名指すカーネルの呼び出しはどれも誤用と答える。`Job`は落とすときに何もしない型なので、致命的な終わりにセルに残った仕事も何も漏らさず、動くこともない。成功したrunの終わりに一覧かdeckに残った仕事は、内部の誤りである (「runの終わり」)

まだ始めていない仕事は、出したworkerの開いた一覧にある。だから`compute`の仕事は、実行待ちの列の通りが終わるとループが1つずつ取るので、その通りの間に準備のできたタスクより先に動く (「workerのループ」)。仕事を出したタスクが列のどこで再開するかは、仕事がいつ動くかで決まり、互いを待たない2つのタスクの出力の順と`peak_objects`はスケジュールで変わる。どちらの順も言語の約束ではない ([標準ライブラリ](stdlib.md)の「`compute`」)。仕事は終わるまで動くので、終わらない仕事は、その通りで準備のできたタスクを、そのworkerで動かさない。止めるビットの止まりは、それでもrunを終える ([ネイティブの実行系](native.md)の「止める手順」)。どのworkerも取らなかった`par`の右の子はjoinで、親のフレームの中で動く (「`par`のforkとjoin」)。メインのworkerは仕事を取らないので、固定したタスクが出した仕事は、worker 0..N-1のどれかが取る。

## `par`のforkとjoin

`par`の右の子は、昇格した後、親のworkerのdeckに載るjoinの仕事である。昇格前のforkは持ち主のworkerの輪にだけあり、ほかのworkerからは見えない。`fork::fork`は昇格 (`par::promote`) で走り、親の今のIDの下で右の子をforkする ([ネイティブの実行系](native.md)の「`par`」)。`Heap::fork_worker`から新しい論理的なID`c`を取り、閉包`g`に`c`への印を付け (`fork::mark`。`reclaim_if_due`の後に`Heap::share`)、`Job { g, id: c, site, done: Done::Join { worker } }`をdeckに載せる。`worker`は親のworkerの番号で、値の宛先にだけ使う。`fork`は`c`と、kitが仕事に与えた通し番号を返す。左の子は、親のフレームで親のIDの下で動く。

forkとjoinの速い道はlockを取らない。workerの手がkitを席から持ち上げ (`Hand::lift`)、持ち上げたkitの上で行う。kitは、次にカーネルの欄の関数を呼ぶときに席に戻る (「眠りと起こし」の規則7)。載せること (`Hand::offer`) は、`Publish`から始まる空きの手順の`Push`である。位置が`Work`でないか、kitが取られたforkを負っていれば誤用で、シェルは`Internal("a worker forks out of its turn")`とする。kitに段`bottom`のセルがなければ、手は答え`Grow`で仕事を返し、シェルはkitを席に戻し、自分の欄の区間で段を1つ足し (`Slot::grow`)、また持ち上げて載せる。段が2^30に達していれば`Internal("a deck ran out of levels")`である。そうでなければ、通し番号と仕事を段`bottom`のセルに書き、語に1回の`fetch_add`で1を足して載せ、その後で、眠ったworkerがいて探すworkerがいないかを`waiting`の1回の読みで読む。そうなら、シェルは`Slot::publish`の後と同じく起こしを渡す。通し番号はkitの数から取り、増えるだけである。

joinはまず、`fork::take_own(serial)`によって、持ち上げたkitで自分の仕事を取り戻す。語から1回の`fetch_sub`で1を引き、前の値が`top < bottom`なら、仕事はjoinのもので、セルから取る。`Some(job)`は誰もそれを取らなかったことを表し、エンジンは右の子を親のフレームで`c`の下で動かし、その後で親のIDに戻る。workerのjoinは入れ子になるので、取り戻すforkは最も新しいforkである。セルの通し番号が`serial`でなければ、どのビルドでも`Internal("a join's own job is behind a newer one")`で、待ちではない。kitはそのとき整ったままで、仕事は返らない。前の値が`top == bottom`なら、ほかのworkerがその仕事を取っている。kitはその`Joined`を負い、`take_own`は`None`を返す。joinは`fork::wait_join(serial)`を呼ぶ。kitが負う間、そのworkerはforkもjoinもしない。

ほかのworkerは、`Foreign`か走査でjoinの仕事を取り、その仕事の通し番号も一緒に受け取る (「仕事の一覧」)。`Detached`が取るのはセルの仕事だけである。取られた子は、`c`の下で項として動く。それを閉じるとき、ループはworkerの自分のIDに戻って解放を取り込み、その後で、項が`WorkerCore::set_end`で置いた終わりを、`Notice::Joined { serial, value }`として親のworkerに送る。`value`は終わりを包む`Moved`である (`fork::send_back`が呼ぶ`Slot::send_joined`)。終わりには印を付けない。`Done::Cell`の終わりと同じく、終わりは移り、仕事を取ったworkerはその参照を持たないからである (「仕事の一覧」)。親のjoinは`Heap::transfer_back`でそれを自分のIDに戻す。だから子の終わりは、子がその場で動いたか取られたかによらず、同じ参照の数と印のまま親のjoinに届く。

`wait_join`は`Point::Shell(ShellPoint::JoinWait)`を知らせ、自分の欄の区間を1つ取る。自分の通し番号の`Joined`の知らせが受け箱にあればそれを取って値を返し (`Slot::join_take`)、`NOTICE`のほかの止めるビットが立っていればその止まりを返す。居残りの前に区間を取るのは、止める語を見ても値があるかどうかが分からないからである。workerの安全点は知らせを取らずに`NOTICE`を下ろす ([ネイティブの実行系](native.md)の「安全点」)ので、左の子を動かしている間に届いた`Joined`の`NOTICE`は、すでに下りていることがある。どちらもなければ、workerは待つ前に居残る。`Point::Shell(ShellPoint::Linger)`を知らせ、自分の止める語をlockなしで最大`LINGER / PACE`回読む。0を読んだ読みの後には`PACE` (16) 個のpause命令を置く。`LINGER`は1,000である。0でない語を読んだ最初の読みで居残りを終える。`Joined`を送る側は、その知らせを受け箱に入れた区間の後で`NOTICE`を立てる。居残りは何も下ろさないので、前の知らせの`NOTICE`が残っていればすぐに終わる。上限は時間でなくpause命令の数である。pause命令の長さは機械ごとに違うので居残りの長さも違うが、何もその長さに依らない。居残りの間、phaseは`Run`のままで、`joining`も下りたままである。その後でworkerは自分の欄の区間で待つ。各区間は、自分の通し番号の`Joined`の知らせが受け箱にあればそれを取って値を返し (`Slot::join_take`。同じ区間で語の`top`から1を引いて取られた段を片付け、kitはもう負わない)、なければ止める語の`NOTICE`のほかの止めるビットの止まりを返し、どちらでもなければ`joining`を立て、phaseに`Join`を書き、欄の条件変数で待つ。待ちを出る区間は`joining`を下ろし、phaseに`Run`を書く。待ちの条件は、その知らせが受け箱にあるか、`NOTICE`のほかの止めるビットが立っていることだけである。欄が終わっていれば、カーネルの`join_begin`はそう答え、workerは待たない。待ちは止める語を読み直し、`NOTICE`のほかの止めるビットの止まりか、それがなければENDで出て、何も記録しない。ほかの知らせと`woken`はそのままにする。子は`IO`を持たないので、待ちは何も動かさず、driverを見ない。

`wait_join`の中のworkerは`running`に数えられたままなので、それが待つ間、判定は決まらず、仮想の時計も進まない。知らせを送ることと、`wake_all`を含むどの起こしも、区間の後でjoinで待つ相手の条件変数を鳴らす (「眠りと起こし」)。どの止まりも待ちに届く。runの終わりはENDを立ててからすべての欄を終え (「眠りと起こし」)、確保が立てたMEMORYのビットは、確保したworkerを止めてrunを終わらせる。`Counts.join_waits`は、条件変数で待った`wait_join`の呼び出しを、1回の呼び出しにつき1回数える。

`fork::join(ctx, right, c)`は親のIDの下で動く。解放を取り込み、`right`を`c`から移し戻し (`Heap::transfer_back`)、`c`を退かせる (`Heap::retire_worker`)。`right`は、その場で動いた子の結果か、`wait_join`が返した`Moved`の終わりの語である。ヒープの誤りは`TransferLeak`も含めて返し、エンジンはそれでrunを止める。

取られた子の実行時エラーはrunを終わらせる。その項が止まり、取ったworkerのループが止まりを記録してrunを終わらせ、親の待ちはその止まりで出る。ループが受け箱を取るとき (`Inbox`か集め) に会った`Joined`の知らせは`Internal("a joined notice reaches the loop")`である。workerが受け箱を取るのは、forkを残さず何も負わないときだけで、そのとき受け箱に`Joined`はない (「証明すること」の`a_worker_without_a_fork_has_no_loan`)。だからこの答えは、その約束を破ったカーネルにだけ答える。

項は戻る前に自分のしたforkをどれもjoinするので、項の間のworkerのdeckは空である。`Ok`を返した項を閉じるとき、ループはworkerのdeckの語を1回読み、それが0でなければ`Internal("an item returns with a fork it did not join")`である。語は、forkが載っている間も、ほかのworkerが取って片付いていない間も0でないので、この確かめは、載ったままのforkも、ほかのworkerが取って項がjoinしなかったforkも見つける。

joinの仕事はカーネルの事実である。カーネルは、各deckの語と段、各workerの出したjoinの仕事のうちほかのworkerが取って持つものの段とそれを持つworker (`lent`) と、受け箱のどの知らせがどの段とどの通し番号の`Joined`かを持つ。joinの仕事を取ったworkerはそれを持つworkerになり、その`Joined`を`Slot::send_joined`で送るまで持つ。持つ仕事の持ち主、段と通し番号は、workerの位置とともにkitにあり、`send_joined`は知らせにその段と通し番号を記す。眠った形のworkerはforkを残さず何も負わないので、そのworkerの仕事を持つworkerはいない。だから`Joined`を受けるworkerが眠った形にあることはない。カーネルは次の呼び出しを何も変えずに断り、シェルはどれも`RunFault::Internal`として記録する。

- `Roam`にも空きの手順の走査の中にもないworkerが、ほかのworkerの欄から取ること
- joinの仕事を持つworkerが、ほかのworkerの欄から取ること
- forkを残しているか負っているworker、またはほかのworkerの仕事を持つworkerの`roam`
- joinの仕事を持つworker、forkを残しているworker、負っているworkerの`Park`
- 受け手の仕事を持たないworkerからの`Joined` (`send_joined`)
- 負っていないworkerか、負っているforkと違う通し番号を渡したjoinの待ち (`join_begin`)
- 渡した通し番号と負っている段の`Joined`でない知らせを取るjoinの待ち (`join_take`)
- forkを残しているか負っているworkerが受け箱を取ること (`Slot::take_notices`)
- kitが席にない (手が持ち上げている) workerを選ぶ呼び出し
- 持ち上げていない手、位置が`Work`でないkit、負っているkitでのforkとjoin (`Hand::offer`、`Hand::take`)。最も新しいforkと違う通し番号のjoinも断り、kitは整ったままである

欄が終わった後の`join_begin`は断りではない。カーネルは欄が終わったと答え、待ちは記録せずに止まりで出る (上)。

### 子の `evv`

子の`evv`は`()`である。子の`Panic`は子の底が運び、親のhandlerを通らないので ([標準ライブラリ](stdlib.md) の「`std.Par`」)、子は親のhandlerに届かない。子の中のhandlerは空の列に積む。子の中で、その中にhandlerがない操作を行うと、実行時エラー`no evidence of the effect is in the evv`になる。

### 子の誤り

子の中で捕まえない`Panic`は、runの誤りではない。子のフレームを子の底まで巻き戻し、子の底がそれを終えて、メッセージと最初に上げた位置を持ち運ぶ。左の子のものは親のフレームの記録の`left`、`left_function`、`left_site`に置き、右の子のものは右の子の終わり (`End::Panic`) にする。joinは両方を受け取り、親の`par`の文でpanicを上げ直す。左の子のpanicが勝ち、もう一方のメッセージの語は手放す ([ネイティブの実行系](native.md)の「`par`」)。ほかの実行時エラーは、runを終わらせる。止めるビットの止まり、深さとメモリの上限、`Panic`でないexternの誤り、ヒープの誤りと内部の誤り、子の中でhandlerのない操作、子の中の`exit`がそうである。それらは致命的な誤りの道で子のフレームを切り、誤りが起きたworkerがそれを記録する。

- runを終えるのは最初に記録した止まりである (「runの手順」)。そのため2つの子が失敗すると、runは、workerの数にも方針にもよらず、先に記録された方を報告する。どちらの子の誤りが先かは、タイミングで変わりうる。workerが1つなら、最初の誤りがrunを終わらせ、もう一方の子は失敗しない
- stdの`par`は、引数をそろえた呼び出しがそのまま`par`の命令になるexternである。子の`Panic`は子の底が運び、joinが親で起こし直す ([標準ライブラリ](stdlib.md) の「`std.Par`」)

### `compute` の仕事

`std.Async.compute`の仕事 ([標準ライブラリ](stdlib.md)の「`compute`」) は、`fork::fork_cell`が出すセルの仕事で、取ったworkerの上で仕事の項として動く (「仕事の一覧」)。joinを持たず、終わり (`End`) を登録表の仕事のセルに置く ([タスク](tasks.md)の「セルと登録表」)。セルは`End`を変種ごと持ち、放すときはどちらの変種の語も手放す。仕事を出したタスクは、ほかの`Async`の待ちと同じく継続だけになって待つ ([タスク](tasks.md)の「待ちの2種類」)。

仕事は空の`evv`で、閉包に`()`を適用して動く。仕事の中の`par`は、仕事の項の中でforkし、joinする。終わりをセルに置き、出したタスクを起こすことは「仕事の一覧」の`Done::Cell`が定める。

仕事の中の実行時エラーは、深さの上限とほかのexternの誤りを含め、どれもその場でrunを止める。仕事のセルは実行時エラーを持たないので、出したタスクが受け取ることはない。仕事の中で捕まえない`Panic`は実行時エラーではなく、仕事の底が終わり (`End`) として運ぶ。出したタスクは`take_job`でそれを起こし直す ([標準ライブラリ](stdlib.md) の「`compute`」)。

`take_job j`と`drop_job j`は、登録表のlockの下で終わった仕事のセルを放し、仕事のIDと終わり (`End`) を取り出す。今のタスクが仕事を出したタスクでなければ内部の誤り`a task takes the job of another task`に、仕事が終わっていなければ内部の誤り`a job is taken before it ends`にする。lockを放してから、終わりの語 (`End::word`) を`Heap::transfer_back`で今のタスクのIDに戻し、`Heap::retire_worker`で仕事のIDを退かせる。`take_job`は値を返し、`drop_job`は終わりの語を手放す ([ネイティブの実行系](native.md)の「タスク」)。

## 判定

準備のできた項がないとき、worker 0の眠りは判定である。判定は`eml_steps::verdict::step`の手順で、その位置はカーネルが持ち、それが動く間、phaseは`Idle`である。判定は`verdict::first`が与える効果から入る。シェルは効果を行う前に、それを`Point::Kernel(Label::Verdict(effect))`として方針に知らせる。判定の各効果は次の効果を答えるカーネルの呼び出しで、1回のアトミックな読みか1つの区間である。シェルが読む事実 (登録表、driverの答え、mail、`NOTICE`、止まり) は、それを読む呼び出しの引数である。例外は仮想の時計の`Registry`である。期限を読んだとき、worker 0は区間の後でdriverを作り、そのwakerとbinを置くので、登録表をもう1回取る (「時計」)。事実はそれでも1つの区間で読み、driverは`Own`より前に置くので、判定の決めることは変わらない。もう1つの例外は期限のある`Advance`で、2つのdriverの待ちの間にworker 0の欄の区間を1回取る (下)。runの時計 (仮想か本物か) はrunの間変わらず、カーネルはそれを`Board`に持つ。効果は次の事実を読む。

- `Count`: worker 0のほかのworkerが`running`に数えられているか
- `Lists`: どれかの欄の開いた一覧に仕事があるか。各欄の`listed`を欄0から順にlockなしで読み、0でないものを読んだらやめる。読みごとに機械の遷移を1つ行い、終わりにもう1つ行う (「証明すること」)。lockなしで`listed`を読むのは2か所だけで、`Count`の後のこの読みと、居残る探す側の`Board::shows_work` (「眠りと起こし」) である。`shows_work`の読みは何も決めない
- `Registry`: 1つの登録表の区間で、根のスコープが閉じたか、どれかの区画に期限 (予定のシグナルも含む) があるか、進行中の操作があるか、中継するシグナルを待つタスクがあるかを読む
- `Own`: worker 0の欄の1つの区間で、カーネルを2回呼ぶ。1回目 (`Slot::own_counts`) は`running`、次に`owed`、次に`holds`を読み、欄の受け箱と`woken`を記す。シェルは次にmailに項があるか、`NOTICE`、止まり (止めるビットか、このworkerが記録した止まり) を読み、2回目 (`Slot::own_facts`) に渡し、それが決める

`holds`は、中継するシグナルを待つタスクと同じく、起こしで終わる待ちの事実である (「ゲート」)。仮想の時計では判定はそれに`Wait`を、本物の時計では`WaitUntil`を決める。判定の待ちは3つある。`Wait` (仮想の時計でほかのworkerが動く間か、行き詰まったdriverの待ちの後) では、判定はworker 0の眠った形が終わるまで、その欄の条件変数で待つ。`WaitUntil` (本物の時計と、渡されたdriverのrun) では、worker 0は起こしか完了か自分の区画のいちばん早い期限まで、driverを持てばその中で、持たなければ欄の条件変数で待つ。期限のあるworker 0は、先にdriverを作る。ほかのworkerの期限は、それぞれが自分で待つ (「時計」)。`Advance` (仮想の時計) では、worker 0はdriverがなければ作り、タイマーがなければその中で期限なしに待つ。タイマーがあれば、まずdriverの中で期限なしに待つ。この待ちが操作を決着させ、プールの仕事を動かす。何かが完了したかwakerが鳴っていたとdriverが答えたら、時計を進めずに待ちを終える。そうでなければ、worker 0は自分の欄の区間で`running`を読み直す。どれかのworkerが`running`に数えられていれば、眠った形を終え、時計を進めずに待ちを終える。数えられていなければ、同じ区間で`advancing`を立て (カーネルの`Slot::hold`、「時計」)、driverの中ですべての区画のいちばん早い期限まで待つ。それで仮想の時計はその期限まで進む。その後、worker 0はまず集め、それから期限の来たほかの区画の持ち主を起こし、`advancing`を下ろす (`Slot::free`、「時計」)。外からの入力なしには何も進まないと答えたdriver (`Ok(false)`) は、その答えを`stalled`として返すときは眠った形をそのままにし、判定はそれを`stalled`として読む。そうでなければ、worker 0は眠った形を終える。判定が`stalled`を返すのは、worker 0のdriverがrunのすべての操作を持つときだけで、仮想の時計、渡されたdriverのrun、worker 0がrunのただ1つの欄である本物の時計である。ほかのrunでは、期限のないworker 0は期限`u64::MAX`で待ち、driverが何も持たなくても入力なしには戻らない。runが待つ操作は、ほかのworkerのdriverにありうるからである。`stalled`と答えなかった`WaitUntil`と`Advance`の後、worker 0は、待ちが自分で戻っていれば欄の区間で眠った形を終え、次の効果の前に完了と期限の来たタイマーを集める。driverの誤りは`RunFault::Driver`でrunを終える。判定は、`RootClosed` (根は`Closed`になる)、`Deadlock` (先に`RunFault::Deadlock`として記録する)、`Restart`か`Stop`で終わる。どの終わりも、worker 0はカーネルの1回の呼び出し (`Slot::end`) で行う。それはworker 0の欄の1つの区間で、worker 0がまだ眠った形なら形を終えて`running`に数え、`woken`を下ろし、空きの手順の次の効果 (`Delist`) を答える。`Restart`の後、worker 0は空きの手順に戻る前に集める。空きの手順が起こしを渡すのは、受け渡しがworker 0を眠りの集合から取り出していたときだけである (「眠りと起こし」)。`Deadlock`と`Stop`の後も、worker 0は空きの手順を終え (`Delist`、`DecSleepers`、要るなら起こしの受け渡し)、ループが次の手順で止まりを読んで`Work`から出る。

## I/Oの受け持ち

workerのI/Oのdriverは、その`WorkerCore`の欄である。workerはそれを自分のスレッドで作り、そこで落とすので、driverがほかのスレッドへ移ることはない。操作のhostは、そのdriverが操作を動かすworkerである。新しいハンドルを作る操作 (listen、connect、仕事、ファイルを開くこと) のhostは`WorkerCore::host`で、本物の時計ではworker自身、仮想の時計と渡されたdriverのrunではworker 0である。既にあるハンドルへの操作のhostは、そのハンドルを結んだworkerである。listenerと接続したストリームは、それを作ったdriverに留まる。本物のdriverが受け入れたストリームは、最初の操作までどのdriverにも結ばれず、その操作を出したworkerのdriverがそれを引き取る。`std.Stream`が開いたファイルは、開くときに結ぶ。

`WorkerCore::own_driver`はworkerのdriverを貸す。自分の操作のhostで、まだdriverを持たないworkerは、そのときにrunの時間の基準 (`RunClock::driver`) から、自分のスレッドでdriverを作る。仮想の時計では、worker 0のほかのworkerはdriverを持たず、`own_driver`は`None`を返す。driverを初めて貸すか待つ前に、workerはそのwakerを自分の欄に、binを自分の欄と登録表に置く。だから起こしはdriverのwakerを鳴らし、ほかのworkerが落としたハンドルはbinに届く。借用は`RefMut`なので、エンジンの行はそれを`WorkerCore::here`と一緒に持ち、両方を`cells`の関数に渡す。持っている間にもう一度求めるのは内部の誤りである。workerの終わりの手順がdriverを落とした後で、そのdriverを求めるのは内部の誤り`the worker's driver is retired`である。`own_driver`は`unsafe fn`である。行がdriverの`submit`、`cancel`、`completions`、`wait`、`quiesce`に届くのは`cells`の関数を通してだけである。鍵への完了は、どのdriverから来たかによらずその鍵の記録を終え、鍵はrunで1つの空間だからである。

ほかのworkerがhostである操作をタスクが出したworkerは、同じ登録表の区間でhostに`Submit`を送る。hostはそれを受け箱を取るとき (`Inbox`か集め) に取り、`ShellPoint::Submit`を知らせた後で、操作を自分のdriverに出す。もうほかのworkerのdriverにある操作の取り消しはhostへの`CancelIo`で、hostは自分のdriverに取り消しを求める。ほかのworkerのタスクの記録に完了が届くと、hostは結果を記録に置き、タスクがそれを待つときだけ持ち主に`Completion`を送る。完了を渡すために`cells`を呼ぶ前に、hostは`ShellPoint::HandBack`を知らせる。持ち主は受け箱を取るとき (`Inbox`か集め) に結果を適用する。workerがdriverの完了を集めるのは、`Look`の手順、行き詰まりを答えなかったdriverの待ちの後、静かでなかった`Park`の後と、判定の`Restart`の後である。どの集めも、受け箱に知らせがあれば、完了を適用する前に受け箱を取る。binのための起こし (`Run::ring_hosts`) はただの起こしで、運ぶのは`woken`だけである。workerの`woken`を下ろす者 (`Park`の区間、driverの待ちの終わり、メインのworkerの起き上がり、判定の`Restart`) は、そのworkerにまた眠れるようになる前に集めさせ、workerはそのどれでも`running`に数えられている。workerは眠れるようになる前とjoinで待つ前に、自分がbinを満たしたhostを起こす。失敗した集めと受け箱の取り出しは、hostを起こさない。失敗は止まりを記録し、workerはループを出て、どのhostもdriverを静止させるときにbinのハンドルを閉じるからである。joinの待ちは取られた子が計算する間続くので、`fork::wait_join`は`ShellPoint::JoinWait`を知らせる前に`Run::ring_hosts`を呼ぶ。空きの手順の`Scan`が取った仕事の後には`Look`も`Inbox`も来ないので、worker 0とほかのworkerは、空きの手順に入るとき、最初の効果の前に`Run::ring_hosts`を呼ぶ。メインのworkerには自分の起こしは要らない。仕事を取らず、項を流した後にはいつも`Look`が来て、その集めが起こすからである。

渡されたdriver (`Start.driver`) はworker 0のもので、runは時刻をそれから読む。そのようなrunは、合わせた席でworkerを1つ持つ。Nが2以上か分かれた席では、`sequence::run`は何も始めず、driverを落とし、`Internal("an injected driver runs one worker")`を返す。時刻に答えるdriverを持つのはworker 0だけだからである。判定はそのようなrunを本物の時計の規則で扱う。渡されたdriverはR-3の全体を守る ([LIR](lir.md)の「エンジンの約束」)。それは`sequence::run`の`# Safety`が呼ぶ側に求めることである。

`Run::ring`は、wakerが鳴らしを覚えていること、つまり待ちの前の鳴らしが次の待ちを終わらせることに頼る。`eml_io`の3つのbackendとテストのdriverはこれを守り、渡されたdriverのwakerも守らなければならない。driverの待ちは、wakerが前に鳴っていたか、システムコールが割り込まれたので、理由なく戻ることがある。呼ぶ側は、どの待ちの後にも状態を読み直す。`Run::ring`が鳴らすwakerはどれも、欄の条件変数の後に、それぞれ自分のcatchの下で、順位2のlockを持たずに鳴らす。メインのworkerの`Park`のwakerと、driverを持つworkerのdriverのwakerである。driverのwakerのpanicは、そのdriverのworkerに`RunFault::Driver("the driver's waker panicked")`として記録し、鳴らしたスレッドはそのまま進む。記録は起こしではない。起きているworkerは、記録の後の次の手順で出る。鳴らすたびにwakerがpanicするdriverの中で眠るworkerは、ENDのものも含めてその鳴らしでは起きず、runはdriverの待ちが自分で戻るまで待つ。この記録だけを持つrunは、panicが終わりの`wake_all`で起きたときにも成功ではない。

## 時計

runの時間の基準 (`RunClock`) はrunの間変わらない。本物の時計はrunの始め (`epoch`) から数え、runのどのdriverもその基準で作る。仮想の時計は0から始まるrunに1つのミリ秒の数で、テストのdriverがそれを分け合う。渡されたdriverのrunは、時刻をそのdriverに聞く。`WorkerCore::now_ceil`は今の時刻を切り上げたミリ秒で読み、タイマーはこの時刻で登録する。`WorkerCore::now_floor`は切り捨てたミリ秒で読み、満期の判定と期限との比べはこの時刻を使う。そのため、本物の時計で`ms`ミリ秒のタイマーが早く満ちることはない。

タイマーは登録表の中の、待つタスクを持つworkerの区画にある。`RunConfig::signals`の仮想のシグナルは、worker 0の区画のタイマーである。runはどの項も動く前に、どのタイマーよりも先に、それを並びの順で載せるので、同じ期限ではプログラムのタイマーより先に満ちる。予定はどちらの時計でも載せる。

workerは、自分の区画の期限の来たタイマー、つまり期限が切り捨てた今の時刻以下のものを、期限の順に、同じ期限なら登録の順に外す。外すのは集めるたびで、ループの`Look`、空きの手順のdriverの待ちか条件変数の眠りの後、静かでなかった`Park`の後、判定のdriverの待ちと`Restart`の後である。満ちた時間の待ちのタイマーは、そのタスクを`Woke`で再開する。満ちた操作の待ちの期限は操作のhostに取り消しを頼み、タスクは取り消しの完了を当てるときに再開する。満ちた予定のシグナルは、それを待つタスクに届ける。区画にタイマーのないworkerは時計を読まない。

自分の区画に期限があり、自分のhostであるworkerは、空きの手順とメインのworkerのparkの入口で、眠った形になる前にdriverを作る。そのためwakerは眠る前に置かれ、`Park`の後の起こしもdriverの中の待ちを終わらせる。本物の時計では、どのworkerも自分の期限を自分で待つ。worker 1..N-1は自分のいちばん早い期限までdriverの中で眠る。メインのworkerの期限は、その3つの待ちのどれにも届く。`default_wait`は自分のいちばん早い期限まで待ち、`Pending::run`の`Wait`と`Park::wait`の`timeout`は期限までの残りを運ぶ。worker 0の`WaitUntil`は自分の区画のいちばん早い期限まで待つ。期限の来たメインのworkerは、ほかにすることがなくても、`Park`が戻るか`run`を呼んだときに起きる。

仮想の時計では、時計を進めるのはworker 0だけで、判定の`Advance`で進める。進めるのは、ほかのworkerが`running`に数えられておらず、一覧に仕事がなく、自分の事実が静かなときだけで、進める先はすべての区画のいちばん早い期限である。worker 0は、判定が`Own`より前にどれかの区画の期限を読んだときにdriverを作るので、`Own`の後、`Advance`の前に来た起こしは、時計を進めずにその待ちを終わらせる。worker 0は`Advance`で時計を持つ。まずdriverの中で期限なしに待ち、プールの仕事はそこで動き、操作はそこで決着する。その待ちが何も返さなければ、自分の欄の1つの区間で`running`を読み、どのworkerも数えられていなければ、その区間で`advancing`を立てる (カーネルの`Slot::hold`)。数えられていれば時計は進まない。時計を進め、集め、期限の来た区画の持ち主を起こした後で、worker 0は同じ欄の区間で`advancing`を下ろす (`Slot::free`)。`Advance`のどの出口でも下ろす。worker 0のほかのworkerは、眠りが終わったら、ループが何かをする前に効果`Gate`で時計の門を通る。worker 0の欄の区間でカーネルの門 (`Slot::pass`) を呼び、答えが`Held` (`advancing`が立っている) の間はその欄の条件変数で待つ。起こしも、知らせも、メインのworker自身の`rise`も、眠りの終わりはどれも門を通る。そのため`advancing`が立っている間、ほかのworkerはどれも`Park`と門の間にいて、項目を動かさず、何も集めない。その間に起こしか知らせが眠った形を終え、workerを`running`に数えることはあるが、workerが先に進むのは`advancing`が下りた後である。本物の時計では何も`advancing`を立てず、門を通るworkerもない。wakerが前に鳴っていたdriverの待ちは、何も進めずに戻ることがあり、そのとき判定はやり直すので、判定を何回通るかは定めない。時計を進めた後、worker 0はまず集めるので、自分の期限の来たタイマーと予定のシグナルはその集めで先に満ちる。それから期限の来たほかの区画の持ち主を起こし、それぞれは起こしの後に集めるときに自分のタイマーを外す。そのため予定のシグナルは、同じミリ秒のほかのworkerのタイマーがタスクを再開するより前に満ちる。ほかのworkerが仕事かタスクを動かす間、判定は待ち、時計は進まない。閉じた根は、時計を後のタイマーやシグナルまで進める前にrunを終える。満ちたときに待つタスクのいない予定のシグナルは、聞く者のいなかったシグナルになり、runを止める (「シグナルと監視のスレッド」)。

## シグナルと監視のスレッド

監視のスレッドは、OSのシグナルをそれを待つタスクへ中継し、runの外で止めるビットが立ったときにworkerを起こす。runが監視のスレッドを持つのは、欄が2つ以上あるとき (Nが2以上か、分かれた席) か、時計が仮想の時計でないとき (本物の時計か、渡されたdriverのrun) である。そのため監視のスレッドのないrunは、仮想の時計でworkerが1つの、合わせた席のrunだけである。そのworker 0は、外から止めるビットが届きうる間に眠ることがない (「判定」)。runのスレッドを始める関数 (「runの手順」) は、監視のスレッドを最後に、門の後ろで、塞いで、`eml-monitor`という名前と64 KiBのスタックで始める。始められない監視のスレッドは、始められないworkerと同じく、どの項も動く前にrunを終え、その理由はworker 0に記録する。監視のスレッドが持つのはrunの`Control`、runの状態、呼び鈴だけで、ヒープの語も`Ctx`も持たず、登録表のlockを取らない。

監視のスレッドの待ちは1つである。runの呼び鈴 (`RunConfig::doorbell`) があれば、それが鳴るまで期限なしに待つ。なければ、シグナルのハンドラは誰も起こせないので、刻みの10 msを期限として待つ。どちらの待ちも早く戻ってよく、監視のスレッドは戻るたびに確かめ直す。起きるたびに、まだ中継していない保留のシグナルを取る (`Control::claim_signals`)。あれば、それを1つの`MailItem::Signal`としてrunのmailに積み、すべてのworkerの止める語に`NOTICE`を立て、すべてのworkerを起こす。項を積んでからビットを立てるので、ビットを見たworkerは集める地点で項を見つける。シグナルを届けるのは、集める地点に最初に着いたworkerである。worker 0はjoinを待っているか項の中にいて、mailを取らないことがあるので、起こすのはすべてのworkerである。眠るworkerがなく、どのworkerも集める地点に着かない間は、シグナルは待つ。続いて、止めるビット (`INTERRUPT`、`TERMINATE`、`MEMORY`) が立っていれば、すべてのworkerを起こす (`wake_all`)。眠った形のworkerと`wait_join`で待つworkerは、それで止まりを読む。止めるビットが立っている間は、監視のスレッドの刻みか呼び鈴のたびに、すべてのworkerをまた起こす。それはrunが終わるまで`Park`のwakerとすべてのdriverのwakerを鳴らすが、害はない。runの外で止めるビットを立てる者は、自分では誰も起こさない。呼び鈴のあるrunでは、シグナルのハンドラと同じく、ビットを立てた後に呼び鈴を鳴らす。

OSのシグナルをタスクへ中継するのは、本物の時計のrunだけである。runはそれを、どの項も動く前に1回だけ登録表の`relay`に書く。テストのdriverと渡されたdriverのrunでは、見張りの語は0のままで、OSのシグナルは既定の動きをする。どの集め (「時計」) も、期限の来たタイマーを外す登録表の区間で、待ち手のいるシグナルの種類を見張りの語に写し (`Control::set_watched`)、シグナルのハンドラはその語を読んで、シグナルを保留にするか止めるかを決める。タスクをシグナルの待ちでparkする行は、待ち手を載せる登録表の区間で見張りの語を書き (`Registry::watch`)、その後は集めが語を合わせ続ける。そのため本物の時計では、シグナルを待つタスクは判定にデッドロックを決めさせず (「判定」)、その待ちに期限はない。中継したシグナルは、worker 0..N-1のうちmailを最初に処理したものが届け、保留から下ろす (`Control::settle`)。メインのworkerはmailから中継したシグナルを取らない (「メインのworker」)。届けたシグナルは、その種類を待つすべてのタスクを待ち始めた順に起こす。届けたときに待つタスクのいない種類は、聞く者のいなかったシグナルである。

中継したシグナルは受け箱を取るとき (`Inbox`か集め) に、予定のシグナルはどの集める地点でも届くので、聞く者のいなかったシグナルが止まりになる所は1つである。期限の来たタイマーを外す集めの登録表の区間がそれを読み、集めは失敗する。workerはまず`RunFault::Stopped`を記録し、その後でそのシグナルのビットをすべてのworkerの止める語に立てる (`TERMINATE`、次に`INTERRUPT`)。そのため、ビットに起こされたworkerは、止まりがもう記録されているのを見る。ビットに`INTERRUPT`があれば`Interrupted`、なければ`Terminated`である。ビットは立ったままなので、`eml run`のシグナルのハンドラは、同じ種類の2回目のシグナルでプロセスを終える。そのため、予定のシグナルを残して行き詰まるrunは時計をそのシグナルまで進め、それを待つタスクがいなければその止まりで終わる。閉じた根は、時計がシグナルに届く前にrunを終える (「根」)。

監視のスレッドを持つrunは、そのrunのどの道でも、監視のスレッドを止めるときに見張りの語に0を書き、保留のシグナルを取る (`Control::take_pending`)。呼ぶスレッドがほかのすべてのworkerのスレッドをjoinした後か、監視のスレッドをjoinする前にrunが終わるときである。だから最後の集める地点の後に保留になったシグナルは、runが終わることで消費する。その後で監視のスレッドを止め (止める旗を立て、呼び鈴を鳴らし、スレッドをunparkする)、joinする。監視のスレッドのないrunは何も中継しない。その見張りの語はいつも0で、シグナルの語には触れない。監視のスレッドのpanicと、その門の待ちのpanicは、worker 0にrunのpanicとして記録し、監視のスレッドはその後ですべてのworkerを起こす。worker 0は次の手順で、`wait_join`で待っていればそのjoinが戻った後で、ループを出て、runは終わる。

## プールの仕事

プールの仕事は、エンジンの行がdriverのブロックする呼び出しのプールで走らせるRustの処理である。仕事は入力を持ち、結果を値で返すので、その記録はヒープの語を持たない。例外は留めを通して持つヒープの記憶で、仕事は、受け付けるworkerが受け付けの前にページを留めた大きい物体を、ほかの誰も書かず、仕事が書くならほかの誰も読まない限り、読み書きしてよい。runの終わりに見捨てた仕事は、プールのスレッドで走り続ける。保留には数えず、runはそのためにdriverを残さず、呼ぶ側はヒープを落としてよい。留めたページは、仕事が留めを落とすまで確保したままだからである ([オブジェクトモデル](object-model.md)の「ページの留め」)。走らなかった仕事は、落ちる所で留めとともに落ちる。取り消しの地点で登録表のlockの下に落ちるときも同じである。留めを落とすことが取るのは留めの表のlockだけで、それはほかのlockを取らない。

`pool::submit`は、タスクのセル、仕事の出どころ (`JobSource`)、閉包`FnOnce() -> T + Send + 'static`を受け取る。呼ぶworkerが自分のhostで、まだdriverを持たなければ、それを作る。閉包をworkerのhost (`WorkerCore::host`) の`Op::Job`の記録として受け付け、記録のtokenを返す。受け付けは取り消しの地点で、タスクを取り消すなら、仕事を走らせずに落とし、記録は取り消しで終わる。本物の時計では、仕事はhostのdriverのプールのスレッドで走る。仮想の時計ではdriverが待つときにworker 0で走り、渡されたdriverのrunではそのdriverが走らせるときに走る。仕事がdriverにある間は、判定の`Registry`がそれを進行中の操作として読むので、判定はそれを待ち、デッドロックと決めない (「判定」)。

仕事は、それを走らせるスレッドで`catch_unwind`の下で走るので、答えはいつも`Result<T, String>`で、中身は値かpanicの文言である。文言は、payloadが`&str`か`String`なら`a job panicked: {payload}`、ほかなら`a job panicked`である。payloadは自分のcatchの下で落とす。panicはその操作だけを失敗させ、runは続く。

`pool::take`は記録を放し、記録の出どころが行のものであること、起こしが`Woke`か`Cancelled`であること、答えが行の型を持つことを、この順に確かめる。外れればそれぞれ内部の誤り`an op is taken by another function`、`an op is taken with another wake`、`an op completes with another kind of result`である。返すのは`Answer::Woke(T)`、`Answer::Failed(e)` (driverが仕事を走らせられなかったか、仕事がpanicした。panicの種類は`Other`)、`Answer::Cancelled`のどれかである。取り消しは、仕事を待つタスクの待ちを外さない。タスクは仕事が終わった後に`Cancelled`で再開し、取り出しは値をタスクのworkerで落とす。

stdの包みは、プールの仕事を手で書く3つ組で待つ。`let (w, op) = Async.io_wait (submit_x a1 … an)`に`take_x op w`が続く。どちらの行も`pub`でない。受け付けの行は記録の番号 (`std.Async.OpId`) を返し、`Unr`の物体の引数を借り、`Lin`の`Foreign`の引数を消費する。取り出しの行は`[Int, Enum]` (tokenと`Wake`) を受ける。どちらの行も`Effectful`である。複数の受け付けの行が、1つの取り出しの行と`JobSource`を共有してよい。`std.Tls`の`submit_client`と`submit_push`は`take_conn`を共有する。受け付けの呼び出しは`Async.io_wait`のじかの引数で、間に何も置かない。仕事は`io_wait`だけで待ち、`io_wait_until`では待たない。driverは仕事を止められず、期限は呼び手のスコープのもので、仕事が終わってから届くためである。

- 受け付けの行は、消費した`Lin`の`Foreign`の引数を、それぞれ`Heap::foreign_take`で箱から移し出し、`decref`で箱を放す (移した後の箱の破棄処理は何もしない。[オブジェクトモデル](object-model.md)の「核の操作」)。`Unr`の入力 (`Bytes`と`String`の中身、スカラー) を写し、それらの持った値だけを捕まえる`move`の閉包を作って、仕事の出どころとともに`pool::submit`に渡す。閉包の制約`FnOnce() -> T + Send + 'static`が、`Ctx`、タスク、スケジューラ、登録表を仕事から締め出す
- 取り出しの行は、`Woke(T)`の`T`を今のタスクのヒープのemlの値にする。`Foreign`の値は`alloc_foreign(_, true)`で作る新しい箱に、バイト列と文字列は新しい物体にし、スカラーはそのまま語にする。値が複数なら組で返す ([Core IR](core-ir.md)の「組を返すextern」)。`Cancelled`なら、種類`Cancelled`、文言`task was cancelled`のIOの失敗を起こす。`Failed(e)`なら、種類を`e`から決め、文言を`{prefix}: {e}`にしたIOの失敗を起こす。prefixは行ごとに決めた固定の文字列である。どちらも`Effectful`の行の失敗として起こし ([ネイティブの実行系](native.md)の「externの失敗」)、値は返さない。仕事が`T`の中で返す失敗はその行のもので、行が決めた種類と文言を持つ
- 取り出しは、今のworkerの上で箱を作り直す。操作か仕事を待っているタスクはworkerを替えないので、取り出しは受け付けたworkerの上で動き、移した値がヒープをまたぐことはない。そうしたタスクを動かす変更は、同じ変更で、箱を記録のworker IDの下で作り、物体に印を付けるように取り出しを変えなければならない

各時点の`T`のある所と、起きることは次のとおりである。

| 時点 | `T`のある所 | 起きること |
|---|---|---|
| 受け付けの行で移した後 | 閉包 | 箱は`decref`で放され、破棄処理は走らない |
| 受け付けで取り消された (`Registry::point`) | `cells::submit`が落とす閉包 | `T`は受け付けたworkerの上で落ちる。記録は取り消しで終わり、取り出しが`Cancelled`のIOの失敗を起こす |
| 仕事が走る間に、タスクが取り消されたか、スコープが失敗した | プールのスレッド | 仕事は最後まで走り、答えは記録に置かれる。タスクは`Cancelled`で再開し、取り出しが持ち主のworkerで`T`を落として、`Cancelled`のIOの失敗を起こす |
| `Woke`で値がある | 記録の答え | 取り出しが箱を戻し、持ち主のヒープに物体を作り直す |
| `Woke`で誤り (driverが仕事を走らせられなかったか、panicを捕まえた) | どこにもない (プールのスレッドで巻き戻しが落とした) | 取り出しがIOの失敗を起こす |
| 終わった記録を残してrunが終わる (`exit`か誤り) | 記録 | runは片付けないので、登録表を落とすスレッドで、`T`は記録と一緒に落ちる。ヒープの物体は、ヒープと一緒に捨てる |
| 静止で、予算を過ぎてまだ列にある仕事 | 閉包 | 静止するworkerのスレッドで、走らずに落ちる |
| 静止で、予算を過ぎてまだ走っている仕事 (見捨てる) | プールのスレッド | 答えは、届いたときにdriverのスレッドが捨てるか、driverを落とすときに受け箱と一緒に捨てるか、捨てずにプロセスが終わる。runはほかと同じく終わり、呼ぶ側はヒープを落としてよい。ヒープは`T`のどの部分も持たない |
| 仮想の時計で、列に仕事を残してrunが終わる | テストのdriverの`quiesce` | 仕事はその場で走り、結果はworker 0で落ちる |

runは、panicが出てはならない所で、走らなかった仕事と答えを落とす。走らなかった仕事は、受け付けの取り消しの地点で登録表のlockの下か、driverの静止で落ちる。答えは、取り消された取り出し、成功したrunの片付け、ほかのrunで登録表を落とすとき、driverを落とした後に答えが届いたプールのスレッドで落ちる。そのため`pool::submit`は、閉包と答えを、落とすことがcatchの下で動き、panicのpayloadを忘れる包みに入れる。仕事の閉包が持つものか値の`Drop`のpanicは、登録表のlockからも、`sequence::run`からも、`Park`のフレームからも出ない。閉包と値は、留めた範囲のほかは自分の記憶を持ち、driverに何も貸さないので、どのスレッドでいつ落としても`cells`のC4を守る。その`Drop`は、runが終わった後も含めて、どのスレッドで走っても正しくなければならない (`pool::submit`の`# Safety`)。1つ目のpanicが巻き戻す間の2つ目のpanicはプロセスを中止するので (Rustの規則)、出ないと言えるのは1つのpanicである。仕事、答え、runの共有の状態の`Drop`のpanicは、起きた所で捕まえ、どこにも記録しない。共有の状態を落とす前に終わり方は確定し、どの`Retired`もできていて、そこで落とすものはもう誰のものでもなく、記憶を貸していないので、呼ぶ側がすることは何も変わらないからである。

runの終わりに、どのworkerもrunの仕事の予算で自分のdriverを静止させる (「runの終わり」)。予算を過ぎてまだ列にある仕事は、静止するworkerのスレッドで走らずに落ち、まだ走っている仕事は見捨てる。見捨てた仕事は保留に数えないので、runはほかと同じく終わり、その答えは後でプールのスレッドかdriverとともに落ちる。仮想の時計のdriverは、静止で列のどの仕事も最後まで走らせ、答えを落とす。

## 操作の予算

タスクの項は操作の予算を持つ。ループは`Item::Entry`を開くときに、workerの方針から予算を引く (`Policy::budget`)。ほかの項の予算は切れない。`InOrder`の予算は切れず、`Seeded`は`1 + r % 128`を引く。`r`はworkerの擬似乱数の列の次の値である。`WorkerCore::spend`は予算から操作を1つ使い、予算が切れていれば真を返す。そのときエントリは譲るべきである。切れた予算は、次の項が開くまで切れたままである。128より短い予算が切れると、`Counts.reorders`に1つ数え、128以上の予算は切れても数えない。予算は`NonZeroU32`なので、切れた予算で開くエントリはない。スケジューラはエントリの中で何も切り替えない。予算が切れたときにエントリが何をするかは、エンジンが決める。ネイティブのコードで予算を使う行と、その答えを読む行は、[ネイティブの実行系](native.md)の「タスク」にある。

予算を使う行は、登録表のセルかchannelを読み書きするエントリの行のうち、`std.Atomic`の4つの行を除いたものである。どの行も`spend`を1回呼ぶ。アトミックな操作は切り替える地点ではない。アトミックな行は譲れないので、そこで予算を使っても次に譲る位置が動くだけである。また、速いコードはアトミックな操作をインラインで行い、そこでは予算を使えないので、使えば速いコードと検査のコードが1つのseedの下で違うスケジュールで動く。予算を使う行は、workerのdriverを借りる (`WorkerCore::own_driver`) 前に予算を使う。`spend`は`&mut self`を取り、借用は`&self`を持つので、行はdriverを持つ間は予算を使えない。

この予算は、`cells`がタスクのセルに持つ操作の予算 ([標準ライブラリ](stdlib.md)の「操作の予算」) とは別で、`spend`はそちらに触れない。

そのため`Seeded`の下で、ネイティブのコードの項がseedのために譲るのは、予算を使う行で項の予算が切れ、stdがその答えを譲りに変えるときだけである (`check_cancelled`の`AsyncSpendBudget`と、`std.Chan`の`send`と`recv`の予約の行)。その再開はタスクの予算を戻すので、seedの下では、タスクの予算が切れる位置と`RunStats.parks`がseedで変わる (「`RunStats`」)。`AsyncOpReady`は、項の予算が切れても答えを`FAST_YIELD`に変えない。`cells`の`op_ready`は、答えを決める区間で待ちを数えるか譲る印を立てるので、行が答えだけを変えると、`cells`の数える待ちと食い違うためである。だからseedの下でも、操作の待ちの速い道は項の予算では譲らない。

## `std.Atomic`の数の表

`counters.rs`は`std.Atomic.Counter`の表を持つ。プロセスに1つの`static`の表で、どのrunとREPLの入力よりも長く生き、`Counter`を空けない。欄は`AtomicI64`で、`64 << b`個の欄を持つ26個の塊にある。塊は最初に要るときに1回だけ作り、動かさないので、欄の番地はプロセスが生きる間ずっと正しい。`Counter`は欄への参照を持ち、ネイティブのコードではその語は欄の番地である。

`Counter`を作る関数は2つだけである。`counters::new(n)`は新しい欄に`n`を置く。表が満ちていれば内部の誤り`the counter table is full`である。`counters::find(word)`は、`new`が渡した語の`Counter`を返す。0、欄の頭を指さない塊の中の番地、どの`new`もまだ添字を取っていない欄の番地、どの塊にもない番地には`None`を返す。`new`がまだ終わっていない欄は見つかることがあるが、それはメモリの上で安全である。`add_and_load`、`load`、`store`は`SeqCst`のアトミックな操作である。`add_and_load`は64ビットで巻き戻り、足した後の値を返す。moduleは`unsafe`を持たない。

ネイティブの速いコードは、`find`を通らずに語を欄の番地として読み書きする。命令はCraneliftのアトミックな命令で、逐次一貫なので、表の`SeqCst`の操作と同じ順序に並ぶ。語が`new`の返したものであることは、LIRの前提である ([LIR](lir.md)の「実行の前提」)。エントリは、どちらのモードでも`find`で語を探し、見つからなければ内部の誤りにする ([ネイティブの実行系](native.md)の「行の下ろし方」)。

## メインのworker

分かれた席のrun (`Seat::Separate`) は、その`Control`のNより1つ多いworker、メインのworkerを持つ。メインのworkerは呼ぶスレッドで動き、その欄と止める語は、worker 0..N-1の後のN番目である (`Place::Main`)。worker 0はrunが始めるスレッドで動き、合わせた席と同じく`main`、根、判定、ENDを持つ。メインのworkerは固定したタスクだけを動かす。`WorkerCore::next_owner(true)`はメインのworkerを名指し、それは合わせた席のrunではworker 0である。`WorkerCore::next_owner(false)`はworker 1..N-1の次のものを順に名指し、runにほかのworkerがなければworker 0を名指す。呼ぶたびに順番が進むので、タスクを始めるときに1回だけ呼ぶ。メインのworkerを名指すことはない。メインのworkerは一覧から仕事を取らず、mailはそれに中継するシグナルを渡さない。

メインのworkerのループは、席`Main`での「workerのループ」のループである。根は初めから`Open`である。止まりのほか、どの源も見た後で準備のできた列が空のときにも戻り、メインのworkerはそこでparkする。ループはこの戻りをまたいで事実を持ち、次の呼び出しは同じ状態から続く。

メインのworkerは、worker 1..N-1と同じように眠る。そのpark (カーネルの入口`MainPark`) は自分の欄の`Park`の区間で、`running`を減らす前に`owed`を上げる。parkで`running`を0にしたら、worker 0を起こす (`WakeZero`)。眠りの集合には入らず、一覧を走査しない。その`Sleep`は`Park`の待ちである。

## メインのworkerの待ち

runは、runのどのスレッドも始まる前に呼ぶスレッドで、`RunConfig::main_park`のfactoryを1回呼ぶか`DefaultPark`を作り、そのときにwakerを読む。`Park`は、メインのworkerのループの後に呼ぶスレッドで落とす。factoryか`Park::waker`がpanicしたら、runは何も始めず、`RunFault::Park("the park could not be made")`で終わる。factory、waker、wakerがpanicした`Park`を落とすことは、それぞれ自分のcatchの下で動くので、落とすときにもpanicする`Park`でもプロセスは中止しない。runは、`sequence::run`が戻る前にwakerへの最後の参照をcatchの下で落とす。そこでのpanicは、止まりがまだ記録されていなければ`RunFault::Park("the park panicked when dropped")`として記録する。`Park`を落とすときのpanicは、どの道でも捕まえる。メインのworkerのループの後では、ループ自身のpanicがあればその後に、`RunFault::Park("the park panicked when dropped")`として記録する。ループが動かなかった所 (factoryが`run`を呼ばなかったか、スレッドを始められなかった) では、止まりがもう記録されていて、落とすときのpanicは何も足さない。

メインのworkerのループは、待ちと番を繰り返す。番はループが戻るまでそれを動かし、その後でparkする。parkが静かでなかったらループをまた動かし、そうでなければメインのworkerは眠っていて、待つ。最初の待ちはループの最初の手順より前にあるので、どの固定したタスクが動くよりも前に`Park`が制御を持つ。メインのworkerは起きたまま`running`に数えられてそこに入り、先にwakerを鳴らす。最初の待ちが`run`を呼ぶか戻るまで、メインのworkerは`running`に数えられているので、判定と仮想の時計は`Park`を待つ。

待ちは、`Park::wait(timeout, pending)`の1回の呼び出しである。`timeout`は、`Pending::run`が返す`Wait`と同じ上限である。

- `Pending::run`は、メインのworkerが起きていればその番を動かす。`Park`が呼ぶ`run`は、メインのworkerがdriverを持てば、まず待たずに1回driverに問う (期限が今以前の`wait`)。driverから完了は取らず、集めるのは、`running`に数えられた後の番の`Look`である。この問いは源に残った起こしも取る。メインのworkerを起こすとdriverのwakerも鳴るので、取らなければ源は読めるままになり、源を見張る`Park`は`run`を呼び続ける。メインのworkerがまた眠ったら、下に書く上限を運ぶ`Wait`を、ループが終わったら`Stopping`を返す。`Stopping`は待ちが終わるまで続く。`Stopping`の後、その待ちのどの`run`も、どのビルドでも`Guard`に尋ねずにすぐ`Stopping`と答えるので、呼び続ける`Park`は終わりを遅らせるだけである。`Guard`が`run`を通すのは待ちの中からだけで、`run`の中からは通さない。通さないときは`Busy`を返す
- `Pending::default_wait`は、メインのworkerがdriverを持てばその中で自分の区画のいちばん早い期限まで (期限がなければ期限なしに)、持たなければ眠った形が終わるまで欄の条件変数で待つ。完了と期限の来たタイマーは、待ちの後に眠りを終えたメインのworkerの番が集める
- `Pending::io`は、メインのworkerのdriverのOSの源を返す。driverを作る前、仮想の時計、Windowsでは`None`である
- `Pending::set_holds`は`holds`を書き、下ろすとworker 0を起こす (「ゲート」)。`Pending::poke`と`Pending::release_gate`は「ゲート」が定める

メインのworkerがdriverを持ち、自分の区画に期限があるとき、`Pending::run`が返す`Wait`と`Park::wait`の`timeout`はその期限までの残りを運ぶ。driverがOSの源を持たずに保留の操作を持つときは、高々10 msを運ぶ。そのため、自分で`run`を呼ぶ`Park`も、`timeout`まで待って戻るだけの`Park`も、そのタイマーを拾い、OSの源のないdriverではその完了も拾う。OSの源を持つdriverでは、戻るだけの`Park`は源を見張らないので、メインのworkerが完了を拾うのは、wakerが鳴るか期限が過ぎて`Park`が次に戻ったときである。

待ちの後と`run`の中で、メインのworkerは`running`に数えられる前に自分のdriverの完了を集めない。集めることは登録表の操作を下げ、判定は`running`を登録表より先に読むので、眠った形のまま集めたメインのworkerは、タスクが準備できている間にworker 0にデッドロックを決めさせうるからである。そのためメインのworkerは、driverに出した操作があるときも、ほかの起きる理由と同じく眠った形を終え、その番のループが`Look`でそれを集める。何も準備ができなければ、メインのworkerは番の後にまたparkする。待ちの後と`run`の中で、メインのworkerが起きているのは、眠った形にないときか、何かが起こしたか、受け箱に知らせがあるか、止まりの途中か、準備のできた列が空でないか、driverに出した操作があるか、自分の区画のタイマーの期限が来ているときである。そのときは欄の1つの区間 (カーネルの`Slot::rise`) で、まだ眠った形なら形を終えて自分を`running`に数え、`woken`を下ろし、空きの手順は`Work`に進む。そうでなければ眠りのままで、`Park`をまた待つ。シェルはメインのworkerが眠っているかを覚えず、待ちの後と`run`の中でいつもこの区間を読む。もう眠りを終えたメインのworker (位置`Work`) には、カーネルは何も変えずに`Awake`と答え、ほかの位置からの呼び出しは誤用である。仮想の時計では、この区間が眠りを終えた後、カーネルは`Work`の前に効果`Gate`を求め、メインのworkerは時計の門を通る (「時計」)。区間の前に読むもの (準備のできた列、driver、自分のタイマー) は、起きるかどうかを決めるだけである。準備のできた列が空でなくなるのは`poke`がメインのworkerのタスクを起こした後だけで、`poke`はすぐに同じ区間を読む。

メインのworkerの眠った形を終えるどの起こしも、区間の後で欄の条件変数と`Park`のwakerを鳴らし、メインのworkerがdriverを持てばそのwakerも鳴らす (「I/Oの受け持ち」)。そのため、wakerを待つ`Park`は、parkの区間の後で待ちの前に来た起こしを逃さない。wakerはスケジューラのlockを取らず、待たない。鳴らしたときのwakerのpanicは鳴らした所で捕まえ、メインのworkerに`RunFault::Park("the park's waker panicked")`として記録する。鳴らしたworkerはそのまま進む。メインのworkerのループは記録の後、`Park`が戻るか`run`を呼んだときに出る。driverのwakerと同じく、この記録だけを持つrunは成功ではない。そのwakerだけを待つ`Park`はこの鳴らしでは起きず、runはそれが自分で戻るまで待つ。`Park`を落とした後も、`sequence::run`が戻るまではwakerが鳴らされることがあり、そのときの鳴らしは何もしない。

`Park`の待ちが返す誤りとその中のpanicは、`RunFault::Park`とその文 (panicでは`"the park panicked"`) でループを終える。`Park::wait`の失敗は、その待ちの`run`が`Stopping`と答えた後でも記録し、最初に記録した止まりが勝つ。`Pending`のメソッドはどれも、失敗の記録も含めて仕事をcatchの下で行う。捕まえたpanicはworkerのpanicとして記録し、同じ待ちの後の`run`の呼び出しは`Stopping`を返す。そのため、`Park`のフレームを越えるpanicはない。どのworkerも`Work`からループを出るので (「眠りと起こし」)、待ちの後にループを出るメインのworkerがまだ眠っていれば、準備ができていなくても先に同じ区間 (`Slot::rise`) で眠りを終え、仮想の時計では時計の門を通る。`Pending`のメソッドの失敗と`Park`の待ちの失敗がそれにあたる。番の中で普通に終わったループでは、メインのworkerは眠っておらず、その区間は`Awake`と答える。手順の途中のpanicや、記録したカーネルの拒否や空きの誤りでループが終わったときは、位置が`Work`にないことがあり、区間は誤用と答える。その記録は先の記録に負けるので、runの結果は変わらない。メインのworkerが待ちの中にいて`run`の中にいない間、phaseは`Park`である (「フック」)。

`park.rs`のdoc commentが述べる約束とこの節が違う所 (driverに出した操作があるまま`Park`が戻ると、メインのworkerがdriverを見ることと、`poke`の後に`Park`が`run`を呼ぶか戻ること) では、この節がこのスケジューラの規則である。

## ゲート

ゲートは、旗と高々1つの待ち手を持つ登録表のセルである。`WorkerCore::open_gate`はゲートを開いてその番号を返し、`WorkerCore::release_gate`はそれを放す。もう放したゲートはそのままにし、タスクが待つゲートを放すのは、runを止める内部の誤りである。`Pending::poke(gate)`は、ゲートで待つタスクを`Woke`で起こし、待つタスクがなければ旗を立てる。放したゲートはそのままにする。起こしたタスクがメインのworkerのものなら準備のできた列に積み、ほかのworkerのものなら持ち主に送る。メインのworkerのタスクを起こす`poke`は、同じ呼び出しの中でメインのworkerの眠った形を終え、wakerを鳴らさない。`poke`が終えた眠りは、その`poke`の呼び出しの中で時計の門を通る (「時計」)。ゲートを満たすこととその知らせは外からの出来事なので、`advancing`が立っている間にも起こりうる。そのため`Park`は、`poke`の後、同じ待ちの中で`run`を呼ぶか戻る。`poke`の後でwakerを待つ`Park`は、起こすもののないままメインのworkerを`running`に数えたままにし、判定と仮想の時計はそれを待つ。`Pending::release_gate`は`WorkerCore::release_gate`と同じことをする。どちらの誤りもメインのworkerに記録し、その待ちの後の`run`の呼び出しは`Stopping`を返す。

`holds`は、GUIのように`Park`にrunの外の待ちがあることを表すrunの旗である。ゲートで待つタスクは判定のどの事実にも数えないので、`holds`が判定にデッドロックを決めさせない (「判定」)。判定の`Own`は`running`と`owed`の後にそれを読み、それへのどのアクセスも`SeqCst`である (「証明すること」)。`Pending::set_holds`と`WorkerCore::swap_holds`がそれを書く。`swap_holds`は、真から下ろすとき、worker 0の欄の同じ区間でworker 0を起こす (カーネルの`Slot::lower_holds`) ので、それを待っていた判定はそれを読み直す。立てても誰も起こさない。`Counts.holds_raised`と`Counts.holds_lowered`は、`holds`を偽から真にした書き込みと、真から偽にした書き込みを数える。`WorkerCore::holds`はそれを読み、`WorkerCore::wake(k)`は、受け渡しの起こしと同じく、worker `k`をその欄の1つの区間で起こす。

## runの手順

`sequence::run`は、runのただ1つの手順である。`drive`を呼ぶのはmodule `sequence`の中だけで、このmoduleには`sequence::run`を通してだけ届く。`sequence::run`はただ1つの`Control::clear_end`を持つ。エンジンは、自分のworkerのfactory (`Workers`) と`Start`を渡してこれを呼ぶ。`Start`は、runのすべての`Ctx`の所有者の表、host、`RunConfig`で、`RunConfig`の`control`がrunの`Control`であり、workerの数Nはその`Control`のものである。合わせた席では呼ぶスレッドがworker 0である。分かれた席では呼ぶスレッドがメインのworkerで、worker 0はrunが始めるスレッドで動く (「メインのworker」)。worker 1..N-1は、runが始めるスレッドで動く。`Control::end_run`を呼ぶのはrun自身の手順だけである。runの間にほかのrunかスレッドがrunの`Control`を使うと、止まり、終了コード、`NOTICE`が狂い、外から立てたENDは、どのworkerもコードの中でそれに当たらなければ、runを`Internal("a run was ended from outside")`で終わらせる (「runの終わり」)。それを避けるのは呼ぶ側の振る舞いの務めで、スケジューラのどの`unsafe`の操作も`Control`から読んだ値では守らないので、`sequence::run`の安全の約束には入らない ([LIR](lir.md)の「エンジンの約束」のR-1)。

`Start.session`が`Some(Carried)`のrunは、セッションを続けるrunである。`Carried`は、runの時間の基準 (`RunClock`) と、登録表の添字ごとに次に出すgenerationを持つ。セッションの最初のrunには`Carried::new(config)`を渡す。`config.clock`で始めた時計と、空のgenerationである。セッションのrunは`config.clock`を読まずに`Carried`の時計で動き、`eml_runtime`もそのrunのdriverの種類を`Carried`の基準から読む。登録表は`Registry::new`でそのgenerationから始まる ([タスク](tasks.md)の「セルと登録表」)。worker 0のfactoryは、呼ぶスレッドがセッションのために`Ctx::new`で作った`Ctx`か、セッションの前のrunが返した`Ctx`をそのまま使ってよく、その`Ctx`もほかの`Ctx`と同じく`Retired`で返す。そのとき`Start.owners`は、その`Ctx`のヒープの表で、その`Ctx`はrunの`config.control`の上に作ったものである (「信頼の一覧」のSM-9)。

セッションのrunは、合わせた席でworkerを1つだけ持ち、driverを渡さない。ほかの数のworkerか分かれた席では、`sequence::run`は何も始めず、`Internal("a session run has one worker")`を返す。ほかのworkerを持つrunの後では、生き残るヒープの物体がほかのworkerのページにありうるので、後の`Ctx::recover`がそのページを読むことになるからである。driverを渡すと、同じく何も始めず、`Internal("a session run makes its own driver")`を返す。渡されたdriverは自分の時間の基準を持つが、セッションの時間の基準は`Carried`にあるからである。渡されたdriverを持つほかのrunも、合わせた席でworkerを1つ持つ (「I/Oの受け持ち」)。

workerの数Nは1以上`eml_heap::MAX_WORKERS`(1024)以下である。そうでなければ、`sequence::run`は何も始めず、`Internal("a run has from 1 to 1024 workers")`を返す。共有のrcの境目の幅は、1つの数を同時に動かすスレッドが`MAX_WORKERS + 1`個までのときにだけ足り、そのスレッドはrunのworkerと分かれた席のメインのworkerだからである([オブジェクトモデル](object-model.md)の「上限」)。カーネルの`waiting`は眠るworkerと探すworkerを32ビットずつで数えるが、この上限の下では欄の数がそれに収まる。

セッションのrunの`Outcome.carried`は、そのrunの時計と、すべてのスレッドをjoinした後で登録表を落とす直前に読んだ`Registry::next_generations`を持つ。断ったrunでは、渡された`Carried`そのものである。ほかのrunでは`None`である。呼ぶ側は、失敗したrunか断られたrunの後も、返った`Carried`を次のrunに渡す。時計を続けるのでセッションの時刻は戻らず、generationを続けるので前のrunの`Scope`と`Chan a`の値は後のrunのセルを指さない。止まったrunの後、呼ぶ側は、次のrunに渡す前に`Ctx`を回復するか落とす。worker 0で`Halt::Panicked`があった後と、どれかの`driver_kept`が真のrunの後の`Ctx`は、呼ぶ側が落とさず、たどらず、回復せずに漏らす (「信頼の一覧」のSM-9)。

1. `Workers::stack`が、runが始める各スレッドのスタックの大きさを、どのスレッドも始まる前に呼ぶスレッドで返す。分かれた席のrunでは、次に`Park`を作る (「メインのworkerの待ち」)。その後で`Control::begin_run`がrunの終わりの欄を開く
2. 呼ぶスレッドは、`eml_io`の`thread_scope`の中でrunのスレッドを始める。workerのスレッドはどれも`eml-worker-k`というOSのスレッドの名前を持ち、スタックの大きさがあれば、その大きさの予約の上で始まる ([ネイティブの実行系](native.md)の「安全点」)。scopeが返すハンドルは、スレッドを始めたスレッドがjoinし、scopeは、戻る前に始めたすべてのスレッドをjoinする。SIGINTとSIGTERMはworker 0に届く。合わせた席では呼ぶスレッドがworker 0で、worker 1..N-1を塞ぐ印を付けて始める。印の付いたスレッドは、本体が動く前に自分で2つのシグナルを塞ぐ。分かれた席では、呼ぶスレッドはまずworker 0を塞がずに始めるので、worker 0は呼ぶスレッドの塞ぎを受け継ぐ。その後で呼ぶスレッドは自分で2つのシグナルを塞ぎ (`driver::mask_calling_thread`)、そのguardは`sequence::run`が戻るときに前の塞ぎに戻す。worker 1..N-1は塞いで始める。runが監視のスレッドを持てば、呼ぶスレッドは最後にそれを塞いで始める (「シグナルと監視のスレッド」)。各スレッドは、すべてのスレッドを始めるまで門で待つ。始められないスレッドがあると、runはそのworkerに`Spawn(...)`を記録し、「始めない」で門を開き、始めたスレッドをjoinし、どのfactoryも動かないまま`finish`がrunを終える
3. 各workerのスレッドは、`Workers::policy`が返す方針でそのworkerの`WorkerCore`を作り、runのcallbackと`Env`を渡して`Workers::on_worker`を呼ぶ。`Env`は核とrunの共有の部分を渡す。factoryは、runの所有者の表の上に`Ctx::for_worker`で`Ctx`を作り (セッションのrunのworker 0は、セッションのために作った`Ctx`か前のrunが返した`Ctx`を使ってよい)、自分の`Exec`を組み、それへのポインタでcallbackを1回呼び、核をそのスレッドで落とし、`Ctx`を切り離して持つ`Retired`を返す
4. callbackはまず、すべてのworkerが着くか、callbackを呼ばずに去るまで、始まりの柵で待つ。だから、すべての`Ctx`ができる前に動く項はない。その後でループを動かす。workerのループが戻ったときが、理由によらず、runを終わらせる出来事である。callbackはpanicを記録し、方針に`Point::Shell(ShellPoint::Leave)`を知らせ、`Control::end_run`がすべての止める語にENDを立てる。それからworkerは、すべての欄を終えてすべてのworkerを起こし、自分を`running`から抜く。記録と知らせはそれぞれ自分のcatchの下で動き、ENDはその後で立てるので、どちらがpanicしてもENDは立つ。柵の待ちがpanicしたら、それはそのworkerのpanicとして記録し、まだ数えていなかったworkerは去ったものとして数えるので、ほかのworkerが柵で待ち続けることはない。callbackを呼ばずに戻ったfactoryも同じ出来事で、`Internal("a worker left without running")`として記録し、柵で数える。その後のことは「runの終わり」が定める
5. 呼ぶスレッドのcallbackは、ループが終わった後に、ほかのすべてのスレッドを始めた順に (分かれた席ではworker 0、次にworker 1..N-1) joinし、その後で監視のスレッドを止めてjoinし (「シグナルと監視のスレッド」)、`finish`がrunを確定させる (「runの終わり」)。最初に記録した止まりが勝ち、終了コードは`Control::exit_code`である。その後で`Control::clear_end`がENDを下ろす。確定がpanicしてもENDは下りる。確定は自分のcatchの下で動き、`clear_end`はcatchが何を返してもその後で動くからである。呼ぶスレッドのcallbackが動かなかったときは、runを終わらせる出来事、join、`finish`は、factoryが戻った後に`sequence::run`から動く
6. `sequence::run`は`Outcome { stop, exit, counts, retired, carried }`を返す。`counts`は、runがworker 1..N-1のために始めたスレッドの数 (`workers`。分かれた席のworker 0のスレッドは数えない) と、始めたworkerとは別のworkerに置いたタスクの数 (`placed_tasks`)、ほかのworkerの一覧から取った仕事の数 (`claims`)、条件変数で待った`wait_join`の呼び出しの数 (`join_waits`)、頭でない項の選びの数と128より短い予算が切れた数 (エントリごとに1回) の和 (`reorders`)、runが始めた固定したタスクの数 (`pinned_tasks`)、`holds`を立てた数と下ろした数 (`holds_raised`、`holds_lowered`) と、登録表が数えたタスクの仕事の、runの終わりの値 (`tasks`。`cells::TaskStats`。片付けるrunでは片付けの後の値で、片付けが放したchannelを`channels_swept`に数える) である。`Finished`は、このうち`claims`、`join_waits`、`reorders`のために同じ名前の欄を持つ。`retired`は、factoryを動かしたすべてのworkerの`Retired`をその場所とともに欄の順に持ち、worker 0のものが先で、メインのworkerのものが最後である。`carried`は、セッションのrunが次のrunに渡すものである

runの登録表 (`cells::Shared`) とそのmailは、runの中にある。登録表を片付けるのは成功したrunだけである (「runの終わり」)。runが終わると、登録表とすべての`WorkerCore`を落とし、それらにまだ残る語には触れない。

記録するのは`Stopped { worker, cause }`である。`cause`は、エンジンの`enter`が`Halt` (`Stopped`か`Panicked`) を返したときは`Cause::Halt`で、誤りはそのworkerの`Retired`にある。スケジューラ自身の理由のときは`Cause::Fault(RunFault)`である。最初に書いたものが勝つ。

実行の関数は`eml_jit::execute(program: &eml_lir::Trusted, linked: &Linked, config: &RunConfig, host: HostRef, options: Options) -> Result<Finished, RuntimeError>`である。新しい`NativeMachine`にプログラムを読み込み、エントリを実行する ([ネイティブの実行系](native.md)の「実行の始めと終わり」)。`linked`は、`eml_clink`がプログラムのCの関数をつないだ結果である ([ネイティブの実行系](native.md)の「Cの関数の呼び出し」)。`RunConfig`は、コンパイルモード (`mode`) と、実行を止める情報 (`control: Arc<Control>`) と、スケジュールの方針 (`sched: Sched`。「フック」) と、タイマーが使う時計 (`clock: Clock`。[I/O](io.md)の「時計とdriver」) を持つ。`RunConfig`は`RunConfig::new(clock)`で時計を渡して作り、`Default`は持たない。時計は`eml_io::Clock`で、runの時間の基準`RunClock`は、`RunClock::start(clock)`が作る`RunClock::Made(clock.start())`である。基準が本物の時計か仮想の時計かは`Timebase::is_virtual`だけが答え、`RunClock::kind`はそれを読むだけで、`eml_sched`はこの種類をどこにも持たない。渡されたdriverのrunの基準は`RunClock::Injected`で、driverを運ばない ([I/O](io.md)の「時計とdriver」)。`file_root`はHostが持つので、`RunConfig`は持たない。実行時エラーの型は1つだけなので、`RuntimeError`と呼ぶ。誤りの種類は`RunFault`と呼ぶ。`Fault`にすると、包んでいる`eml_heap::Fault`と名前がぶつかるためである。

- 1つの`Control`は1回の実行に使う。止める理由のビットは`Control::clear`でしか下りないので、使い回すと、前の実行で立ったビットで次の実行がすぐ止まるためである。終わりの欄 (`exit`の終了コード) と`NOTICE`は、runの始めに`Control::begin_run`が開いて下ろすので、使い回しの妨げにならない (「誤り、止めること、終わり」)。`RunConfig`を`clone`すると`Control`を共有するので、UIテストの仕組みと`eml_test_support`は実行ごとに新しい`RunConfig`を作る
- `RunConfig`に`Control`を持たせるのは、CLIがCtrl-Cのハンドラに同じ`Control`を渡すためである。上限は`Control`が持つので、`RunConfig`に上限の欄は作らない ([オブジェクトモデル](object-model.md)の「実行の制御」)
- `eml_sched`は、`eml_heap`の`Control`、`Limits`、`Stop`、`HostRef`を再公開する。`eml_cli`のlibとbinは`eml_heap`に直接は依存せず (テストは依存する)、これらの名前を`eml_sched`から受け取る。`eml_cli`は、実行のインタフェースのほかの名前を、それを定義するcrateから再公開する ([アーキテクチャ](../implementation/architecture.md)の「CLIとlib API」)

### panic

ほかのworkerがまだ動きうる間は、どの巻き戻しも`Ctx`もヒープも落とさない。ほかのスレッドが共有の物体を持っているヒープは落としてはならないからである ([オブジェクトモデル](object-model.md)の「`share`」)。そのため次のようにする。

- `Halt`は、受け取る側が何をしてよいかで定める。`Stopped`は、workerが止まり、そのヒープが操作の間にあることを表す。`Panicked`は、workerが止まり、そのヒープが操作の途中にあるかもしれないことを表す。受け取る側はそのヒープを切り離し、その中の何もたどらず、確かめない。`Exec::enter`はどちらを返してもよく、エントリがRustのpanicを捕まえたエンジンは`Panicked`を返す。ループはそれを変えずに渡し、エンジンが誤りを持つので`Cause::Halt`として記録する。3つ目の変種はない
- runのcallbackは、すべての文がcatchの下にある1つの関数である。始まりの柵とループ、ループの終わり、最後の取り出し、呼ぶスレッドではjoinと`finish`がそれぞれ自分のcatchの下で動くので、そのどれかのpanicは`Internal("a worker thread panicked")`として記録され、後のものもそのまま動く。そのときcallbackは`Err(Halt::Panicked)`をfactoryに返す
- `Err(Halt::Panicked)`のとき、factoryは`Ctx`を切り離して包むだけで、それでも`Retired`を返す。`Outcome.retired`はすべてのworkerを持ち、panicしたworkerのヒープをどうするかは、runの後に呼ぶ側が決める
- `Ctx`を切り離すとは、それをどのスレッドのエンジンの状態からも外し、落とさずに`Retired`に入れることである。切り離した`Ctx`を落とすか、たどるか、回復するかは、runの後に呼ぶ側が決める。エンジンのエントリがヒープの操作の途中でpanicしうるときは、`Halt`が`Panicked`だったworkerについて、呼ぶ側はそのどれもしない。`Scripts`の項は閉包なので、`Halt::Panicked`の後のヒープが操作の途中にあるのは、閉包が操作の途中でpanicしたときだけである。そうしない閉包のテストは、戻ってきた`Ctx`を落としてよい
- runが持つ`Retired`はどれも、それを受け取る式から`Outcome`に移すまで`ManuallyDrop`の中にあり、その間の手順はどれもcatchの下で動く。ほかのworkerの`Retired`も、スレッドの根元からjoinを通して呼ぶスレッドに渡る間、`ManuallyDrop`の中にある。だからそのようなフレームの巻き戻しは、ヒープを落とさずにリークする
- factoryはcallbackの外でpanicせず、フレームの巻き戻しが`Ctx`を落とさずにリークするように`Ctx`を持つ。それでもフレームが巻き戻ったら、`sequence::run`はスレッドの根元で巻き戻しを捕まえ、`eml: a worker's set-up panicked outside its loop; aborting`をstderrに書き、プロセスを中止する。巻き戻しは`Ctx`をリークしたので、中止の前にほかのスレッドが解放した記憶を読むことはなく、中止は定義された終わりである。同じくcallbackの外で動く`Workers::policy`と`Workers::stack`のpanicも、同じように中止する
- `sequence::run`は、すべてのスレッドをjoinした後、runの共有の状態 (登録表を含む) を、確定した`Outcome`を持たない閉包のcatchの下で落とす。それが届く`Drop` (driverのwakerや仕事の値) のpanicは捕まえてpayloadを忘れ、runの終わり方は確定したとおりに残る
- 捕まえたpanicのpayloadは、自分のcatchの下で落とす。その落とし方の中のpanicのpayloadは忘れる。どのpanicも`sequence::run`の外に出ない

## runの終わり

runは、どの道でも同じように終わる。成功、`exit`、どれかのworkerの`Halt`、止めるビット、panicである。

1. runを終わらせる出来事は、理由によらず、workerのループが戻ったか、そのfactoryが`run`を呼ばずに戻ったことである。runの手順は、止まりがまだ記録されていなければその理由を記録し、`Control::end_run`ですべての止める語にENDを立て、workerの手のkitを席に戻し、すべての欄を終えてすべてのworkerを起こす (「runの手順」、「眠りと起こし」)。ENDを見たworkerは、次の手順でループを出る
2. ループの後、callbackがfactoryに戻る前に、workerは受け箱をもう1回取り出す。これが最後の取り出しである。そこにある、動くはずの知らせ (`Place`、`Joined`、`Completion`、このworkerのタスクを再開する`Wake`) は、残ったものとして数える。worker 0でないworkerは、空でない実行待ちの列も残ったものとして数える。worker 0は数えない。そのループは根の規則で戻り、それが残したタスクはエンジンの登録表の確かめが見つけるからである。`Submit`と`CancelIo`は数えない。hostでは何も動かさず、その操作を待つタスクは登録表の確かめが見つけるからである。最後の取り出しは、カーネルがそれを断ったとき (「`par`のforkとjoin」) のほかは何も記録せず、driverに何も出さず、知らせをその語に触れずに落とす。項が止まるか、panicするか、joinせずに戻ったworkerは、forkを残したまま最後の取り出しに来ることがあり、カーネルはその取り出しを断る。そのworkerは`Leave`の手順より前に自分の止まりを記録しており、最初に記録した止まりが勝つので、断りの記録がrunの止まりになることはない。だから、取られたforkをjoinせずに`exit`した項のrunに`Joined`が遅れて届いても、runは項の止まりと終了コードを保つ。最後の取り出しが数える知らせには`Joined`も入るが、forkを残さないworkerの受け箱に`Joined`はないので、それを数えることはない (「証明すること」)。その後でworkerは、runの仕事の予算 (`RunConfig::job_budget`。runの最初の静止が期限を決め、ほかの静止はそれを分け合う) で自分のdriverを静止させ、静止が返した完了をその記録に置き (記録の欄だけで、誰も起こさない)、driverが保留の操作を残したかを書き、driverを自分のスレッドで落とす。静止と落とすことはそれぞれ自分のcatchの下で動くので、静止がpanicしてもdriverは落とす。静止か落とすことがpanicしたdriverは、残したものとして数える。この手順には、どちらの時計でもworkerの間の順番がない。どのworkerも、ほかのworkerが何をしていても、自分のループが戻った後にこれを行う。driverが持つのは、自分のworkerのループがそれに出したものだけである。最後の取り出しのときかその後にhostに届いた`Submit`と`CancelIo`は、知らせか受け箱と一緒に落とし、その操作は記録に残って、driverに貸すことはない。どのworkerも、ループの終わりの手順、最後の取り出し、静止、落とすことのpanicを、自分のスレッドでそのworkerのpanicとして記録する。それは呼ぶスレッドのjoinより前なので、呼ぶスレッドの確定がその記録を読む
3. 呼ぶスレッドのworker (合わせた席ではworker 0、分かれた席ではメインのworker) は、ほかのすべてのスレッドをjoinし、その後で`finish`がrunを確定させる。最初に記録した止まりが勝ち、終了コードは`Control::exit_code`である。止まりが記録されておらず終了コードもないのに、worker 0のループが根の終わりで戻らなかったrunでは、ENDはrunの外から立ったので、runはworker 0に`Internal("a run was ended from outside")`を記録して終わり、何も確かめず、何も片付けない。ほかの、止まりが記録されておらず、終了コードもない成功したrunは、どのビルドでも確かめる。どれかのworkerのdriverが保留の操作を残したなら、runはそのworkerに`RunFault::Driver("the driver kept pending ops after quiesce")`を記録して終わり、何も片付けない。driverはまだヒープに書きうるからである。そうでなく、どれかのworkerの最後の取り出しが何かを残ったものとして数えていれば、runは`Internal("a task is left at the end")`で終わる。そうでなく、開いた一覧かdeckに仕事が残っていれば`Internal("an open job is left at the end")`で終わる。deckはその語を1回読む。そうでなく、受け箱に動くはずの知らせがあれば、その中に`Joined`があるときは`Internal("a joined notice is left at the end")`で、ないときは`Internal("a task is left at the end")`で終わる。`Joined`がworkerの受け箱にあれば、そのworkerのdeckの語は0でなく、その項は`Ok`で戻って項を閉じる確かめが止まりを記録したか、`Halt`で戻ってループがそれを記録しているので、止まりのないrunがこの`Joined`の確かめに着くことはない。そのときにはすべてのスレッドをjoinしてあるので、後から届くものはなく、知らせはそのworkerの最後の取り出しの前に届いても後に届いても数える。どれも、それが名指すworkerに記録する。すべての確かめが通ると、runを片付ける。`cells::sweep_all(shared, ctx, 0)`が、呼ぶスレッドのworkerの`Ctx`の上で、登録表に残ったすべてのセルを放し、片付けの誤りはそのworkerに記録する。ほかのrunは何も片付けず、登録表はその語に触れずに落とす。その後で`Control::clear_end`がENDを下ろす。ENDを下ろすのはここだけで、runごとに1回である。確定、確かめ、片付けは1つのcatchの下で動き、`clear_end`はcatchが何を返してもその後で動く。呼ぶスレッドのcallbackが動かなかったとき (そのfactoryが`run`を呼ばなかったか、スレッドを始められなかった) は、`finish`はjoinの後に`sequence::run`から、片付けなしで動く。片付けに使う`Ctx`がなく、そのようなrunは成功ではないからである
4. `sequence::run`は、すべてのworkerの`Retired`を持つ`Outcome`を返す。登録表とすべての`WorkerCore`は、それが戻る前に落とす。どの`Retiree`も`driver_kept`を持つ。それは、そのworkerのdriverが静止の後も保留の操作を残したか、その静止か落とすことがpanicしたときに真である。hostのdriverはほかのworkerのヒープから貸した記憶を持ちうるので、runのどれかの`Retiree`が`driver_kept`を持てば、呼ぶ側はrunのすべての`Retired`を漏らし、そのどのヒープも落とさず、回復せず、確かめない

片付けの`Ctx`は、どちらの席でも、workerがいくつでも、呼ぶスレッドのworkerのものである。それが落とす語は、物体がほかのworkerのヒープにありうるタスクと仕事のものである。`Discards::run`はそれぞれをそのIDの下で落とし、ほかのヒープのページの物体を空けることは、ふつうの別のスレッドからの解放である ([オブジェクトモデル](object-model.md)の「別のスレッドからの解放」)。ほかのworkerのスレッドはどれもjoinしてあり、そのヒープは`Retired`の中で生きている。そのため、`sequence::run`が戻った後、終わりのどの検査よりも前に、エンジンは`Outcome.retired`のすべてのヒープで別のスレッドからの解放を`Ctx::reclaim`で取り込み、呼ぶスレッドのヒープを最後にする。取り込んでいないヒープへの`Owners::check`は`NotQuiescent`を返す。

## 誤り、止めること、終わり

- 実行時エラー`RuntimeError`は、誤り (`RunFault`)、関数の名前、省略できる位置、省略できるバックトレースを持つ`Fault`と、検査モードのリークの`Leak`と、すべてのタスクが待つ`Deadlock` ([I/O](io.md)の「時計とdriver」) である。`RunFault`は、extern、基本操作、ヒープの操作の誤り (`Extern(Fault)`)、捕まえる`try_panic`のない利用者の`panic`と、`par`の子と`compute`の仕事の底が運んだ`Panic` (`Panicked(String)`)、安全点で止めたこと (`Stopped(Stop)`)、verifierを通ったIRでは起きないはずの誤り (`Internal`)、空きのループが見つけたデッドロック (`Deadlock`)、I/Oのdriverを作れなかったかdriverが壊れたこと (`Driver(String)`。[I/O](io.md)の「時計とdriver」)、runのスレッドを始められなかったこと (`Spawn(String)`。driverの誤りではない。「runの手順」)、メインのworkerの`Park`の誤り (`Park(String)`。「メインのworkerの待ち」) の8つである。runは`RunFault::Deadlock`を、関数の名前も位置も付けずに`RuntimeError::Deadlock`にする
- 表示の形は次のとおりである。位置があれば`{fault}\n  at path:line:column`、なければ``{fault} in `function` ``、リークは`memory leak: objects were not freed: {n} {name}, …`、内部の誤りの`{fault}`は`internal error: {what}`、利用者の`panic`と底が運んだ`Panic`の`{fault}`は`panicked: {message}`、デッドロックは`deadlock: every task is waiting and no timer is pending`である。`eml run`は、この表示の前に`runtime error: `を付けて標準エラーに書く。誤りが解いたバックトレースを持てば (`RuntimeError::backtrace()`)、`eml run`はその後に`backtrace:`の行とバックトレースの行を続ける ([ネイティブの実行系](native.md)の「バックトレース」)。バックトレースは表示の形に入らない
- 関数の名前は、誤りが起きたコードのアドレスから引き、位置は地点から引く ([ネイティブの実行系](native.md)の「実行の始めと終わり」)。位置のないfaultは、ランタイムがコードのアドレスを知る所 (安全点、算術のfault) ではそのアドレスから関数を名指し、ほかでは`<native code>`を名指す。`<native code>`を名指すのは、runの終わりに駆動が作る誤りと、どのworkerもコードの中で当たらなかった止めるビットの止まりと、ランタイムのエントリか検査モードの監査が報告するfaultである ([ネイティブの実行系](native.md)の「externの失敗」)。デッドロックは、どの関数も名指さない。runの終わりに途中のまま残ったyieldは、内部の誤り`an abort reached the bottom of the task`である
- 行`root_result`が起こし直した失敗は、根の失敗である。位置を付けず、エントリの関数の名前から`entry$`を除いた名前 (`main`) を付ける。根のタスクの中で起きた失敗はタスクの底を通って値として`root_result`に届くので、示す位置を持たない
- 捕まえない`Panic`は、上げた所でなく、動いている項の底で記録する。巻き戻しが途中のフレームを片付けてから記録するためである ([ネイティブの実行系](native.md)の「externの失敗」)。誤りの文と位置は上げた所のもので、最初に書いたものが勝つ規則もほかの誤りと同じである。項が巻き戻る間にほかのworkerが先に誤りを記録すれば、runはそちらを報告する
- runの中で起きたhostのコードのRustのpanic (エントリの中で呼んだ`Host`のメソッドや、メインのworkerの`Park`のpanic) は、runの外に出ず、runは`<native code>`を名指す誤りで終わる。エントリの中のpanicは内部の誤り`a runtime entry panicked`、`Park`のpanicは、落とすときのpanicも含めて`RunFault::Park`である (「メインのworkerの待ち」)
- `Arith`、`Output`、`Io`、`NotUtf8`、`Heap(_)` の文言は `eml_heap` のものを使う ([オブジェクトモデル](object-model.md) の「誤り」)。extern の結果と文言は、`crates/eml_heap/src/heap/tests/expected.txt` の表が固定する ([テスト戦略](../implementation/testing.md) の「期待値の表」)
- 安全点の `Ctx::poll` が返す `Stop` と extern の `Fault::Stopped` は、どちらも `Stop` の文言で表示する。`FileIn` の読み、標準入力の読み、子の起動と `Child` の読み書きと `Proc.wait` の `Fault::Stopped` は extern の誤りなので位置を付け、安全点の `Stop` には付けない
- 割り込みで止めたときの表示も、ほかの実行時エラーと同じ形である。安全点で止めたときは ``interrupted in `f` `` (`f` は止めたときの関数)、extern (`FileIn` の読み、標準入力の読み、子の起動と `Child` の読み書きと `Proc.wait`) の中で止めたときは位置付きの `interrupted` である。`RuntimeError::interrupted()` は、安全点の `Stopped(Stop::Interrupted)` と、extern の中で止めた `Extern(Fault::Stopped(Stop::Interrupted))` の両方で真を返す。`RuntimeError::terminated()` は、同じ2つの形の `Stop::Terminated` で真を返す。CLI が終了コードを決めるのに使う (「上限と割り込み」)
- runは、どの終わり方でもHostを書き出してから結果を返す。`> out 2>&1`のときに出力と誤りの順を保つためである ([ネイティブの実行系](native.md)の「実行の始めと終わり」)
- runの手順は、workerを始める前に`Control::begin_run`を呼び、終わりの欄を開いて`NOTICE`と`END`を下ろす。止める理由のビットとシグナルの語は下ろさない ([オブジェクトモデル](object-model.md)の「実行の制御」)。runの終わりの確かめと片付けは「runの終わり」にある

## 上限と割り込み

`eml run`の既定の上限は、`eml_runtime::process::default_limits() -> Limits`が作る。`eml_heap`をvstdだけに依存したままにするため、OSに問い合わせるコードは`eml_io`に置く。

| 上限 | 既定の値 | 理由 |
|---|---|---|
| `max_bytes` | 物理メモリの 80% | GHC がスタックの上限 (`-K`) の既定を物理メモリの 80% にしているのに倣う。ヒープの上限としての前例ではなく、「機械を使い切る前に、分かる誤りで止める」という考え方を借りる。物理メモリを読めない OS では上限なし (`usize::MAX`) にする |
| `max_evv` | 上限なし | `evv` はヒープの物体なので、確保量の上限で抑えられる |

- 物理メモリは、unixでは`sysconf(_SC_PHYS_PAGES) * sysconf(_SC_PAGESIZE)`で読む。macOSとLinuxのどちらもこの2つを持つ。Windowsでは`GlobalMemoryStatusEx`の`ullTotalPhys`で読む。どちらも`eml_io::physical_memory`が読み、`eml_runtime::process`の`default_limits`と`eml_cli`の`repl_limits`が上限に使う。`eml_cli`の`src/`の`unsafe`の置き場所は、docs/implementation/architecture.mdの「CLI と lib API」が持つ
- Linux のコンテナでは、物理メモリは cgroup の上限を反映しない。上限が cgroup より大きくなり、分かる誤りの前に OOM で殺されうる。cgroup を読むのは要るときに足す
- スタックはヒープの外にあるので`max_bytes`に数えない。深さの上限はworkerのスタックである ([ネイティブの実行系](native.md)の「安全点」)
- `Foreign` の Rust の値が別に確保するメモリも `max_bytes` に数えない。`std.Net.TcpStream` と `std.Stream.Reader` の `IoStream` の行の buffer ([タスク](tasks.md)の「操作の記録」) と、`std.Tls.Conn` の平文の列、rustls の buffer、`pull_tls` が埋める `Vec` がこれに当たる。`Foreign` の物体そのものは数える。どれも読みの規則が量を抑える。`IoStream` の buffer は、残りが1行の上限 (1 048 576 バイト) を超えると読みを誤りで終える ([タスク](tasks.md)の「操作の記録」)。`Conn` の返していない平文は1つあたり 1 048 576 + 2 × 65 536 バイトまでである ([標準ライブラリ](stdlib.md) の「`std.Tls`」)
- 検査モードは解放したブロックを使い回さないので、debugモード (`--debug`) の長い実行は、速いモードより先に`max_bytes`に当たりうる。暴走を止める安全網という上限の役 ([オブジェクトモデル](object-model.md)の「確保と解放」) は変わらないので、受け入れる
- 上限を変えるCLIのフラグは足さない。要るときに足す
- `eml repl`の上限は`eml_cli::repl_limits()`が作る。確保量だけが違い、物理メモリの40%である ([REPLの端末](repl.md)の「コマンドライン」)
- 深さか確保量の上限で止まったときは ``the call depth limit is exceeded in `f` `` か ``the memory limit is exceeded in `f` `` と表示し、終了コードは 1 である
- `max_bytes`を超えると、`Async`のタスクの中でもrunを止める。`try_io`と`try_all`は捕まえない
- `Async`のタスクの項でスタックの上限を超えても、`par`の子の外ならrunは止めず、そのタスクに種類`ResourceLimit`のIOの失敗を起こす。文言は`the call depth limit is exceeded`で、位置を持たない ([ネイティブの実行系](native.md)の「タスクの上限」)。捕まえられなかった失敗は、ほかのタスクのIOの失敗と同じく、`root_result`が根の失敗として起こし直す

`eml run`と`eml repl`は、`eml_runtime::process::Process::install`でシグナルのハンドラを入れる。`Process::install`は、`Control`を作った直後に`eml_io`の`interrupt`モジュールを呼ぶ。ハンドラは、unixではSIGINTのハンドラとSIGTERMのハンドラ、Windowsではコンソールのhandler (`SetConsoleCtrlHandler`) である。SIGTERMのハンドラは`eml run`だけが入れる。Windowsのhandlerはどちらでも入れるが、閉じることとシャットダウンを受けるのは`eml run`だけである。`eml repl`のプロンプトでは止める語を読む者がいないので、SIGTERMとWindowsの閉じることとシャットダウンは、OSの既定の動作でプロセスを終わらせる。`eml run`はファイルを読む前に入れるので、読み込みとコンパイルの間のCtrl-Cと`Terminate`のシグナルも、OSの既定の動作 (プロセスを終わらせる) でなく、このハンドラが受ける。`eml check`には入れない。

- unixではSIGINTとSIGTERMのどちらも`libc::sigaction`で入れ、`sa_flags`に`SA_NODEFER`を入れ、`SA_RESTART`は入れない。`SA_RESTART`を外すので、待っている読みと書き込みは`EINTR`で戻り、`FileIn`の読み、標準入力の読み、`Child`の読みと書き込みが止める語を読んで止まる ([オブジェクトモデル](object-model.md)の「読み手」)。子のプロセスを待つ間のCtrl-Cは、同じプロセスグループの子にも届くので、子が終わって`Proc.wait`が戻る。runがいつ止まるかは[標準ライブラリ](stdlib.md)の「`Proc`」にある。`SA_NODEFER`を入れるので、ハンドラが動く間もシグナルは塞がれず、worker 0はそのときの2回目のシグナルも受けられる。同じ種類のハンドラは、種類ごとの数で順に動く。ハンドラは数に1を足し、足す前の数が0でなければすぐに戻る。0なら下の手順を行って1を引き、数がまだ0より大きければ手順を繰り返す。そのため、ハンドラの中で届いた2回目のシグナルは、1回目の途中でなくその後で扱う。OSが届ける前にまとめた2つのシグナルは1回と数える
- Windowsのhandlerは、OSが作るスレッドで、プログラムのスレッドと並んで動く。`CTRL_C_EVENT`は`INTERRUPT`として下の手順で扱い、TRUEを返す。`eml run`では`CTRL_CLOSE_EVENT` (コンソールを閉じたときと、タスク マネージャーでタスクを終了したとき) と`CTRL_SHUTDOWN_EVENT`を`TERMINATE`として扱う。この2つではhandlerが返るとすぐにOSがプロセスを終わらせるので、handlerは手順2か3と4を行った後、返らずにスレッドを止めておく。プロセスは、プログラムが普通の道で終わるか、OSの待ち時間 (既定で5秒。サービスのシャットダウンでは20秒) が切れたときに終わる。待ち時間が切れたときは、まだ書いていない出力は失われ、終了コードはOSが決める。続けて来た閉じるとシャットダウンも手順1に進まず、同じく返らずに待つ。どちらも人が送り直すものでなく、安全点に来ない処理からの出口はOSの待ち時間だからである。`CTRL_BREAK_EVENT`と`CTRL_LOGOFF_EVENT`、`eml repl`での閉じるとシャットダウンにはFALSEを返し、OSの既定のhandlerがプロセスを終わらせる。このとき、まだ書いていない出力は捨てる。ログオフを写さないのは、それを受けるのが主にサービスで、サービスにはどの利用者のログオフでも届くためである。Ctrl-Breakは、REPLが抜けられない処理から抜ける道である ([REPLの端末](repl.md)の「残る制限」)
- Windowsでは続けて押した2回のCtrl-Cのhandlerが同時に動くと、どちらも1回目として扱うことがある。そのとき`eml run`は次のCtrl-Cで終わる。unixの同じ種類のハンドラは順に動くので、この重なりはない
- Windowsでは待っている読みはCtrl-Cで止まらない。コンソールの標準入力の読みはCtrl-Cで戻るが、stdがその場で読み直す。pipeとファイルの読みと書き込みはCtrl-Cで戻らない。標準入力、`FileIn`、`Child`の読みは、データが来るか相手が閉じて読みが戻った後で止める語を見る。`eml run`は、待っている読みからも2回目のCtrl-Cで抜けられる。子のプロセスを待つ間のCtrl-Cは同じコンソールにつながる子にも届くので、子が終わって`Proc.wait`が戻る。runがいつ止まるかは[標準ライブラリ](stdlib.md)の「`Proc`」にある
- `std.Stream` と `std.Exec` の待ち (ファイルと pipe の読み書き、子の終わりの待ち) では、どの OS でも、止める語は次の安全点で読まれる。タスクのスレッドは driver の待ちで眠り、OS の読みや子の待ちの中で止まらないためである。眠っている worker は監視のスレッドが起こす ([I/O](io.md)の「時計と driver」)。上の同期の読みの制限は、ブロックする `Stdin`、`FileIn`、`Proc` の行だけのものである
- ハンドラはstaticに置いた`Control`と自己パイプ (`Doorbell`) と動き方だけを読み、アトミックな読み書きと、自己パイプを鳴らすことと、その場で終わる関数 (unixは`libc::_exit`、Windowsは`TerminateProcess`) だけを呼ぶ。staticはハンドラを入れる前に置く。`eml run`と`eml repl`は自己パイプを1つ作り、ハンドラとrunの設定 (`RunConfig::with_doorbell`) の両方に渡す。作れなければ``warning: cannot create the signal doorbell: {e}``と書き、自己パイプなしで続ける。Windowsの閉じるとシャットダウンでは、その後スレッドを止めて返らない。止めたスレッドはロックを持たない
- ハンドラは、受けたシグナルのビット `b` (Ctrl-C は `INTERRUPT`、SIGTERM と Windows の閉じることとシャットダウンは `TERMINATE`) について、次の順に決める ([オブジェクトモデル](object-model.md) の「実行の制御」)
  1. `eml run` で、止める語か保留のシグナル (`Control::pending_signals()`) に `b` が立っていれば、その場で終わる。Ctrl-C は終了コード 130、SIGTERM は 143 である。前の同じシグナルをまだ届けていないか、それがもう run を止めているので、これは2回目である。まだ書いていない出力は捨てる。安全点に来ない処理から抜けるための道だからである。Windows の閉じることとシャットダウンはこの手順を持たない (上)
  2. そうでなく、`Control::watched()` に `b` が立っていれば (そのシグナルを待つタスクがいれば)、`Control::defer(b)` で保留にする
  3. どちらでもなければ、Ctrl-Cは`control.interrupt()`を、SIGTERMは`control.terminate()`を呼ぶ。runは次の安全点で止まる。コンパイルの間に立ったビットは、実行の最初の安全点で読まれる
  4. 2か3を行ったときは、自己パイプがあれば鳴らす。監視のスレッドが保留を中継し、眠っているworkerを起こす (「シグナルと監視のスレッド」)
- 本物のdriverのrunで監視のスレッドが動いていれば、OSのシグナルを待つタスクへ届ける。そのために`cells`は、`park_signal`の登録表の区間と、どのworkerの集める地点でも最後の登録表の区間で、待ち手の列が空でない種類のビットを`Control::set_watched`で見張りの語に写す。列と同じlockの下で写すので、複数のworkerが写しても、最後に写した値が列の今の形に合う。中継するかはworker 0がrunの始めに登録表の`relay`に1回だけ書き、どのworkerもそれを読む。中継を決める監視のスレッドはworker 0だけが持つためである。そのため、`park_signal`が戻ってから集める地点で列が空になるまで、待つタスクのいる種類はいつも見張りの語に立っている。テストのdriverのrun、`with_driver`で渡したdriverのrun、監視のスレッドを始められなかったrunでは、見張りの語は0のままなので、ハンドラは手順3に進み、OSのシグナルは既定の動きをする。保留のシグナルは、監視のスレッドがrunのmailへ中継してすべてのworkerの語に`NOTICE`を立て、最初に集めたworkerが届けて`Control::settle`で保留から下ろす (「シグナルと監視のスレッド」)。emlのコードを動かしているworkerは、`NOTICE`で次の安全点に集め、眠っているworkerは監視のスレッドに起こされて集める。どのworkerも標準入力、`FileIn`、`Child`の同期の読みで止まっていれば、読みが戻ってから集める。どちらの間も保留が残るので、`eml run`では同じシグナルの2回目が1の手順でその場で終わらせる。集める地点で列が空になった後に保留になったシグナルは、次の集める地点で聞く者のいなかったシグナルになり、runを止める。runの最後の集める地点の後に保留になったシグナルは、runが終わることで消費し、`eml run`はrun自身の終了コードで終わる
- 届けた後のシグナルは保留から下りるので、次の同じシグナルは1回目として扱う。2つの種類は互いのビットを見ないので、Ctrl-C の後の SIGTERM も、SIGTERM の後の Ctrl-C も1回目である
- `eml repl`は1の手順を持たず、終わらない。2か3を行うだけである ([REPLの端末](repl.md)の「割り込み」)
- `eml run`は、runをプロセスの最初のスレッドで動かす。OS、ビルド、`--gui`の値によらない ([ネイティブの実行系](native.md)の「メインのworker」)。runを持つスレッドはrunの間メインのworkerである (「メインのworker」)。`main`はworker 0で動き、worker 0はrunの手順が始めるスレッド`eml-worker-0`である。runの手順はworker 0を塞がずに始めてから、呼ぶスレッドで2つを塞ぎ、どのスレッドもすべてのスレッドを始めるまで門で待つ (「runの手順」)。フロントエンドのコンパイル (`eml_cli::Session`) と読み込みはworker 0ができる前に呼んだスレッドで行うので、その間のシグナルはハンドラがビットとして受け、最初の安全点で読む。worker 0を始められなければ、runは`RunFault::Spawn`で終わる。表示は`cannot start a worker thread: ...`である。`eml repl`は、入力を読む繰り返しの全体を、`eml_cli`が`Options.stack`の大きさで始めるスレッド`eml-run`で動かし、最初のスレッドは待つ間SIGINTとSIGTERMを塞ぐ。セッションのrunは合わせた席の1つのworkerで動き、呼ぶスレッドがworker 0なので、runの間も`eml-run`のスレッドは2つを塞がない ([ネイティブの実行系](native.md)の「セッション」)
- unixでは、runの間、worker 0はSIGINTとSIGTERMを塞がない。`eml_io`、`eml_sched`、`eml_cli`、`eml_test_support`の`src/`が作るほかのスレッドは、どれも本体を動かす前に2つを塞ぐ。runを呼んだスレッド (`eml run`では最初のスレッド) は、worker 0がコードを動かす前に2つを塞ぐ。ほかのスレッドにシグナルが届くと、worker 0の待っている読みに`EINTR`が来ないためである。`eml run`は、ハンドラを入れるとき (`interrupt::install`。どのスレッドもできる前) に、メインスレッドで2つの塞ぎを外す。`eml repl`は、`eml-run`のスレッドでハンドラを入れ、そのスレッドで外す。親が2つを塞いだまま起動したプロセスでも、Ctrl-Cを受けるためである。外すのはハンドラを入れた後なので、起動の前から保留だったシグナルも、既定の動作でなくハンドラが受ける。worker 0のほかのスレッドは、worker 1..N-1と監視のスレッド (「シグナルと監視のスレッド」)、本物のdriverの名前の解決のスレッドとプールのスレッド ([I/O](io.md)の「時計とdriver」)、`CaptureHost`が子の出力を読むスレッドである。どれも`eml_io::spawn_masked` (scopedのスレッドは`eml_io::spawn_scoped_masked`) で始める。これは新しいスレッドの本体の始めで2つを塞ぎ、呼んだスレッドの塞ぎには触れない。塞いだスレッドが作るスレッドは塞ぎを受け継ぐので、シグナルを受けうるのは、worker 0が作るスレッドが塞ぐまでの数マイクロ秒だけである。そこで受けても、ハンドラはビットを立てて自己パイプを鳴らす。逃すのはworker 0の待っている読みの`EINTR`だけで、読みに入る直前に届いたシグナルと同じである
- 2つのシグナルを塞ぐスレッドは、子を1つ作る呼び出し (`Command::spawn`) の間だけ、`eml_io::Unmasked`で2つの塞ぎを外す。子は作ったスレッドの塞ぎを受け継ぐためである ([標準ライブラリ](stdlib.md)の「`Proc`」)。`eml run`とREPLのHost (`script_host`と`stdio_host`) は、これを`StdHost::with_around_spawn`に渡し ([オブジェクトモデル](object-model.md)の「出力のバッファ」)、テストの`CaptureHost`は自分の呼び出しを包む。標準出力の書き出しとリダイレクトのファイルを開くことは包まない。worker 0では何も変わらない。落とすと塞ぎ直し、Appleではそのスレッドの保留に残ったシグナルを送り直す (次の項目)。その呼び出しの間に来たシグナルは、そのスレッドがメインのworkerなら、LinuxでもmacOSでもそのスレッドへ行く。Linuxはスレッドグループの先頭のスレッド、つまりメインスレッドを先に試し (カーネルのソースからの推論で、確かめていない)、macOSは塞いでいないいちばん古いスレッドを選ぶためである。受けても、ハンドラはビットを立てて自己パイプを鳴らす。逃すのは、そのときworker 0がいるブロックする読みの`EINTR`だけで、読みに入る直前に届いたシグナルと同じ類である
- Appleでは、カーネルがスレッドに向けた直後にそのスレッドが塞いだシグナルは、そのスレッドの保留に残り、後でほかのスレッドが受けることはない。そこで、`Masked`、`spawn_masked`が始めたスレッド、落とした`Unmasked`は、塞いだ後、2つのシグナルのうち自分のスレッドで保留になっているものを`sigwait`で取り、`kill`でプロセスへ送り直す。塞いでいないスレッド、つまりworker 0がそれを受ける。Linuxでは、そうしたシグナルはプロセス全体の集合に入り、塞いでいない最初のスレッドが受けるので、送り直さない。残る場合が1つある。送り直しが保留を見た後、塞ぎが効く前にカーネルがそのスレッドに向けたシグナルは、そこの保留に残る。これはXNUの作りからの推論で、見たことはない
- `eml run`は、Cのライブラリを開く間 (`link_program`) も、メインスレッドで2つのシグナルを塞ぐ。ライブラリの初期化が始めるスレッドに塞ぎを受け継がせるためである。その間に来たシグナルは、メインスレッドが塞ぎを外したときに受ける。worker 0の上で呼んだC関数が始めるスレッドは2つを塞がず、シグナルがそこへ行きうる。これは制限である。ただし、どちらのカーネルも、そうした後から作ったスレッドよりworker 0を先に選ぶ。macOSは塞いでいないいちばん古いスレッドを選び、Linuxはスレッドグループの先頭のスレッドが塞いでいれば、前にシグナルを受けたスレッドから探すためである。そうしたスレッドがシグナルを受けるのは、worker 0がすでに保留のシグナルを持ち、動いていない間だけである
- スレッドを作る所と、呼んだスレッドの塞ぎを変える所は、`crates/eml_cli/tests/spawns.rs`の`every_thread_but_worker_0_is_masked`が、呼ぶ相手ごとの数の一覧で固定する。Windowsでは塞がない
- プロファイラのsamplerのスレッドは、同期のシグナルのほかをすべて塞いで始まり、SIGINTとSIGTERMも受けない。プロファイラのSIGPROFはrunのシグナルでなく、ここの手順に入らない。samplerは登録したworkerのスレッドにだけ`pthread_kill`で送り、登録の間だけそのスレッドでSIGPROFの塞ぎを外す ([プロファイラ](profile.md)の「samplerのスレッド」)
- 塞ぐのを SIGINT と SIGTERM に限るのは、SIGSEGV などの同期のシグナルを塞ぐと、その動きが未定義になるためである

runの結果の終了コードは`eml_runtime::process::exit_code`が決める。割り込みで止まったとき (`RuntimeError::interrupted`) は、1回目でも終了コードを130にする。SIGTERMで止まったとき (`RuntimeError::terminated`) は143 (Windowsの閉じることとシャットダウンも同じ) にする。どちらも、シェルがSIGINTとSIGTERMで終わった子に報告する値と同じである。SIGTERMで止まったときの表示は、割り込みと同じ形で、文言は`terminated`である。ほかの実行時エラーは1である。

## `RunStats`

runは、成功すると`Finished { stats, exit, workers, placed_tasks, pinned_tasks, holds_raised, holds_lowered, claims, join_waits, reorders }`を返す。`stats`は下の`RunStats`で、`exit`は`exit`で終わったときの終了コード (`Option<i64>`。終わりの欄から読む。「runの終わり」)、`workers`はそのrunが始めに作ったworkerの数 (メインのworkerは数えない)、`placed_tasks`はほかのworkerに置いた`Async`のタスクの数、`pinned_tasks`は固定して始めたタスクの数 ([タスク](tasks.md)の「`Async`のタスク」) である。ほかの欄の意味は「runの手順」の`counts`にある。

`RunStats`は、実行の仕事の回数と、同時に生きていたヒープの物体の数の最大である。検査モードだけで数え、速いモードの欄は0のままである。実行時エラーとリークのときは返さない。欄は次の23で、`peak_objects`以外が仕事の回数である。

- `evidence_steps`: 節の呼び出しの`ev_lookup`、中断の届け先を探す`ev_find`、`evv_mask`がたどった`evv`の節点の数。今有効なhandlerの数で決まり、呼び出しの深さにはよらない。検査モードの`evv_mask`は、合うevidenceが足りずに誤りを返したときは数えない ([オブジェクトモデル](object-model.md)の「速いモードと検査モード」)。出どころは`Ctx`の`CtxStats`である
- `yields`: `yield_to` を実行した回数。すぐに再開する操作は yield しないので数えない。中断 (`yield_abort` と `exit`) は yield でないので数えない。出どころは `CtxStats` である
- `yield_frames`: `yield_cont_set` を実行した回数。yield が handler まで戻る間に、継続 κ に足したフレームの数である。再開する操作では、操作と handler の間のフレームの数に比例する。これは方式の性質である。中断は κ を組み立てないので、数に入らない。出どころは `CtxStats` である
- `unwound_frames`: 中断の巻き戻しで外したフレームの数 ([ネイティブの実行系](native.md)の「巻き戻しの地点」)。`eml$apply$<m>`の後始末と、区切った末尾の`apply`の手放しの鎖の終わりも数え、着地したフレームは数えない。中断の仕事が呼び出しの深さに比例することを、スケーリングのテストで確かめるために数える。検査モードのコードが数える ([ネイティブの実行系](native.md)の「検査モード」)
- `string_bytes_copied`: extern がヒープの文字列とバイト列の物体に写したバイト数 ([オブジェクトモデル](object-model.md) の「仕事の回数」)。`++` では、新しい文字列を作る側が |左辺| + |右辺|、一意な左辺に足す側が |右辺| になる。出力への書き込みと、コード生成が定数を作る書き込みは数えない。出どころは `CtxStats` である
- `rc_increments`: 参照の数を増やした回数。`dup`、共有の側の `release` が残すフィールド、基本操作が残す参照を数える。確保のときの最初の1は数えない。凍結した領域の物体とダミーは数えない ([オブジェクトモデル](object-model.md) の「検査モードでは数えない」)。出どころは `Heap` の `Stats` である
- `rc_decrements`: 参照の数を減らした回数。`decref`、`drop`、解放の連鎖で子を手放した分を数える。`release` と `free_block` は、持ち主を空けるときにも1つ足す。出どころは `Heap` の `Stats` である
- `boxes`: 検査モードのコードが実行した`box` (`BoxInt`、`BoxEnum`、`BoxFloat`、`BoxConst`) の数。語の値の表現では確保しうる変換なので数える
- `unboxes`: 検査モードのコードが実行した`unbox`の数。数える理由は`boxes`と同じである
- `allocations`: ヒープが物体を確保した回数。検査モードで数える `Heap` の `Stats` の `allocations` を写す ([オブジェクトモデル](object-model.md) の「仕事の回数」)。速いモードは数えず 0 である。回復の確保は数えない。worker `k` (`k` ≥ 1) のヒープが `Ctx` を作るときに確保するダミーの物体も数えない (下の、worker が複数ある run の段落)。
- `reuses`: tokenを受ける`con`が、空でないtokenの箱を使った回数。空のtokenで確保した`con`は数えず、その確保は`allocations`に入る。検査モードのコードが数える
- `peak_objects`: 同時に生きていたヒープの物体の数の最大 (`Heap` の `Stats` の `peak_live`)。ヒープごとのダミーの物体を1つ含む。フレームはスタックにあり、凍結した領域の物体も数えないので、どちらも含まない
- `tasks`: `Async`のタスクのセルを作った回数。`Async`をrowに持つ`main`と入力の根のタスクも数える。登録表の`start`が数える([タスク](tasks.md)の「`Async`のタスク」)
- `parks`: `Async` の待ち (`await`)、`yield_now`、`sleep_ms`、`drain_within`、channel の待ち、driver の操作の待ち、シグナルの待ち、`compute` の回数。相手がもう終わっていて、すぐ再開する待ちも数える。`compute` は1回につき仕事のセルへの `park` を1つ数え、`tasks` は数えない。driver の操作の待ちは `io_wait` と `io_wait_until` の呼び出しの数で、操作が終わっていて継続を渡さずに続けた待ち (速い道) も1つずつ数える。予算を使い切って `reschedule` で譲る待ちは、その `ready` が1つ数え、譲らずに続ける待ちは `op_ready` が数える。ほかの待ちは継続をランタイムに渡した回数である。登録表の `park`、`ready`、`park_time`、`park_drain`、`park_send`、`park_recv`、`park_io`、`park_io_until`、`park_signal` と、続けると答えた `op_ready` が数える
- `dropped_failures`: スコープの最初の失敗より後に終わった、失敗したタスクと失敗した`scope`の本体の数。失敗の原因の数ではない。スコープは最初の失敗だけを`root`か`scope`に返すので、残りの失敗は捨てられる。`await`が捕まえずに起こし直した失敗は、それを待ったタスクの失敗になるので、数える。登録表の`finish`と`fail_scope`が数える
- `cancels`: 取り消しが届いた回数。待つ前に取り消しを見つけた `park`、`park_time`、`park_drain`、`park_send`、`park_recv`、`park_io`、`park_io_until`、`park_signal`、mail の処理が外した待ちと取り消しを頼んだ操作の待ち、取り消しで再開する `yield_now` (速い道が譲る `reschedule` は数えない)、仕事の後で `Cancelled` に替えた `compute` の再開、真を返した `cancel_point`、偽を返した `claim_scope` を数える ([タスク](tasks.md)の「取り消しの届け方」)。登録表が数える
- `timers`: `await_time` と `await_io_until` が求めた、`ms` が正の待ちの数。待つ前に取り消しが見つかった待ちは数えない。`await_io_until` で操作がもう終わっていて輪に載せなかった待ちと、`io_wait_until` の速い道で続けた待ちも数える。予定した仮想のシグナルは数えない ([タスク](tasks.md)の「時間の待ち」)。登録表の `park_time`、`park_io_until`、`op_ready` が数える
- `shared_objects`: `share`がrcを負にした物体の数。すでに共有の物体は数えない。`par`の昇格、`compute`の`fork_job`、`Async`のタスクの始めが、渡す閉包とセッションの根に印を付けるときと、タスクの結果を`finish_ok`が預けるときと、channelの`push_raw`が品物に印を付けるときに増える。出どころは`Heap`の`Stats`の`shared`である
- `promotions`: `par`のforkを昇格した回数 ([ネイティブの実行系](native.md)の「`par`」)。左の子が`BEAT`回の入口より前に戻り、Cの関数も呼ばなかったforkは昇格しないので、forkの回数以下である。昇格の集合はプログラムだけで決まる ([ネイティブの実行系](native.md)の「時計」)。昇格 (`par::promote`) がworkerの構造体で数える
- `channel_ops`: `std.Chan` の速い道が品物を積んだ回数と取った回数の和。登録表の `push_raw` と `pop_raw` が数える
- `channel_waits`: `send` と `recv` が継続を `park_send`、`park_recv` に渡した回数。すぐ再開する待ちも数え、`parks` にも数える
- `channels_swept`: run の終わりの `sweep_all` が放した channel の数。閉じなかった channel と、閉じても品物の残った channel を数える。閉じて空になってその場で放した channel は数えない
- `completions`: 終わった driver の操作の数。受け付けで終わった操作 (`Submit::Done`) と、driver から取り出して記録に当てた完了の和である ([タスク](tasks.md)の「操作の記録」)。その場で終わるかはスケジュールで変わるが、和は変わらない。操作ごとの数は下の表にある。`quiesce` が捨てた完了は数えない。登録表の決着が数える

| 操作 | `completions` |
|---|---|
| `Net.listen`、`Net.accept`、`Net.connect` (`_within` も) | 1。受けの再試行、接続の試行、名前の解決は driver の中で済ませる |
| `Net.write_bytes` (`write`、`write_line` も) | 1。短く終わった送りの出し直しは driver の中で済ませる |
| `Net.shutdown_write`、`Net.set_nodelay` | 1 |
| `Net.read_chunk` (`_within` も)、空きが 8 バイト以上の一意な buffer | 1。ストリームの buffer の残りから返したときは 0 |
| `Net.read_chunk` (`_within` も)、ほかの buffer | 2 (読めるようになるのを待つ操作と読み)。読めるようになる前に取り消した読みと、読めるようになる前に期限が来た読みと、読めるようになるのを待つ操作が受け付けで誤りに終わった読み (本物の driver の覗きがリセットの誤りを返したときなど) は 1。本物の driver では期限が読みの途中に来ることもあり、そのときは 2。`Net.read_chunk` がストリームの buffer の残りから返したときは 0 |
| `Net.read_line` (`_within` も) | 読みの1周ごとに、ストリームの buffer に空きがあれば 1、なければ 2。空きのない最後の周が、読めるようになる前に取り消されたか、期限が来たか、読めるようになるのを待つ操作が受け付けで誤りに終わったときは、その周は 1。ストリームの buffer にもう1行あったときは 0 |

取り消しが届かず、channelの操作も待ちもないrunでは、`tasks`、`parks`、`timers`、`dropped_failures`、`shared_objects`、`promotions`、`channels_swept`、`completions`の欄はスケジュールの方針によらない。`completions`は出した操作の数で決まり、テストのdriverではseedが混ぜるのは1回の決着で終わった操作の順だけである。ただし、データのある端の`ms`が0以下の期限の読みは例外で、待ち始める前に読みが終わったかで`completions`も結果も変わる ([標準ライブラリ](stdlib.md)の「`std.Net`」)。channelを使うrunでは、待つかどうかと、送り手が参照を持ち続けた品物の裏返しが順で変わり、仕事の回数と`parks`、`shared_objects`がそれに従う。そうしたrunでもスケジュールによらないのは`tasks`、`timers`、`dropped_failures`、`completions`で、`channels_swept`は次の条件のときだけである。`tasks`と`timers`はプログラムが決め (`timers`は、操作がもう終わっていた期限の待ちも数えるため)、`dropped_failures`は最初の失敗がどれかによらないので、この3つはタスクの順で変わらない。`channels_swept`はrunの終わりに閉じていないか品物の残ったchannelの数で、どのchannelが閉じずに残るか、品物が残るかがプログラムで決まるときだけ、タスクの順で変わらない。`try_send`の成否や、受け手が早く止まるかが順で変わると、残る品物も変わる。

driverの操作を使うrunでは、仕事の回数 (`evidence_steps`、`yields`、`rc_increments`、`allocations`など) もスケジュールで変わる。操作が受け付けで終わるかが順で変わり、終わった操作の待ちはperformも切り替えもしないためである。`parks`と`completions`は上のとおり変わらない。

`cancels` はスケジュールで変わる。取り消しが届くと、届いた時点からそのタスクの仕事が変わるためである。

`Seeded`の下では、`parks`もseedで変わる。項の予算が切れた所で譲った再開はタスクの予算を戻すので、タスクの予算が切れる位置が変わるためである (「操作の予算」)。`par`でforkするrunと`compute`の仕事を出すrunでは、`peak_objects`もスケジュールで変わる。まだ始めていない仕事がいつどのworkerで動くかが、どのworkerが取るかで変わるためである (「仕事の一覧」)。

回復 ([オブジェクトモデル](object-model.md)の「回復」) の仕事 (写すための確保と`dup`) は数えない。回復はヒープを入れ替えるので、エンジンは、捨てる古いヒープが実行でした仕事を積算に足し、新しいヒープが写すためにした仕事を起点にして引く。`peak_objects`は、積算の最大と新しいヒープの最大の大きい方である。写している間の、古いヒープと新しいヒープを合わせた物体の数は数えない。

workerが複数あるrunでは、`RunStats`はrunが作ったすべてのworkerの合算である。`Ctx`とヒープの回数はworker 0と、抜けたworkerがworker 0に返した値をすべて足し、登録表の回数はrunに1つの登録表が数えたものをそのまま使う。`peak_objects`は最大を取る。分かれたrunのメインのworkerのヒープも、worker 1..N-1のヒープと同じく畳み込む。worker `k` (`k` ≥ 1) のヒープが`Ctx`を作るときに確保するダミーの物体は実行の仕事ではないので、`allocations`に入れない。こうして、スケジュールによらない欄 (上) は、workerの数によらずworkerが1つのrunと同じになる。`Finished`の`stats`のほかの欄は`RunStats`の欄ではなく、`--stats`にも出さない。

どの回数も時間ではなく、仕事か物体を数える。そのため、2乗の時間にならないことと、ループが物体を溜めないことを、ふだんのテストで確かめられる ([テスト戦略](../implementation/testing.md)の「性能のテスト」)。

## lockの順位

スケジューラのlockはどれも`rank.rs`を通して、`PoisonError::into_inner`で取る。lockの下でpanicしたスレッドは、状態を1回の代入が残すとおりに残したからである。順位は2つある。

| 順位 | lock |
|---|---|
| 1 | 登録表 (`cells::Shared`) |
| 2 | スケジューラのほかのすべてのlock。各workerの欄、眠りの集合、止まりの記録、runの確定した終わり、runの門と始まりの柵、`Scripts`がworker 0で続けて使う`Ctx`である |

順位2のlockは、ほかの順位2のlockを持たないときにだけ取り、順位2のlockを持つ間は登録表を取らない。だからスレッドが持つのは、多くても登録表と、その下の1つの順位2のlockである。順位2のlockの下で条件変数を待つスレッドは、待つ間ほかのlockを取らないので、印はそのまま残る。登録表を中でlockする`cells`の関数を呼ぶことも、登録表を取ることに数える。デバッグのビルドでは、スレッドローカルな値がスレッドの持つlockを記録し、表明が違反を止める。同じ表明が、`Policy::at`をlockを持たずに呼ぶことを確かめる。リリースのビルドは何も記録しない。

スケジューラのファイルは、登録表を`rank::registry`で取り、`&Shared`を取る`cells`の関数をどれも`rank::cells`を通して呼ぶ。どちらも、順位2のlockを持たず、登録表もまだ持たないことを表明する。`cells`は登録表を持ったまま`Mailer`のメソッドを呼ぶので、そのどれもが`rank::under_registry`で順位1の印を付ける。この印は真偽ではなく、guardが上げ下げする深さである。スケジューラのファイルの呼び出しは入れ子になり (`rank::cells`、`cells`、`Mailer`の順)、エンジンの行の呼び出しは`Mailer`で1回だけ印を付けるからである。`WorkerCore::shared`を通して登録表をlockするエンジンの行は、表明の外にある。それでよいのは、スケジューラのほかのlockが`eml_sched`の外に見えず、行はそのどれも持てないからである。登録表のlockを持つ行は、それを取る核のメソッドを呼ばない。`own_driver`の最初の呼び出し、`open_gate`、`release_gate`、タイマーのある区画の上の`now_floor`と`now_ceil`である。表明は行自身のlockを見ないので、そうした呼び出しは自分で行き詰まる。`Mail`と`HostBin`のlockは`cells`の中にあって何も呼び返さないので、順位の外にある。`eml_heap`の留めの表のlockも、ほかのlockを取らない葉のlockなので、順位の外にある。プロファイラの登録の表のmutex ([プロファイラ](profile.md)の「登録の表」) も順位の外にある。workerがそれを取るのは`on_worker`で登録するときと退くときだけで、どちらのときもスケジューラのlockを1つも持たない。samplerのスレッドがmutexの下で呼ぶエンジンの状態の閉包は、atomicを1つ読むだけでlockを取らない ([ネイティブの実行系](native.md)の「プロファイルの登録」)。

## フック

`Policy::at(&self, worker, point)`は、その地点を行うworkerが、行う前に、lockを持たずに呼ぶ。`Point::Kernel(label)`は`eml_steps`のカーネルの手順か効果 (`eml_steps::Label`) で、それを行うインタプリタの頭にある1つの文が知らせる。`Point::Shell(point)`は、どのカーネルも決めない、シェルの5つの地点の1つである。`JoinWait` (`wait_join`が最初の区間を取る前)、`Linger` (joinの居残りの前と、探す側の`IncSearching`の後の居残りの前)、`Submit` (hostが操作を自分のdriverに出す前)、`HandBack` (hostが完了を持ち主に渡すために`cells`を呼ぶ前)、`Leave` (ループを出るworkerがすべての欄を終える前) である。ループは自分の手順を、空きの手順と判定は自分の効果 (`Gate`も含む) を知らせ、シェルは5つの地点をすべて知らせる。

`at`は、スケジューラが読むものを何も決めない。テストは、`at`の中でworkerを止めて、交互の順を強いる。方針の`pick`と`budget`は、次の項と項の予算を決める (「workerのループ」「操作の予算」)。方針は`Sched`の値で選ぶ。`InOrder` (既定)と`Seeded(seed)`の2つで、`Copy`である。`RunConfig::with_sched`で渡す。`eml run`はいつも既定の`InOrder`で動き、CLIでほかの方針は選べない。`Seeded`は、決定的なテストのための方針である。`Sched::InOrder`は`InOrder`を選び、それは頭を選び、その予算は切れない。`Sched::Seeded(seed)`は`Seeded`を選ぶ。worker `k`の擬似乱数の列は`splitmix64(seed ^ k)`から始まるsplitmix64で、メインのworkerの`k`はNである。`Standard::of(sched, k)`は、`sched`がworker `k`のために選ぶ方針を作る。

`Signs`は各workerのフックの値を自分の`Arc`に持つので、runの後もそれを持つ読み手が届くのは、workerごとのアトミックな値だけで、ヒープの語には届かない。`WorkerCore::signs`がそれを返す。`current`は、エントリが動いているタスクのセルの番号の即値、仕事の項では`JOB_TAG`と仕事を取った一覧のworkerの番号の和、どちらでもなければ`NO_CELL`で、項を開くときと閉じるときに書く。phase (`Phase`) は、項を開いてから`Run`、workerが空きの手順を動かす間 (worker 0では判定も含む) は`Idle`、その後でまた`Run`である。workerが`wait_join`で条件変数に待つ間、phaseは`Join`である。メインのworkerのphaseは、`Park`で待ち、`Pending::run`の中にいない間は`Park`である。phaseの値は`Run`、`Idle`、`Join`、`Park`の4つで、数はこの順に0から3、名前は`"run"`、`"idle"`、`"join"`、`"park"`である (`Phase::NAMES`)。数と名前は固定なので、プロファイルの記録のファイルに持ってよい。プロファイル用のビルドでは、エンジンがworkerを記録に登録するときに渡す状態の閉包がphaseを読む ([ネイティブの実行系](native.md)の「プロファイルの登録」)。空きの手順の間にdriverの中で眠るworkerは、`Idle`を示す。スタックの範囲は、workerのスタックの組`(base, top)`である。エンジンはそのworkerのスレッドでスタックを測ったときに、`WorkerCore::set_stack`で1回だけ書く。それまで`Signs::stack(k)`は`None`を返し、エンジンが測らないworkerでは、runの間ずっと`None`である。書き手は`top`を最後に`Release`で書き、読み手は`top`を先に`Acquire`で読むので、`top`が見えれば一緒に書いた`base`も見える。スケジューラのどれも、これらの値を読まない。

## 証明すること

Verusは、workerの数がいくつでも、どちらの時計でも、カーネルの呼び出しのどの並びも、誰が呼んでも、カーネルの値 (`Board`、`Slot`、`Set`、`Hand`) をどう組み合わせても、それぞれの値が属するインスタンスの機械`proto`の実行であることを証明する。公開の関数はカーネルの値を多くて1つ取り、その`requires`はその値の`wf`だけなので、ほかのboardの手で呼んでも、その手はそのboardのkitしか持ち上げない。また、`running`、`sleepers`、`searching`、`owed`と一覧の長さ`listed`が、数えるものに等しく、溢れないことも証明する。deckの語の4つの操作 (載せる、取り戻す、盗む、片付ける) は、どれも1回のアトミックな操作の中でその遷移を行い、セルはその許しを持つ者だけが読み書きする。kitと欄が許しを持つセルは空で、deckの語が許しを持つセルは仕事を持つので、forkの書き込みが仕事を上書きすることはない。だから、段に書いた仕事は、持ち主の取り戻しか1人の盗む側の訪れのどちらか1つにだけ返る。盗まれた段は、持ち主がその`Joined`を取って片付けるまで使い直さない。機械とその不変条件は`eml_steps`の`proto.rs`にある。カーネルの関数は、状態を変えるたびとworkerの位置を動かすたびにその遷移を行い、状態を読むときはそのトークンを持つ。位置を動かさないただの読み (`Board::holds()`、`Slot::sleeps()`、`Slot::open_len()`など) は、トークンを持って読むが遷移を行わない ([アーキテクチャ](../implementation/architecture.md)の「`eml_steps`の内部」)。カーネルのアトミックな語はvstdのアトミックな型で、どの操作も`SeqCst`である。

空きの手順には入口`Search`もある。その最初の効果`IncSearching`は、機械の遷移`inc_searching`が`Roam`の位置から受け付ける。入口`Idle`の`IncSleepers`を`inc_sleepers`が受け付けるのと同じ形である。`Board::shows_work`は、deckの語と`listed`をただ読むだけである。遷移を行わず、何も決めないので、どの主張もそれに触れない。

Verusはまた、14の主張を証明する (`eml_steps`の`claims.rs`)。1つ目は判定の手順の関数`verdict::step_spec`についての主張である。次の5つと、runの終わりについての5つは機械についての主張である。そのうち`claims::an_end_is_never_undone`は機械のどの遷移についても述べ、ほかは機械の到達できるどの状態でも成り立つ。だから、機械がいつでも認める`wake`と`send`はそれらを偽にしない。残りの3つは、機械とrunの外のものの組について述べる。runの外のもの (登録表の事実、mail、`NOTICE`、止まり、時計) は`eml_steps`の`world.rs`が環境の手順として書き、どの手順も下の「信頼の一覧」の行に拠る。組は機械の遷移か環境の手順で動き、`world.rs`は、組の到達できるどの状態でも組の不変条件が成り立つことを証明する。`wake`と`send`も組の遷移なので、この3つも偽にしない。

- `claims::a_closed_root_ends_the_verdict`: `Count`がほかのworkerを読まず、`Lists`が載った仕事を読まず、`Registry`が閉じた根を読み、`Own`の読みがみな静かなら (止めるビットがなく、受け箱、`woken`、ほかのworkerの`running`、`owed`、mail、`NOTICE`のどれもない)、`Start`から進めた判定は`RootClosed`で終わる。期限、操作、シグナルを待つタスク、`holds`が何であっても、driverが進めないと答えていてもいなくても同じである
- `claims::the_verdict_ends_only_when_quiet`: 判定が`Own`の後に`RootClosed`、`Deadlock`か`Advance`と答えるとき、`Own`が`running`を読んだ時点で次が成り立っていた。(1) ループを出ていないworkerはみな眠った形にあり、worker 0のほかのworkerは、同じ判定の`Count`が0を読んでから途切れずにそうだった。(2) `WakeZero`を負うworkerはなく、起こしを運ぶworker (積んだ後でまだ`waiting`を読んでいない出す側、受け渡しを決めてまだ行っていないworker、`Wake`の相手を持つworker) もなかった。(3) ループを出たworkerのものも含め、どの開いた一覧も空で、ループを出ていないworkerのdeckの語は0だった。ループを出たworkerのdeckについては述べない。workerがループを出るのはENDの後だけで (ST-1)、そのworkerに残った段はrunの終わりの確かめが読む (「runの終わり」)。証明が述べることが狭くなるのはここだけである。(4) ループを出ていないworkerの受け箱はどれも空だった。worker 0の受け箱は、`Own`が自分の欄を読んだときにも空だった。(5) joinで待つworkerはなかった。`Own`が`running`を読んだ後の`wake`と`send`は除かない。どの行も、ループを出たworkerがいてもいなくても成り立つ
- `claims::the_clock_is_held_at_rest`: worker 0が時計を持つ間 (`hold`から`free`まで)、runは仮想の時計で動き、ループを出ていないほかのworkerはみな休んでいる。休むとは、位置が`Park`の最初の手順の後から時計の門を通るまでにあることである。これは位置についての主張である。休むworkerが項を動かさず何も集めないことはST-2に拠る。位置を使わない手順 (受け箱を空けること、自分の一覧から取ること、join、deckを伸ばすこと、`holds`) を、機械はいつでも認めるからである
- `claims::no_listed_job_is_stranded`: ループを出たworkerも去るところのworkerもいない間、どれかの開いた一覧に仕事があるか、どれかのdeckに段が載っていれば、眠った形にない取る側のworker (分かれた席のメインのworkerでないworker) がいるか、起こしを運ぶworker (積んだ後でまだ`waiting`を読んでいない出す側、受け渡しを決めてまだ行っていないworker、`Wake`の相手を持つworker) がいる。取る側は自分の一覧に仕事があるうちは眠らず、どのworkerもdeckにforkを残すうちは眠らない (`Park`が拒む)。メインのworkerは自分の一覧を見ずに眠り、その一覧を守るのは出すことの`waiting`の読みである。取る側がどれも眠った形にあるなら、運ばれる起こしはその仕事のためのものである。仕事のある一覧はメインのworkerのもので、メインのworker自身が起こしを運び、`Wake`の相手を持つならそれは取る側である。ENDの後については何も述べない
- `claims::a_resting_worker_has_no_fork`: 眠った形にあるか、`Roam`から入った位置にあるか、判定の位置にあるworkerは、forkを残さず何も負わず、そのdeckの語は0である
- `claims::a_worker_without_a_fork_has_no_loan`: forkを残さず何も負わないworkerのdeckの語は0で、その欄の`lent`は空で、受け箱に`Joined`はない。workerが受け箱を取るのはこの形のときだけなので、受け箱を取る所は`Joined`に会わない (「`par`のforkとjoin」)
- `claims::an_ended_slot_stays_awake`: 終わった欄は眠った形になく、joinでも待たない。欄を終える遷移は位置を読まないので、誰が欄を終えたかにも、その欄のworkerの位置にもよらない。`Park`は終わった欄を眠った形にせず、`join_begin`はそれを待たせない
- `claims::an_end_is_never_undone`: 機械のどの遷移の後も、欄の数は変わらず、終わった欄は終わったままで、`swept`は減らない。だから、ほかのrunの終わりの主張は、`swept`が欄の数に達した後のどの状態でも成り立つ
- `claims::the_end_blocks_nobody`: 欄を順に終えた数`swept`が欄の数に等しければ、すべての欄は終わっていて、どのworkerも眠った形になく、joinで待たず、動けない形にない。動けないとは、`claims::every_block_is_the_end_or_waits_on_a_source`と同じ意味である
- `claims::a_worker_leaves_after_the_end`: 去るところのworkerか去ったworkerがいれば、`swept`は欄の数に等しい。workerが`running`から抜けるのは、worker 0もほかのworkerも、`swept`が欄の数に達した後だけである
- `claims::a_block_after_the_end_is_the_end`: `swept`が欄の数に等しい状態で、ループを出ていないworkerがみな動けないか時計の門で止められているなら、どのworkerもループを出ている。門で止められたworkerがいないのは`claims::every_block_is_the_end_or_waits_on_a_source`と同じ理由により、動けないworkerがいないのは`claims::the_end_blocks_nobody`による
- `claims::a_deadlock_has_no_source`: 判定が`Deadlock`と答えるとき、それを決めた判定の読みについて次が成り立つ。`Registry`は期限もシグナルを待つタスクも読まず、根は閉じていなかった。進行中の操作も読まなかったか、driverが何も進められないと答えていた。登録表の事実は、その判定の`Count`から`Own`が`running`を読んだ時点まで変わらず、`Registry`が読んだものはその時点の事実だった。登録表の事実を変えるのは、眠った形にないworkerと、ENDの後にループを出たworkerか呼ぶスレッドの片付けだけで (ST-6)、前者は`claims::the_verdict_ends_only_when_quiet`の (1) か`Own`の`woken`の読みが、後者はENDの後なので`Own`の止まりの読みが見るからである。`Own`は`holds`を偽と読み、mail、`NOTICE`、止まりもworker 0の欄の区間で静かと読んだ (ST-1)。`holds`を偽と読んだことはその読みについての事実で、その後に`holds`が立つことは除かない
- `claims::the_clock_moves_only_while_held`: 仮想の時計の値が変わるのは、worker 0が時計を持つ間 (`hold`から`free`まで) だけである。それは環境の手順の仮定 (ST-4) で、主張の中身は`claims::the_clock_is_held_at_rest`との組み合わせである。時計が変わるとき、ループを出ていないほかのworkerはみな休んでいる。休むworkerは項を動かさず何も集めないので (ST-2)、時計が変わるのは、worker 0のほかのworkerが項を動かさず何も集めない間だけである
- `claims::every_block_is_the_end_or_waits_on_a_source`: ループを出ていないworkerがみな動けないか時計の門で止められているとき、次が成り立つ。動けないとは、joinで待ち、待つ仕事の`Joined`が受け箱にないか、worker 0なら判定の`Wait`か`WaitUntil`で、ほかのworkerなら`Sleep`で眠った形にあることで、門で止められているとは、worker 0が時計を進める間に`Gate`の前にいることである。待つ仕事の`Joined`が受け箱にあれば、待つworkerはそれを取れる。門で止められたworkerはいない。門が閉じているのはworker 0が時計を持つ間だけで、そのworker 0は動けない形にないからである。時計を持つことは、期限のあるdriverの待ちである (ST-4)。worker 0が判定で眠った形にあるなら、ループを出たworkerも去るところのworkerもいない。機械の不変条件により、去るworkerはすべての欄を終えた後にいて、終わったworker 0の欄は眠った形にないからである。止まりがなければ、joinで待つworkerはなく、worker 0は判定で眠った形にあり、判定の待つ源が立っている。源とは、期限、進行中の操作、シグナルを待つタスク、`holds`のどれかか、`holds`を下ろした呼び出しがまだworker 0を起こしていないことである。joinで待つworkerの仕事を持つworkerは、カーネルが持つworkerの`Park`を断るので眠った形になく、止まりがなければループを出ていないので、動けないならそれもjoinで待つ。ほかの欄から取るのはforkを残さず何も負わず何も持たないworkerだけなので、この待ちの列は仕事を取った順に進み、どこかで動けるworkerに行き着く。ほかのworkerが眠った形のままでいる間の待ちは、最後の`Own`の読みが決めたもので、その読みは今の登録表の事実か、worker 0を起こすものを読んだ。`holds`もその下ろしもなければ、worker 0の待ちは、今の登録表の事実に`verdict::decide_spec`が答える効果である。止まりがあれば、その止まりを読んだ`Own`の後の判定は`Stop`と答える

証明が捕まえないもの。これらはシェルのテスト、explorer、TSan、Miriが確かめる。

- 眠りを終えた区間の後の鳴らしが届かないこと (ST-2)。カーネルは鳴らしを`#[must_use]`の値として返すだけである
- 偽の引数の事実。`Delist`での`other`と、次の効果の前に集める決まりも含む (ST-1)
- driverが何も進められないという答え (`stalled`) が、いつの事実か。`claims::a_deadlock_has_no_source`が読むのは、その判定の`Count`の前のdriverの待ちの時点の答えで (ST-1)、その答えから`Count`までの間は主張もexplorerも見ない
- 行われないままの外からの起こし (ST-5)
- 誰が行うか。機械は行う者を区別しないので、呼び手自身でないworkerの番号での呼び出しも機械の実行である。そのworkerがちょうどその位置にいなければ、カーネルは誤用と答える (ST-2)
- `Listed`などの誤用の答えが起きないこと。これはループと生成したコードの性質 (項は戻る前に自分のforkをjoinする) である
- runが進み続けること (explorerの表明 (6) と (7)、[テスト戦略](../implementation/testing.md)の「`eml_steps`の検証」)
- 盗む側の訪れの繰り返しが終わること。`Raced`はどれも持ち主の済んだ手順なのでrunは進むが、1人の持ち主にいつまでも負け続ける盗む側は除かない
- 訪れの順 (セルの仕事を先に取ること)。機械はどちらの順も認め、テストとexplorerが確かめる
- 誤用の答えか誤りの後、workerのスレッドは止まるか、記録した止まりを読むまで動き続ける。どちらでもworkerは機械の中でその位置に残り、機械についての主張は、そのとき、その位置から動かないworkerについて述べる。誤りはその前に記録する。runの終わりについての主張は、`swept`が欄の数に達した時点から成り立つ。`swept`は欄を順に終えたときだけ進むので、これはすべての欄が終わったことより強い。それより前の状態のうち、ループを出るworkerが欄を終えている途中の状態は、explorerが欄を1つずつ終えるモデルで確かめる。ループを出るworkerのスレッドがすべての欄を終えること、つまり欄を終えずに終わるスレッドがないことはST-2に拠り、シェルのテストが確かめる。ループを出てから`leave`が`Left`と答えるまで、workerは機械の中で、ループを出たときの位置にいる。去るところのworkerとは、`leave`の呼び出しの中の一瞬のことである。だから、ループを出ていないworkerについて述べる主張は、このworkerをループを出ておらず眠った形にないworkerとして数え、この間に一覧に残った仕事については意味のあることを述べない。`Stranded`と答えられたworkerがその後に何をするかについて、証明は何も述べない
- 居残りが上限の中で終わること、workerがどちらの入口 (`Search`か`Idle`) から入るか。どちらの入口から入っても機械が認める実行なので、入口を誤っても、探索と居残りが1回増えるか、居残りが1回減るだけである。そのため、これは信頼の一覧の行でもない
- `cells`の意味 (タスクの持ち主の置き方と、起こしたタスクが知らせを受けること)
- 昇格前のfork。それは持ち主のworkerの輪 (`Worker.latent`) にだけあり、ほかのスレッドはそれを名指せないので、スレッドをまたぐ進行はこれに頼らない。機械が見るのは、昇格が`Hand::offer`で載せた後の仕事だけである。輪は検証していない`eml_runtime`のスレッドごとの状態で、生成したコードの`par`の形がそれを動かす。主張にしても、その形を仮定することになり、シェルの検査以上のことは示せない。だから輪の規則 (左の順、昇格の親のID、`wait_join`の前の空の輪、普通に戻った項の空の輪) は、どのビルドでもシェルが確かめる ([ネイティブの実行系](native.md)の「`par`」)

## 信頼の一覧

Verusが`eml_heap`と`eml_steps`について証明することのほかに、スケジューラの記憶の安全が拠りどころにするもの。スケジューラ自身のファイルの`unsafe`のブロックはどれも、拠りどころにする行か約束を名指す。`cells`のブロックはそのmoduleの「呼ぶ側の約束」に拠る。スケジューラが使う`eml_io`の`doorbell.rs`のブロックはSM-8に拠る。そのファイルは`eml_io`のもので、`eml_sched`の`every_unsafe_block_has_its_reason`は読まない。

A群、シェルによるカーネルの実行。カーネルはプロトコルの状態とそのどの読み書きも機械`proto`に結びつける (「証明すること」)。A群は、その結びつけがカーネルの外で拠りどころにするものである。結びつけはほかに、Verus、vstd、`verus_state_machines_macros`のVerusSyncのトークンの規則に拠る。

- ST-1、事実: シェルがカーネルの関数に渡す事実 (止めるビットと止まりの記録、`mail.pending`、`NOTICE`、登録表の`timer`、`ops`、`signal_waiters`、`root`、`ready`、`other`、driverの待ちの答え) は真で、仕様が定める所で読む。`Own`では、シェルはmail、`NOTICE`、止まりの事実を、2つのカーネルの呼び出しの間に、worker 0の欄の同じ区間の中で読む。シェルは、ENDを立ててからworkerをループから出す (最初の`close`の前)。ENDは`finish`の中の`clear_end`まで下りない。`finish`は、ほかのすべてのworkerのスレッドをjoinした後に動く (join自身がpanicしたときを除く)。止めるビットと止まりの記録は、runの始まりから`clear_end`までどれも下りない。runの間は誰も`Control::clear`も`begin_run`も呼ばない。`begin_run`を呼ぶのは、workerのスレッドを作る前のrunの始めの`sequence::run`だけで、出荷するコードで`Control::clear`を呼ぶのは、runとrunの間のREPL (`crates/eml_cli/src/repl.rs`) だけである。テストが呼ぶのも、runとrunの間か、runのない`Control`の上だけである。`Park`では、シェルは止まりの事実を欄の同じ区間の中で読む。`world.rs`のモデルは`clear_end`の前までを扱い、その後はどのworkerのスレッドもカーネルを呼ばない
- ST-2、待ち、鳴らし、行う者: シェルが待つのは、カーネルの関数が待てと答えた所だけで、待ちから戻るたびにカーネルに入り直す。鳴らしを返すカーネルの関数の区間の後には、その欄の条件変数、`Park`のwaker、driverのwakerを鳴らす。wakerは、鳴らしを後の待ちまで覚えている (`crates/eml_io/tests/real.rs`の`wakes_before_a_wait_end_only_that_wait`)。シェルはworker `k`の手順を、worker `k`のスレッドでだけ、手順の関数が与える順に呼ぶ。worker `k`の手は、worker `k`のスレッドの核だけが持つ。`Gate`が`Held`と答えた後、workerはworker 0の欄で待って聞き直し、`Passed`までほかに何もしない。ループを出るworkerのスレッドは、すべての欄を順に`close`し、それぞれが答えた鳴らしを行い、それから`leave`を呼ぶ (`end::a_leaving_worker_wakes_a_sleeping_peer`、`par::a_join_wait_sees_end`、`crates/eml_sched/src/run.rs`の`a_stranded_leave_still_ends_every_slot`)
- ST-3: `std::sync::Mutex`、`Condvar`、スレッドのparkは、文書のとおりに動く
- ST-4、時計: 仮想の時計の値が変わるのは、真と答えた`hold`から`free`までの間の、worker 0の期限のあるdriverの待ちの中だけである。期限が今より後でない待ち (`look_once`と`look_at_os`の待ち) は、その間の外でも入るが、時計を動かさない (`crates/eml_io/tests/test_driver.rs`の`a_wait_until_now_leaves_the_clock`)。仮想の時計のrunでは、worker 0のほかのworkerは自分のdriverの待ちを持たない。`world.rs`の環境の手順`the_clock_moves`がこれを書く
- ST-5、外からの起こし: 次の起こしは行われる。各項目に、それを確かめるテストを挙げる。crateを書かない名前は`crates/eml_sched/tests`のものである
  - `ring_hosts`: `io::a_handle_dropped_for_an_awake_host_is_closed`、`io::a_handle_dropped_during_the_verdict_is_closed`
  - `wake_due`: `clock::a_timer_on_a_peer_advances_the_virtual_clock`
  - 中継の後の監視のスレッド: `signals::a_relayed_signal_wakes_a_waiter_on_another_worker`と、`crates/eml_sched/src/monitor.rs`の`a_relay_wakes_every_sleeping_worker`
  - 止めるビットの後の監視のスレッド: `signals::an_interrupt_wakes_a_parked_worker_without_a_doorbell`と、`crates/eml_sched/src/monitor.rs`の`a_stop_bit_wakes_every_sleeping_worker`
  - `holds`を下ろすゲートとGUIの起こし: `gates::lowering_holds_alone_wakes_worker_0`と、`crates/eml_jit/tests/gui.rs`の`a_panicking_run_is_reaped_and_a_later_deadlock_is_reported`
- ST-6、登録表: 登録表の事実 (期限、進行中の操作、シグナルを待つタスク、根のスコープ) が変わるのは、眠った形にないworkerによるときと、ENDが立った後に、ループを終えたworker (カーネルが`leave`に`Left`と答えなかったworkerも含む) か呼ぶスレッドが片付けるとき (`quiesce_driver`の`Registry::quiesced`、`finish`の`sweep_all`) だけである。眠った形に入る途中の`Slot::park`の呼び出しの中のworkerは、`running`に数えられていても登録表を変えない。runの外から来るもの (メインのworkerのタスクを起こす`poke`とゲートを放すこと、監視のスレッドの中継、プールのスレッド、`Drop`) は、この4つの事実を変えない。runの外からメインのworkerのタスクを起こす`poke`は、`holds`が真の間だけ認める (`Park`が`Pending::set_holds`で守る約束、「ゲート」)。`world.rs`の環境の手順`a_worker_moves_the_registry`と`a_worker_after_end_moves_the_registry`がこれを書く。`the_outside_moves_the_registry`は`holds`が真の間の変化も認める。そうした書き手はないが、モデルを広く保ち、主張はそれでも成り立つ

B群、スケジューラの境界の約束。

- SM-5、`Exec`の約束: `with`は、このworkerのスレッドの核と`Ctx`を自分の閉包にだけ貸し、閉包が戻った後はどちらの借用も持たない。`enter`をまたいで、呼ぶ側は`Exec`のポインタから導いたものを何も持たない。`enter`はその`Ctx`の上で項を1つ動かし、panicを捕まえたときは`Halt::Panicked`を返す。`with`は、panicが`with`か`enter`から巻き戻った後と、`enter`が`Halt::Panicked`を返した後にもまた呼ばれうる。そのときスケジューラの閉包は核だけを読み書きする。ループの外で`Ctx`を借りる閉包は片付けのものだけで、それは`Ok`を返したループの後にだけ動く。仕事の項は、`enter`が`Ok`を返す前に、終わり (`End`) を渡して`WorkerCore::set_end`を1回呼ぶ。終わりの語は仕事のIDの下で参照を1つ持ち、項は`set_end`の後にその参照を持たない。`set_end`の後、項のworkerは終わりの語から届くどの局所の物体にも届かず、終わりの語は、それを受け取るworkerについて`Heap::transfer_back`の`# Safety`を満たす ([オブジェクトモデル](object-model.md)の「`transfer_back`」)。ほかの項は`set_end`を呼ばない
- SM-6、`Marked`と`Moved`の作り方: `cells`の外では、語は`Marked`か`Moved`としてだけworkerの間を移る。`Marked`の作り方はどれも、語を移せる形にした`share`を名指す。作り方は2つある。`Marked::placed`は、`cells::Registry::start`が`Post::place`を呼ぶ前にタスクの論理的なIDへ`share`したタスクの閉包である。`fork::mark`は、送り手のスレッドで`reclaim_if_due`の後に受け手へ`share`した語で、`compute`の仕事の閉包と`par`の右の子の閉包である。`fork::mark`はそれを`Marked::shared`で作り、ほかにこれを呼ぶものはない。`Moved`は`share`を名指さない。その1つの参照は送り手から受け手へ移り、送り手は参照を持たない。作るのは`fork::send_back`だけで、項が終わりの語の1つの参照を核に渡した後に (SM-5)、取られた右の子の終わり (`End`) を`Moved::end`で包む。`Moved`が運ぶ語は終わりの語1つだけである。`Done::Cell`の終わりがセルを通して移るのと同じである
- SM-7、`cells`の約束の広げ方と`here`: `sequence::run`を呼ぶ側は、`cells`のC3が登録表について請け負うように、エンジンがrunの`WorkerCore`を通して行うことをすべて請け負う。`schedule`と`set_end`で置く語と、`Here`とともに`cells`の関数に渡す語はC2を、渡す`Ctx`はC1を守り、登録表はC1からC4を守る呼ぶ側だけが動かす。`WorkerCore::here`は`unsafe fn`で、その結果は`cells`の関数にだけ渡す。`WorkerCore::own_driver`も`unsafe fn`で、その借用がdriverの`submit`、`cancel`、`completions`、`wait`、`quiesce`に届くのは`cells`の関数を通してだけである。だから`Here`の`post` (`Mailer`) を呼ぶのは`cells`の関数だけで、登録表を持ったまま呼ぶ。プールの仕事が留めを通して読み書きする範囲は、`eml_heap`のT17に拠る
- SM-8、`eml_io`の`doorbell.rs`の`libc`の呼び出し: doorbellが持つ2つのfdへの`pipe`、`fcntl`、`write`、`poll`、`read`、`close`と、OSの場所を返す関数を通した`errno`である
- SM-9、`Workers`の約束: `on_worker`は、workerの自分のスレッドで1回だけ動く。callbackを呼ぶ前に、そのスレッドで、runの所有者の表の上に`Ctx::for_worker`で`Ctx`を作る。callbackは多くても1回呼ぶ。callbackの外でpanicせず (`Workers::policy`と`Workers::stack`も)、巻き戻しが`Ctx`をリークするように持つ。核をそのスレッドで落とし、`Ctx`を切り離して落とさずに`Retired`に入れて返す。ただし`Start.session`のあるrunでは、worker 0は、呼ぶスレッドがセッションのために作った`Ctx`か、セッションの前のrunが返した`Ctx`を使ってよく、その`Ctx`もほかの`Ctx`と同じく`Retired`で返す。その`Ctx`は、このrunの`config.control`の上に作ったものである。`Ctx`は止める理由のビットと終了コードを自分の`Control`で読み書きするので、ほかの`Control`の`Ctx`はこのrunのENDを見ないからである。止まったrunの後、呼ぶ側は、次のrunに渡す前に`Ctx`を回復するか落とす。worker 0で`Halt::Panicked`があった後と、どれかの`driver_kept`が真のrunの後の`Ctx`は、呼ぶ側が落とさず、たどらず、回復せずに漏らす
