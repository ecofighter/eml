# ネイティブ化の設計

位置づけ: 将来の設計。

LIRからCraneliftでネイティブのコードを出す設計をまとめる。JITは`eml run`として動き、実装したものは[ネイティブの実行系](../spec/native.md)が定める。AOTと配布は実装していない。ネイティブのコードは唯一の実行系で、検査モード、タスク、`par`を持ち、どのプログラムも動かす。REPLは後でネイティブのコードで動かす ([ロードマップ](roadmap.md)の「段の列」)。複数のコアで動かす仕組み (worker、スケジューラ、スレッドをまたぐRC)は[マルチコア対応の設計](multicore.md)にあり、この文書はそのうちネイティブのコードに関わる所だけを書く。

## 目的と範囲

- 完了の条件: 実用的なプログラム (`tests/ui/run/scripts/`のスクリプトのような文字列の処理と、数値計算の計測) で、Python 3.14の1.5倍以下の実時間になること。今の比は[計測の基準](../implementation/benchmarks.md)の「今の数値」にある。externは本当に必要なもの (OSやHostに触れるもの、文字列の表現に触れる核、emlで書くと計算量の桁が悪くなるもの) にとどめ、この条件はネイティブ化で満たす。ネイティブにしたときの見込みは[計測の基準](../implementation/benchmarks.md)の「CraneliftのコードとRustの1回の走査」にある。確保の多い`logstat`は測っていないので、借用パラメータ ([LIR](../spec/lir.md)の「借用の推論」) とreuse ([ロードマップ](roadmap.md)の「処理系」のPerceusの最適化の項目) の効果を見て詰める
- 目標: `tests/ui/run/scripts/` の `wc`、`grep -n`、`logstat`、`csv2jsonl` で、同じ出力を返す Rust の実装の約2倍以内の実時間にする。Rust の実装は eml の実装と同じ手順 (走査の回数、標準ライブラリの操作、同じ計算量のデータ構造) を標準ライブラリだけで書いたもので、`bench/scripts/rust/` に置く。測り方は [計測の基準](../implementation/benchmarks.md) の「C/Rust との比べ方」にある。上の完了の条件は変えない。今の入力では、4本でこの目標を満たせば Python の1.5倍の条件も満たす。`csv2jsonl` は欄ごとに新しい文字列を作る今の書き方では届かない見込みである。2倍を超えた行では原因 (1バイトずつの呼び出し、RC、確保、写し、境界と桁あふれの確かめ、ベクトル化の有無、読み込み) を計測の基準に記録する
- コンパイルの条件: JIT は std と 1000 行のプログラムを release のビルドで 300 ms 未満でコンパイルする
- 範囲: コード生成器、呼び出し規約とエントリ、中断と実行時エラー、安全点とスタック、extern のエントリ、展開、生の要素の配列、並列の実行、AOT と配布、テスト
- ネイティブのコードが唯一の実行系である。ネイティブのコードは検査モードと速いモードで動き、どのプログラムも動かす。ただし、速くなっても特別な場合や二重の論理が要る最適化は諦め、諦めたことを書く。ネイティブの設計はどれも、速い道の費用のモデルと、諦めた最適化を述べる。将来のプロファイラのために、フレームポインタと、名前を鍵にした記号を保つ
- 範囲の外: 利用者の`extern "C"`の宣言と型の対応、GUIのtoolkit (`Std.Gui`)。GUIはネイティブのコードの上で動く ([ネイティブの実行系](../spec/native.md)の「メインのworker」)。ネイティブのコードは利用者の`blocking`でないCの関数を直に呼び、`blocking`の関数をプールの仕事から橋渡しを通して呼ぶ ([ネイティブの実行系](../spec/native.md)の「Cの関数の呼び出し」)。この文書は、AOTでリンクする形だけを書く。宣言と型の対応と拡張の設計は[FFIと拡張の設計](ffi.md)にある

## 確定した設計判断

