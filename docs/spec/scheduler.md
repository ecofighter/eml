# スケジューラ

位置づけ: 規範。

## 範囲

この文書は、`eml_sched`のスケジューラを定める。ネイティブのコードはこのスケジューラの上で動き、根の項にだけ入る ([ネイティブの実行系](native.md)の「実行の始めと終わり」)。テストは、項がRustの閉包である`Exec`、`Script`を通してこれを動かす。VMは自分のスケジューラを動かし、それは[VM](vm.md)が定める。

スケジューラの判断は`eml_steps`の関数で、Verusで証明してある ([アーキテクチャ](../implementation/architecture.md)の「`eml_steps`の内部」)。この文書は、スケジューラがそれをどう行うかを述べる。runの手順は、2つの席でN個のworkerを動かす。合わせた席では呼ぶスレッドがworker 0で、`main`と根のスコープとそのタスクを動かし、ほかのworkerはそれぞれ自分のスレッドで、そこに置いたタスクと、取った仕事を動かす。分かれた席では呼ぶスレッドはメインのworkerで、固定したタスクを`Park`を通して動かし、worker 0は自分のスレッドで動く。各節は、今あるものを述べる。

## もの

| もの | 定義 | workerの間を移るか |
|---|---|---|
| worker | OSのスレッド1つ、`Ctx`1つ、ヒープ1つ、受け箱1つ、準備のできた列1つ、開いた一覧1つ、本物の時計ではI/Oのdriver1つ。worker 0は`main`を動かし、時計、判定、ENDを持つ。メインのworkerは呼ぶスレッドの上の追加のworkerで、取り替えられる`Park`を持つ。workerの番号`k`は、その欄と止める語を指す。論理的なworker IDではない | - |
| タスク | `Async`のタスク。登録表のセルと、待つ間はその継続である | 置いた後は移らない |
| 根のタスク | `main`の行が`Async`を持つとき、`main`を動かすタスク | 移らない |
| 仕事 | まだ始めていない`Job { g: Marked, id, site, done }`。開いた一覧の中にだけある | 始まるまで。取られるだけで、送られない |
| 子 | 始めた仕事か、親のフレームの中で動く`par`の子 (左の子はいつも、右の子は誰も取らなかったとき) | 移らない |
| 項 | `Exec::enter`が終わりか次の待ちまで動かすもの。`main` (`Item::Root(Root::Main)`)、タスクのエントリ (`Item::Entry`)、結果の項 (`Item::Root(Root::Result)`)、取った仕事である | 移らない |

スケジューラ自身の型は次のとおりである。

- `WorkerCore`は、workerが自分で持つスケジューラの部分で、workerの番号、方針、準備のできた列、`main`が置いた根のスコープ、動いている仕事の項が置いた終わりを持つ。workerのI/Oのdriverも持ち、workerはそれを自分のスレッドで作り、そこで落とす (「I/Oの受け持ち」)。`Send`ではなく、workerのスレッドだけが持つ。`Env`がfactoryに渡し、`Exec::with`が項の間に貸す。公開の作り方はない
- `Entry`はタスクの項で、タスクのセル、タスクの論理的なID、始め方 (`EntryKind`。始める、再開する、操作の後に再開する)、項が参照を1つ持つ語 (閉包か継続) を持つ
- `Job`は、まだ始めていない仕事である。閉包`g`を`Marked`として持ち、論理的なID、エンジンの`site`、ループが仕事の終わりをどうするかを表す`Done`を持つ。`fork::fork`と`fork::fork_cell`が作る (「仕事の一覧」「`par`のforkとjoin」)
- `Signs`は、各workerのフックの値を持つ (「フック」)
- `Run`は、1つのrunのworkerが分け合う状態で、workerごとの欄 (知らせの受け箱、開いた一覧、眠った形、joinの待ち、条件変数、一覧の仕事の数)、空きの手順の4つの数、眠りの集合、止まりの記録を持つ (「眠りと起こし」)。各欄は、そのworkerのdriverのwakerとbinも持ち、それはdriverを作るときに1回だけ書く。分かれた席のrunでは、メインのworkerの欄と`holds`も持つ (「ゲート」)。runのスレッドは`Arc`を通してこれを分け合う
- `Notice`は、workerがほかのworkerに送る知らせで、`Place`、`Wake`、`Cancel`、`Joined`と、I/Oの受け持ちの3つの知らせ`Submit`、`CancelIo`、`Completion`のどれかである (「眠りと起こし」「I/Oの受け持ち」)。運ぶ語は`Marked`と`Moved`だけである
- `Exec`はエンジンの、1つのworkerの項を動かすものである。`Workers`はrunのworkerのfactoryである (「runの手順」)
- `Halt`は、workerが止まる理由を表す (「runの手順」)

## workerのループ

`drive`はworkerのループで、`eml_steps::plan::next`のただ1つのインタプリタである。繰り返しのたびに事実 (`plan::Facts`) を集め、`next`に手順を尋ね、それを行う。`Exec::enter`を呼ぶのは`drive`だけで、`drive`を呼ぶのは`sequence`のmoduleだけである。ループは手順を行う前に、それを`Point::Kernel(Label::Loop(step))`として方針に知らせる (「フック」)。

ループは次の事実を自分で持つ。根の状態 (「根」)、今の準備のできた列の通りに残る項の数、最後の`Inbox`の手順かループの始めの後に、それぞれの源 (切り離した仕事、ほかのworkerの仕事、driver) を見たかである。`WorkerCore`は、何も取らなかった最後の`Detached`の後に、workerがセルの仕事を積んだかを持つ。ループが`next`に渡す事実はどれも、ループが読んだものか、ループが行った手順が書いたものである。例外は1つで、メインのworkerの待ちからの起き上がりと、静かでなかったそのparkは「driverを見たか」を下ろすので、その次の番は戻る前に自分のdriverを見る。下ろした事実は、ループにその手順をもう1回行わせるだけである。

workerはループの始めに、自分のIDを1回だけ読む。ヒープの論理的なworker IDで、新しいヒープでは0、貸した`Ctx`ではセッションの今のIDである。workerは項の間をこのIDで過ごす。

ループの手順は次のとおりである。

- `Stop`: workerの止める語に止めるビット (`INTERRUPT`、`TERMINATE`、`MEMORY`、`END`のどれか。`NOTICE`は含まない) が立っているか、このworkerが止まりを記録した。項の`Halt`はすぐにループを出る。ループが続く間にこのworkerが記録したスケジューラの誤りは、次の手順であるこの手順でループを出る。止まりがまだ記録されていなければ、ループはこの手順のために読んだ語で、`INTERRUPT`、`TERMINATE`、`MEMORY`のうちこの順で最初に立っているものの`RunFault::Stopped`を記録し、戻る。ENDだけでは何も記録しない。ENDは理由にならない。立てた者が理由を記録したか、runが成功したかのどちらかだからである
- `Root(Main)`: worker 0が`Item::Root(Root::Main)`に1回だけ入る。`main`が`WorkerCore::set_root`で根のスコープを置いていれば根は開き、置いていなければループは`main`の後で戻る。`enter`が`Err(halt)`を返すと、ループはどの`Halt`でも`Cause::Halt`を記録し、同じ`halt`を返す。どの項でも同じである。`enter`が`Halt`を返すとき、エンジンはその誤りをそのworkerの`Retired`のために持つ
- `Root(Result)`: 判定が根のスコープの閉じたことを読んだ後、worker 0が`Item::Root(Root::Result)`に1回だけ入り、その後でループは戻る
- `Inbox`: 通りが終わり、源を見た後で、受け箱に知らせがあるか、知らせを集めるよう求められているか、mailを見る借りがあってmailに項があるか、準備のできた列が空でないか、何も取らなかった最後の`Detached`の後にセルの仕事を積んだ。workerは`NOTICE`を下ろし、受け箱の知らせを取って届いた順に1つの登録表の区間で処理し、自分が取ってよいmailの項を処理し (`cells::drain`)、それらが再開するタスクを準備のできた列に積み、そのときの列の項の数だけを動かす通りを始める。知らせとmailの項は、その前の集めがもう取っていることがある。受け箱の`Joined`の知らせは内部の誤りである (「`par`のforkとjoin」)。この手順は、源を見たことの3つの事実を消す
- `Ready`: 通りに項が残っている。workerは、方針が通りに残る項から選ぶ項 (`Policy::pick`。`InOrder`では頭の項) を準備のできた列から取り、動かす。通りの間に積んだ項は、次の通りで動く。頭でない選びは`Counts.reorders`に数え、残る項の数以上の位置の選びは内部の誤り`the policy picks past the ready pass`である
- `Detached`: workerは自分の一覧の仕事を取って動かす (「仕事の一覧」)。なければ、自分の一覧を見る借りはもうない
- `Foreign`: 準備のできた列が空のときだけ、workerはほかのworkerの一覧の仕事を取って動かす (「仕事の一覧」)
- `Look`: workerは、自分のdriverに出した操作があれば、まず今の時刻を期限としてOSを1回見る。次に、受け箱に知らせがあるか、mailを見る借りがあってmailに項があれば、`Inbox`と同じ手順で受け箱を取る。`NOTICE`を下ろし、知らせを届いた順に取り、自分が取ってよいmailの項を処理する (`cells::drain`)。完了を適用するのはその後である。だから、操作を完了させる出来事より前に送った取り消しは、このworkerのタスクが通りの中で積んだものも、ほかのworkerが知らせで送ったものも、その完了より先に取る。取り消しはタスクの操作に印を付け、その完了はタスクを`Cancelled`で再開する。前の`Look`が当てた完了は、もうタスクを`Woke`で再開している。driverに出した操作があるか、ほかのworkerがこのworkerのbinにハンドルを落としていれば、workerは完了を集める。完了をその記録に置き、自分が持ち主のものを適用してそれが再開するタスクを準備のできた列に積み、ほかのworkerの記録は持ち主に`Completion`で知らせる。その後で、自分の区画の期限の来たタイマーを外す (「時計」)。最後に、このworkerがbinを満たしたhostを起こす (「I/Oの受け持ち」)。driverを持たないworkerも、同じ条件で先に受け箱を取り、その後は期限の来たタイマーを外し、binを満たしたhostを起こすだけである
- `Idle`: 準備のできた項がなく、受け箱は空で、mailと自分の一覧を見る借りがなく、知らせを集めるよう求められておらず、どの源も見た。workerは空きの手順を動かす (「眠りと起こし」)。worker 0の眠りは判定である (「判定」)
- `Return`: 根が終わったか、`main`が根のスコープを置かず、worker 0のループが`Ok(())`を返す。メインのworkerのループは、どの源も見た後で準備のできた列が空のときにも何も書かずに戻り、`Park`へ行く (「メインのworker」)。worker 1..N-1のループは、`Stop`でだけ戻る

workerは項を動かすか完了を集めると、mailを見る借りを負う。借りは、mailに項を見つけた`Look`か、次に受け箱を取るとき (`Inbox`か集め) に返す。workerがmailの旗を読むのは、この借りがある間だけである。ほかのworkerの`Cancel`は旗を立てたままにし、それを取るのは持ち主だけなので、毎回旗を読むworkerは、持ち主が項の中にいる間、空きにならない。1つのworkerだけが取ってよい項 (持ち主が自分の項から積む`Cancel`) と、どのworkerにも知らせない項 (workerのヒープが包みを落とす所で積む`HandleDropped`) は、項を開いてからそのworkerの次の`Inbox`までの間に、そのworkerのスレッドで積まれるので、積んだworkerが集める。`Park`はmailを読まず、判定の`Own`は旗そのものを読む。

項は安全点で自分のworkerの`NOTICE`を下ろしてよく、何も集めない。ループは項の後にこのビットを要らない。知らせはビットが立つ前に受け箱にあり、項を動かしたworkerはmailを見るからである。1つの項の中では、完了を集めず、ほかのworkerがこのworkerに回した操作をdriverに出さず、中継したシグナルをこのworkerは届けない。どれも、そのworkerの次の`Look`か`Inbox`を待つ。だから長い項は、そのworkerが受け持つI/Oを遅らせる。

項を開くときは、どのビルドでも、`evv`が`()`であること、yieldの途中でないこと、置いた失敗がないことを確かめる。速いモードの`switch_task`は、`Ctx`の持つ語を新しいIDが持つことを求め、これらがそれを満たすからである。その後でループは、項を`current`に書き、phaseに`Run`を書き、`switch_task`で項のIDに切り替える。タスクのエントリはタスクのID (`Entry.worker`) の下で、取った仕事は`Job.id`の下で、根の項はworkerのIDの下で動く。`Ok`を返した項を閉じるときは、`evv`とyieldについて同じ2つを確かめ、`current`に`NO_CELL`を書き、workerのIDに戻り、ほかのスレッドから受けた解放を取り込む (`reclaim_if_due`)。仕事の項なら、その後で仕事の終わりを渡す (「仕事の一覧」)。`Halt`を返した項は閉じない。`Halt::Stopped`の後はヒープが操作の間にあるので、ループは`switch_task((), ID, 0)`でworkerのIDに戻り、戻ってくる語、つまり止まった項の`evv`を放さずに捨てる。タスクのIDの節をworkerのIDの下で放すと検査モードでは`WrongOwner`になり、止まったrunのヒープは回復が取り替えるか落とすからである。したがって、panicしなかったrunの後、workerの`Ctx`はループの始めのIDの下にあり、新しいヒープに古いヒープのworker IDを与える回復は、セッションのIDを保つ。`Halt::Panicked`の後は、ループは`Ctx`にもヒープにも触れない。

準備のできた列は、積んだ順にエントリを持つ。`WorkerCore::schedule`は、`cells`の`Runnable`を`Entry`にする。`Runnable::Token`はtokenによる待ちで、スタックを持ったVMのエントリだけが作るので、`Internal("a token wait reached the native scheduler")`として記録する。スケジューラが渡す`depth_offset`の引数はどれも`0`である。エントリは語の参照を持ち、動かなかったエントリは語に触れずに`WorkerCore`と一緒に落とす。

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

動かすもののないworkerは、空きの手順`eml_steps::idle::step`を行う。インタプリタは効果を行う前に、それを`Point::Kernel(Label::Idle(effect))`として方針に知らせ、それが動く間、phaseは`Idle`である。各効果は1回のアトミックな操作か1つのlockの区間で、インタプリタはそこで読んだものだけを返す。例外は`Seen.other`で、区間の後に、worker自身だけが変えるものも読む (下)。何も見つけなかったworkerは眠った形になる。眠りの集合に入り、走査し、`Park`する。worker 0の眠りは判定である (「判定」)。worker 1..N-1のうち、driverを持つもの (本物の時計) は、wakerが鳴るかdriverが自分で戻るまで、自分の区画のいちばん早い期限を期限として、期限がなければ期限なしに、driverの中で眠る (「時計」)。driverを持たないものは、誰かが起こすまで自分の欄の条件変数で待ち、起きた後はdriverの待ちの後と同じく集める。仮想の時計でそれに期限の来たタイマーを運ぶのは、時計を進めたworker 0の起こしだけである。自分で戻ったdriverの待ちは、worker自身の欄の区間で眠った形を終え、workerはカーネルの次の効果の前に完了を集める。driverの待ちの後にカーネルへ返す答え (`Seen.other`) が真になるのは、待ちが自分で戻ったとき、受け箱に知らせがあるとき、止まりの途中のとき、集めた後で準備のできた列が空でないかループの受け箱の事実が立つときである。この答えは片側の事実で、理由なく真と答えても、ループが1周するだけである。ほかのworkerのただの起こしで終わった待ちも完了を集めることがあり、`Park`は準備のできた列もmailも読まないので、これがなければworkerはタスクが準備できたまままた眠る。静かでなかった`Park`は`woken`を下ろした。ただの起こしが運ぶのは`woken`だけである。driverは次の`wait`、`completions`、`quiesce`とdropのときにもbinのハンドルを閉じるので、driverの中で待ち続けるhostはそこで閉じる。集めることがそれを閉じるのは、driverの外で眠るhost (判定の条件変数の`Wait`にいるworker 0や、自分の`Park`にいるメインのworker) のためである。静かでなかった`Park`の後、workerはdriverの待ちの後と同じく集め、カーネルへの答えも同じように読む。その集めの失敗は記録し、答えは真である。メインのworkerの眠りは`Park`の待ちである (「メインのworkerの待ち」)。

各workerは、順位2のlockの下に欄を1つ持つ。知らせの受け箱、workerが眠った形にあるか (`sleeping`)、誰かが起こしたか (`woken`)、`wait_join`で待つか (`joining`)、worker 0が仮想の時計を進めているか (`advancing`)、条件変数、開いた一覧の仕事の数 (`listed`) である。`advancing`が立つのはメインのworkerの欄だけである (「時計」)。runは4つの数を持ち、どれも`SeqCst`で読み書きする (「信頼の一覧」のST-2)。眠った形にないworkerの数で欄の数 (Nで、分かれた席のrunではN+1) から始まる`running`、`sleepers`、`searching`、`running`を0にしてまだworker 0を起こしていない`Park`の数`owed`である。`sleepers`と`searching`は1つのアトミックな語を分け合い、出す側の`Probe`は2つを1回の読みで読む。カーネルのモデルは2つを1つの遷移で読むからである。

