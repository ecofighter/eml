runがコードに入る所である (docs/spec/native.mdの「`Image`」)。`main`と`argv`は、runの`eml_enter`の引数である。
`root_result`があれば、`main`は始めの関数で、`root_result`は根の`Task`を受け取るエントリである。
エントリの結果が、runの手放す数える語かどうか。エントリは、`root_result`があればそれで、なければ`main`である。
コードへの正しい呼び出しであるか、そのコードの規則を守る代役を走らせる。代役は`ctx`をworkerのスレッドの上で
だけ使い、emlのコードかエントリの呼び出しをまたいでそれへの参照を持たない。panicで巻き戻らない。`eml_fatal`で
終わりうる呼び出しをまたいで、デストラクタを持つ値を生かしておかない。emlのコードが残しうる状態の`ctx`で戻る。
`entrances.argv`は引数と結果の場所を持つ。
#[cfg_attr(miri, ignore = "Miri does not run inline assembly")]
上の限りが`SIZE`でなく`4 * SIZE`なのは、glibcが終わったスレッドのスタックを取っておき、求めた大きさの4倍までの
ものを渡して、その大きさを報告するためである。`4 * SIZE`は16 MiBより小さくし、16 MiB低すぎる`base`を見逃さない
const SIZE: usize = 2 << 20;
SIZE / 2 < width && width <= 4 * SIZE,
workerがほかのworkerの開いた一覧から取った仕事の数。スケジューラが`sequence::Counts`の`claims`に数えるもので、
VMは0を報告する (docs/spec/runtime.mdの「runの手順」)。
`fork::wait_join`の呼び出しの数。スケジューラが`sequence::Counts`の`join_waits`に数えるもので、VMは0を報告する
(docs/spec/runtime.mdの「runの手順」)。
準備のできた列の頭でない項の選びの数と、128より短い予算が切れた数 (エントリごとに1回) の和。スケジューラが
`sequence::Counts`の`reorders`に数えるもので、VMは0を報告する (docs/spec/runtime.mdの「runの手順」)。
| `libc` | 0.2 | SIGINTのハンドラ (`sigaction`)、物理メモリの大きさ (`default_limits`)。`eml_io`はunixだけで依存し、epollとkqueueのbackendのソケット、登録、待ち、起こし (`sys/unix.rs`、`sys/epoll.rs`、`sys/kqueue.rs`) と、シグナルの塞ぎ (`mask.rs`の`pthread_sigmask`。Appleでは送り直しの`sigpending`、`sigwait`、`kill`も) に使う。`eml_sched`もunixだけで依存し、自己パイプ (`Doorbell`。`pipe`、`poll`、`write`) に使う。`eml_nrt`もunixだけで依存し、呼ぶスレッドのスタックの範囲を求めるのに使う (`stack.rs`の`pthread_getattr_np`、`pthread_attr_getstack`、`pthread_attr_destroy`、`gettid`、`getpid`。macOSでは`pthread_get_stackaddr_np`、`pthread_get_stacksize_np`)。`eml_vm`はunixのテストだけで使う (`tests/pinned.rs`の`poll`、`tests/api.rs`の`mkfifo`) |
| `windows-sys` | 0.61 | Windowsのコンソールのhandler (`SetConsoleCtrlHandler`、`TerminateProcess`)、物理メモリの大きさ (`GlobalMemoryStatusEx`)。`eml_io`はWindowsだけで依存し、IOCPのbackendのポートと待ちと起こし (`CreateIoCompletionPort`、`GetQueuedCompletionStatusEx`、`PostQueuedCompletionStatus`)、Winsock (ソケット、`WSARecv`と`WSASend`、`WSAIoctl`で得る`AcceptEx`と`ConnectEx`、`CancelIoEx`、`WSAGetOverlappedResult`)、名前付きパイプ (`CreateNamedPipeW`、`CreateFileW`、`ReadFile`、`WriteFile`)、子の終わりの待ち (`RegisterWaitForSingleObject`、`UnregisterWaitEx`)、ファイルの種類の確かめ (`GetFileType`) に使う。`eml_nrt`もWindowsだけで依存し、呼ぶスレッドのスタックの範囲を求めるのに使う (`stack.rs`の`GetCurrentThreadStackLimits`) |
- `Entrances { main, argv, result_rc, root_result }`は、runがコードに入る所である。`Door { thunk, code }`は`eml_enter`が呼ぶ関数1つで、`thunk`を`code`と項の`argv`で呼ぶ。`main`と`argv`はrunの`eml_enter`の引数で、`result_rc`はエントリの結果がrunの手放す数える語かどうかである。そのエントリは、`root_result`があればそれで、なければ`main`である。`root_result`があれば、`main`は始めの関数で、`root_result`は根の`Task`を受け取るエントリである。runが読むのは`main`、`argv`、`result_rc`だけで、`NativeMachine`は`root_result`に`None`を渡す
6. `sequence::run`は`Outcome { stop, exit, counts, retired }`を返す。`counts`は、runがworker 1..N-1のために始めたスレッドの数 (`workers`。分かれた席のworker 0のスレッドは数えない) と、始めたworkerとは別のworkerに置いたタスクの数 (`placed_tasks`)、ほかのworkerの一覧から取った仕事の数 (`claims`)、`wait_join`の呼び出しの数 (`join_waits`)、頭でない項の選びの数と128より短い予算が切れた数 (エントリごとに1回) の和 (`reorders`)、runが始めた固定したタスクの数 (`pinned_tasks`)、`holds`を立てた数と下ろした数 (`holds_raised`、`holds_lowered`) である。`Finished`は、このうち`claims`、`join_waits`、`reorders`のために同じ名前の欄を持ち、VMはどれも0を報告する。`retired`は、factoryを動かしたすべてのworkerの`Retired`をその場所とともに欄の順に持ち、worker 0のものが先で、メインのworkerのものが最後である
`Machine::run`、`run_shown`、`eml_vm::execute`は、成功すると`Finished { stats, exit, preemptions, workers, placed, placed_tasks, pinned_tasks, placed_jobs, claims, join_waits, reorders }`を返す。`stats`は下の`RunStats`で、`exit`は`exit`で終わったときの終了コード (`Option<i64>`。終わりの欄から読む。「`exit`」)、`preemptions`は`Seeded`の`tick`が始めた切り替えの数、`workers`はそのrunが始めに作ったworkerの数 (メインのworkerは数えない)、`placed`はほかのworkerに置いた`par`の右の子の数、`placed_tasks`はほかのworkerに置いた`Async`のタスクの数、`pinned_tasks`は固定して始めたタスクの数 (「`Async`のタスク」)、`placed_jobs`はほかのworkerに置いた`compute`の仕事の数 (どれも「タスクとスケジュール」) である。`claims`、`join_waits`、`reorders`には、VMはどれも0を報告する。