| # | 領域 | 決定 |
|---|---|---|
| 1 | コード生成器 | コード生成器は1つで、開いた後のLIRをCLIFにするcrate `eml_native`である。JIT (`eml run`とREPL。`cranelift-jit`) とAOT (`eml build`。`cranelift-object`) の両方が、同じCLIFと同じ実行系のエントリを使う。出すコードが呼ぶ実行系のエントリ、エントリのstub、runの駆動はcrate `eml_runtime`に置く。`eml_runtime`はCraneliftに依存せず、実行系の静的ライブラリ (成果物のcrate `eml_rtlib`が組む) はそこから作る。実行の方式によらない共有の層はcrate `eml_sched`で、externの行の本体はcrate `eml_runtime`が持つ。依存の辺は`eml_native` → `eml_runtime` → `eml_sched` → `eml_heap`で、`eml_native`はほかに`eml_lir`と、定数を読むためだけに`eml_heap`にも依存する。FFIの橋渡しの関数とCのライブラリの解決はcrate `eml_clink`が持ち、libloadingに依存するのは`eml_clink`だけである。`eml_native`は、Cの関数のシグネチャを作る`c_signature`を使うために`eml_clink`に依存し、ほかに`eml_extern`、`eml_cabi`、Craneliftにも依存する ([コンパイラの構成](../implementation/architecture.md)の「crateの依存関係」) |
| 2 | コンパイルの単位 | プログラム全体 (利用者のモジュールと、届くstd) を、Core IRの最適化の後で一度にコンパイルする。`eml run`は始めに、REPLは入力の境目ごとに、その入力が足す関数をコンパイルする。どちらもworkerが動いていない間に行う。関数ごとに遅れてコンパイルするstubは置かない |
| 3 | 検査モード | ネイティブは`eml_heap`を速いモードと検査モードの両方で具体化する。検査モードの下ろし方は、速いモードの下ろし方と同じインラインの命令の列を出し、その前に、`eml_heap`で検証したその操作の監査のエントリの呼び出しを置く。ネイティブのコードはどのプログラムも動かし、何も断らない |
| 4 | 呼び出し規約 | eml の中の呼び出しは Cranelift の `tail` 規約で、末尾呼び出しは `return_call` と `return_call_indirect` である。extern と C の関数は OS の既定の規約で、`tail` のコードから普通の `call` で呼ぶ |
| 5 | `ctx` | `ctx: *mut Ctx` は、すべての eml の関数とすべての extern の最初の引数である。スレッドに局所的な変数は使わない |
| 6 | 中断 | 中断 (`never` の操作、`try_io` が捕まえる IO の失敗、`try_panic`、`exit`) は戻り値で伝える。巻き戻しの地点ごとに旗を1回確かめ、yield の確かめと一緒にする |
| 7 | 実行時エラー | 評価全体を止める誤りは、自前の setjmp と longjmp の組 (`eml_enter` と `eml_fatal`) でエントリまで切る。後始末はしない。extern の失敗は `Ctx.fault` で返す |
| 8 | 安全点 | 関数のエントリで、止めるビットとスタックの限度を確かめる。ループの後ろ向きの辺ができたら、そこでも確かめる。ネイティブのタスクは`Async`の操作でだけ切り替わる |
| 9 | スタック | emlのコードを動かすスレッドは、スタックを明示して予約する。workerのスレッドは1 GiBの仮想の予約で、それを変える`--stack-size`を出すかは利用者が決める ([ロードマップ](roadmap.md)の「ネイティブ化」)。AOTのバイナリでは、メインのworkerはプロセスのメインスレッドのOSの既定のスタックで動く。`eml run`のメインのworkerは、ネイティブのGUIのbackendが最初のスレッドを使うrunのほかは、`Options.stack`を予約したスレッド`eml-run`で動く ([ネイティブの実行系](../spec/native.md)の「メインのworker」)。スタックの限度は、硬い限度`hard` (workerでもメインのworkerでも`base + 2 MiB`) と、`real = hard + LIMIT_HEADROOM_BYTES`の2つである。Windowsでは、`eml`とAOTのバイナリがそのスタックに8 MiBを予約する (`/STACK:8388608`) |
| 10 | 使い回しの鍵 | ネイティブのコードを使い回す単位は関数1つで、鍵は名前と、開いた後の LIR と、それが指す形と配置の中身のハッシュである |
| 11 | 生の要素の配列 | `UnboxedArray a` と `MutUnboxedArray a` の要素の読み書きは、呼び出しにせず展開する |

## IR の層

- LIRのブロックの列とブロック引数は、Craneliftのブロック引数に1対1で写る。多相な位置の`Int`は語の表現 ([オブジェクトモデル](../spec/object-model.md)の「語」)、`Float`は`float`の位置では生の64ビット、`tobj`では箱という表現を前提にする。ネイティブのコードは`eml_heap`の値とヒープの形を使う。`eml_extern`の表は、`eml_heap`の語のABIの関数になる
- 型で分けた Core IR と LIR、1対1の `to_lir`、今のパスの順番を保つ ([Core IR](../spec/core-ir.md) の「実行系の方針」)。1つの IR にまとめると、約9つのパスに届かない命令の枝が要り、減る行 (`to_lir` の約150行、Core IR の生存解析の約70行と末尾の位置の判定の約50行) より増える行が多い。そのため、次の重複は分かったうえで残す。構造体にする型を決める2つの道が `MAX_STRUCT_WORDS` を共有すること、推移的でない Repr の互換、スカラーの箱、2つの生存解析と2つの末尾の位置の判定 (EP が Core IR の上のものを要る)、Core IR と LIR のテキストの形が同じであること (共通の右辺の読み書きは `eml_lir::syntax` の部品を使う)、`eml_lir::check` を共有する2つの verifier である。ネイティブのバックエンドが LIR のほかの形を要るときに見直す
- コード生成は関数の開いた後の LIR と、それが指す配置だけを読む。extern の行には記号の名前で届く

## 呼び出し規約とエントリ