知らせ (`Notice`) は、タスクの持ち主のworkerに届く。`Place`は、`cells::Registry::start`がこのworkerを持ち主にしたタスクで、その閉包はタスクの論理的なIDへ共有にした`Marked`である (SM-6)。`Wake`は持ち主のタスクの起こし、`Cancel`は持ち主のタスクの取り消しで、受けたworkerがタスクを待ちから外す。`cells`は登録表を持ったまま`Mailer`を通してこれらを送るので、相手の欄のlockは登録表の下の順位2のlockである。持ち主は受け箱を取るとき (`Inbox`か集め) にこれらを処理する。`Joined`は取られた右の子の値を親のworkerに運び、それを取るのは`wait_join`だけである (「`par`のforkとjoin」)。runにないworkerへの知らせは内部の誤りである。`Submit`と`CancelIo`は操作のhostに届き、hostは操作を自分のdriverに出すか、driverに取り消しを求める。`Completion`は記録の持ち主に届き、持ち主はhostがそこに置いた結果を適用する (「I/Oの受け持ち」)。

4つの規則がこの手順を支える。

- 送ることは、相手の欄の1つの区間である。知らせを積み、相手が眠った形なら`woken`を立て、形を終えて相手を`running`にまた数える。相手の`NOTICE`のビットと条件変数を鳴らすのは区間の後である。眠った形を終えるのは眠る側ではなく起こす側なので、起こされたworkerは、何かを動かす前の、起こされた瞬間から`running`に数えられる。眠りの集合の起こし (`Wake`) とworker 0の起こし (`WakeZero`) も同じ区間である。`wait_join`で待つworkerは眠った形になく、`running`に数えられたままである。送ることや起こしの相手がそのようなworker (`joining`) なら、区間の後にその欄の条件変数だけを鳴らし、何も数えない。送ることはその`woken`をそのままにし、起こしは、眠っていないどのworkerとも同じくそれを立てる
- `Park`は、worker自身の欄の1つの区間である。受け箱、`woken`、止まりを読み直し、どれかがあれば`woken`を下ろして眠らない。そうでなければworkerは眠った形になり、`running`から抜ける。worker 0のほかのworkerは、`running`を減らす前に`owed`を上げ、減らしても0にならなかったら`owed`を下げ直す
- `Park`で`running`を0にしたworkerはworker 0を起こし (`WakeZero`)、同じ区間で`owed`を下げる。判定の`Own`は`running`、次に`owed`を読むので、worker 0がまだ起こされていないのに両方が0であるのを見ることはない
- 眠りを抜けたworkerは眠りの集合から自分を出し、そこでまだ集合にいたかを読む。起こしを渡す (眠りの集合からworkerを1つ取って起こす) のは、仕事を取ったときか、ほかのworkerの受け渡しが自分を集合から取り出していたときだけである。起こしを決めるのは出す側の`Probe`と仕事を取ったworkerだけで、集合から取り出されたworkerはその起こしを渡されている。知らせ、`WakeZero`、`wake_all`、自分で戻った待ちで起き、まだ集合にいたworkerは何も渡されておらず、何も渡さない。ほかの仕事なしに起きたworkerは仕事を探し、何も見つけなかったworkerはまた眠る。起こしは失われない。誰も取り出さなかった受け渡しは集合が空なのを見ており、集合の外のworkerはどれも、動いているか、受け渡しが決めた起こしが届く途中の眠りにあるか、`Park`する前に集合に入って走査する

止めるビットが立つと、すべてのworkerを起こす (`wake_all`) ので、眠った形のworkerは止まりを読んでループを出る。ループが戻ったworkerは`running`から抜ける。`Push`と`Probe`は出す側の効果で (「仕事の一覧」)、空きの手順がほかの所でそれを求めたら内部の誤りである。runの外で立てた止めるビットは、すべてのworkerを起こす監視のスレッドを通して、眠ったworkerに届く (「シグナルと監視のスレッド」)。

## 仕事の一覧

`compute`の仕事は、それを出すタスクが自分のworkerの開いた一覧に出し、それを取ったworkerの上で項として動く。`par`の右の子も、同じ一覧の仕事、joinの仕事である (「`par`のforkとjoin」)。仕事を運ぶ知らせはない。仕事はworkerが取るまで開いた一覧の中にだけあり、`Job`は`Clone`でないので1回だけ動く。

- `fork::fork_cell`は、タスク`submitter`のために仕事を出す。タスクのIDの下で`Heap::fork_worker`から新しい論理的なID`c`を取り、閉包`g`に`c`への印を付け (`fork::mark`。`reclaim_if_due`の後に`Heap::share`)、`Registry::new_job`で`c`と出したタスクを仕事のセルに記録し、`Job { g, id: c, site, done: Done::Cell(cell) }`を出す。`site`は仕事を動かすコードをエンジンに伝えるもので、スケジューラは読まない
- 各workerの欄は開いた一覧 (`eml_steps::open::Open`) を持ち、一覧は仕事を通し番号の順に持つ。一覧のどの操作もその欄のlockの1つの区間で、一覧の長さ`listed`は同じ区間で書く
- 出すことは項の中で、`Publish`から始まる空きの手順として動く。`Push`は自分の欄の1つの区間で、仕事を積み、`listed`を書く。次に出す側の`Probe`が、眠ったworkerがいて探すworkerがいないかを1回のアトミックな読みで読む。そうなら、出す側は起こしを渡す (`PassOn`、次に`Wake`)。セルの仕事を積んだworkerは、何も取らない`Detached`まで、自分の一覧を見る借りがある (`plan::Facts.own`)
- workerが仕事を取る所は3つある。`Detached`は自分の一覧の最も古いセルの仕事を取る。準備のできた列が空のときだけの`Foreign`と、空きの手順の`Scan`は、ほかのworkerの一覧の最も古い仕事を取る。どちらも、走査のたびに1つずつ進む始めの欄から、ほかのworkerの一覧をそれぞれその欄の1つの区間で1回ずつ訪れ、仕事のある最初の一覧から取る。ほかのworkerの一覧から取った仕事は数える (「runの手順」の`claims`)。ほかのworkerの一覧から仕事を取ったworkerは、その一覧での仕事の通し番号も一緒に受け取る
- 取った仕事は項`Item::Job(job)`である。ループはそれを`Job.id`の下で開き、`current`に仕事の印を書く (「フック」)。項は戻る前に、`WorkerCore::set_end`で終わりを置く。ループは項を閉じるとき、workerのIDに戻り、ほかのスレッドから受けた解放を取り込み (`reclaim_if_due`)、その後で終わりを渡す。`Done::Cell`では、`cells::finish_job`が終わりを仕事のセルに置き、終わりを待つ、仕事を出したタスクを起こす。終わりには印を付けない。終わりは移り、取ったworkerはその参照を持たないからである。出したタスクは、自分のIDの下で`Registry::take_job`、`Heap::transfer_back`、`Heap::retire_worker`によってそれを取り戻す。`Done::Join`の仕事の閉じ方は「`par`のforkとjoin」が定める。`set_end`は、終わりがまだ置かれていないことをどのビルドでも確かめる。終わりを置かずに戻った仕事の項と、終わりを置いたほかの項は、内部の誤りである。`Halt`の後、終わりは核に残り、放されないまま核とともに落ちる
- runが終わると、一覧は仕事とともに落ち、その仕事の語には触れない。成功したrunの終わりに一覧に残った仕事は、内部の誤りである (「runの終わり」)

## `par`のforkとjoin

`par`の右の子は、親のworkerの開いた一覧にあるjoinの仕事である。`fork::fork`は、親の今のIDの下でそれをforkする。`Heap::fork_worker`から新しい論理的なID`c`を取り、閉包`g`に`c`への印を付け (`fork::mark`。`reclaim_if_due`の後に`Heap::share`)、`Job { g, id: c, site, done: Done::Join { worker } }`を出す。`worker`は親のworkerの番号で、値の宛先にだけ使う。`fork`は`c`と、一覧が仕事に与えた通し番号を返す。左の子は、親のフレームで親のIDの下で動く。

joinはまず、自分の欄の1つの区間で、`fork::take_own(serial)`によって自分の仕事を取る。`Some(job)`は誰もそれを取らなかったことを表し、エンジンは右の子を親のフレームで`c`の下で動かし、その後で親のIDに戻る。`None`は、ほかのworkerがそれを取ったことを表す。workerのjoinは入れ子になるので、まだ一覧に載っている自分の仕事は最も新しいjoinの仕事である。その後ろに載ったより新しいjoinの仕事は、どのビルドでも`Internal("a join's own job is behind a newer one")`で、待ちではない。`None`の後、joinは`fork::wait_join(serial)`を呼ぶ。

ほかのworkerは、どの仕事とも同じく`Foreign`か走査でjoinの仕事を取り、その仕事の通し番号も一緒に受け取る (`Open::take_oldest`)。`Detached`が取るのはセルの仕事だけである。取られた子は、`c`の下で項として動く。それを閉じるとき、ループはworkerの自分のIDに戻って解放を取り込み、その後で、項が`WorkerCore::set_end`で置いた終わりを、`Notice::Joined { serial, value }`として親のworkerに送る (`fork::send_back`)。終わりには印を付けない。`Done::Cell`の終わりと同じく、終わりは移り、仕事を取ったworkerはその参照を持たないからである (「仕事の一覧」)。親のjoinは`Heap::transfer_back`でそれを自分のIDに戻す。だから子の終わりは、子がその場で動いたか取られたかによらず、同じ参照の数と印のまま親のjoinに届く。

`wait_join`は`Point::Shell(ShellPoint::JoinWait)`を知らせ、その後で自分の欄の区間で待つ。各区間は、自分の通し番号の`Joined`の知らせが受け箱にあればそれを取って値を返し、なければ止める語の`NOTICE`のほかの止めるビットの止まりを返し、どちらでもなければ`joining`を立て、phaseに`Join`を書き、欄の条件変数で待つ。待ちを出る区間は`joining`を下ろし、phaseに`Run`を書く。待ちの条件は、その知らせが受け箱にあるか、`NOTICE`のほかの止めるビットが立っていることだけである。ほかの知らせと`woken`はそのままにする。子は`IO`を持たないので、待ちは何も動かさず、driverを見ない。

`wait_join`の中のworkerは`running`に数えられたままなので、それが待つ間、判定は決まらず、仮想の時計も進まない。知らせを送ることと、`wake_all`を含むどの起こしも、区間の後でjoinで待つ相手の条件変数を鳴らす (「眠りと起こし」)。どの止まりも待ちに届く。runの終わりはENDを立ててからすべてのworkerを起こし、確保が立てたMEMORYのビットは、確保したworkerを止めてrunを終わらせる。`Counts.join_waits`は`wait_join`の呼び出しを数える。

`fork::join(ctx, right, c)`は親のIDの下で動く。解放を取り込み、`right`を`c`から移し戻し (`Heap::transfer_back`)、`c`を退かせる (`Heap::retire_worker`)。`right`は、その場で動いた子の結果か、`wait_join`が返した`Moved`の語である。ヒープの誤りは`TransferLeak`も含めて返し、エンジンはそれでrunを止める。

取られた子の実行時エラーはrunを終わらせる。その項が止まり、取ったworkerのループが止まりを記録してrunを終わらせ、親の待ちはその止まりで出る。ループが受け箱を取るとき (`Inbox`か集め) に会った`Joined`の知らせは、joinせずに戻った項が残したもので、`Internal("a joined notice reaches the loop")`である。ループの最後の`Inbox`の手順の後に届いた`Joined`の知らせは、ループの後の最後の取り出しとrunの終わりの確かめが扱う (「runの終わり」)。

項は戻る前に自分のしたforkをどれもjoinするので、項の間のworkerの一覧にjoinの仕事はない。`Ok`を返した項を閉じるとき、ループはworkerの自分の一覧をその欄の1つの区間で読み、まだそこに載っているjoinの仕事は`Internal("an item returns with a fork it did not join")`である。閉じる前にほかのworkerが取った仕事は、`Joined`の規則が見つける。

### 子の `evv`

子の`evv`は`()`である。`fork_join`の子は全域なので ([標準ライブラリ](stdlib.md) の「`Std.Par`」)、子は親のhandlerに届かない。子の中のhandlerは空の列に積む。子の中で、その中にhandlerがない操作を行うと、実行時エラー`no evidence of the effect is in the evv`になる。

### 子の誤り

子の中の実行時エラーは、次のように扱う。

- 止めたこと (割り込み、SIGTERM、確保量の上限) と `exit` が run を捨てたこと (`Stop::Ended`) は、どの worker の子でも、その worker をエントリへ戻す。run を終えるのは worker 0 で、同じビットを自分の語で読む。ヒープの誤り、内部の誤り、デッドロック ([I/O](io.md)の「時計と driver」) は子の中でもすぐに実行を止める。worker 0 の上なら今までどおり誤りで戻る。ほかの worker の上なら、その worker が run の致命的な誤りの欄に最初の書き手として誤りを書き、すべての worker の語に終わりのビットを立てて起こし、エントリへ戻る。worker 0 は終わりのビットを見て戻り、致命的な誤りの欄が埋まっていればその誤りを報告する。デッドロックは worker 0 だけが判定する
- そのほかの子の中の実行時エラー (深さの上限、externの誤り、子の中のhandlerが捕まえない`panic`) も、runを終わらせる。子に誤りの終わりはなく、joinは値だけを記録する。誤りが起きたworkerが、runの致命的な誤りの欄に書く。worker 0は、ループが誤りを返したときに、ほかのworkerを止める前に書く。ほかのworkerは最初の箇条書きのとおりである。失敗したタスクと、残ったすべてのタスクとjoinの節点は、巻き戻さずに捨てる
- 致命的な誤りの欄は最初に書かれた誤りを残し、何も置き換えない。そのため2つの子が失敗すると、runは、workerの数にも方針にもよらず、先に誤りが書かれた方を報告する。どちらの子の誤りが先かは、タイミングで変わりうる。workerが1つなら、最初の誤りがrunを終わらせ、もう一方の子は失敗しない。報告した誤りは回復も決める。ほかのworkerが後から書く誤りは、ヒープの誤りと内部の誤りも含めて報告せず、最初の誤りが許せば`Machine`は回復する。これで失うものはない。欄に書く者が複数いるrun (worker 1..N-1を作ったrunか、別のスレッドにメインのworkerがある分けたrun) は、セッションの根に届かない。workerは根のないrunでだけ作り、分けたrunは根に届くコードを断るので、回復は何も写さずにrunのすべてのヒープを捨てるためである。欄の誤りは、worker 0の成功した結果にも、静かな止まり (`exit`の終わり、割り込み、終了、確保量の上限) にも勝つ
- stdの`par`の子が捕まえない`Panic`は、joinに届かない。`par`が子の中で捕まえ、親で起こし直す ([標準ライブラリ](stdlib.md) の「`Std.Par`」)
- `vm::run` は誤りを返す前に `switch_to` で `ctx.switch_task((), エントリのタスクの ID, 0)` を呼び (タスクの上限の状態は `Stops`。[ネイティブの実行系](native.md)の「タスクの上限」)、ヒープの worker をエントリの ID に、`Ctx` の深さの上限をエントリのタスクのものに戻す。回復は新しいヒープの worker を古いヒープから写すので、次の入力はエントリの ID で始まる。返る語 (失敗したタスクの `evv`) は手放さずに捨てる。子の ID の節点をエントリの ID で手放すと、検査モードは `WrongOwner` を返すためである。誤りの後のヒープは、回復で置き換えるか (続けられる誤り。REPL も `execute` も同じ `run` を通る)、`Ctx` ごと落とすので (`is_broken` の誤り)、どちらでも古いヒープは丸ごと捨てる ([VM](vm.md)の「追記」、[オブジェクトモデル](object-model.md) の「回復」)。リークの確かめは置き換えた後のヒープを見るので、捨てた語は漏れに数えない

### `compute` の仕事

`Std.Async.compute` の仕事 ([標準ライブラリ](stdlib.md) の「`compute`」) は、左の子のない `par` の右の子と同じ形の `Task` で動く。join の節点を持たず、終わりを登録表の仕事のセルに置く ([タスク](tasks.md)の「セルと登録表」)。仕事を出したタスクは、ほかの `Async` の待ちと同じく継続だけになって待つ ([タスク](tasks.md)の「待ちの2種類」)。

`fork_job g` は、次の順に動く。

