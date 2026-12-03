実行のエントリ。`main`を`()`で呼ぶ関数で、始めの関数があればその結果を引数に1つ受け、なければ引数を取らない
(docs/spec/core-ir.mdの「変換の規則」)。
始めの関数。あれば、エンジンはエントリより先にこれを引数なしで呼び、その結果をエントリに渡す
(docs/spec/core-ir.mdの「変換の規則」)。
`program.entry`、`program.root`、ランタイムが名前で呼ぶ関数 (`RuntimeEntry`) から`Call::Direct`、`Rhs::MakeClosure`、
エントリの関数と始めの関数はemlのコードから呼ばれないので、根にして残す (docs/spec/core-ir.mdの「最適化」)
エントリが根のタスクとして動くときの、REPLの入力のエントリの関数が呼ぶ`Std.Async.root`のinstanceか、`main`の
始めの関数が包みに使う`Std.Async.bottom`のinstance (docs/spec/core-ir.md の「変換の規則」)。
宣言の型の最初の矢印のrowに`Async`を持つエントリは、runの根のタスクとして動く。REPLの入力のエントリの関数は、
エントリの結果の型で`Std.Async.root`のinstanceを呼ぶ。`main`では始めの関数が`Std.Async.bottom`のinstanceで
包む。どちらもemlのコードからは呼ばれないので、エントリと同じく根にする (docs/spec/core-ir.md の「変換の規則」)
`main`の包みは根の待つ所で2つに分かれる。始めの関数が根のタスクを始めて`Task`を返し、エンジンがそれをエントリに
渡す。REPLの入力のエントリは1つのまま`Std.Async.root`を呼ぶ (docs/spec/core-ir.md の「変換の規則」)
`call`は、エントリの関数の値を`()`で呼ぶか、`Std.Async.root`に渡すか、始めの関数が返した根の`Task`から結果を取るかである。
根のタスクとして動くエントリは、エントリの関数の値を`root`に渡すか、根の`Task`から結果を取る。どちらの行も
yieldするラベルを持たないので、エントリの関数はyieldしない (docs/spec/core-ir.md の「変換の規則」)
始めの関数`root$<名前>`を作る。エントリの関数の値を`Std.Async.bottom@[T]`の閉包に包んで`root_start`に渡し、
返った根の`Task`を返す。`root_start`が根のスコープの閉じるのを待つ。エントリはその`Task`を受けて結果を取る
(docs/spec/core-ir.md の「変換の規則」)。
始めの関数もエンジンが外から呼ぶので、内部の関数でない
エントリの関数の値と印。等式に引数のない`main`は、呼んで関数値を得る。
根の`Task`のReprと印。`root_start`の結果の型で、`root_result`の引数の型である。
エントリの関数が、エントリの関数の値をどう使うか (docs/spec/core-ir.md の「変換の規則」)。
`()`で呼ぶ。
REPLの入力の関数の値を、この`Std.Async.root@[T]`に渡す。
始めの関数が返した根の`Task`を引数に受け、`root_result`で結果を取る。
rowに`Async`を持つ`main`のエントリの関数は、始めの関数が返した根の`Task`を受けて結果を取る。rowに`Async`を持たない
`main`のプログラムには、`Std.Async`を読み込んでいても`root`のinstanceがない (docs/spec/core-ir.md の「変換の規則」)。
`root`の行は始めの関数を名前で指す。エントリは名前で決まるので書かない (docs/spec/lir.mdの「LIR の命令」)。
行がなければ`root`はない。
rowに`Async`を持つ`main`の包みは、待つ所で2つに分かれる。始めの関数`root$main`は`main`を`bottom`で包んで根の
タスクを始め、その`Task`を返す。エントリ`entry$main`はその`Task`を受けて根の結果を取る。`Program.root`は始めの関数を
指し、`Std.Async.root`のinstanceは作らない (docs/spec/core-ir.mdの「変換の規則」)。
等式に引数のない`main`では、始めの関数が`main`の返す関数値を`bottom`に渡す
実行のエントリ。`main`を`()`で呼ぶ関数で、始めの関数があればその結果を引数に1つ受け、なければ引数を取らない
(docs/spec/core-ir.mdの「変換の規則」)。
始めの関数。あれば、エンジンはエントリより先にこれを引数なしで呼び、その結果をエントリに渡す
(docs/spec/core-ir.mdの「変換の規則」、docs/spec/lir.mdの「エンジンの約束」)。
`root`の行が指す始めの関数。
関数の前の、配置、エフェクト、Cのハンドルの型とCの関数の宣言と、`root`の行。続けて関数の名前に番号を振る。
`root`の行は関数より前にあるので、名前は関数に番号を振ってから引く
始めの関数を指す`root`の行。エントリは名前で決まるので書かない (`Reader::finish`)。
ランタイムがその関数に入るか。プログラムのエントリと始めの関数と`RuntimeEntry::ALL`の関数で、エンジンは名前でそれを探す。
`root`があれば、エンジンは始めの関数を引数なしで呼び、返った`obj`を1つエントリに渡す。エントリはその参照を持って
手放すので、引数は貸されない。`root`がなければエントリの引数に規則はなく、エンジンが走らせる前に確かめる
(docs/spec/lir.mdの「verifier」「エンジンの約束」)。
`root`の行は始めの関数を名前で指す。エントリは名前で決まるので書かない (docs/spec/lir.mdの「LIR の命令」)。
行がなければ`root`はない。
始めの関数`start`を`root`に書いたプログラム。エントリは`entry$main`である。
`root`が名前を指す始めの関数は引数を取らず、`obj`を1つ返す。エンジンはそれを引数なしで呼び、結果をエントリに渡す
ためである (docs/spec/lir.mdの「verifier」)。
`root`を持つプログラムのエントリは、始めの関数の結果を受ける`obj`の引数をちょうど1つ取る (docs/spec/lir.mdの
「verifier」)。
`root`を持つプログラムのエントリは、受けた`Task`の参照を持つ。貸された引数なら、エンジンが渡した1つの参照を
手放す者がいない (docs/spec/lir.mdの「verifier」)。
プログラムが始めの関数を持てば、その`CodeBase`での番号。
読み込んだ塊を付け替え、エントリの関数と始めの関数の番号にこの`Machine`の印を付ける。始めの関数は名前で引く。
読み込みはプログラムのどの関数にも名前で番号を振っている。
ほかの`Machine`が返した`loaded`と、runが渡す引数と数の合わない関数のプログラムは、何も実行せずに内部の誤りで
断る。始めの関数があれば、先にそれを実行し、同じrunのうちにその結果をエントリの関数に渡す。
壊れた誤り (`is_broken`) の後も`Machine`は使えるが、失敗したrunの物体とほかのworkerのヒープを、落とすまで持つ。後のrunは失敗するか、壊れたdriverで
runはエントリに、始めの関数がなければ引数を渡さず、あればその結果を1つ渡す。数の合わない関数を走らせると、
速いモードは引数のスロットの`()`を物体として読みうるので、どのビルドでも何かを実行する前に断る
(docs/spec/lir.mdの「エンジンの約束」)
始めの関数があれば、runはそれから始め、同じrunのうちにその結果をエントリに渡す
(docs/spec/vm.mdの「追記」)
始めの関数の結果は根の`Task`で、`Finish`は手放さずにエントリへ残す
始めの関数の後に動かすエントリ。
始めの関数が`Finish`に着いた後に、同じrunで動かすエントリ (docs/spec/vm.mdの「追記」)。
エントリの結果を`Finish`が手放さずに残すか。`run_shown`が写すためである。
始めの関数が`Finish`に着いたら、同じrunのうちに、間に命令も安全点も置かずにエントリへ移る。根の`Task`は
`Finish`が残した、VMの持つ参照で、エントリの引数になる。誤りか`exit`で終わればエントリには行かず、
根の`Task`はヒープとともに捨てる (docs/spec/vm.mdの「追記」)
根はrunのエントリの`Task`からだけ始まる。`root`はstdの外から呼べず、translateは`root_start`を始めの関数から、
`root`をREPLの入力のエントリの関数からだけ呼ぶ (docs/spec/vm.mdの「`Async` のタスク」)
`root`のないプログラムのエントリが引数を取れば、`run`はどちらのモードでも何も実行せずにネイティブのコードと同じ文言の
内部の誤りで断り、`Machine`はその後も使える。引数は貸された`obj`で、本体はそれを読まない。断りがなければ`()`の入った
引数を読まずに`println`を実行するので、誤りがなくなり出力が残る (docs/spec/lir.mdの「エンジンの約束」)。
`root`を持つプログラムでは、引数を取る始めの関数と、引数がちょうど1つでないエントリを、`run`がどちらのモードでも
何も実行せずに断る。verifierも拒むので`Trusted::unverified`で包む。引数はどれも貸された値で、本体は読まない
(docs/spec/lir.mdの「エンジンの約束」)。
`program`を両方のモードで読み込み、`run`が何も実行せずに`message`の内部の誤りで断り、その後の`run`が動くことを
確かめる。
SAFETY: P2: 前に読み込んだプログラムと名前が同じ関数`say`は同じコードである。debugのビルドは比べて確かめる
始めの関数の`Task`のスタックも`peak_stack`に数える。runはエントリへ移る前に、始めの関数の`Task`が使った語の数を
覚える (docs/spec/vm.mdの「`RunStats`」)。
`peak_stack`は検査モードだけが数える
- 関数は、名前、内部の関数かどうかの印 (`internal`。[LIR](lir.md) の「関数の ABI」)、一様な位置の始まり (`split`。[LIR](lir.md) の「関数の ABI」)、yieldしうるかの印 (`yields`。下の「`yields` の印」)、エントリの関数の印 (`clause`。[LIR](lir.md) の「エントリの関数の印」)、変数の表、`ret`と`ret_mark`、ブロックの列を持つ。プログラムは、関数、エントリ、始めの関数 (`root`。ないこともある。下の「変換の規則」)、文字列の表、配置の表、構造体の形の表、エフェクトの表、ファイルの表、Cの関数の表、Cのハンドルの型の表を持つ。externの行は、`extern`命令が持つ`ExternRef`と、プログラムのCの関数の表から引く (`Program::row`)。どちらもLIRと同じ欄で、LIRへの変換がそのまま写す (下の「Core IR から LIR への変換」)
  - エントリの宣言の型の最初の矢印のrowにラベル`Std.Async.Async`があれば、エントリの結果の型での`Std.Async.bottom`のinstance (`Std.Async.bottom@[T]`。rowのビットは空) も根にする。始めの関数がそれでエントリの値を包み、emlのコードは呼ばないためである。REPLの入力のエントリでは、代わりに`Std.Async.root`のinstance (`Std.Async.root@[T]`) を根にし、エントリの関数がそれを呼ぶ