- 開いた後のLIRは構造体を葉の変数の並びとして持ち ([LIR](../spec/lir.md) の「開く」)、葉はそのままCraneliftの値になる。葉はどれも8バイトで、`float`の葉は浮動小数のレジスタに、ほかは整数のレジスタに載る。複数の値の戻りはemlの中の規約で、externやCの境目を越えない。結果がレジスタに収まらなければ、バックエンドが呼ぶ側の用意した領域で返す。スタックで渡す引数が呼び出し元より多い関数への`return_call`も、`tail`の規約で出せる。コード生成は5つのターゲット (`aarch64-apple-darwin`、`x86_64-unknown-linux-gnu`、`aarch64-unknown-linux-gnu`、`x86_64-pc-windows-msvc`、`aarch64-pc-windows-msvc`) で確かめてある。実行 (末尾呼び出し、複数の値の戻り、`return_call_indirect`、エントリのstub) は、CIの4つの対象 (macOS、x86_64とaarch64のLinux、x86_64のWindows) で`eml_native`と`eml_runtime`のテストが確かめる ([テスト戦略](../implementation/testing.md)の「`eml_native` の検証」と「`eml_runtime`の検証」)
- 末尾の位置の呼び出しは、結果の Repr が呼び出し元の結果と互換なときだけ末尾呼び出しになる ([LIR](../spec/lir.md) の「末尾の位置の呼び出し」)。結果を変えるフレームがないので、Cranelift の `return_call` をそのまま使える。`return_call` は両側に末尾呼び出しのできる規約を要るので、eml の中は `tail` にする。1つの関数の中で `tail` の呼び出しと OS の既定の規約 (`system_v`、`apple_aarch64`、`windows_fastcall`) の呼び出しは並べられる。C の関数に `tail` の関数のポインタは渡さない
- 関数のABIは開いた後の引数と`rets`と`split`で決まり、関数の値の捕まえた値より後ろの引数と結果はいつも一様な語である ([LIR](../spec/lir.md)の「関数のABI」)。`apply`は引数の数だけを比べ、実行時にReprを変えない ([ネイティブの実行系](../spec/native.md)の「関数の値」)。そのため、シグネチャごとのエントリや変換の遅い道は要らない。ネイティブの関数のエントリは、関数と、クロージャの捕まえた値の数kの組で決まり、プログラムに現れる組にだけ作る。kでエントリが分かれるのは、クロージャから入るときに、捕まえた値をReprごとに読んで引数に置くためである ([オブジェクトモデル](../spec/object-model.md)の「クロージャ」)。部分適用は、kごとのエントリを作らずに、汎用の部分適用の物体を作る。その物体は引数を1つずつ持ち、`m`個の引数への部分適用はその鎖になる。引数が余る適用は、最後の引数を剥がして入れ子にする ([ネイティブの実行系](../spec/native.md)の「関数の値」)
- 貸された引数は、自分の参照を持たないただの語である ([LIR](../spec/lir.md)の「関数の ABI」)。呼ぶ側は、呼ばれる側の末尾呼び出しを通る間も含め、呼び出しが戻るまで物体を生かし、変えずにおく。呼ばれる側はそれを放さず、その場で書き換えもしない。そのため、ネイティブのコードは、借りた`String`と`Bytes`の中身の先頭と長さを、関数の実行ごとに1回読み、ループの外へ巻き上げられる。`apply`、節、ランタイムから入る関数は貸された引数を持たないので、関数とkの組のエントリはいつも所有した語を渡す
- 関数の値の呼び出し規約では、次の案を採らない。実行時に Repr を変える規約にしてフレームの合成を Cranelift に任せる案は、複雑さが残る。すべての関数の値を薄い包みにする案は、末尾呼び出しの保証を失い、2^27 語の `DepthLimit` に届く。値として使うすべての関数に `$uniform` を作る案は、値として生まれる関数の一様さを複製で作り直すことになる。結果の変換の種類ごとに変種を作る案は、呼ぶ場所のシグネチャごとに変種が要り、合成の問題が戻る。すべての関数の結果を一様にする案は、`Float` を返すたびに確保する
- Rustからemlに入るエントリは`eml_enter(ctx, thunk, entry, argv)`で、0か、致命的な誤りの符号とsiteを返す。ISAとABIごとにasmのstubを1つ置き (AAPCS64、x86_64のSysV、x86_64のWin64の3つ)、3つとも揃えておく。stubは、SP、FP、呼ばれる側が保存するレジスタを自分のフレームの中の`JmpBuf`に保存し、それを`Ctx`の`jmp`からつなぐ。`JmpBuf`は1つ前のものとつながり、エントリは入れ子にできる。stubは標準のフレームレコードを作ってから、Craneliftが作る既定の呼び出し規約のthunkを呼ぶ。thunkは`argv`から引数を読み、`tail`の関数 (関数とkの組のエントリ) を呼び、結果を`argv`に書く。stubが`tail`のコードを直接呼ばないのは、Craneliftの`tail`の規約が引数に別のレジスタを割り当て、すべてのレジスタを壊すためである。OSとCRTのsetjmpは使わないので、WindowsのSEHはこのフレームを見ない
- stubが保存するレジスタは、SysVのx86_64ではrbx、rbp、r12〜r15、Win64ではそれにrdi、rsi、xmm6〜xmm15を足したもの、AAPCS64ではx19〜x28、x29、x30、d8〜d15である。足りないと、致命的な誤りの後にRustの局所変数がおかしくなる。`crates/eml_runtime/tests`のstubのテストが、CIの4つの対象 (macOSとLinux aarch64のAAPCS64、Linux x86_64のSysV、WindowsのWin64) で、致命的な誤りの後も呼ばれる側が保存する整数と浮動小数のレジスタが保たれることを確かめる
- `eml_run_pending(ctx) -> Progress`は、toolkitのコールバックから入る、メインのworkerの繰り返しのエントリである。受け箱を取り、走れるエントリに1つずつ`eml_enter`で入り、メインのworkerをまた眠らせて、`Wait(timeout)`か`Stopping`を返す。`Park`の待ちの外で呼ばれれば`Busy`を返す。自分のフレームより先へlongjmpも巻き戻しもしない。エントリの中の致命的な誤りは`eml_enter`の符号で戻り、`Stopping`になる。Cの記号`eml_run_pending`は、最初のCの呼び手とともに`native-aot`で入る。それまでは、メインのworkerの繰り返しはRustの関数である