1. 今の `Task` のセルを読む。閉包 `g` は `fork_job` が消費する参照である
2. forkの手順2と3と同じく、仕事のIDを出し、まだ印のない根と`g`に印を付ける
3. 登録表の lock の下で仕事のセルを作る
4. 仕事の`Task`を作る。workerは仕事のID、`evv`は`()`、深さの起点`depth_offset`は0、状態は始まっていない (`Unstarted(g)`)、`boundaries`は番兵のjoin `JOB`だけで、`Task.job`に仕事のセルと`fork_job`の命令の位置を持つ。深さを0から数えるのはエントリの`Task`と同じ規則で、呼んだタスクがparkの後に作り直すフレームの数に`peak_stack`が左右されないためである
5. 仕事の `Task` を置く先を、fork の手順 7 と同じく決める。空いている worker `k` を取り出せれば、`placed_jobs` に1を足してから、`Child` の知らせで `k` に送る。`Task::placed` は持たせず、`in_flight` にも足さない。仕事の終わりは join の節点でなく仕事のセルを通って、出したタスクを起こすためである。仕事の `Task` の番号は受けた worker が振る。置かないときは、呼んだ worker の走れるタスクの列の後ろに入れる
6. 仕事のセルの番号を `Std.Async.Job` の即値で `dst` に書く

仕事に入るときは、まだ始まっていない右の子と同じく、仕事の ID に替えた後で `g` に `()` を適用する。そのときの誤りには、`fork_job` の命令の関数の名前と位置を付ける。命令は std の `compute` の中にあるので、位置は std の中である。仕事の中の `par` は、仕事の `Task` を親として fork し、join する。

仕事の本体が値で戻ると、`ChildDone`が境目を外して`boundaries`が空になる。`Task.job`があるので、joinの節点を引かずに次の順に終える。

1. 結果を仕事の終わりにする。終わりは値で、誤りの終わりはない
2. `heap.decref(ctx.switch_task((), 仕事の ID, 0))` で、仕事の ID のまま残りの `evv` を手放す
3. `ctx.switch_task((), その worker の run の始めの ID, 0)` で、ヒープの worker を戻す
4. 登録表の lock の下で仕事のセルに終わりを置き、待っているタスクがいれば起こしを route する ([タスク](tasks.md)の「セルと登録表」)。持ち主が自分なら再開の項を列の後ろに積み、ほかの worker なら受け箱に `Wake` を送る。ほかの worker に置いた仕事の起こしは、出したタスクの持ち主、つまり仕事を置いた worker の受け箱へ行く
5. タスクを捨てて、ほかのタスクに切り替える

route を切り替えより先に行うのは、起こしを受け箱に積んで相手を動いている形にしてから、この worker が眠るためである。順を逆にすると、worker 0 が `running` が 0 で受け箱も空なのを見て、デッドロックを誤って決めうる ([I/O](io.md)の「時計と driver」)。

仕事の中の実行時エラーは、深さの上限とほかのexternの誤りを含め、どれもその場でrunを止める。仕事のセルは誤りの終わりを持たないので、出したタスクが受け取ることはない。仕事の中で捕まえない`Panic`が、仕事の誤りとして終わることはない。stdの`compute`は仕事を`try_panic`の下で走らせる ([標準ライブラリ](stdlib.md) の「`compute`」)。

`take_job j` と `drop_job j` は、次の順に動く。

1. 登録表の lock の下で、終わった仕事のセルを放し、仕事の ID と終わりを取り出す。今のタスクが仕事を出したタスクでなければ内部の誤り `a task takes the job of another task` に、仕事が終わっていなければ内部の誤り `a job is taken before it ends` にする
2. lockを放してから、終わりの語を`heap.transfer_back(w, 仕事のID)`で今の局所に戻し、`heap.retire_worker(仕事のID)`でIDを退かせ、`Ctx::reclaim_if_due`を呼ぶ。`drop_job`でも同じである
3. `take_job`は値を`dst`に書く
4. `drop_job`は語を手放し、`()`を`dst`に書く

## 判定

準備のできた項がないとき、worker 0の眠りは判定である。判定は`eml_steps::verdict::step`のインタプリタで、それが動く間、phaseは`Idle`である。インタプリタは効果を行う前に、それを`Point::Kernel(Label::Verdict(effect))`として方針に知らせる。各効果は1回のアトミックな読みか1つの区間で、インタプリタはそこで読んだものだけを返す。例外は仮想の時計の`Registry`である。期限を読んだとき、worker 0は区間の後でdriverを作り、そのwakerとbinを置くので、登録表をもう1回取る (「時計」)。事実はそれでも1つの区間で読み、driverは`Own`より前に置くので、判定の決めることは変わらない。もう1つの例外は期限のある`Advance`で、2つのdriverの待ちの間にメインのworkerの欄の区間を1回取る (下)。runの時計 (仮想か本物か) はrunの間変わらず、最初の`pc`とともに入る。効果は次の事実を読む。

- `Count`: worker 0のほかのworkerが`running`に数えられているか
- `Lists`: どれかの欄の開いた一覧に仕事があるか。`listed`をlockなしで読むのはここだけで、`Count`の後である (ST-2)
- `Registry`: 1つの登録表の区間で、根のスコープが閉じたか、どれかの区画に期限 (予定のシグナルも含む) があるか、進行中の操作があるか、中継するシグナルを待つタスクがあるかを読む
- `Own`: worker 0の欄の1つの区間。受け箱、`woken`、`running`とその後に`owed`と`holds`、mailに項があるか、`NOTICE`、止まり (止めるビットか、このworkerが記録した止まり) を読む

`holds`は、中継するシグナルを待つタスクと同じく、起こしで終わる待ちの事実である (「ゲート」)。仮想の時計では判定はそれに`Wait`を、本物の時計では`WaitUntil`を決める。判定の待ちは3つある。`Wait` (仮想の時計でほかのworkerが動く間か、行き詰まったdriverの待ちの後) では、判定はworker 0の眠った形が終わるまで、その欄の条件変数で待つ。`WaitUntil` (本物の時計と、渡されたdriverのrun) では、worker 0は起こしか完了か自分の区画のいちばん早い期限まで、driverを持てばその中で、持たなければ欄の条件変数で待つ。期限のあるworker 0は、先にdriverを作る。ほかのworkerの期限は、それぞれが自分で待つ (「時計」)。`Advance` (仮想の時計) では、worker 0はdriverがなければ作り、タイマーがなければその中で期限なしに待つ。タイマーがあれば、まずdriverの中で期限なしに待つ。この待ちが操作を決着させ、プールの仕事を動かす。何かが完了したかwakerが鳴っていたとdriverが答えたら、時計を進めずに待ちを終える。そうでなければ、worker 0はメインのworkerの欄の区間で`running`を読み直す。どれかのworkerが`running`に数えられていれば、眠った形を終え、時計を進めずに待ちを終える。数えられていなければ、`advancing`を立ててメインのworkerが起きるのを止め、driverの中ですべての区画のいちばん早い期限まで待つ。それで仮想の時計はその期限まで進む。worker 0は期限の来たほかの区画の持ち主を起こして集め、それから`advancing`を下ろす (「時計」)。外からの入力なしには何も進まないと答えたdriver (`Ok(false)`) は、その答えを`stalled`として返すときは眠った形をそのままにし、判定はそれを`stalled`として読む。そうでなければ、worker 0は眠った形を終える。判定が`stalled`を返すのは、worker 0のdriverがrunのすべての操作を持つときだけで、仮想の時計、渡されたdriverのrun、worker 0がrunのただ1つの欄である本物の時計である。ほかのrunでは、期限のないworker 0は期限`u64::MAX`で待ち、driverが何も持たなくても入力なしには戻らない。runが待つ操作は、ほかのworkerのdriverにありうるからである。`stalled`と答えなかった`WaitUntil`と`Advance`の後、worker 0は、待ちが自分で戻っていれば欄の区間で眠った形を終え、次の効果の前に完了と期限の来たタイマーを集める。driverの誤りは`RunFault::Driver`でrunを終える。判定は、`RootClosed` (根は`Closed`になる)、`Deadlock` (`RunFault::Deadlock`として記録する)、`Restart`か`Stop`で終わる。`Restart`と`RootClosed`は、worker 0がまだ眠った形ならその欄の1つの区間で形を終えて空きの手順に戻る。`Restart`は`woken`も下ろすので、worker 0は空きの手順に戻る前に集める。空きの手順が起こしを渡すのは、受け渡しがworker 0を眠りの集合から取り出していたときだけである (「眠りと起こし」)。`Deadlock`と`Stop`ではループを出る。

## I/Oの受け持ち

workerのI/Oのdriverは、その`WorkerCore`の欄である。workerはそれを自分のスレッドで作り、そこで落とすので、driverがほかのスレッドへ移ることはない。操作のhostは、そのdriverが操作を動かすworkerである。新しいハンドルを作る操作 (listen、connect、仕事、ファイルを開くこと) のhostは`WorkerCore::host`で、本物の時計ではworker自身、仮想の時計と渡されたdriverのrunではworker 0である。既にあるハンドルへの操作のhostは、そのハンドルを結んだworkerである。listenerと接続したストリームは、それを作ったdriverに留まる。本物のdriverが受け入れたストリームは、最初の操作までどのdriverにも結ばれず、その操作を出したworkerのdriverがそれを引き取る。`Std.Stream`が開いたファイルは、開くときに結ぶ。

`WorkerCore::own_driver`はworkerのdriverを貸す。自分の操作のhostで、まだdriverを持たないworkerは、そのときにrunの時間の基準 (`RunClock::driver`) から、自分のスレッドでdriverを作る。仮想の時計では、worker 0のほかのworkerはdriverを持たず、`own_driver`は`None`を返す。driverを初めて貸すか待つ前に、workerはそのwakerを自分の欄に、binを自分の欄と登録表に置く。だから起こしはdriverのwakerを鳴らし、ほかのworkerが落としたハンドルはbinに届く。借用は`RefMut`なので、エンジンの行はそれを`WorkerCore::here`と一緒に持ち、両方を`cells`の関数に渡す。持っている間にもう一度求めるのは内部の誤りである。workerの終わりの手順がdriverを落とした後で、そのdriverを求めるのは内部の誤り`the worker's driver is retired`である。`own_driver`は`unsafe fn`である。行がdriverの`submit`、`cancel`、`completions`、`wait`、`quiesce`に届くのは`cells`の関数を通してだけである。鍵への完了は、どのdriverから来たかによらずその鍵の記録を終え、鍵はrunで1つの空間だからである。

ほかのworkerがhostである操作をタスクが出したworkerは、同じ登録表の区間でhostに`Submit`を送る。hostはそれを受け箱を取るとき (`Inbox`か集め) に取り、`ShellPoint::Submit`を知らせた後で、操作を自分のdriverに出す。もうほかのworkerのdriverにある操作の取り消しはhostへの`CancelIo`で、hostは自分のdriverに取り消しを求める。ほかのworkerのタスクの記録に完了が届くと、hostは結果を記録に置き、タスクがそれを待つときだけ持ち主に`Completion`を送る。完了を渡すために`cells`を呼ぶ前に、hostは`ShellPoint::HandBack`を知らせる。持ち主は受け箱を取るとき (`Inbox`か集め) に結果を適用する。workerがdriverの完了を集めるのは、`Look`の手順、行き詰まりを答えなかったdriverの待ちの後、静かでなかった`Park`の後と、判定の`Restart`の後である。どの集めも、受け箱に知らせがあれば、完了を適用する前に受け箱を取る。binのための起こし (`Run::ring_hosts`) はただの起こしで、運ぶのは`woken`だけである。workerの`woken`を下ろす者 (`Park`の区間、driverの待ちの終わり、メインのworkerの起き上がり、判定の`Restart`) は、そのworkerにまた眠れるようになる前に集めさせ、workerはそのどれでも`running`に数えられている。workerは眠れるようになる前とjoinで待つ前に、自分がbinを満たしたhostを起こす。失敗した集めと受け箱の取り出しは、hostを起こさない。失敗は止まりを記録し、workerはループを出て、どのhostもdriverを静止させるときにbinのハンドルを閉じるからである。joinの待ちは取られた子が計算する間続くので、`fork::wait_join`は`ShellPoint::JoinWait`を知らせる前に`Run::ring_hosts`を呼ぶ。空きの手順の`Scan`が取った仕事の後には`Look`も`Inbox`も来ないので、worker 0とほかのworkerは、空きの手順に入るとき、最初の効果の前に`Run::ring_hosts`を呼ぶ。メインのworkerには自分の起こしは要らない。仕事を取らず、項を流した後にはいつも`Look`が来て、その集めが起こすからである。

渡されたdriver (`Start.driver`) はworker 0のもので、runは時刻をそれから読む。そのようなrunは、合わせた席でworkerを1つ持つ。Nが2以上か分かれた席では、`sequence::run`は何も始めず、driverを落とし、`Internal("an injected driver runs one worker")`を返す。時刻に答えるdriverを持つのはworker 0だけだからである。判定はそのようなrunを本物の時計の規則で扱う。渡されたdriverはR-3の全体を守る ([LIR](lir.md)の「エンジンの約束」)。それは`sequence::run`の`# Safety`が呼ぶ側に求めることである。

`Run::ring`は、wakerが鳴らしを覚えていること、つまり待ちの前の鳴らしが次の待ちを終わらせることに頼る。`eml_io`の3つのbackendとテストのdriverはこれを守り、渡されたdriverのwakerも守らなければならない。driverの待ちは、wakerが前に鳴っていたか、システムコールが割り込まれたので、理由なく戻ることがある。呼ぶ側は、どの待ちの後にも状態を読み直す。`Run::ring`が鳴らすwakerはどれも、欄の条件変数の後に、それぞれ自分のcatchの下で、順位2のlockを持たずに鳴らす。メインのworkerの`Park`のwakerと、driverを持つworkerのdriverのwakerである。driverのwakerのpanicは、そのdriverのworkerに`RunFault::Driver("the driver's waker panicked")`として記録し、鳴らしたスレッドはそのまま進む。記録は起こしではない。起きているworkerは、記録の後の次の手順で出る。鳴らすたびにwakerがpanicするdriverの中で眠るworkerは、ENDのものも含めてその鳴らしでは起きず、runはdriverの待ちが自分で戻るまで待つ。この記録だけを持つrunは、panicが終わりの`wake_all`で起きたときにも成功ではない。

## 時計

runの時間の基準 (`RunClock`) はrunの間変わらない。本物の時計はrunの始め (`epoch`) から数え、runのどのdriverもその基準で作る。仮想の時計は0から始まるrunに1つのミリ秒の数で、テストのdriverがそれを分け合う。渡されたdriverのrunは、時刻をそのdriverに聞く。`WorkerCore::now_ceil`は今の時刻を切り上げたミリ秒で読み、タイマーはこの時刻で登録する。`WorkerCore::now_floor`は切り捨てたミリ秒で読み、満期の判定と期限との比べはこの時刻を使う。そのため、本物の時計で`ms`ミリ秒のタイマーが早く満ちることはない。

タイマーは登録表の中の、待つタスクを持つworkerの区画にある。`RunConfig::signals`の仮想のシグナルは、worker 0の区画のタイマーである。runはどの項も動く前に、どのタイマーよりも先に、それを並びの順で載せるので、同じ期限ではプログラムのタイマーより先に満ちる。予定はどちらの時計でも載せる。

workerは、自分の区画の期限の来たタイマー、つまり期限が切り捨てた今の時刻以下のものを、期限の順に、同じ期限なら登録の順に外す。外すのは集めるたびで、ループの`Look`、空きの手順のdriverの待ちか条件変数の眠りの後、静かでなかった`Park`の後、判定のdriverの待ちと`Restart`の後である。満ちた時間の待ちのタイマーは、そのタスクを`Woke`で再開する。満ちた操作の待ちの期限は操作のhostに取り消しを頼み、タスクは取り消しの完了を当てるときに再開する。満ちた予定のシグナルは、それを待つタスクに届ける。区画にタイマーのないworkerは時計を読まない。

自分の区画に期限があり、自分のhostであるworkerは、空きの手順とメインのworkerのparkの入口で、眠った形になる前にdriverを作る。そのためwakerは眠る前に置かれ、`Park`の後の起こしもdriverの中の待ちを終わらせる。本物の時計では、どのworkerも自分の期限を自分で待つ。worker 1..N-1は自分のいちばん早い期限までdriverの中で眠る。メインのworkerの期限は、その3つの待ちのどれにも届く。`default_wait`は自分のいちばん早い期限まで待ち、`Pending::run`の`Wait`と`Park::wait`の`timeout`は期限までの残りを運ぶ。worker 0の`WaitUntil`は自分の区画のいちばん早い期限まで待つ。期限の来たメインのworkerは、ほかにすることがなくても、`Park`が戻るか`run`を呼んだときに起きる。