- 変換は、`main`を`()`で呼ぶエントリの関数を作る。等式に引数のない`main`は関数値を返すので、エントリの関数が返った値に`()`を適用する。エントリの宣言の型の最初の矢印のrowに`Async`があれば、この包みを根を待つ所で2つの関数に分ける。始めの関数`root$<名前>`は引数を取らず、エントリの値 (等式に引数のない`main`では、それが返す関数値) を`Std.Async.bottom@[T]`の閉包に包んで`root_start`に渡し、`root_start`が返す根の`Task`を返す (`root$main () = root_start (bottom main)`)。`Program.root`がこの関数を指す。エントリの関数`entry$<名前>`はその`Task`を1つの引数に受け、`root_result`で結果を取る (`entry$main t = <after> (root_result t)`)。エンジンは始めの関数を先に呼び、その結果を持って、同じrunのうちにエントリの関数へ渡す ([LIR](lir.md)の「エンジンの約束」、[標準ライブラリ](stdlib.md)の「`Std.Async`」)。`entry$main`が引数を1つ取るのは`main`のrowに`Async`があるときだけで、それは`main`の型だけで決まる。名前が同じ関数は同じコードになるという規則 ([VM](vm.md)の「追記」) は、そのまま成り立つ。エントリの関数が結果をどう扱うかは、どの形でも同じである。
- エントリの関数`entry$<名前>`の印と、その中の`apply f(())`の印は、エントリの関数の宣言の型の最初の矢印から決める。等式に引数のないエントリ (`main = fn () -> ..`) では、エントリの関数のinstanceの印 (引数の数が0なので立たない) が使えないためである。型検査が記録したその矢印の分類 (`BodyTypes::first_arrow_yield`、[型とKind](types.md)の「row の具体化の記録」) を、エントリのinstanceのビットで解く。始めの関数と、`Std.Async.root`を呼ぶか根の`Task`を受けるエントリの関数は印を立てない。`root`、`root_start`、`root_result`のrowにyieldしうるラベルがないためである
- 入力の関数の宣言の型のrowに`Async`があれば ([型とKind](types.md)の「REPL の入力」)、`entry$input$N`は`main`の包み (上の「変換の規則」) と違って2つに分けずに包む。`input$N`を`()`で呼ばずに`Std.Async.root@[T]`に渡し、その結果を下のとおり入力の種類ごとに扱う
- 既知の閉包への特殊化 (`specialize`)、handlerへの特殊化 (`handlers`)、融合 (`fuse`) の順に動く。それぞれの後に`yields`の印を付け直し (下の「`yields` の付け直し」)、最後にエントリから届かない関数を落とす。始めの関数とランタイムが名前で呼ぶ関数はエントリと並べて根にし、何も呼ばなくても残す。残った関数は元の順のまま番号を振り直す。
- `to_lir(eml_core_ir::Program) -> eml_lir::Program`は、関数、ブロック、変数の表、配置の表、文字列の表、エフェクトの表、ファイルの表、Cの関数とハンドルの型の表を、番号と名前を変えずに写す。エントリと始めの関数も同じ関数を指す。関数の印 (`internal`、`yields`、`clause`)、`split`、構造体の形の表と`extern`命令の位置も写す。Core IRの`ret`と`ret_mark`は、LIRの値1つの`rets`になる
- プログラムは、関数、エントリ、始めの関数 (`root`。ないこともある。[Core IR](core-ir.md)の「変換の規則」)、文字列の表、配置の表、構造体の形の表、エフェクトの表、ファイルの表、Cの関数の表、Cのハンドルの型の表を持つ。Core IRのプログラムと同じ欄である。テキストの形では、Cの関数の行の後に`root <名前>`の行を書いて始めの関数を指す。テキストの形が名前で指すのは始めの関数で、エントリは指さない。エントリは`entry$main`という名前の関数で、なければ最初の関数である ([テスト戦略](../implementation/testing.md)の「LIR のテキストの形」)。LIRのパスはCの2つの表を変えずに写す。エフェクトの表は、`clause`のABI (操作のRepr) と、`evidence`のエントリの数と、`evv_mask`の項目のために持つ
- プログラムが`root`を持てば、`root`が指す関数は引数を取らずに`obj`を1つ返し、エントリは貸されない`obj`の引数をちょうど1つ取る (`the start function takes parameters`、`` the start function does not return one `obj` ``、`` the entry function does not take one `obj` from the start function ``、`the entry function borrows the result of the start function`)。この検査は6つの段のすべてで走る。`root`がなければ、verifierはエントリの引数に規則を持たない。エンジンが確かめる (下の「エンジンの約束」のR-17)
- R-17: エンジンは、プログラムに`root`がなければエントリに引数を渡さず、あれば始めの関数の結果を渡す。どちらのエンジンも、どのビルドでも、プログラムのコードを実行する前にこれを確かめる。`root`がなければ、引数を取るエントリを内部の誤り`the entry function takes parameters`で断る。`root`があれば、引数を取る始めの関数と、引数がちょうど1つでないエントリを断る。これはエンジンの確かめで、`Trusted::new`の前提ではない
- rowに`Async`を持つ`main`とREPLの入力は、runの根のタスクである([型とKind](types.md)の「REPLの入力」)。REPLの入力のエントリの関数は、入力の関数を`Std.Async`の`pub`でない関数`root : (Unit -> <IO, Panic, Async> a) -> <IO, Panic> a` (`root f = root_result (root_start (bottom f))`)に渡す。`root`を呼ぶのはREPLの入力のエントリの関数だけである。`main`の包みは、これを根を待つ所で分けた始めの関数とエントリである。始めの関数が`root_start (bottom main)`を呼んで根の`Task`を返し、エントリがそれを受けて`root_result`を呼ぶ。2つは合わせて`root`と同じに動く([Core IR](core-ir.md)の「変換の規則」)。`root_start`はrunの根のスコープを開き、渡された関数をその最初のタスクとして動かす
- `Machine::run(loaded)`は、エントリの関数を`()`で実行する。プログラムが始めの関数を持てば ([Core IR](core-ir.md)の「変換の規則」)、先に始めの関数を`()`で実行し、同じrunのうちにその結果をエントリの関数に渡す。`loaded`は、同じ`Machine`の`load`か`extend`が返した`Loaded`である。`Loaded`は欄を隠し、返した`Machine`の印を持つので、`run`はほかの`Machine`の`Loaded`を、何も実行せずに内部の誤り`a loaded entry of another machine`で断り、その後も`Machine`は使える。runが渡す引数と数の合わない関数も、同じく何も実行せずに内部の誤りで断る。始めの関数がなければ引数を取るエントリの関数 (`the entry function takes parameters`) で、あれば引数を取る始めの関数 (`the start function takes parameters`) と、引数がちょうど1つでないエントリの関数 (`the entry function does not take one parameter`) である ([LIR](lir.md)の「エンジンの約束」のR-17)。`Loaded::entry()`はエントリの関数の番号を読む。統計は`Machine`を作ってからの積算で、`peak_stack`と、実行ごとの登録表が数える`tasks`、`parks`、`timers`、`dropped_failures`、`cancels`だけがその実行の値である (`shared_objects`はヒープの数なので積算である)。検査モードでは、実行の後にヒープの不変条件だけを確かめる。セッションの根は手放さず、次の実行に残す。続けられる誤り (`is_broken`が偽) の後と、`exit`がrunを捨てた後 (「誤り、止めること、終わり」) は`Ctx::recover`を呼び、根から届く物体を新しいヒープに写して古いヒープを捨てる ([オブジェクトモデル](object-model.md)の「回復」)。スタックと`evv`とyieldの状態に残った語も、残った物体のページも、古いヒープと一緒に消える。回復が成功したら、検査モードでは新しいヒープの不変条件を確かめ、元の誤りをそのまま返す。捨てたrunでは、誤りの代わりに`exit`の終了コードを持つ`Finished`を返す。`eml run` (`execute`) も同じ`run`を通る。根がないので写すものはなく、古いヒープを捨てて届かない`Foreign`の物体を閉じるだけである
- VMだけが受け持つのは、`root_start`を呼んだ始めの関数 (REPLの入力ではエントリの関数) の`Task`をスタックを持ったまま待たせること (`WaitingCell`)、`Seeded`が切り替えた`Task`がスタックを持つこと、誤りと`exit`で`vm::run`から誤りで出ることの3つである
- tokenの待ち (`Waiter::Token`): `root_start`を呼んだ始めの関数 (REPLの入力ではエントリの関数) のVMの`Task`が、スタックを持ったまま根のスコープを待つ。workerを移らず、取り消しの地点でもない。`par`のjoinで待つ親と同じ扱いである。その関数はいつもスタックを持ったまま根を待つので、この待ちはなくせない
- `root_start g`: セルを持たない、始めの関数 (REPLの入力ではエントリの関数) の`Task`の上でだけ動き、タスクの中では内部の誤り (`a root starts inside a task`) にする。親も開いたタスクも持たない根のスコープを開き (写す旗はないので、旗は立たない)、`start_raw`と同じくそこにタスクを固定せずに置き、根のスコープを今の`Task`の番号のtokenで待つ。ハンドルを`dst`に書き、今の`Task`を`WaitingCell`にしてほかのタスクに切り替える。根のスコープが閉じて起こされると、命令の次から続ける。根のタスクは呼んだworkerに置かれ、切り替えの後にしか始まらないので、呼んだ`Task`が表に入る前に起こしが届くことはない
- `root_start`と`root_result`は、エントリの関数の`Task`の上、つまりタスクの外で動く (下の項)。`task_cell`、`take_result`、`detach`、`cancel_raw`、`close_scope`、`cancel_scope_raw`、`fail_scope_io`、`fail_scope_panic`、`cancel_members`も今の`Task`のセルを使わないので、タスクの外でも動く。`cancel_point`はタスクの外で偽を返す。`finish_ok`、`finish_io`、`finish_panic`はタスクの外では内部の誤り (`a task finishes twice or outside a task`) にする。残りの行 (`start_raw`、`start_in_raw`、`park`、`park_time`、`park_drain`、`park_send`、`park_recv`、`park_io`、`park_io_until`、`park_signal`、`ready`、`open_scope`、`leave_scope`、`shield_enter`、`shield_leave`、`spend_budget`、`claim_scope`) は今の`Task`のセルが要り、タスクの外では内部の誤り (`an Async operation runs outside a task`) にする。`root_start`と`root_result`のほかの行は`Async`を持つ包みからしか呼ばれず、`root_start`は始めの関数とREPLの入力のエントリの関数からしか呼ばれないので、これらの誤りは検査を通ったプログラムからは届かない
- rowに`Async`を持つ`main`では、始めの関数が`root_start`を呼び、エントリの関数が始めの関数の返したハンドルで`root_result`を呼ぶ。`Machine::run`は始めの関数を先に実行する ([標準ライブラリ](stdlib.md)の「`Std.Async`」、「追記」)。どちらもセルを持たない`main`の`Task`の上で動くので、根は親を持たず、その`Task`はスタックを持ったまま根のスコープを待つ (tokenの待ち)。`main`のコードは根のタスク、つまり`start_task`から始まるエントリの`Task`の中で、タスクの上限の状態`Task`で動く。そのため、その中の深さの超過は捕まえられる`ResourceLimit`の失敗である (「タスクの上限」)