## 中断と実行時エラー

ネイティブのコードは、戻り値で伝える中断、externの失敗、評価全体を止める誤りを分けて扱う ([LIR](../spec/lir.md)の「実行時エラー」)。規則は[ネイティブの実行系](../spec/native.md)の「巻き戻しの地点」「externの失敗」「エフェクト」「`eml_fatal`」にある。中断はフレームを1つずつふつうに戻って抜け、実行時エラーは自前のlongjmpでエントリまで切る。`par`の子の規則は[ネイティブの実行系](../spec/native.md)の「`par`」に、タスクごとの上限は下の節にある。

### タスクごとの上限

タスクごとの上限の規則は[ネイティブの実行系](../spec/native.md)の「タスクの上限」にある。すべての関数のエントリと、末尾でないすべての呼び出しの位置が巻き戻しの地点になる。タスクの中でスタックの上限を超えたときは、そのタスクのIOの失敗`ResourceLimit`を起こし、上の戻り値の道で巻き戻す。ネイティブのコードではyieldの地点でない末尾でない呼び出しの位置ごとに、確かめが1つ増える。この費用は受け入れる。メモリの上限は評価全体を止める。

上限の類、`hard`と`real`の2つの限度、安全点のサービスの判断、上限の後の中断の規則は、[ネイティブの実行系](../spec/native.md)の「タスクの上限」と「安全点」にある。取り消しを受けたタスクは、ふつうの起こしと同じ入口 (`resume`か`resume_io`) から再開する ([ネイティブの実行系](../spec/native.md)の「`Image`」)。

## 安全点とスタック