仮想の時計では、時計を進めるのはworker 0だけで、判定の`Advance`で進める。進めるのは、ほかのworkerが`running`に数えられておらず、一覧に仕事がなく、自分の事実が静かなときだけで、進める先はすべての区画のいちばん早い期限である。worker 0は、判定が`Own`より前にどれかの区画の期限を読んだときにdriverを作るので、`Own`の後、`Advance`の前に来た起こしは、時計を進めずにその待ちを終わらせる。メインのworkerはworker 0を起こさずに自分の眠りを終える (`Run::rise`) ので、`Advance`はメインのworkerの欄の区間で`running`を読み直し、worker 0が時計を進めて集め終えるまで、`Run::rise`はその欄の条件変数で待つ。そのため、時計が進むのはほかのworkerが数えられていない間だけで、メインのworkerは、worker 0が集め終えるまで新しい時刻で何も動かさない。worker 0の期限の来たタイマーと予定のシグナルは、その集めで満ちる。wakerが前に鳴っていたdriverの待ちは、何も進めずに戻ることがあり、そのとき判定はやり直すので、判定を何回通るかは定めない。時計を進めた後で、worker 0は期限の来たほかの区画の持ち主を起こし、それぞれは起こしの後に集めるときに自分のタイマーを外す。ほかのworkerが仕事かタスクを動かす間、判定は待ち、時計は進まない。閉じた根は、時計を後のタイマーやシグナルまで進める前にrunを終える。満ちたときに待つタスクのいない予定のシグナルは、聞く者のいなかったシグナルになり、runを止める (「シグナルと監視のスレッド」)。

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

runは、panicが出てはならない所で、走らなかった仕事と答えを落とす。走らなかった仕事は、受け付けの取り消しの地点で登録表のlockの下か、driverの静止で落ちる。答えは、取り消された取り出し、成功したrunの片付け、ほかのrunで登録表を落とすとき、driverを落とした後に答えが届いたプールのスレッドで落ちる。そのため`pool::submit`は、閉包と答えを、落とすことがcatchの下で動き、panicのpayloadを忘れる包みに入れる。仕事の閉包が持つものか値の`Drop`のpanicは、登録表のlockからも、`sequence::run`からも、`Park`のフレームからも出ない。閉包と値は、留めた範囲のほかは自分の記憶を持ち、driverに何も貸さないので、どのスレッドでいつ落としても`cells`のC4を守る。その`Drop`は、runが終わった後も含めて、どのスレッドで走っても正しくなければならない (`pool::submit`の`# Safety`)。1つ目のpanicが巻き戻す間の2つ目のpanicはプロセスを中止するので (Rustの規則)、出ないと言えるのは1つのpanicである。仕事、答え、runの共有の状態の`Drop`のpanicは、起きた所で捕まえ、どこにも記録しない。共有の状態を落とす前に終わり方は確定し、どの`Retired`もできていて、そこで落とすものはもう誰のものでもなく、記憶を貸していないので、呼ぶ側がすることは何も変わらないからである。

runの終わりに、どのworkerもrunの仕事の予算で自分のdriverを静止させる (「runの終わり」)。予算を過ぎてまだ列にある仕事は、静止するworkerのスレッドで走らずに落ち、まだ走っている仕事は見捨てる。見捨てた仕事は保留に数えないので、runはほかと同じく終わり、その答えは後でプールのスレッドかdriverとともに落ちる。仮想の時計のdriverは、静止で列のどの仕事も最後まで走らせ、答えを落とす。

## 操作の予算

タスクの項は操作の予算を持つ。ループは`Item::Entry`を開くときに、workerの方針から予算を引く (`Policy::budget`)。ほかの項の予算は切れない。`InOrder`の予算は切れず、`Seeded`は`1 + r % 128`を引く。`r`はworkerの擬似乱数の列の次の値である。`WorkerCore::spend`は予算から操作を1つ使い、予算が切れていれば真を返す。そのときエントリは譲るべきである。切れた予算は、次の項が開くまで切れたままである。128より短い予算が切れると、`Counts.reorders`に1つ数え、128以上の予算は切れても数えない。予算は`NonZeroU32`なので、切れた予算で開くエントリはない。スケジューラはエントリの中で何も切り替えない。予算が切れたときにエントリが何をするかは、エンジンが決める。ネイティブのコードで予算を使う行と、その答えを読む行は、[ネイティブの実行系](native.md)の「タスク」にある。

予算を使う行は、登録表のセルかchannelを読み書きするエントリの行のうち、`Std.Atomic`の4つの行を除いたものである。どの行も`spend`を1回呼ぶ。アトミックな操作は切り替える地点ではない。アトミックな行は譲れないので、そこで予算を使っても次に譲る位置が動くだけである。また、速いコードはアトミックな操作をインラインで行い、そこでは予算を使えないので、使えば速いコードと検査のコードが1つのseedの下で違うスケジュールで動く。予算を使う行は、workerのdriverを借りる (`WorkerCore::own_driver`) 前に予算を使う。`spend`は`&mut self`を取り、借用は`&self`を持つので、行はdriverを持つ間は予算を使えない。

この予算は、`cells`がタスクのセルに持つ操作の予算 ([標準ライブラリ](stdlib.md)の「操作の予算」) とは別で、`spend`はそちらに触れない。

## `Std.Atomic`の数の表

`counters.rs`は`Std.Atomic.Counter`の表を持つ。プロセスに1つの`static`の表で、どのrunとREPLの入力よりも長く生き、`Counter`を空けない。欄は`AtomicI64`で、`64 << b`個の欄を持つ26個の塊にある。塊は最初に要るときに1回だけ作り、動かさないので、欄の番地はプロセスが生きる間ずっと正しい。`Counter`は欄への参照を持ち、ネイティブのコードではその語は欄の番地である。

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

待ちの後と`run`の中で、メインのworkerは`running`に数えられる前に自分のdriverの完了を集めない。集めることは登録表の操作を下げ、判定は`running`を登録表より先に読むので、眠った形のまま集めたメインのworkerは、タスクが準備できている間にworker 0にデッドロックを決めさせうるからである。そのためメインのworkerは、driverに出した操作があるときも、ほかの起きる理由と同じく眠った形を終え、その番のループが`Look`でそれを集める。何も準備ができなければ、メインのworkerは番の後にまたparkする。待ちの後と`run`の中で、メインのworkerが起きているのは、眠った形にないときか、何かが起こしたか、受け箱に知らせがあるか、止まりの途中か、準備のできた列が空でないか、driverに出した操作があるか、自分の区画のタイマーの期限が来ているときである。そのときは欄の1つの区間 (`Run::rise`) で、まだ眠った形なら形を終えて自分を`running`に数え、`woken`を下ろし、空きの手順は`Work`に進む。そうでなければ眠りのままで、`Park`をまた待つ。仮想の時計では、この区間はまず、worker 0が時計を進めて集め終えるまで待つ (「時計」)。準備のできた列が空でなくなるのは`poke`がメインのworkerのタスクを起こした後だけで、`poke`はすぐに同じ区間を読む。

メインのworkerの眠った形を終えるどの起こしも、区間の後で欄の条件変数と`Park`のwakerを鳴らし、メインのworkerがdriverを持てばそのwakerも鳴らす (「I/Oの受け持ち」)。そのため、wakerを待つ`Park`は、parkの区間の後で待ちの前に来た起こしを逃さない。wakerはスケジューラのlockを取らず、待たない。鳴らしたときのwakerのpanicは鳴らした所で捕まえ、メインのworkerに`RunFault::Park("the park's waker panicked")`として記録する。鳴らしたworkerはそのまま進む。メインのworkerのループは記録の後、`Park`が戻るか`run`を呼んだときに出る。driverのwakerと同じく、この記録だけを持つrunは成功ではない。そのwakerだけを待つ`Park`はこの鳴らしでは起きず、runはそれが自分で戻るまで待つ。`Park`を落とした後も、`sequence::run`が戻るまではwakerが鳴らされることがあり、そのときの鳴らしは何もしない。

`Park`の待ちが返す誤りとその中のpanicは、`RunFault::Park`とその文 (panicでは`"the park panicked"`) でループを終える。`Park::wait`の失敗は、その待ちの`run`が`Stopping`と答えた後でも記録し、最初に記録した止まりが勝つ。`Pending`のメソッドはどれも、失敗の記録も含めて仕事をcatchの下で行う。捕まえたpanicはworkerのpanicとして記録し、同じ待ちの後の`run`の呼び出しは`Stopping`を返す。そのため、`Park`のフレームを越えるpanicはない。メインのworkerが待ちの中にいて`run`の中にいない間、phaseは`Park`である (「フック」)。

`park.rs`のdoc commentは、VMが守る約束を述べる。それがこの節と違う所 (driverに出した操作があるまま`Park`が戻ると、メインのworkerがdriverを見ることと、`poke`の後に`Park`が`run`を呼ぶか戻ること) では、この節がこのスケジューラの規則である。

## ゲート

ゲートは、旗と高々1つの待ち手を持つ登録表のセルである。`WorkerCore::open_gate`はゲートを開いてその番号を返し、`WorkerCore::release_gate`はそれを放す。もう放したゲートはそのままにし、タスクが待つゲートを放すのは、runを止める内部の誤りである。`Pending::poke(gate)`は、ゲートで待つタスクを`Woke`で起こし、待つタスクがなければ旗を立てる。放したゲートはそのままにする。起こしたタスクがメインのworkerのものなら準備のできた列に積み、ほかのworkerのものなら持ち主に送る。メインのworkerのタスクを起こす`poke`は、同じ呼び出しの中でメインのworkerの眠った形を終え、wakerを鳴らさない。そのため`Park`は、`poke`の後、同じ待ちの中で`run`を呼ぶか戻る。`poke`の後でwakerを待つ`Park`は、起こすもののないままメインのworkerを`running`に数えたままにし、判定と仮想の時計はそれを待つ。`Pending::release_gate`は`WorkerCore::release_gate`と同じことをする。どちらの誤りもメインのworkerに記録し、その待ちの後の`run`の呼び出しは`Stopping`を返す。

`holds`は、GUIのように`Park`がrunの外の待ちを持つことを表すrunの旗である。ゲートで待つタスクは判定のどの事実にも数えないので、`holds`が判定にデッドロックを決めさせない (「判定」)。判定の`Own`は`running`と`owed`の後にそれを読み、それへのどのアクセスも`SeqCst`である (「信頼の一覧」のST-2)。`Pending::set_holds`と`WorkerCore::swap_holds`がそれを書く。真から下ろした者はworker 0を起こす (`swap_holds`の後に`WorkerCore::wake(0)`) ので、それを待っていた判定はそれを読み直す。立てても誰も起こさない。`Counts.holds_raised`と`Counts.holds_lowered`は、`holds`を偽から真にした書き込みと、真から偽にした書き込みを数える。`WorkerCore::holds`はそれを読み、`WorkerCore::wake(k)`は、受け渡しの起こしと同じく、worker `k`をその欄の1つの区間で起こす。

## runの手順

`sequence::run`は、runのただ1つの手順である。`drive`を呼ぶのはmodule `sequence`の中だけで、このmoduleには`sequence::run`を通してだけ届く。`sequence::run`はただ1つの`Control::clear_end`を持つ。エンジンは、自分のworkerのfactory (`Workers`) と`Start`を渡してこれを呼ぶ。`Start`は、runのすべての`Ctx`の所有者の表、host、`RunConfig`で、`RunConfig`の`control`がrunの`Control`であり、workerの数Nはその`Control`のものである。合わせた席では呼ぶスレッドがworker 0である。分かれた席では呼ぶスレッドがメインのworkerで、worker 0はrunが始めるスレッドで動く (「メインのworker」)。worker 1..N-1は、runが始めるスレッドで動く。runの間にほかのrunかスレッドがrunの`Control`を使うと、止まり、終了コード、END、`NOTICE`が狂うが、それを避けるのは呼ぶ側の振る舞いの務めで、スケジューラのどの`unsafe`の操作も`Control`から読んだ値では守らないので、`sequence::run`の安全の約束には入らない ([LIR](lir.md)の「エンジンの約束」のR-1)。

`Workers::session`が真のfactoryは、セッションの`Ctx`のように、runより長く生きる`Ctx`をworker 0に貸す。そのrunは、合わせた席でworkerを1つだけ持つ。ほかの数のworkerか分かれた席では、`sequence::run`は何も始めず、`Internal("a session run has one worker")`を返す。ほかのworkerを持つrunの後では、生き残るヒープの物体がほかのworkerのページにありうるので、後の`Ctx::recover`がそのページを読むことになるからである。そのとき`Start.owners`は、貸した`Ctx`のヒープの表である。止まったrunの後、貸す側は、もう一度貸す前に`Ctx`を回復するか落とす。worker 0で`Halt::Panicked`があった後の貸した`Ctx`は、貸す側が落とさず、たどらず、回復しないものである。渡されたdriverを持つrunも、同じく合わせた席でworkerを1つ持つ (「I/Oの受け持ち」)。

1. `Workers::stack`が、runが始める各スレッドのスタックの大きさを、どのスレッドも始まる前に呼ぶスレッドで返す。分かれた席のrunでは、次に`Park`を作る (「メインのworkerの待ち」)。その後で`Control::begin_run`がrunの終わりの欄を開く
2. 呼ぶスレッドは、`eml_io`の`thread_scope`の中でrunのスレッドを始める。workerのスレッドはどれも`eml-worker-k`というOSのスレッドの名前を持ち、スタックの大きさがあれば、その大きさの予約の上で始まる ([ネイティブの実行系](native.md)の「安全点」)。scopeが返すハンドルは、スレッドを始めたスレッドがjoinし、scopeは、戻る前に始めたすべてのスレッドをjoinする。SIGINTとSIGTERMはworker 0に届く。合わせた席では呼ぶスレッドがworker 0で、worker 1..N-1を塞ぐ印を付けて始める。印の付いたスレッドは、本体が動く前に自分で2つのシグナルを塞ぐ。分かれた席では、呼ぶスレッドはまずworker 0を塞がずに始めるので、worker 0は呼ぶスレッドの塞ぎを受け継ぐ。その後で呼ぶスレッドは自分で2つのシグナルを塞ぎ (`driver::mask_calling_thread`)、そのguardは`sequence::run`が戻るときに前の塞ぎに戻す。worker 1..N-1は塞いで始める。runが監視のスレッドを持てば、呼ぶスレッドは最後にそれを塞いで始める (「シグナルと監視のスレッド」)。各スレッドは、すべてのスレッドを始めるまで門で待つ。始められないスレッドがあると、runはそのworkerに`Driver("cannot start a thread: ...")`を記録し、「始めない」で門を開き、始めたスレッドをjoinし、どのfactoryも動かないまま`finish`がrunを終える
3. 各workerのスレッドは、`Workers::policy`が返す方針でそのworkerの`WorkerCore`を作り、runのcallbackと`Env`を渡して`Workers::on_worker`を呼ぶ。`Env`は核とrunの共有の部分を渡す。factoryは、runの所有者の表の上に`Ctx::for_worker`で`Ctx`を作り、自分の`Exec`を組み、それへのポインタでcallbackを1回呼び、核をそのスレッドで落とし、`Ctx`を切り離して持つ`Retired`を返す
4. callbackはまず、すべてのworkerが着くか、callbackを呼ばずに去るまで、始まりの柵で待つ。だから、すべての`Ctx`ができる前に動く項はない。その後でループを動かす。workerのループが戻ったときが、理由によらず、runを終わらせる出来事である。callbackはpanicを記録し、方針に`Point::Shell(ShellPoint::Leave)`を知らせ、`Control::end_run`がすべての止める語にENDを立て、すべてのworkerを起こし、自分を`running`から抜く。記録と知らせはそれぞれ自分のcatchの下で動き、ENDはその後で立てるので、どちらがpanicしてもENDは立つ。柵の待ちがpanicしたら、それはそのworkerのpanicとして記録し、まだ数えていなかったworkerは去ったものとして数えるので、ほかのworkerが柵で待ち続けることはない。callbackを呼ばずに戻ったfactoryも同じ出来事で、`Internal("a worker left without running")`として記録し、柵で数える。その後のことは「runの終わり」が定める
5. 呼ぶスレッドのcallbackは、ループが終わった後に、ほかのすべてのスレッドを始めた順に (分かれた席ではworker 0、次にworker 1..N-1) joinし、その後で監視のスレッドを止めてjoinし (「シグナルと監視のスレッド」)、`finish`がrunを確定させる (「runの終わり」)。最初に記録した止まりが勝ち、終了コードは`Control::exit_code`である。その後で`Control::clear_end`がENDを下ろす。確定がpanicしてもENDは下りる。確定は自分のcatchの下で動き、`clear_end`はcatchが何を返してもその後で動くからである。呼ぶスレッドのcallbackが動かなかったときは、runを終わらせる出来事、join、`finish`は、factoryが戻った後に`sequence::run`から動く
6. `sequence::run`は`Outcome { stop, exit, counts, retired }`を返す。`counts`は、runがworker 1..N-1のために始めたスレッドの数 (`workers`。分かれた席のworker 0のスレッドは数えない) と、始めたworkerとは別のworkerに置いたタスクの数 (`placed_tasks`)、ほかのworkerの一覧から取った仕事の数 (`claims`)、`wait_join`の呼び出しの数 (`join_waits`)、頭でない項の選びの数と128より短い予算が切れた数 (エントリごとに1回) の和 (`reorders`)、runが始めた固定したタスクの数 (`pinned_tasks`)、`holds`を立てた数と下ろした数 (`holds_raised`、`holds_lowered`) と、登録表が数えたタスクの仕事の、runの終わりの値 (`tasks`。`cells::TaskStats`。片付けるrunでは片付けの後の値で、片付けが放したchannelを`channels_swept`に数える) である。`Finished`は、このうち`claims`、`join_waits`、`reorders`のために同じ名前の欄を持ち、VMはどれも0を報告する。`retired`は、factoryを動かしたすべてのworkerの`Retired`をその場所とともに欄の順に持ち、worker 0のものが先で、メインのworkerのものが最後である