- 安全点は関数のエントリに置く。LIRの辺が前へだけ向き、自分への`return_call`がエントリに入り直す間は、それで足りる。ループの後ろ向きの辺ができたら、そこにも同じ安全点を置く。安全点はworkerの止める語 ([マルチコア対応の設計](multicore.md)の「スレッドと worker」) とスタックの限度を読み、止めるビットが立っているか、SPが限度より下なら冷たいブロックへ分岐する。SPはCLIFの`get_stack_pointer`で読む
- 冷たいブロックは止めるビットなら`eml_fatal`を呼ぶ。SPが`stack_limit`を下回ったときは、上限の種類と関数の種類で、`ResourceLimit`を起こすか、`DepthLimit`にするか、続けるかを実行系のサービスが決める (上の「タスクごとの上限」)
- ネイティブのタスクは`Async`の操作でだけ切り替わり、安全点はスタックと止めるビットのためにあって、時間の配分のためにはない。`Control`、SIGINT、EINTRの扱いは[スケジューラ](../spec/scheduler.md)の「上限と割り込み」にある
- emlのコードを動かすスレッドは、スタックを明示して予約する。workerのスレッド (worker 0とworker 1..N-1) は1 GiBの仮想の予約である。それを変える`--stack-size`を出すかは利用者が決める ([ロードマップ](roadmap.md)の「ネイティブ化」)。出すなら、Linuxで`vm.overcommit_memory=2`のときは小さい値を使うよう文書に書く。`main`のタスクはプロセスのメインスレッドの8 MiBのスタックでなく、大きいスタックで作るworker 0のスレッドで動く。AOTのバイナリでは、メインのworkerはプロセスのメインスレッドのOSの既定のスタックで動き、下の限度で深い再帰を止める。`eml run`でメインのworkerが動くスレッドは、[ネイティブの実行系](../spec/native.md)の「メインのworker」にある。ブロックする呼び出しのプールのスレッドはemlのコードを動かさないので、OSの既定のスタックで足りる
- スタックの限度はスレッドごとに決める。`base`をスタックのいちばん低いアドレスとして、硬い限度`hard`は、workerでもメインのworkerでも`base + 2 MiB`である ([ネイティブの実行系](../spec/native.md)の「安全点」)。`real = hard + LIMIT_HEADROOM_BYTES` (2 MiB) で、普通に動いている間の`stack_limit`は`real`である。emlのフレームの大きさはLIRのverifierのフレームの上限 (`u16::MAX`語 = 512 KiB) で抑えられ、`eml_heap`のRustのexternはスタックで再帰しない (解放は明示したワークリストで行う) ので、`hard`の下の2 MiBにemlのフレーム1つと任意のexternが収まる
- ページより大きいフレームにはその場で stack probe を入れる (`probestack_strategy=inline`)。Windows で要り、ほかの OS でも害がない
- ネイティブでは `max_depth` を使わず、スタックの限度で深さを止める。タスクの外で止めるときの誤りの文は `DepthLimit` のままにする
- `Ctx`は、ネイティブのコードが決まったずれで読む欄を1つの`#[repr(C)]`の構造体として先頭に持ち、ヒープはそのすぐ後にある。欄は、`yielding`、`fault`、workerの止める語へのポインタ、`stack_limit`、`jmp`、`runtime` (スレッドに局所的な変数の代わりになる、workerごとの状態へのポインタ) である。欄は、出すコードかasmにそれを読む所が初めてできるときに足す。ずれは`eml_heap`が`offset_of!`から求めた`pub const`として`Ctx`の隣に書き出す (`eml_heap::layout`には置かない)。ネイティブのコードは、`Ctx`の欄をこのconstのずれでだけ読む

## extern のエントリ

- 出すコードが呼ぶ実行系のエントリ、externの行ごとの包み、利用者のCの関数の呼び出しは、[ネイティブの実行系](../spec/native.md)の「行の下ろし方」と「Cの関数の呼び出し」にある。`blocking`のCの行は、ブロックする呼び出しのプールへの受け付けと待ちと取り出しに下ろす ([FFIと拡張の設計](ffi.md)の「効果と中断の分類」と「長く走る呼び出し」)。ここには、プラグインの行の設計だけを置く
- プラグインの行は普通の表の行なので、ほかの行と同じ包みを通る ([FFIと拡張の設計](ffi.md)の「拡張」)

## 展開と最適化の前提

- 前提は借用パラメータ ([LIR](../spec/lir.md)の「借用の推論」) である。文字列を読むだけの呼ばれる側はRCなしで受け取るので、呼び出しごとの`dup`はない。`bench/words_loop.em`がこの形を測る ([計測の基準](../implementation/benchmarks.md)の「基準のプログラム」)。文字列を所有して繰り返しごとに呼ばれる関数の形と、展開した形の差が、2倍の目標までの差だった
- 目標には、`String`と`Bytes`を1バイトずつ読む行の展開 (呼び出しにせず、長さの読み込みと範囲の確かめとバイトの読み込みにする) が要る。読む行はすでに引数を借りる ([LIR](../spec/lir.md)の「externの借用」)。`wc`の内側のループをCraneliftで書いた試作を、同じ1回の走査で書いたRust (LLVM) のループと比べると、展開した形が約1.5〜1.7倍、借用したexternを呼ぶ形が約2.2〜2.6倍、文字列を所有して繰り返しごとに呼ばれる関数の形 (読む関数が文字列を所有するときの`words_loop`の形) が約3.7〜4.0倍だった。数は[計測の基準](../implementation/benchmarks.md)の「CraneliftのコードとRustの1回の走査」にある
- ネイティブのバックエンドが頼る要件は次のとおりである。借りた `String` と `Bytes` の i 番目のバイトは中身の先頭から i の位置にあり、中身の先頭と長さは借りるごとに1回読めばよいので、ループの外に巻き上げられる ([オブジェクトモデル](../spec/object-model.md) の「バイト列と文字列」)。1バイトを読む行の展開は、長さの読み、符号なしの比較1つ、`Panic` への冷たい分岐、バイトの読みである。`String.char_at` の展開も、バイトの読みまでは同じである。読んだバイト `b` が `0x80` より小さければ結果は `b` で、そうでなければ冷たいブロックへ分岐する。そこでは、続きのバイトなら `Panic` を起こし、先頭のバイトなら残りのバイトを読んで文字を組み立てる。その場の更新は、所有した rc 1 の値だけに行い、借りた値と共有の値は書き換えない。これが中身の先頭と長さの巻き上げを正しくする。桁あふれと範囲の確かめは、どれも比較1つと冷たいブロックへの分岐になる
- `Array` と `MutArray` の要素の読み書きも同じ形で展開する
- 巻き上げにループ化 ([ロードマップ](roadmap.md) の「処理系」のループ化の項目) は要らない。自分への `return_call` は機械語ではすでにループである。測ったループが回るたびに中身の先頭と長さを読み直すせいで目標に届かないときだけ、ループ化を入れる
- Cranelift の mid-end は制御フローをほとんど変えないので、jump threading と既知のコンストラクタの畳み込みは Core IR の融合が行い ([Core IR](../spec/core-ir.md) の「既知のコンストラクタ」)、Cranelift の mid-end に頼らない
- 範囲の確かめを消す最適化は、この設計の範囲の外にする

## 生の要素の配列

- 型と関数は [標準ライブラリ](../spec/stdlib.md) の「`Std.UnboxedArray`」と「`Std.MutUnboxedArray`」に、物体の形は [オブジェクトモデル](../spec/object-model.md) の「配列」にある
- ネイティブのコードは`UnboxedArray.get`、`MutUnboxedArray.read`、`MutUnboxedArray.write`を展開する。要素の数を読み、符号なしで比べ、`Panic`の道へ冷たい分岐をし、[オブジェクトモデル](../spec/object-model.md) の「配列」の要素の位置を読み書きする。`Float`の要素は`load.f64`か`store.f64`で浮動小数のレジスタと、`Int`の要素は`load.i64`か`store.i64`で整数のレジスタとやりとりする。`Float`の箱は作らない。`MutUnboxedArray`のrcはいつも1なので ([オブジェクトモデル](../spec/object-model.md) の「配列」)、展開した`write`は一意かを確かめずにその場で書く
- `Par.for_mut_unboxed`は呼び出しごとに1度写す。`Raw`のペイロードを`par`の木に貸して子にその場で書かせることは、後の項目である ([ロードマップ](roadmap.md)の「マルチコア対応」)。`MutUnboxedArray`に`split_at`はない

## 並列の実行

ネイティブのコードは、`par`、タスク、`compute`、メインのworkerを`eml_sched`のスケジューラの上で動かす。規則は[ネイティブの実行系](../spec/native.md)の「`par`」「タスク」「メインのworker」「止める手順」に、スケジューラの規則は[スケジューラ](../spec/scheduler.md)にある。ここには、その設計の要点と、まだ入れていないものを置く。

- ネイティブのコードはスタックを切り替えない。タスクは`Async`の操作でだけ切り替わり、`Async`の操作を持たないタスクは、終わるまでworkerを持ち続け、同じworkerのほかのタスクは待つ。CPUを多く使う仕事は`compute`に入れる。ほかのworkerが子を取ったjoinは、取ったworkerが値を送るまで自分のworkerを止めて待ち、その間ほかに何も動かさない。joinでの手伝いは後の項目である ([ロードマップ](roadmap.md)の「マルチコア対応」)。メインのworkerは、ほかのworkerの開いた仕事を取らない
- スタックを切り替えないので、エントリはフレームを持ったまま根のタスクを待てない。そこで`Async`のrowを持つ`main`では、エンジンが始めの関数を先に呼び、根のスコープが閉じるまでworkerのループを回し、その後でエントリに根の結果を渡す ([ネイティブの実行系](../spec/native.md)の「タスク」)。エントリが根の結果を受け取る約束は[非同期の設計](async.md)の「スコープとタスク」にある
- 今の行はどれもemlのコードに入り直さない。どの項にも、workerのループが`eml_enter`で入る ([ネイティブの実行系](../spec/native.md)の「`eml_enter`」)。閉包を`eml_enter`で走らせる行を足すときは、3つの規則を守る。入り直しをまたいで持つのは`Copy`の値だけである。入れ子のコードが`abort`のバイトを立てて戻ったら、行はふつうに戻り、生成したコードは行の後に`Faults`の確かめに加えて`Call`の確かめも置く ([ネイティブの実行系](../spec/native.md)の「巻き戻しの地点」)。再開できるyieldが行をまたぐことはない。行のシグネチャが、閉包の再開できるエフェクトをどれも扱わなければならない
- 捨てたネイティブのフレームは、Rustの局所変数 (externはもう戻っている) もデストラクタも持たない。`Foreign`のファイナライザは、ヒープを落とすときか回復のときに走る

## AOT と配布