runの登録表 (`cells::Shared`) とそのmailは、runの中にある。登録表を片付けるのは成功したrunだけである (「runの終わり」)。runが終わると、登録表とすべての`WorkerCore`を落とし、それらにまだ残る語には触れない。

記録するのは`Stopped { worker, cause }`である。`cause`は、エンジンの`enter`が`Halt` (`Stopped`か`Panicked`) を返したときは`Cause::Halt`で、誤りはそのworkerの`Retired`にある。スケジューラ自身の理由のときは`Cause::Fault(RunFault)`である。最初に書いたものが勝つ。

### panic

ほかのworkerがまだ動きうる間は、どの巻き戻しも`Ctx`もヒープも落とさない。ほかのスレッドが共有の物体を持っているヒープは落としてはならないからである ([オブジェクトモデル](object-model.md)の「`share`」)。そのため次のようにする。

- `Halt`は、受け取る側が何をしてよいかで定める。`Stopped`は、workerが止まり、そのヒープが操作の間にあることを表す。`Panicked`は、workerが止まり、そのヒープが操作の途中にあるかもしれないことを表す。受け取る側はそのヒープを切り離し、その中の何もたどらず、確かめない。`Exec::enter`はどちらを返してもよく、エントリがRustのpanicを捕まえたエンジンは`Panicked`を返す。ループはそれを変えずに渡し、エンジンが誤りを持つので`Cause::Halt`として記録する。3つ目の変種はない
- runのcallbackは、すべての文がcatchの下にある1つの関数である。始まりの柵とループ、ループの終わり、最後の取り出し、呼ぶスレッドではjoinと`finish`がそれぞれ自分のcatchの下で動くので、そのどれかのpanicは`Internal("a worker thread panicked")`として記録され、後のものもそのまま動く。そのときcallbackは`Err(Halt::Panicked)`をfactoryに返す
- `Err(Halt::Panicked)`のとき、factoryは`Ctx`を切り離して包むだけで、それでも`Retired`を返す。`Outcome.retired`はすべてのworkerを持ち、panicしたworkerのヒープをどうするかは、runの後に呼ぶ側が決める
- `Ctx`を切り離すとは、それをどのスレッドのエンジンの状態からも外し、落とさずに`Retired`に入れることである。切り離した`Ctx`を落とすか、たどるか、回復するかは、runの後に呼ぶ側が決める。エンジンのエントリがヒープの操作の途中でpanicしうるときは、`Halt`が`Panicked`だったworkerについて、呼ぶ側はそのどれもしない。`Scripts`の項は閉包なので、`Halt::Panicked`の後のヒープが操作の途中にあるのは、閉包が操作の途中でpanicしたときだけである。そうしない閉包のテストは、戻ってきた`Ctx`を落としてよい
- runが持つ`Retired`はどれも、それを受け取る式から`Outcome`に移すまで`ManuallyDrop`の中にあり、その間の手順はどれもcatchの下で動く。ほかのworkerの`Retired`も、スレッドの根元からjoinを通して呼ぶスレッドに渡る間、`ManuallyDrop`の中にある。だからそのようなフレームの巻き戻しは、ヒープを落とさずにリークする
- factoryはcallbackの外でpanicせず、フレームの巻き戻しが`Ctx`を落とさずにリークするように`Ctx`を持つ。それでもフレームが巻き戻ったら、`sequence::run`はスレッドの根元で巻き戻しを捕まえ、`eml: a worker's set-up panicked outside its loop; aborting`をstderrに書き、プロセスを中止する。巻き戻しは`Ctx`をリークしたので、中止の前にほかのスレッドが解放した記憶を読むことはなく、中止は定義された終わりである。同じくcallbackの外で動く`Workers::policy`、`Workers::stack`、`Workers::session`のpanicも、同じように中止する
- `sequence::run`は、すべてのスレッドをjoinした後、runの共有の状態 (登録表を含む) を、確定した`Outcome`を持たない閉包のcatchの下で落とす。それが届く`Drop` (driverのwakerや仕事の値) のpanicは捕まえてpayloadを忘れ、runの終わり方は確定したとおりに残る
- 捕まえたpanicのpayloadは、自分のcatchの下で落とす。その落とし方の中のpanicのpayloadは忘れる。どのpanicも`sequence::run`の外に出ない

## runの終わり

runは、どの道でも同じように終わる。成功、`exit`、どれかのworkerの`Halt`、止めるビット、panicである。

1. runを終わらせる出来事は、理由によらず、workerのループが戻ったか、そのfactoryが`run`を呼ばずに戻ったことである。runの手順は、止まりがまだ記録されていなければその理由を記録し、`Control::end_run`ですべての止める語にENDを立て、`wake_all`ですべてのworkerを起こす (「runの手順」)。ENDを見たworkerは、次の手順でループを出る
2. ループの後、callbackがfactoryに戻る前に、workerは受け箱をもう1回取り出す。これが最後の取り出しである。そこにある、動くはずの知らせ (`Place`、`Joined`、`Completion`、このworkerのタスクを再開する`Wake`) は、残ったものとして数える。worker 0でないworkerは、空でない実行待ちの列も残ったものとして数える。worker 0は数えない。そのループは根の規則で戻り、それが残したタスクはエンジンの登録表の確かめが見つけるからである。`Submit`と`CancelIo`は数えない。hostでは何も動かさず、その操作を待つタスクは登録表の確かめが見つけるからである。最後の取り出しは何も記録せず、driverに何も出さず、知らせをその語に触れずに落とす。`Joined`を内部の誤りにするのはループ自身が受け箱を取るとき (`Inbox`か集め) なので、`exit`で終わったrunに遅れて届いた`Joined`が、runを失敗にすることはない。その後でworkerは、runの仕事の予算 (`RunConfig::job_budget`。runの最初の静止が期限を決め、ほかの静止はそれを分け合う) で自分のdriverを静止させ、静止が返した完了をその記録に置き (記録の欄だけで、誰も起こさない)、driverが保留の操作を残したかを書き、driverを自分のスレッドで落とす。静止と落とすことはそれぞれ自分のcatchの下で動くので、静止がpanicしてもdriverは落とす。静止か落とすことがpanicしたdriverは、残したものとして数える。この手順には、どちらの時計でもworkerの間の順番がない。どのworkerも、ほかのworkerが何をしていても、自分のループが戻った後にこれを行う。driverが持つのは、自分のworkerのループがそれに出したものだけである。最後の取り出しのときかその後にhostに届いた`Submit`と`CancelIo`は、知らせか受け箱と一緒に落とし、その操作は記録に残って、driverに貸すことはない。どのworkerも、ループの終わりの手順、最後の取り出し、静止、落とすことのpanicを、自分のスレッドでそのworkerのpanicとして記録する。それは呼ぶスレッドのjoinより前なので、呼ぶスレッドの確定がその記録を読む
3. 呼ぶスレッドのworker (合わせた席ではworker 0、分かれた席ではメインのworker) は、ほかのすべてのスレッドをjoinし、その後で`finish`がrunを確定させる。最初に記録した止まりが勝ち、終了コードは`Control::exit_code`である。止まりが記録されておらず、終了コードもない成功したrunは、どのビルドでも確かめる。どれかのworkerのdriverが保留の操作を残したなら、runはそのworkerに`RunFault::Driver("the driver kept pending ops after quiesce")`を記録して終わり、何も片付けない。driverはまだヒープに書きうるからである。そうでなく、どれかのworkerの最後の取り出しが何かを残ったものとして数えていれば、runは`Internal("a task is left at the end")`で終わる。そうでなく、開いた一覧に仕事が残っていれば`Internal("an open job is left at the end")`で終わる。そうでなく、受け箱に動くはずの知らせがあれば、その中に`Joined`があるときは`Internal("a joined notice is left at the end")`で、ないときは`Internal("a task is left at the end")`で終わる。そのときにはすべてのスレッドをjoinしてあるので、後から届くものはなく、知らせはそのworkerの最後の取り出しの前に届いても後に届いても数える。どれも、それが名指すworkerに記録する。すべての確かめが通ると、runを片付ける。`cells::sweep_all(shared, ctx, 0)`が、呼ぶスレッドのworkerの`Ctx`の上で、登録表に残ったすべてのセルを放し、片付けの誤りはそのworkerに記録する。ほかのrunは何も片付けず、登録表はその語に触れずに落とす。その後で`Control::clear_end`がENDを下ろす。ENDを下ろすのはここだけで、runごとに1回である。確定、確かめ、片付けは1つのcatchの下で動き、`clear_end`はcatchが何を返してもその後で動く。呼ぶスレッドのcallbackが動かなかったとき (そのfactoryが`run`を呼ばなかったか、スレッドを始められなかった) は、`finish`はjoinの後に`sequence::run`から、片付けなしで動く。片付けに使う`Ctx`がなく、そのようなrunは成功ではないからである
4. `sequence::run`は、すべてのworkerの`Retired`を持つ`Outcome`を返す。登録表とすべての`WorkerCore`は、それが戻る前に落とす。どの`Retiree`も`driver_kept`を持つ。それは、そのworkerのdriverが静止の後も保留の操作を残したか、その静止か落とすことがpanicしたときに真である。hostのdriverはほかのworkerのヒープから貸した記憶を持ちうるので、runのどれかの`Retiree`が`driver_kept`を持てば、呼ぶ側はrunのすべての`Retired`を漏らし、そのどのヒープも落とさず、回復せず、確かめない

片付けの`Ctx`は、どちらの席でも、workerがいくつでも、呼ぶスレッドのworkerのものである。それが落とす語は、物体がほかのworkerのヒープにありうるタスクと仕事のものである。`Discards::run`はそれぞれをそのIDの下で落とし、ほかのヒープのページの物体を空けることは、ふつうの別のスレッドからの解放である ([オブジェクトモデル](object-model.md)の「別のスレッドからの解放」)。ほかのworkerのスレッドはどれもjoinしてあり、そのヒープは`Retired`の中で生きている。そのため、`sequence::run`が戻った後、終わりのどの検査よりも前に、エンジンは`Outcome.retired`のすべてのヒープで別のスレッドからの解放を`Ctx::reclaim`で取り込み、呼ぶスレッドのヒープを最後にする。取り込んでいないヒープへの`Owners::check`は`NotQuiescent`を返す。

## 誤り、止めること、終わり

- 実行時エラー`RuntimeError`は、誤り (`RunFault`)、関数の名前、省略できる位置を持つ`Fault`と、検査モードのリークの`Leak`と、すべてのタスクが待つ`Deadlock` ([I/O](io.md)の「時計と driver」) と、回復の失敗の`Unrecovered` ([VM](vm.md)の「追記」) である。`RunFault`は、extern、基本操作、ヒープの操作の誤り (`Extern(Fault)`)、捕まえる`try_panic`のない利用者の`panic` (`Panicked(String)`)、安全点で止めたこと (`Stopped(Stop)`)、verifierを通ったIRでは起きないはずの誤り (`Internal`)、空きのループが見つけたデッドロック (`Deadlock`)、I/Oのdriverを作れなかったかdriverが壊れたこと (`Driver(String)`。[I/O](io.md)の「時計と driver」)、メインのworkerの`Park`の誤り (`Park(String)`。「メインのworkerの待ち」) の7つである。`CodeBase::error`は`RunFault::Deadlock`を、関数の名前も位置も付けずに`RuntimeError::Deadlock`にする
- 表示の形は次のとおりである。位置があれば `{fault}\n  at path:line:column`、なければ ``{fault} in `function` ``、リークは `memory leak: objects were not freed: {n} {name}, …`、内部の誤りの `{fault}` は `internal error: {what}`、利用者の `panic` の `{fault}` は `panicked: {message}`、デッドロックは `deadlock: every task is waiting and no timer is pending` である。`eml run` は、この表示の前に `runtime error: ` を付けて標準エラーに書く
- 関数の名前は、命令の位置から `FnEntry` の範囲を二分探索して引く (`function_at`。位置が範囲の終わりより前であることも確かめる)。`Finish`、`ApplyRest`、`ChildDone` はどの関数にも属さないので、そこで起きた誤りには、最後に戻った関数の名前を付ける。`par` の join の完了とその後の安全点で起きた誤りと、右の子を始めるときの誤りには、`par` の命令の関数の名前と位置を付ける (「`par` の fork と join」)。VM は `Ret` のたびにその位置を `Task::last_ret` に覚える。末尾の位置の部分適用が作ったクロージャを返すときも、関数の中で起きたなら同じく覚える
- 行`root_result`の`Async`の命令が起こし直した失敗は、根の失敗である。位置を付けず、失敗した`Task`のエントリの関数の名前から`entry$`を除いた名前 (`main`。REPLでは`input$N`) を付ける。`CodeBase::error`はスケジューラの状態でなく、失敗した位置の命令を読むので、古い状態が後の誤りに名前を付けることはない。根のタスクの中で起きた失敗はタスクの底を通って値として`root_result`に届くので、示す位置を持たない
- 位置は `locations` から命令の位置で引く。表に載せるのは、位置を持つ extern の呼び出しから作った命令である。専用の算術と比較の命令も含む。`run-fail` の UI テストの多くは `/` と `+` の誤りの位置を表示している
- `Arith`、`Output`、`Io`、`NotUtf8`、`Heap(_)` の文言は `eml_rt` のものを使う ([オブジェクトモデル](object-model.md) の「誤り」)。extern の結果と文言は、`crates/eml_rt/src/heap/tests/expected.txt` の表が固定する ([テスト戦略](../implementation/testing.md) の「期待値の表」)
- 安全点の `Ctx::poll` が返す `Stop` と extern の `Fault::Stopped` は、どちらも `Stop` の文言で表示する。`FileIn` の読み、標準入力の読み、子の起動と `Child` の読み書きと `Proc.wait` の `Fault::Stopped` は extern の誤りなので位置を付け、安全点の `Stop` には付けない
- 割り込みで止めたときの表示も、ほかの実行時エラーと同じ形である。安全点で止めたときは ``interrupted in `f` `` (`f` は止めたときの関数)、extern (`FileIn` の読み、標準入力の読み、子の起動と `Child` の読み書きと `Proc.wait`) の中で止めたときは位置付きの `interrupted` である。`RuntimeError::interrupted()` は、安全点の `Stopped(Stop::Interrupted)` と、extern の中で止めた `Extern(Fault::Stopped(Stop::Interrupted))` の両方で真を返す。`RuntimeError::terminated()` は、同じ2つの形の `Stop::Terminated` で真を返す。CLI が終了コードを決めるのに使う (「上限と割り込み」)
- 繰り返しが誤りで終わっても、`Finish` に着いても、`Machine::run` は `Ctx::flush` を呼んでから結果を返す。`> out 2>&1` のときに出力と誤りの順を保つためである
- 中断の巻き戻しで起きた誤りには、中断を始めた命令の関数の名前と、その命令の位置があれば位置を付ける ([VM](vm.md)の「巻き戻し」)
- `Machine::run`は最初に`Control::begin_run`を呼び、終わりの欄を開いて`NOTICE`と`END`を下ろす。止める理由のビットとシグナルの語は下ろさない ([オブジェクトモデル](object-model.md)の「実行の制御」)
- `exit` で終わったときは、先に[VM](vm.md)の「`exit`」の手順で中断を片付ける
- `vm::run`が`Stopped(Stop::Ended)`を返したら、`exit`がrunを捨てたとして扱う。ほかのタスクは動かさず、片付けもしていない。書き出した後で、終わりの欄に終了コードがあることを確かめ (なければ内部の誤り`a run ended without an exit`)、その時点の数で`Finished { exit: Some(n), .. }`を作る。下の`Finish`の手順の`check_finished`と検査モードの不変条件は確かめない。`Scheduler`と登録表は回復の前に捨てる。残った物体は[VM](vm.md)の「追記」の回復で古いヒープと一緒に捨て、回復が成功したら`Finished`を返す。静止の後にもdriverが保留の操作を残したときも、先にそのdriverを落としてから同じく回復し、`Finished`を返す ([I/O](io.md)の「時計と driver」)
- `Finish` に着いたとき、受け箱の知らせと mail を処理して終わっていない `Async` のタスクがないことを確かめた後で ([タスク](tasks.md)の「終わり」)、エントリのタスクのほかにタスクか join が残っていれば、内部の誤り (`a task is left at the end`) にする。子の境目が開いているのに `exit` の終了コードがあっても、内部の誤り (`an exit ends a run with an open par`) にする。`par` の子は `IO` を使えないので、どちらも正しいプログラムでは起きない
- `vm::run` は誤りを返す前に、ヒープの worker と `Ctx` の深さの上限をエントリのタスクのものに戻す (「子の誤り」)
- worker 1..N-1 を作った run では、worker 0 がすべての worker を join した後 ([VM](vm.md)の「タスクとスケジュール」)、成功でも誤りでも、worker 0 とほかの worker のすべてのヒープで `Ctx::reclaim` を呼び、ほかのスレッドが積んだ解放を取り込む ([オブジェクトモデル](object-model.md) の「別のスレッドからの解放」)。この後はどのスレッドも解放を積まないので、下の確かめと回復の前提 (取り込みを終えたヒープ) が成り立つ。worker を作らなかった run にはほかのスレッドがないので、取り込まない
- 成功したrunは、workerをまたいで次の順で終える。(1) worker 0の`main`の`Finish`が、自分の受け箱の知らせとmailを処理し、登録表のlockの下で、終わっていないタスクも、driverに出したままか置いたままの操作の記録もないことを確かめる。結果を置いただけの記録は残ってよく、(6) の`sweep_all`が語を落とす。どれかがあれば内部の誤り`a task is left at the end`にする。(2) `vm::run`から戻ったworker 0が、workerを作っていれば`END`を立ててすべてのworkerを起こす ([VM](vm.md)の「タスクとスケジュール」)。(3) worker `k`は安全点か空きの待ちでだけ`END`に応じ、抜ける前に受け箱を最後に1回見て、走らせるはずの知らせが残っていれば`left`を立てる。channelの予約のholdが空であることをdebugで確かめる。自分のdriverを持っていれば`quiesce`で静止させ、driverに出したままの記録があれば、driverが返した完了を記録に置く。置くのは記録の欄だけで、ヒープには触れない。静止させた後にも保留の操作が残ったかを`kept_pending`に書き、driverを自分のスレッドで落としてから、`Ctx`を返す。カーネルとプールのスレッドがヒープに書く操作を、`Ctx`を返した後に残さないためである。(4) worker 0はすべてのworkerをjoinしてから、自分のdriverを`quiesce`で静止させ、driverに出したままの記録があれば、driverが返した完了を記録に置く。worker 1..N-1はもう受け付けを送らないので、静止させるのはjoinの後である。分かれたrunではメインのworkerがまだ動いていうるが、成功したrunでは (1) が確かめたとおりタスクが残っていないので、このdriverに届く受け付けはない。(5) worker 0のdriverが保留の操作を残したか、どれかのworkerの`kept_pending`が立っていれば`RunFault::Driver`で終わる。worker 0はそのdriverを、どのヒープにも触れる前に自分のスレッドで落とす ([I/O](io.md)の「時計とdriver」)。どれかのworkerの`left`が立っていれば`a task is left at the end`で終わる。どちらの誤りにも`Finish`の位置を付ける。(6) worker 0のholdが空であることをdebugで確かめる。合わせたrunではworker 0が、分かれたrunでは`Machine`を持つスレッドが両方のjoinの後に (次の項)、`sweep_all`で残ったセルを放してから ([タスク](tasks.md)の「終わり」)、すべてのヒープで取り込み、下の`Finish`の手順の書き出しと確かめに進む。誤りで終わったrunと`exit`が捨てたrunでも、worker `k`は抜ける前に、worker 0はjoinの後にdriverを静止させる。そのときは登録表に触れない。登録表は`run_scheduled`が持ち、runの終わりの後に`Machine`を持つスレッドが落とす
- 分かれたrunでは、worker 0は本体のどの出口でも`END`を立ててメインのworkerを起こす (本体の最初の文で置く見張り`Shutdown`)。worker 0の本体は、worker 1..N-1をjoinし、結果を決め、`Machine`のdriverを静止させて落としたところで終わる。`Machine`を持つスレッドは、自分のメインのworkerの繰り返しが戻った後でだけworker 0をjoinし、両方のjoinの後でrunの終わりの残りを次の順で行う。(a) runの`fatal`でもう一度結果を決める。worker 0が決めた後にメインのworkerが書いた致命的な誤り (固定したタスクの誤りなど) を失わないためである。(b) 上の (5) の確かめを、メインのworkerの`kept_pending`と`left`も含めて行う。(c) 成功したrunだけが`sweep_all`で残ったセルを放す。(d) 登録表からタスクの数、`placed_tasks`、`pinned_tasks`、generationを読む。(e) `Machine`の`Ctx`、worker 1..N-1、メインのworkerのすべてのヒープで取り込む。メインのworkerのヒープは最後に畳み込む。(f) ほかのヒープの統計を読む。(g) `END`を下ろす (`Control::clear_end`)。worker 0が下ろすと、メインのworkerが`END`を見逃して眠り続けうるためである。(a) から (f) の間は`END`が立ったままなので、どの手順も止める語を読まない。どのスレッドもメインのworkerを待たない。セッションの根に触れるコードは、メインのworkerを別のスレッドに置くrunでは動かない。runの後に根が、落としたメインのworkerのヒープを指しうるためで、`Seat::Separate`の`Machine`は内部の誤り`code reaching session roots cannot run with a main worker on another thread`で拒む
- `Finish` に着いたら、次の順に処理する
  1. エントリの関数の結果を手放す。結果の Repr が `obj` か `tobj` のときだけ `decref` する (`FnEntry` の `ret_rc`)。`run_shown` では手放さずに残し、繰り返しを抜けた直後に `Ctx::copy_string` で写して手放す。写すときの誤りは、次の書き出しの誤りより先に返す。後の手順の確かめ (リークと不変条件) は、手放した後のヒープを見る。結果はほかの worker のヒープの物体でありうるので、worker を作った run では、写して手放した後にすべてのヒープでもう一度取り込む
  2. flush する。誤りなら、位置なしで返す
  3. `Ctx::check_finished` で、`evv` が空で yield の状態がなしであることを、worker 0 とほかの worker のすべての `Ctx` で確かめる。モードによらず確かめ、満たさなければ内部の誤りにする
  4. 検査モードでは、どのヒープでも`Ctx::check_invariants` (先にすべて取り込む) を確かめてから、すべてのヒープを渡してIDごとの数を数え直す (worker 0のヒープの表についての`Owners::check`。どのworkerの`Ctx`もその表で作る)。ほかのヒープのページの子は、ほかのヒープの物体の規則で判定する ([オブジェクトモデル](object-model.md)の「検査モード」)。不変条件の誤りには、最後に戻った関数の名前を付ける
  5. 検査モードでは、ほかの worker のヒープに生きている物体が残っていれば、リークの誤りにする (`Ctx::leaks`)。根を持つセッションは worker を作らず、子の結果はどれも親が受け取って手放すので、成功した run の後のほかのヒープは空である
  6. ほかの worker の `Ctx` を落とす
- 誤りで終わった run と `exit` が捨てた run は、取り込んだ後に書き出してから、[VM](vm.md)の「追記」の回復をほかの worker のヒープを生かしたまま行う。書き出しを確かめと回復より先にするのは、`> out 2>&1` で出力が誤りより前に出るようにするためである
- 検査モードの `Machine::close` は `Ctx::leaks` (先にすべて取り込む) を確かめる。リークがあれば、種類の名前ごとの数を持つ誤りにする。`execute` は実行の後に閉じるので、1回の実行の終わりにリークを確かめる

## 上限と割り込み

`eml run` の既定の上限は、`eml_cli::default_limits() -> Limits` が作る。`eml_rt` を vstd だけに依存したままにするため、OS に問い合わせるコードは `eml_cli` に置く。

| 上限 | 既定の値 | 理由 |
|---|---|---|
| `max_depth` | 2^27 語 (1 GiB 分のスタック) | OCaml 5 のスタックの既定の上限 (128M 語) と同じ量である。1段が 8 語なら、約 1600 万段まで入る |
| `max_bytes` | 物理メモリの 80% | GHC がスタックの上限 (`-K`) の既定を物理メモリの 80% にしているのに倣う。ヒープの上限としての前例ではなく、「機械を使い切る前に、分かる誤りで止める」という考え方を借りる。物理メモリを読めない OS では上限なし (`usize::MAX`) にする |
| `max_evv` | 上限なし | `evv` はヒープの物体なので、確保量の上限で抑えられる |

- 物理メモリは、unix では `sysconf(_SC_PHYS_PAGES) * sysconf(_SC_PAGESIZE)` で読む。macOS と Linux のどちらもこの2つを持つ。Windows では `GlobalMemoryStatusEx` の `ullTotalPhys` で読む。`eml_cli` の `src/` の `unsafe` は、この関数と、bin の `interrupt` モジュールと、`terminal.rs` の `stdout_width` の中だけに置く
- Linux のコンテナでは、物理メモリは cgroup の上限を反映しない。上限が cgroup より大きくなり、分かる誤りの前に OOM で殺されうる。cgroup を読むのは要るときに足す
- VM のスタックはヒープの外にあるので `max_bytes` に数えず、`max_depth` で抑える ([VM](vm.md)の「スロットとスタック」)
- `Foreign` の Rust の値が別に確保するメモリも `max_bytes` に数えない。`Std.Net.TcpStream` と `Std.Stream.Reader` の `IoStream` の行の buffer ([タスク](tasks.md)の「操作の記録」) と、`Std.Tls.Conn` の平文の列、rustls の buffer、`pull_tls` が埋める `Vec` がこれに当たる。`Foreign` の物体そのものは数える。どれも読みの規則が量を抑える。`IoStream` の buffer は、残りが1行の上限 (1 048 576 バイト) を超えると読みを誤りで終える ([タスク](tasks.md)の「操作の記録」)。`Conn` の返していない平文は1つあたり 1 048 576 + 2 × 65 536 バイトまでである ([標準ライブラリ](stdlib.md) の「`Std.Tls`」)
- 検査モードは解放したブロックを使い回さないので、`--debug-heap` の長い実行は、速いモードより先に `max_bytes` に当たりうる。暴走を止める安全網という上限の役 ([オブジェクトモデル](object-model.md) の「確保と解放」) は変わらないので、受け入れる
- CLI のフラグ (`--max-depth` など) は足さない。要るとき (REPL など) に足す
- `eml repl`の上限は`eml_cli::repl_limits()`が作る。確保量だけが違い、物理メモリの40%である ([REPLの端末](repl.md)の「コマンドライン」)
- 深さか確保量の上限で止まったときは ``the call depth limit is exceeded in `f` `` か ``the memory limit is exceeded in `f` `` と表示し、終了コードは 1 である
- `max_bytes`を超えると、`Async`のタスクの中でもrunを止める。`try_io`と`try_all`は捕まえない
- `Async`のタスクの深さの上限は、タスクごとに`max_depth`を自分の深さの起点から数える。`par`の子の外で超えてもrunは止めず、そのタスクに種類`ResourceLimit`のIOの失敗を起こす。文言は`the call depth limit is exceeded`で、位置を持たない ([ネイティブの実行系](native.md)の「タスクの上限」)。捕まえられなかった失敗は、ほかのタスクのIOの失敗と同じく、`root_result`が根の失敗として起こし直す

`eml run` と `eml repl` は、`Control` を作った直後に、`eml_cli` の bin の `interrupt` モジュールでシグナルのハンドラを入れる。ハンドラは、unix では SIGINT のハンドラと SIGTERM のハンドラ、Windows ではコンソールの handler (`SetConsoleCtrlHandler`) である。SIGTERM のハンドラは `eml run` だけが入れる。Windows の handler はどちらでも入れるが、閉じることとシャットダウンを受けるのは `eml run` だけである。`eml repl` のプロンプトでは止める語を読む者がいないので、SIGTERM と Windows の閉じることとシャットダウンは、OS の既定の動作でプロセスを終わらせる。`eml run` はファイルを読む前に入れるので、読み込みとコンパイルの間の Ctrl-C と `Terminate` のシグナルも、OS の既定の動作 (プロセスを終わらせる) でなく、このハンドラが受ける。`eml check` には入れない。

- unixではSIGINTとSIGTERMのどちらも`libc::sigaction`で入れ、`sa_flags`に`SA_NODEFER`を入れ、`SA_RESTART`は入れない。`SA_RESTART`を外すので、待っている読みと書き込みは`EINTR`で戻り、`FileIn`の読み、標準入力の読み、`Child`の読みと書き込みが止める語を読んで止まる ([オブジェクトモデル](object-model.md)の「読み手」)。子のプロセスを待つ間のCtrl-Cは、同じプロセスグループの子にも届くので、子が終わって`Proc.wait`が戻る。runがいつ止まるかは[標準ライブラリ](stdlib.md)の「`Proc`」にある。`SA_NODEFER`を入れるので、ハンドラが動く間もシグナルは塞がれず、VMのスレッドはそのときの2回目のシグナルも受けられる。同じ種類のハンドラは、種類ごとの数で順に動く。ハンドラは数に1を足し、足す前の数が0でなければすぐに戻る。0なら下の手順を行って1を引き、数がまだ0より大きければ手順を繰り返す。そのため、ハンドラの中で届いた2回目のシグナルは、1回目の途中でなくその後で扱う。OSが届ける前にまとめた2つのシグナルは1回と数える
- Windows の handler は、OS が作るスレッドで、プログラムのスレッドと並んで動く。`CTRL_C_EVENT` は `INTERRUPT` として下の手順で扱い、TRUE を返す。`eml run` では `CTRL_CLOSE_EVENT` (コンソールを閉じたときと、タスク マネージャーでタスクを終了したとき) と `CTRL_SHUTDOWN_EVENT` を `TERMINATE` として扱う。この2つでは handler が返るとすぐに OS がプロセスを終わらせるので、handler は手順2か3と4を行った後、返らずにスレッドを止めておく。プロセスは、プログラムが普通の道で終わるか、OS の待ち時間 (既定で 5 秒。サービスのシャットダウンでは 20 秒) が切れたときに終わる。待ち時間が切れたときは、まだ書いていない出力は失われ、終了コードは OS が決める。続けて来た閉じるとシャットダウンも手順1に進まず、同じく返らずに待つ。どちらも人が送り直すものでなく、安全点に来ない処理からの出口は OS の待ち時間だからである。`CTRL_BREAK_EVENT` と `CTRL_LOGOFF_EVENT`、`eml repl` での閉じるとシャットダウンには FALSE を返し、OS の既定の handler がプロセスを終わらせる。このとき、まだ書いていない出力は捨てる。ログオフを写さないのは、それを受けるのが主にサービスで、サービスにはどの利用者のログオフでも届くためである。Ctrl-Break は、REPL が抜けられない処理から抜ける道である ([REPL の端末](repl.md) の「残る制限」)
- Windowsでは続けて押した2回のCtrl-Cのhandlerが同時に動くと、どちらも1回目として扱うことがある。そのとき`eml run`は次のCtrl-Cで終わる。unixの同じ種類のハンドラは順に動くので、この重なりはない
- Windowsでは待っている読みはCtrl-Cで止まらない。コンソールの標準入力の読みはCtrl-Cで戻るが、stdがその場で読み直す。pipeとファイルの読みと書き込みはCtrl-Cで戻らない。標準入力、`FileIn`、`Child`の読みは、データが来るか相手が閉じて読みが戻った後で止める語を見る。`eml run`は、待っている読みからも2回目のCtrl-Cで抜けられる。子のプロセスを待つ間のCtrl-Cは同じコンソールにつながる子にも届くので、子が終わって`Proc.wait`が戻る。runがいつ止まるかは[標準ライブラリ](stdlib.md)の「`Proc`」にある
- `Std.Stream` と `Std.Exec` の待ち (ファイルと pipe の読み書き、子の終わりの待ち) では、どの OS でも、止める語は次の安全点で読まれる。タスクのスレッドは driver の待ちで眠り、OS の読みや子の待ちの中で止まらないためである。眠っている worker は監視のスレッドが起こす ([I/O](io.md)の「時計と driver」)。上の同期の読みの制限は、ブロックする `Stdin`、`FileIn`、`Proc` の行だけのものである
- ハンドラは static に置いた `Control` と自己パイプ (`Doorbell`) と動き方だけを読み、アトミックな読み書きと、自己パイプを鳴らすことと、その場で終わる関数 (unix は `libc::_exit`、Windows は `TerminateProcess`) だけを呼ぶ。static はハンドラを入れる前に置く。`eml run` と `eml repl` は自己パイプを1つ作り、ハンドラと run の設定 (`RunConfig::with_doorbell`) の両方に渡す。作れなければ ``warning: cannot create the signal doorbell: {e}`` と書き、自己パイプなしで続ける。Windows の閉じるとシャットダウンでは、その後スレッドを止めて返らない。止めたスレッドはロックを持たない
- ハンドラは、受けたシグナルのビット `b` (Ctrl-C は `INTERRUPT`、SIGTERM と Windows の閉じることとシャットダウンは `TERMINATE`) について、次の順に決める ([オブジェクトモデル](object-model.md) の「実行の制御」)
  1. `eml run` で、止める語か保留のシグナル (`Control::pending_signals()`) に `b` が立っていれば、その場で終わる。Ctrl-C は終了コード 130、SIGTERM は 143 である。前の同じシグナルをまだ届けていないか、それがもう run を止めているので、これは2回目である。まだ書いていない出力は捨てる。安全点に来ない処理から抜けるための道だからである。Windows の閉じることとシャットダウンはこの手順を持たない (上)
  2. そうでなく、`Control::watched()` に `b` が立っていれば (そのシグナルを待つタスクがいれば)、`Control::defer(b)` で保留にする
  3. どちらでもなければ、Ctrl-C は `control.interrupt()` を、SIGTERM は `control.terminate()` を呼ぶ。VM は次の安全点で止まる。コンパイルの間に立ったビットは、実行の最初の安全点で読まれる
  4. 2か3を行ったときは、自己パイプがあれば鳴らす。監視のスレッドが保留を中継し、眠っている worker を起こす ([VM](vm.md)の「タスクとスケジュール」)