- `eml build` は `cranelift-object` で object を書き、システムのリンカを呼ぶ。リンカは rustc と同じやり方で探す (Unix では `cc`、Windows では Visual Studio の `link.exe`、あれば `lld-link`)。モジュールの `link` の指示は `-l` と `-framework` にして渡す。利用者のマシンに rustc も cargo も要らない
- emlの配布物 (Nixのパッケージと、リリースのtarball) は、実行系の静的ライブラリを、emlのビルドのときに固定したtoolchainで作って同梱する。作るのは成果物のcrate `eml_rtlib`で、`eml_runtime`から (`eml_sched`、`eml_io`、`eml_heap`を含めて)、互いに独立したfeature `tls`と`gui`で4つの変種 (`base`、`tls`、`gui`、`tls+gui`) を組む。どの変種も実行系とエントリのstubをまとめる。`tls`の変種は`eml_tls`と`Std.Tls`の腕を、`gui`の変種はtoolkitの行の腕、`Park`の繋ぎ、runの外の待ちの印とゲートと回収の処理、`eml_gui`、shimのobjectを加える。ライブラリは自分のプロファイル (ライブラリの中のLTO、`panic = "unwind"`) で組む。AOTのプログラムにリンクするRustの静的ライブラリは、いつもちょうど1つである。1つのリンクに複数のRustの静的ライブラリを入れると衝突するためである (personalityの記号の直しが入るrustcは、固定した版より後である)
- `eml build`はビルドのプロファイル`--profile console|gui`を取り、既定は`console`である。プロファイルは、リンクする変種の`gui`の軸を決める。Windowsのsubsystemや後のバンドルは、プログラムの事実でなく作者の選択だからである。`tls`の軸は、モジュールのグラフに`Std.Tls`が (直接か`Std.Http`を通して) あるかで決まる。`Std.Tls`のないプログラムはTlsのコードを動かさないので、外して変わるのは大きさとライセンスだけである

  | | `console` (既定) | `gui` |
  |---|---|---|
  | 実行系の静的ライブラリ | `base`の変種 (`Std.Tls`があれば`tls`) | `gui`の変種 (`Std.Tls`があれば`tls+gui`) |
  | `Std.Gui`をimportするプログラム | 組むと誤り: `` `Std.Gui` needs the gui profile (eml build --profile gui) `` | 組める |
  | Windows | `/SUBSYSTEM:CONSOLE` | `/SUBSYSTEM:WINDOWS`と`/ENTRY:mainCRTStartup`。エントリは`main`のままで、コンソールのウィンドウは出ない |
  | macOS | 裸の実行ファイル | 裸の実行ファイル (`.app`のバンドルは、後でこのプロファイルの選択肢にする) |
  | Linux | – | Qt 6に動的にリンクする |

- `Std.Gui`の確かめは、`eml build`がリンクの前に報告するモジュールの依存の事実である。`--link`の失敗と同じく終了コード2の機械の事実の誤りで、ソースの診断ではない。プログラムは妥当なemlで、`eml run`は動かすからである。`Std.Gui`を`console`で許してGUIの実行系をつなぐ形は、プロファイルが`gui`の軸を決めなくなるので採らない。`console`で組めて実行のときに失敗する形は、動かないビルドを成功させるので採らない
- プロファイルはリンクの形に名前を付けるだけで、プログラムの意味を変えない。後のプラグインは自分のコードを`gui`の変種に足すか新しいプロファイルになり、後から足すライブラリにはならない。`eml run`はプロファイルを持たず、`--gui native|stub`とfeature `gui-native`はプロファイルと関わらない
- Cのruntimeとプラットフォームのライブラリは、既定で動的にリンクする。LinuxではglibcとQt 6、それに`gui`のプロファイルのQtのshimのためだけの`libstdc++`、macOSでは`libSystem`、`libobjc`、AppKit、Foundation、WindowsではUCRTと`vcruntime140.dll`である。Windowsは動的なCRTを使うので、出力を動かすにはVisual C++の再頒布可能パッケージが要る。静的なCRT (`+crt-static`) にしてこの前提をなくすかは、`native-aot`の段で決める。Windows App SDKはリンクの時に名指さず、実行のときにbootstrapで探す。システムのDLLは`raw-dylib`でimportする。実行系の静的ライブラリの4つの変種と最後のリンクは、同じCRTの設定を使う
- `gui`の変種は下限の版に対して組み、その版を記録する。Qt 6.2のヘッダ、glibc 2.35、libstdc++ 12で、Ubuntu 22.04にあたる。`eml build`は、Qtがそれより古いhostを断る (機械の事実の誤りで、診断ではない)。shimはemlのビルドのときに組むので、利用者のマシンにC++のコンパイラもQtの開発用のファイルも要らない
- リンクに渡すもの: Linuxでは`cc`、`-lstdc++`、版を持つsonameのQt (pkg-configを優先する)。Windowsでは`link.exe`か`lld-link`で、SDKのimport libraryは使わない。macOSではXcodeのCommand Line Toolsと`-framework AppKit -framework Foundation`
- emlは変種ごとに通知のファイルを1つ、静的ライブラリと並べて配り、`eml build`はリンクした変種のものを`THIRD-PARTY-LICENSES-runtime.md`として出力の隣にコピーする。ファイルは3つの部分からなる。その変種のcrate (`eml_rtlib`をその変種のfeatureでcargo-aboutにかけたもの)、Rustの標準ライブラリとそれが取り込むcrate、`gui`の変種ではGPL-3.0とLGPL-3.0を含むシステムのライブラリの節である。出力を配り直すときは、このファイルも要る ([配布とGUIの前提](../implementation/distribution.md)の「AOTの出力」)
- `gui`のプロファイルのWindowsのプログラムはコンソールを持たない。そこでは、`Std.Stdout`と`Std.Stderr`への書き込みは捨て、`Std.Stdin`の読みは入力の終わりを見る。IOの失敗にはしない
- Windowsでは、GUIのbackendはRustのruntimeが`main`と名づけたスレッドでだけ開く。AppKitとQtは、プロセスの最初のスレッドかをOSに問う ([コンパイラの構成](../implementation/architecture.md)の「`eml_gui`の内部」)。Cの`main`を持つAOTのバイナリでは、Windowsでこの確かめを見直す
- 展開の情報は正しさに要らない (中断も致命的な誤りも使わない)。`cranelift-object` が出せる所ではデバッガのためだけに出す
- 使い回しの鍵は、名前と、開いた後の LIR と、それが指す形と配置の中身のハッシュにする。関数の値の ABI は一様で、直接呼ぶ関数の ABI はその名前で決まるので、呼ぶ関数のシグネチャは鍵に入れなくてよい。鍵は今決め、使い回しの仕組みは後で作る
- 定数の静的なデータは、凍結した領域と同じ約束 (rc 0、書き込まない、検査ビルドでは前置きを持つ) に乗る ([オブジェクトモデル](../spec/object-model.md) の「凍結した領域」)。検査モードの範囲の確かめのようにページの頭を読む道は、起動時に `freeze` で定数を作る形を既定にする。静的なデータに容量を持たせる形は、起動時の `freeze` が測定で重いときの代案にする
- AOTの`main()`は、`Control` (N+1語) を作り、スタックを予約してworker 0を作り、メインのworkerの繰り返しを動かし、worker 0をjoinし、ヒープを畳み込んで終了コードを返す。`Park`は、`console`のプロファイルでは既定の`Park`、`gui`のプロファイルではGUIの`Park`である