- 本物の driver の run で監視のスレッドが動いていれば、OS のシグナルを待つタスクへ届ける。そのために VM は、`park_signal` の登録表の区間と、どの worker の集める地点でも最後の登録表の区間で、待ち手の列が空でない種類のビットを `Control::set_watched` で見張りの語に写す。列と同じ lock の下で写すので、複数の worker が写しても、最後に写した値が列の今の形に合う。中継するかは worker 0 が run の始めに登録表の `relay` に1回だけ書き、どの worker もそれを読む。中継を決める監視のスレッドは worker 0 だけが持つためである。そのため、`park_signal` が戻ってから集める地点で列が空になるまで、待つタスクのいる種類はいつも見張りの語に立っている。テストの driver の run、`with_driver` で渡した driver の run、監視のスレッドを始められなかった run では、見張りの語は 0 のままなので、ハンドラは手順3に進み、OS のシグナルは既定の動きをする。保留のシグナルは、監視のスレッドが run の mail へ中継してすべての worker の語に `NOTICE` を立て、最初に集めた worker が届けて `Control::settle` で保留から下ろす ([VM](vm.md)の「タスクとスケジュール」)。eml のコードを動かしている worker は、`NOTICE` で次の安全点に集め、眠っている worker は監視のスレッドに起こされて集める。どの worker も標準入力、`FileIn`、`Child` の同期の読みで止まっていれば、読みが戻ってから集める。どちらの間も保留が残るので、`eml run` では同じシグナルの2回目が1の手順でその場で終わらせる。集める地点で列が空になった後に保留になったシグナルは、次の集める地点で聞く者のいなかったシグナルになり、run を止める。run の最後の集める地点の後に保留になったシグナルは、run が終わることで消費し、`eml run` は run 自身の終了コードで終わる
- 届けた後のシグナルは保留から下りるので、次の同じシグナルは1回目として扱う。2つの種類は互いのビットを見ないので、Ctrl-C の後の SIGTERM も、SIGTERM の後の Ctrl-C も1回目である
- `eml repl` は1の手順を持たず、終わらない。2か3を行うだけである ([REPL の端末](repl.md) の「割り込み」)
- `eml run`は`eml_vm::execute`を呼ぶ。`execute`は呼んだスレッド (`Machine`を持つスレッド。`eml run`ではプロセスのメインスレッド) で`Machine`を作り、プログラムを読み込んで実行する。このスレッドはrunの間メインのworkerである (「メインのworker」)。`main`はworker 0で動く。worker 0は`run_scheduled`がrunの中で作ってjoinするスレッド`eml-worker-0`で、スタックは8 MiBである。worker 0は塞がずに作るが、何かを動かす前に、呼んだスレッドが`eml_io::Masked`でSIGINTとSIGTERMを塞ぐのを待つ。呼んだスレッドは、worker 0をjoinし終えるまで2つを塞いだままにする。作る前に塞がないのは、新しいスレッドが作ったスレッドの塞ぎを受け継ぎ、worker 0まで塞がれるためである。作ってから塞ぐまでの間はどちらのスレッドもシグナルを受けうるが、worker 0はまだプログラムのコードを動かしていないので、ハンドラが立てたビットは最初の安全点で読む。フロントエンドのコンパイル (`eml_cli::Session`) と`Machine::load`はworker 0ができる前に呼んだスレッドで行うので、その間のシグナルはハンドラがビットとして受け、最初の安全点で読む。worker 0を作れなければ、関数を`<worker 0>`とするdriverの誤り (`the I/O driver failed: {e}`) で終わる。`eml repl`はworker 0を作らず、自分のスレッドでVMを動かす (`Seat::Merged`)。ネイティブのrun (`eml run --native`) も同じに塞ぐ。`eml_sched`のrunの手順がworker 0を塞がずに始めてから呼ぶスレッドで2つを塞ぎ、どのスレッドもすべてのスレッドを始めるまで門で待つ ([スケジューラ](scheduler.md)の「runの手順」)
- unixでは、runの間、VMのスレッド (`eml run`ではworker 0、`eml repl`では呼んだスレッド) はSIGINTとSIGTERMを塞がない。`eml_vm`、`eml_io`、`eml_cli`の`src/`が作るほかのスレッドは、どれも本体を動かす前に2つを塞ぐ。`Machine`を持つスレッドは、worker 0が最初の命令を動かす前に2つを塞ぐ。ほかのスレッドにシグナルが届くと、VMのスレッドの待っている読みに`EINTR`が来ないためである。`eml run`と`eml repl`は、ハンドラを入れるとき (`interrupt::install`。どのスレッドもできる前) に、メインスレッドで2つの塞ぎを外す。親が2つを塞いだまま起動したプロセスでも、Ctrl-Cを受けるためである。外すのはハンドラを入れた後なので、起動の前から保留だったシグナルも、既定の動作でなくハンドラが受ける。worker 0のほかのスレッドは、worker 1..N-1と監視のスレッド ([VM](vm.md)の「タスクとスケジュール」)、本物のdriverの名前の解決のスレッドとプールのスレッド ([I/O](io.md)の「時計とdriver」)、`CaptureHost`が子の出力を読むスレッドである。どれも`eml_io::spawn_masked` (scopedのスレッドは`eml_io::spawn_scoped_masked`) で始める。これは新しいスレッドの本体の始めで2つを塞ぎ、呼んだスレッドの塞ぎには触れない。塞いだスレッドが作るスレッドは塞ぎを受け継ぐので、シグナルを受けうるのは、VMのスレッドが作るスレッドが塞ぐまでの数マイクロ秒だけである。そこで受けても、ハンドラはビットを立てて自己パイプを鳴らす。逃すのはVMのスレッドの待っている読みの`EINTR`だけで、読みに入る直前に届いたシグナルと同じである
- 2つのシグナルを塞ぐスレッドは、子を1つ作る呼び出し (`Command::spawn`) の間だけ、`eml_io::Unmasked`で2つの塞ぎを外す。子は作ったスレッドの塞ぎを受け継ぐためである ([標準ライブラリ](stdlib.md)の「`Proc`」)。`eml run`とREPLのHost (`script_host`と`stdio_host`) は、これを`StdHost::with_around_spawn`に渡し ([オブジェクトモデル](object-model.md)の「出力のバッファ」)、テストの`CaptureHost`は自分の呼び出しを包む。標準出力の書き出しとリダイレクトのファイルを開くことは包まない。worker 0では何も変わらない。落とすと塞ぎ直し、Appleではそのスレッドの保留に残ったシグナルを送り直す (次の項目)。その呼び出しの間に来たシグナルは、そのスレッドがメインのworkerなら、LinuxでもmacOSでもそのスレッドへ行く。Linuxはスレッドグループの先頭のスレッド、つまりメインスレッドを先に試し (カーネルのソースからの推論で、確かめていない)、macOSは塞いでいないいちばん古いスレッドを選ぶためである。受けても、ハンドラはビットを立てて自己パイプを鳴らす。逃すのは、そのときworker 0がいるブロックする読みの`EINTR`だけで、読みに入る直前に届いたシグナルと同じ類である
- Appleでは、カーネルがスレッドに向けた直後にそのスレッドが塞いだシグナルは、そのスレッドの保留に残り、後でほかのスレッドが受けることはない。そこで、`Masked`、`spawn_masked`が始めたスレッド、落とした`Unmasked`は、塞いだ後、2つのシグナルのうち自分のスレッドで保留になっているものを`sigwait`で取り、`kill`でプロセスへ送り直す。塞いでいないスレッド、つまりVMのスレッドがそれを受ける。Linuxでは、そうしたシグナルはプロセス全体の集合に入り、塞いでいない最初のスレッドが受けるので、送り直さない。残る場合が1つある。送り直しが保留を見た後、塞ぎが効く前にカーネルがそのスレッドに向けたシグナルは、そこの保留に残る。これはXNUの作りからの推論で、見たことはない
- `eml run`は、Cのライブラリを開く間 (`link_program`) も、メインスレッドで2つのシグナルを塞ぐ。ライブラリの初期化が始めるスレッドに塞ぎを受け継がせるためである。その間に来たシグナルは、メインスレッドが塞ぎを外したときに受ける。worker 0の上で呼んだC関数が始めるスレッドは2つを塞がず、シグナルがそこへ行きうる。これは制限である。ただし、どちらのカーネルも、そうした後から作ったスレッドよりworker 0を先に選ぶ。macOSは塞いでいないいちばん古いスレッドを選び、Linuxはスレッドグループの先頭のスレッドが塞いでいれば、前にシグナルを受けたスレッドから探すためである。そうしたスレッドがシグナルを受けるのは、worker 0がすでに保留のシグナルを持ち、動いていない間だけである
- スレッドを作る所と、呼んだスレッドの塞ぎを変える所は、`crates/eml_cli/tests/spawns.rs`の`every_thread_but_worker_0_is_masked`が、呼ぶ相手ごとの数の一覧で固定する。Windowsでは塞がない
- 塞ぐのを SIGINT と SIGTERM に限るのは、SIGSEGV などの同期のシグナルを塞ぐと、その動きが未定義になるためである

割り込みで止まったとき (`RuntimeError::interrupted`) は、1回目でも終了コードを 130 にする。SIGTERM で止まったとき (`RuntimeError::terminated`) は 143 (Windows の閉じることとシャットダウンも同じ) にする。どちらも、シェルが SIGINT と SIGTERM で終わった子に報告する値と同じである。SIGTERM で止まったときの表示は、割り込みと同じ形で、文言は `terminated` である。ほかの実行時エラーは 1 である。

## `RunStats`

`Machine::run`、`run_shown`、`eml_vm::execute`は、成功すると`Finished { stats, exit, preemptions, workers, placed, placed_tasks, pinned_tasks, placed_jobs, claims, join_waits, reorders }`を返す。`stats`は下の`RunStats`で、`exit`は`exit`で終わったときの終了コード (`Option<i64>`。終わりの欄から読む。[VM](vm.md)の「`exit`」)、`preemptions`は`Seeded`の`tick`が始めた切り替えの数、`workers`はそのrunが始めに作ったworkerの数 (メインのworkerは数えない)、`placed`はほかのworkerに置いた`par`の右の子の数、`placed_tasks`はほかのworkerに置いた`Async`のタスクの数、`pinned_tasks`は固定して始めたタスクの数 ([タスク](tasks.md)の「`Async`のタスク」)、`placed_jobs`はほかのworkerに置いた`compute`の仕事の数 (どれも[VM](vm.md)の「タスクとスケジュール」) である。`claims`、`join_waits`、`reorders`には、VMはどれも0を報告する。

`RunStats` は、実行の仕事の回数と、同時に生きていたヒープの物体の数と、スタックの語の数の最大である。検査モードだけで数え、速いモードの欄は 0 のままである。実行時エラーとリークのときは返さない。欄は次の23で、`peak_objects` と `peak_stack` 以外が仕事の回数である。

- `evidence_steps`: 節の呼び出しの`ev_lookup`、中断の届け先を探す`ev_find`、`evv_mask`がたどった`evv`の節点の数。今有効なhandlerの数で決まり、呼び出しの深さにはよらない。検査モードの`evv_mask`は、合うevidenceが足りずに誤りを返したときは数えない ([オブジェクトモデル](object-model.md)の「速いモードと検査モード」)。出どころは`Ctx`の`CtxStats`である
- `yields`: `yield_to` を実行した回数。すぐに再開する操作は yield しないので数えない。中断 (`yield_abort` と `exit`) は yield でないので数えない。出どころは `CtxStats` である
- `yield_frames`: `yield_cont_set` を実行した回数。yield が handler まで戻る間に、継続 κ に足したフレームの数である。再開する操作では、操作と handler の間のフレームの数に比例する。これは方式の性質である。中断は κ を組み立てないので、数に入らない。出どころは `CtxStats` である
- `unwound_frames`: 中断の巻き戻しで外したフレームの数 ([VM](vm.md)の「巻き戻し」)。`ApplyRest` のフレームも数え、着地したフレームは数えない。中断の仕事が呼び出しの深さに比例することを、スケーリングのテストで確かめるために数える。VM が数える
- `string_bytes_copied`: extern がヒープの文字列とバイト列の物体に写したバイト数 ([オブジェクトモデル](object-model.md) の「仕事の回数」)。`++` では、新しい文字列を作る側が |左辺| + |右辺|、一意な左辺に足す側が |右辺| になる。出力への書き込みと、コード生成が定数を作る書き込みは数えない。出どころは `CtxStats` である
- `rc_increments`: 参照の数を増やした回数。`dup`、共有の側の `release` が残すフィールド、基本操作が残す参照を数える。確保のときの最初の1は数えない。凍結した領域の物体とダミーは数えない ([オブジェクトモデル](object-model.md) の「検査モードでは数えない」)。出どころは `Heap` の `Stats` である
- `rc_decrements`: 参照の数を減らした回数。`decref`、`drop`、解放の連鎖で子を手放した分を数える。`release` と `free_block` は、持ち主を空けるときにも1つ足す。出どころは `Heap` の `Stats` である
- `boxes`: VM が実行した `box` (`BoxInt`、`BoxEnum`、`BoxFloat`、`BoxConst`) の数。語の値の表現では確保しうる変換なので数える
- `unboxes`: VM が実行した `unbox` の数。数える理由は `boxes` と同じである
- `allocations`: ヒープが物体を確保した回数。検査モードで数える `Heap` の `Stats` の `allocations` を写す ([オブジェクトモデル](object-model.md) の「仕事の回数」)。速いモードは数えず 0 である。回復の確保は数えない。worker `k` (`k` ≥ 1) のヒープが `Ctx` を作るときに確保するダミーの物体も数えない (下の、worker が複数ある run の段落)。
- `reuses`: token を受ける `con` が、空でない token の箱を使った回数 ([VM](vm.md)の「reuse」)。空の token で確保した `con` は数えず、その確保は `allocations` に入る。VM が数える
- `peak_objects`: 同時に生きていたヒープの物体の数の最大 (`Heap` の `Stats` の `peak_live`)。ヒープごとのダミーの物体を1つ含む。フレームはスタックにあり、凍結した領域の物体も数えないので、どちらも含まない
- `peak_stack`: タスクのスタックで同時に使った語の数の最大。タスクごとの `depth_offset + stack.len()` ([VM](vm.md)の「深さ」) の最大を `Scheduler` が取る。`compute` の仕事の `Task` も含み、その `depth_offset` は 0 である (「`compute` の仕事」)。スタックの `Vec` の長さは縮めないので、`Task::reserve` が伸ばした長さがそのままそのタスクの最大になり、タスクが動くのをやめるときと実行の終わりに `stack.len()` を読むだけで済む。タスクごとの値はそのタスクの動きだけで決まるので、スケジュールによらない。フレームはスタックにあって `peak_objects` に表れないので、末尾呼び出しを失ったことはこの欄で見つける
- `tasks`: `Async`のタスクのセルを作った回数。`Async`をrowに持つ`main`と入力の根のタスクも数える。登録表の`start`が数える([タスク](tasks.md)の「`Async`のタスク」)
- `parks`: `Async` の待ち (`await`)、`yield_now`、`sleep_ms`、`drain_within`、channel の待ち、driver の操作の待ち、シグナルの待ち、`compute` の回数。相手がもう終わっていて、すぐ再開する待ちも数える。`compute` は1回につき仕事のセルへの `park` を1つ数え、`tasks` は数えない。driver の操作の待ちは `io_wait` と `io_wait_until` の呼び出しの数で、操作が終わっていて継続を渡さずに続けた待ち (速い道) も1つずつ数える。予算を使い切って `reschedule` で譲る待ちは、その `ready` が1つ数え、譲らずに続ける待ちは `op_ready` が数える。ほかの待ちは継続をランタイムに渡した回数である。登録表の `park`、`ready`、`park_time`、`park_drain`、`park_send`、`park_recv`、`park_io`、`park_io_until`、`park_signal` と、続けると答えた `op_ready` が数える
- `dropped_failures`: スコープの最初の失敗より後に終わった、失敗したタスクと失敗した`scope`の本体の数。失敗の原因の数ではない。スコープは最初の失敗だけを`root`か`scope`に返すので、残りの失敗は捨てられる。`await`が捕まえずに起こし直した失敗は、それを待ったタスクの失敗になるので、数える。登録表の`finish`と`fail_scope`が数える
- `cancels`: 取り消しが届いた回数。待つ前に取り消しを見つけた `park`、`park_time`、`park_drain`、`park_send`、`park_recv`、`park_io`、`park_io_until`、`park_signal`、mail の処理が外した待ちと取り消しを頼んだ操作の待ち、取り消しで再開する `yield_now` (速い道が譲る `reschedule` は数えない)、仕事の後で `Cancelled` に替えた `compute` の再開、真を返した `cancel_point`、偽を返した `claim_scope` を数える ([タスク](tasks.md)の「取り消しの届け方」)。登録表が数える
- `timers`: `await_time` と `await_io_until` が求めた、`ms` が正の待ちの数。待つ前に取り消しが見つかった待ちは数えない。`await_io_until` で操作がもう終わっていて輪に載せなかった待ちと、`io_wait_until` の速い道で続けた待ちも数える。予定した仮想のシグナルは数えない ([タスク](tasks.md)の「時間の待ち」)。登録表の `park_time`、`park_io_until`、`op_ready` が数える
- `shared_objects`: `share` が rc を負にした物体の数。すでに共有の物体は数えない。`par` の fork、`compute` の `fork_job`、`Async` のタスクの始めが、渡す閉包とセッションの根に印を付けるときと、タスクの結果を `finish_ok` が預けるときと、channel の `push_raw` が品物に印を付けるときに増える。出どころは `Heap` の `Stats` の `shared` である
- `channel_ops`: `Std.Chan` の速い道が品物を積んだ回数と取った回数の和。登録表の `push_raw` と `pop_raw` が数える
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

取り消しが届かず、channel の操作も待ちもない run では、`tasks`、`parks`、`timers`、`dropped_failures`、`shared_objects`、`channels_swept`、`completions` の欄はスケジュールの方針によらない。`completions` は出した操作の数で決まり、テストの driver では seed が混ぜるのは1回の決着で終わった操作の順だけである。ただし、データのある端の `ms` が 0 以下の期限の読みは例外で、待ち始める前に読みが終わったかで `completions` も結果も変わる ([標準ライブラリ](stdlib.md) の「`Std.Net`」)。channel を使う run では、待つかどうかと、送り手が参照を持ち続けた品物の裏返しが順で変わり、仕事の回数と `parks`、`shared_objects` がそれに従う。そうした run でもスケジュールによらないのは `tasks`、`timers`、`dropped_failures`、`completions` で、`channels_swept` は次の条件のときだけである。`tasks` と `timers` はプログラムが決め (`timers` は、操作がもう終わっていた期限の待ちも数えるため)、`dropped_failures` は最初の失敗がどれかによらないので、この3つはタスクの順で変わらない。`channels_swept` は run の終わりに閉じていないか品物の残った channel の数で、どの channel が閉じずに残るか、品物が残るかがプログラムで決まるときだけ、タスクの順で変わらない。`try_send` の成否や、受け手が早く止まるかが順で変わると、残る品物も変わる。

driver の操作を使う run では、仕事の回数 (`evidence_steps`、`yields`、`rc_increments`、`allocations` など) と `peak_stack` もスケジュールで変わる。操作が受け付けで終わるかが順で変わり、終わった操作の待ちは perform も切り替えもしないためである。`parks` と `completions` は上のとおり変わらない。

`cancels` はスケジュールで変わる。取り消しが届くと、届いた時点からそのタスクの仕事が変わるためである。

回復 ([VM](vm.md)の「追記」) の仕事 (写すための確保と `dup`) は数えない。回復はヒープを入れ替えるので、`Machine` は、捨てる古いヒープが実行でした仕事を積算に足し、新しいヒープが写すためにした仕事を起点にして引く。`peak_objects` は、積算の最大と新しいヒープの最大の大きい方である。写している間の、古いヒープと新しいヒープを合わせた物体の数は数えない。

workerが複数あるrunでは、`RunStats`はrunが作ったすべてのworkerの合算である。VMとヒープの回数はworker 0と、抜けたworkerがworker 0に返した値をすべて足し、登録表の回数はrunに1つの登録表が数えたものをそのまま使う。`peak_objects`と`peak_stack`は最大を取る。分かれたrunのメインのworkerのヒープも、worker 1..N-1のヒープと同じく畳み込む。`preemptions`は足す。worker `k` (`k` ≥ 1) のヒープが`Ctx`を作るときに確保するダミーの物体は実行の仕事ではないので、`allocations`に入れない。こうして、スケジュールによらない欄 (上) は、workerの数によらずworkerが1つのrunと同じになる。`Finished`の`preemptions`、`workers`、`placed`、`placed_tasks`、`placed_jobs`は`RunStats`の欄ではなく、`--stats`にも出さない。

どの回数も時間ではなく、仕事か物体か語を数える。そのため、2乗の時間にならないことと、ループがフレームを積まないことを、ふだんのテストで確かめられる ([テスト戦略](../implementation/testing.md) の「性能のテスト」)。

前のインタプリタの数え方の `rc_increments`、`rc_decrements`、`peak_objects` の値は、VM の値とは違う。

## lockの順位

スケジューラのlockはどれも`rank.rs`を通して、`PoisonError::into_inner`で取る。lockの下でpanicしたスレッドは、状態を1回の代入が残すとおりに残したからである。順位は2つある。

| 順位 | lock |
|---|---|
| 1 | 登録表 (`cells::Shared`) |
| 2 | スケジューラのほかのすべてのlock。各workerの欄、眠りの集合、止まりの記録、runの確定した終わり、runの門と始まりの柵、`Scripts`が貸す`Ctx`である |

順位2のlockは、ほかの順位2のlockを持たないときにだけ取り、順位2のlockを持つ間は登録表を取らない。だからスレッドが持つのは、多くても登録表と、その下の1つの順位2のlockである。順位2のlockの下で条件変数を待つスレッドは、待つ間ほかのlockを取らないので、印はそのまま残る。登録表を中でlockする`cells`の関数を呼ぶことも、登録表を取ることに数える。デバッグのビルドでは、スレッドローカルな値がスレッドの持つlockを記録し、表明が違反を止める。同じ表明が、`Policy::at`をlockを持たずに呼ぶことを確かめる。リリースのビルドは何も記録しない。

スケジューラのファイルは、登録表を`rank::registry`で取り、`&Shared`を取る`cells`の関数をどれも`rank::cells`を通して呼ぶ。どちらも、順位2のlockを持たず、登録表もまだ持たないことを表明する。`cells`は登録表を持ったまま`Mailer`のメソッドを呼ぶので、そのどれもが`rank::under_registry`で順位1の印を付ける。この印は真偽ではなく、guardが上げ下げする深さである。スケジューラのファイルの呼び出しは入れ子になり (`rank::cells`、`cells`、`Mailer`の順)、エンジンの行の呼び出しは`Mailer`で1回だけ印を付けるからである。`WorkerCore::shared`を通して登録表をlockするエンジンの行は、表明の外にある。それでよいのは、スケジューラのほかのlockが`eml_sched`の外に見えず、行はそのどれも持てないからである。登録表のlockを持つ行は、それを取る核のメソッドを呼ばない。`own_driver`の最初の呼び出し、`open_gate`、`release_gate`、タイマーのある区画の上の`now_floor`と`now_ceil`である。表明は行自身のlockを見ないので、そうした呼び出しは自分で行き詰まる。`Mail`と`HostBin`のlockは`cells`の中にあって何も呼び返さないので、順位の外にある。`eml_rt`の留めの表のlockも、ほかのlockを取らない葉のlockなので、順位の外にある。

## フック

`Policy::at(&self, worker, point)`は、その地点を行うworkerが、行う前に、lockを持たずに呼ぶ。`Point::Kernel(label)`は`eml_steps`のカーネルの手順か効果 (`eml_steps::Label`) で、それを行うインタプリタの頭にある1つの文が知らせる。`Point::Shell(point)`は、どのカーネルも決めない、シェルの4つの地点の1つである。`JoinWait` (`wait_join`が待つ前)、`Submit` (hostが操作を自分のdriverに出す前)、`HandBack` (hostが完了を持ち主に渡すために`cells`を呼ぶ前)、`Leave` (workerの最後の`wake_all`の前) である。ループは自分の手順を、空きの手順と判定は自分の効果を知らせ、シェルは4つの地点をすべて知らせる。

`at`は、スケジューラが読むものを何も決めない。テストは、`at`の中でworkerを止めて、交互の順を強いる。方針の`pick`と`budget`は、次の項と項の予算を決める (「workerのループ」「操作の予算」)。`Sched::Normal`と`Sched::Sequential`はどちらも`InOrder`を選び、それは頭を選び、その予算は切れない。`Sched::Seeded(seed)`は`Seeded`を選ぶ。worker `k`の擬似乱数の列は`splitmix64(seed ^ k)`から始まるsplitmix64で、メインのworkerの`k`はNである。`Standard::of(sched, k)`は、`sched`がworker `k`のために選ぶ方針を作る。

`Signs`は各workerのフックの値を自分の`Arc`に持つので、runの後もそれを持つ読み手が届くのは、workerごとのアトミックな値だけで、ヒープの語には届かない。`WorkerCore::signs`がそれを返す。`current`は、エントリが動いているタスクのセルの番号の即値、仕事の項では`JOB_TAG`と仕事を取った一覧のworkerの番号の和、どちらでもなければ`NO_CELL`で、項を開くときと閉じるときに書く。phase (`Phase`) は、項を開いてから`Run`、workerが空きの手順を動かす間 (worker 0では判定も含む) は`Idle`、その後でまた`Run`である。workerが`wait_join`で待つ間、phaseは`Join`である。メインのworkerのphaseは、`Park`で待ち、`Pending::run`の中にいない間は`Park`である。`Phase::Io`は宣言してあり、このスケジューラは書かない。空きの手順の間にdriverの中で眠るworkerは、`Idle`を示す。スタックの範囲は、workerのスタックの組`(base, top)`である。エンジンはそのworkerのスレッドでスタックを測ったときに、`WorkerCore::set_stack`で1回だけ書く。それまで`Signs::stack(k)`は`None`を返し、エンジンが測らないworkerでは、runの間ずっと`None`である。書き手は`top`を最後に`Release`で書き、読み手は`top`を先に`Acquire`で読むので、`top`が見えれば一緒に書いた`base`も見える。スケジューラのどれも、これらの値を読まない。

## 信頼の一覧

Verusが`eml_rt`と`eml_steps`について証明することのほかに、スケジューラの記憶の安全が拠りどころにするもの。スケジューラ自身のファイルの`unsafe`のブロックはどれも、拠りどころにする行か約束を名指す。`doorbell.rs`のブロックはSM-8に、`cells`のブロックはそのmoduleの「呼ぶ側の約束」に拠る。

A群、シェルによるカーネルの実行。

- ST-1: カーネルが返す効果と手順はどれも、1回のアトミックな操作か1つのlockの区間として行い、返す事実はその区間の中で読む。例外は「眠りと起こし」と「判定」が挙げるものだけである
- ST-2: カーネルのモデルは逐次一貫性を前提にする。`sleepers`、`searching`、`running`、`owed`、`holds`は`SeqCst`である。走査は一覧を、その欄のlockの下でだけ読む。`listed`をlockなしで読むのは判定の`Lists`だけで、`running`の後である
- ST-3: `std::sync::Mutex`、`Condvar`、スレッドのparkは、文書のとおりに動く

B群、スケジューラの境界の約束。

- SM-5、`Exec`の約束: `with`は、このworkerのスレッドの核と`Ctx`を自分の閉包にだけ貸し、閉包が戻った後はどちらの借用も持たない。`enter`をまたいで、呼ぶ側は`Exec`のポインタから導いたものを何も持たない。`enter`はその`Ctx`の上で項を1つ動かし、panicを捕まえたときは`Halt::Panicked`を返す。`with`は、panicが`with`か`enter`から巻き戻った後と、`enter`が`Halt::Panicked`を返した後にもまた呼ばれうる。そのときスケジューラの閉包は核だけを読み書きする。ループの外で`Ctx`を借りる閉包は片付けのものだけで、それは`Ok`を返したループの後にだけ動く。仕事の項は、`enter`が`Ok`を返す前に、仕事のIDの下で参照を1つ持つ語を渡して`WorkerCore::set_end`を1回呼び、その後はその参照を持たない。`set_end`の後、項のworkerは終わりから届くどの局所の物体にも届かず、終わりは、それを受け取るworkerについて`Heap::transfer_back`の`# Safety`を満たす ([オブジェクトモデル](object-model.md)の「`transfer_back`」)。ほかの項は`set_end`を呼ばない
- SM-6、`Marked`と`Moved`の作り方: `cells`の外では、語は`Marked`か`Moved`としてだけworkerの間を移る。`Marked`の作り方はどれも、語を移せる形にした`share`を名指す。作り方は2つある。`Marked::placed`は、`cells::Registry::start`が`Post::place`を呼ぶ前にタスクの論理的なIDへ`share`したタスクの閉包である。`fork::mark`は、送り手のスレッドで`reclaim_if_due`の後に受け手へ`share`した語で、`compute`の仕事の閉包と`par`の右の子の閉包である。`fork::mark`はそれを`Marked::shared`で作り、ほかにこれを呼ぶものはない。`Moved`は`share`を名指さない。その1つの参照は送り手から受け手へ移り、送り手は参照を持たない。作るのは`fork::send_back`だけで、項が終わりの1つの参照を核に渡した後に (SM-5)、取られた右の子の終わりを`Moved::end`で作る。`Done::Cell`の終わりがセルを通して移るのと同じである
- SM-7、`cells`の約束の広げ方と`here`: `sequence::run`を呼ぶ側は、`cells`のC3が登録表について請け負うように、エンジンがrunの`WorkerCore`を通して行うことをすべて請け負う。`schedule`と`set_end`で置く語と、`Here`とともに`cells`の関数に渡す語はC2を、渡す`Ctx`はC1を守り、登録表はC1からC4を守る呼ぶ側だけが動かす。`WorkerCore::here`は`unsafe fn`で、その結果は`cells`の関数にだけ渡す。`WorkerCore::own_driver`も`unsafe fn`で、その借用がdriverの`submit`、`cancel`、`completions`、`wait`、`quiesce`に届くのは`cells`の関数を通してだけである。だから`Here`の`post` (`Mailer`) を呼ぶのは`cells`の関数だけで、登録表を持ったまま呼ぶ。プールの仕事が留めを通して読み書きする範囲は、`eml_rt`のT17に拠る
- SM-8、`doorbell.rs`の`libc`の呼び出し: doorbellが持つ2つのfdへの`pipe`、`fcntl`、`write`、`poll`、`read`、`close`と、OSの場所を返す関数を通した`errno`である
- SM-9、`Workers`の約束: `on_worker`は、workerの自分のスレッドで1回だけ動く。callbackを呼ぶ前に、そのスレッドで、runの所有者の表の上に`Ctx::for_worker`で`Ctx`を作る。callbackは多くても1回呼ぶ。callbackの外でpanicせず (`Workers::policy`、`Workers::stack`、`Workers::session`も)、巻き戻しが`Ctx`をリークするように持つ。核をそのスレッドで落とし、`Ctx`を切り離して落とさずに`Retired`に入れて返す。ただし`Workers::session`が真なら、worker 0は呼ぶスレッドの、runより長く生きる`Ctx`を使ってよく、その`Ctx`は`Retired`に入れない。止まったrunの後、貸す側は、もう一度貸す前に`Ctx`を回復するか落とす。worker 0で`Halt::Panicked`があった後の貸した`Ctx`は、貸す側が落とさず、たどらず、回復しないものである