## テスト

ネイティブのコードのテストは、[テスト戦略](../implementation/testing.md)の「モード」、「`eml_native`の検証」、「`eml_runtime`の検証」にある。

## 却下した案

- Cranelift の `try_call` と、FP をたどる巻き戻し器で中断を伝える案: 試作では動いた。`tail` のフレームから投げ、handler のないフレームを飛ばし、2つ上のフレームの handler と、既定の規約のエントリの handler に着地した。しかし、例外の辺ではすべてのレジスタが壊れる扱いになり、呼び出しをまたいで生きる値を退避するので、中断しうる呼び出しの位置ごとの費用が旗の確かめより重かった。そのうえ、例外の表を取り出して AOT の object に再配置すること、巻き戻し器の始まりの stub、内部向けの crate への依存が要る。旗の確かめは位置ごとに安く、数は同じなので、`try_call` に戻る理由はない
- 関数ごとに遅れてコンパイルする stub: 書き換えられる間接の呼び出しは直接の `return_call` を妨げ、複数の worker の下での書き換えには書き込みの手順が要る
- Rust の `catch_unwind` や OS の巻き戻しで致命的な誤りを扱う案: Cranelift のフレームに展開の情報が要る。Windows の SEH には、Cranelift が出さない funclet が要る
- CRT の `setjmp` と `longjmp`: MSVC の `longjmp` は飛ばすフレームの上で SEH の巻き戻しをし、そのフレームの展開の情報を要る。自前の組は要らない
- Cranelift の `stack_limit` の大域の値: 分岐でなく trap になり、JIT のコードへ戻るシグナルの handler が要る
- JIT だけにする案は配布できる成果物がなく、AOT だけにする案は REPL にリンカが要る

## 未決の論点と将来の拡張

- `ctx` を固定のレジスタに置くか: 既定は明示した引数である
- Windows でのビルドに `lld` を同梱するか: 既定は同梱しない。Visual Studio の Build Tools か、入れてある `lld-link` を求める
- コンパイルの待ち時間: 上の「目的と範囲」のコンパイルの条件に届かないときの既定は、std のコンパイル済みの関数を処理系のビルドごとに使い回すことで、使い回しの鍵がこれを許す
- worker 0のスタック: 大きいスタックのスレッドを作る形と、`main`を大きいスタックで実行し直す形がある。既定はスレッドを作る形である。ネイティブのバイナリでは、プロセスのメインスレッドがworker 0になることはない
- Windowsでの`return_call`と`tail`の実行は、CIの4つの対象で流すABIのテストで確かめてある。見直す条件: Windowsだけの不具合が見つかったときは、Unixだけで`tail`を使い、Windowsでは自分への末尾呼び出しをtrampolineで行う (コードは悪くなるが、意味は同じ)。それもできなければ、Windowsではネイティブで動かさない
- `cranelift-object` が3つのターゲット (Mach-O、ELF、COFF) でシステムのリンカの受け付ける object を出すことも、まだ試していない。出せないターゲットは直るまで JIT だけにする
- 範囲の確かめを消す最適化: 範囲の確かめが測って目立つときに考える
