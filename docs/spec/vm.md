# VM

位置づけ: 規範。

VM は、LIR をレジスタ型のバイトコードに変換し、`eml_rt` の `Ctx` の上で実行する。`eml run` は VM で動く。LIR の命令と規則は [LIR](lir.md) に、物体の形と `Ctx` の基本操作は [オブジェクトモデル](object-model.md) にある。ここでは、実行の API、バイトコードの形、フレーム、呼び出しの規約、命令ごとの実行、誤りと終わりの処理、上限と割り込み、`RunStats` の意味と数え方を定める。テストは [テスト戦略](../implementation/testing.md) の「`eml_vm` のテスト」と「2つのモードで流す」に、計測は [計測の基準](../implementation/benchmarks.md) にある。

判断の基準は、簡潔で洗練された実装を第一に、次に性能である。性能のための工夫は、計測で要ると分かったものだけを入れる。後のマルチコア対応 (VM の並列化と、スレッドをまたぐキュー) を妨げないことも、設計の条件に含める (「並列化への備え」)。

## 置き場所

- バイトコードは LIR から直接作り、中間に別の IR は挟まない。命令列への変換は1回の走査で済むためである
- crate `eml_vm`は、workspaceのcrateでは`eml_lir`、`eml_io`、`eml_rows`、`eml_rt`、`eml_sched`、`eml_extern`、`eml_cabi`だけに依存し、フロントエンドには依存しない。中身は、LIRのプログラムを`CodeBase<M>`に変換するコード生成 (`compile`) と、`CodeBase`を`Ctx<M>`の上で実行するVMの繰り返しの2つである
- crate `eml_sched`は、VMとネイティブの実行系が共有するタスクのセルの核 (`cells.rs`)、実行時エラーの型 (`error.rs`)、時計の選び方 (`driver.rs`)、自己パイプ (`doorbell.rs`)、メインのworkerの`Park` (`park.rs`)、実行の設定と結果の型 (`config.rs`の`RunConfig`、`Finished`、`RunStats`、方針を選ぶ`Sched`、`Seat`) を持ち、workspaceのcrateでは`eml_io`、`eml_rt`、`eml_steps`だけに依存する ([アーキテクチャ](../implementation/architecture.md)の「crate の依存関係」)
- `eml_vm`は、`execute`のシグネチャの型だけを再公開する。`eml_cabi`の`Linked`、`eml_rt`の`HostRef`、`eml_sched`の`RunConfig`、`Finished`、`RuntimeError`である。`eml_sched`のほかの型 (`RunStats`、`Sched`、`Seat`、`RunFault`、`Clock`、`Doorbell`、`ParkFactory`など) は、呼び出し側が`eml_sched`から名指す。実行時エラーの型は1つだけなので、`RuntimeError`と呼ぶ。誤りの種類は`RunFault`と呼ぶ。`Fault`にすると、包んでいる`eml_rt::Fault`と名前がぶつかるためである
- `eml_lir` は、データの物理的な形を決める関数 `LayoutCtor::shape` を持つ ([オブジェクトモデル](object-model.md) の「ペイロード」)
- `eml_lir` は、文の単位の生存を公開の API にする ([LIR](lir.md) の「生存解析」)。スロットの割り当て (「スロットの割り当て」) が文の単位の干渉を作るために使う
- `eml_rt` は、`Word::from_bits` を公開する。生の `int` と `enum` の値をスロットに置くためである (「スロットとスタック」)
- `eml_rt` の関数に、VM のために `#[inline]` を足すのは、繰り返しの中で呼ぶ関数にインライン化の注釈 (`-C remark=inline`) が「definition is unavailable」を示したときだけにする。足す前と後に `bench/rt.sh` を流し、どの計測も 0.5% より大きく増えないことを確かめる。`#[inline]` の置き方によって、`map-reuse` の命令の数がビルドごとに約2倍振れたためである ([計測の基準](../implementation/benchmarks.md) の「`eml_rt` のインライン化」)
- `eml_vm` の中の関数には、2つが分かったときだけ `#[inline]` を付ける。1つは、インライン化の注釈 (`-C remark=inline`) で、VM の繰り返し (`vm::run` と、そこに展開される関数) に「definition is unavailable」で展開されていないことである。もう1つは、付けると `bench/run.sh` で命令の数が減ることである。総称な関数の実体は、コード生成単位の1つにしかできず、ほかの単位からは展開できないためである。`data` の命令の関数 (`con`、`switch_tag`、`switch_int`、`switch_string`、`unpack`、`release`、`unbox`)、`con` と `release` の本体から reuse の命令と共有するために出した `write_fields`、`release_fields`、`drop_children`、`apply` の `make_closure` と `apply_rest` に付けている。測った数は [計測の基準](../implementation/benchmarks.md) の「`eml_vm` のインライン化」にある
- reuse の命令の関数 (`release_reuse` と `con_reuse`) は `#[inline]` にして、token を使う道だけを `vm::run` に展開する。値が共有されていた道 (`release_shared`) と token が空の道 (`con_fresh`) は、`#[cold]` と `#[inline(never)]` を付けた関数に出す。`bench/run.sh` で3つの置き方を比べた ([計測の基準](../implementation/benchmarks.md) の「reuse の命令の関数の置き方」)。2つの関数を `#[inline(never)]` にすると、reuse の命令ごとに呼び出しが1つ増え、`bench/tree.em` の命令の数の減り方が小さくなった。遅い道ごと展開すると、`vm::run` が大きくなり、reuse の命令を1つも使わない `bench/iter_pipeline.em` の命令の数が増えた。遅い道を出した置き方は、reuse するプログラムで最も減り、reuse しないプログラムの増え方は 0.5% 以内に収まった。`eml_rt` の部品 (`is_unique`、`into_token`、`con_at` など) は、速い道の中に展開される
- VM の繰り返し (`vm::run`) は、モードと方針 (「タスクとスケジュール」) の組ごとに写しを作る。`step` から呼ぶ補助の関数 (`data`、`apply`、`vm` の中の関数) は、モード `M` でなく、モードと方針を束ねた1つの型 `R: Exec` (`R::M` と `R::P` を持つ) で総称にする。`M` だけで総称にすると、補助の関数の実体が逐次と seed の2つの写しから呼ばれ、呼び手が1つの関数を inline しやすくする LLVM の判断が外れる。`con`、`release`、`unpack` などが `vm::run` に展開されなくなり、逐次の `bench/run.sh` の実行の分が `records_wide` で 9.8% 増えた。`R` で総称にすれば、補助の関数の実体は写しごとにでき、呼び手は1つのままなので、写しごとの inline の判断は方針のない繰り返しと同じになる。上の `#[inline]` の規則もそのまま使える。測った数は [計測の基準](../implementation/benchmarks.md) の「モードと方針を束ねた型」にある
- release のプロファイルの `codegen-units` は既定の値のままにする。1 にすると、VM の実行の分の命令の数はプログラムによって減ったり増えたりしたためである ([計測の基準](../implementation/benchmarks.md) の「`codegen-units`」)
- releaseのプロファイルはthin LTO (`lto = "thin"`) にする。crateをまたぐ関数 (`eml_rt`、`eml_sched`など) も、1つのcrateの中と同じようにインライン化されるためである。上の`#[inline]`の規則はそのまま使う。devとテストのビルドと、LTOが見通せないものに効くためである。`vm::run`から呼ぶ`eml_sched`の関数も、`eml_vm`の中の関数と同じ規則に従う。LTOの下でもインライン化の注釈が「definition is unavailable」を示し、付けると`bench/run.sh`で命令の数が減るときだけ`#[inline]`を付ける。速さのためにcrateの分け方を戻すことはしない。測った数は[計測の基準](../implementation/benchmarks.md)の「releaseのthin LTO」にある
- 実行の関数は `eml_vm::execute(program: &eml_lir::Trusted, linked: &Linked, config: &RunConfig, host: HostRef) -> Result<Finished, RuntimeError>` の1つである。`execute` は、新しい `Machine` にプログラムを読み込み、エントリを実行して閉じる (「追記」)。`linked` は、`eml_clink` がプログラムの C の関数をつないだ結果である (「C の関数の命令」)。`RunConfig` は、検査モードかどうか (`debug_heap`) と、実行を止める情報 (`control: Arc<Control>`) と、スケジュールの方針 (`sched: Sched`。「タスクとスケジュール」) と、タイマーが使う時計 (`clock: Clock`。[I/O](io.md)の「時計と driver」) を持つ。`file_root` は Host が持つので、`RunConfig` は持たない
- `RunConfig` は `#[non_exhaustive]` にする。欄を足しても呼び出し側を壊さないためである。`RunConfig::default()` は、速いモードと、上限のない新しい `Control` (`Control::new(Limits::default())`) である。`Control` は `Default` を持たないので、`Default` は手で書く。`with_debug_heap(bool)`、`with_control(Arc<Control>)`、`with_sched(Sched)`、`with_clock(Clock)` で組み立てる。方針の既定は `Sched::Sequential` で、時計の既定は `Clock::Virtual` である
- 1つの`Control`は1回の実行に使う。止める理由のビットは`Control::clear`でしか下りないので、使い回すと、前の実行で立ったビットで次の実行がすぐ止まるためである。終わりの欄 (`exit`の終了コード) と`NOTICE`は、`Machine::run`の始めに`Control::begin_run`が開いて下ろすので、使い回しの妨げにならない ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」)。REPL (`eml_cli::Repl`) は1つの`Control`をセッション全体で使い、入力の始めに`clear`を呼ぶ。`RunConfig`を`clone`すると`Control`を共有するので、UIテストの仕組みと`eml_test_support`は実行ごとに新しい`RunConfig`を作る
- `RunConfig` に `Control` を持たせるのは、CLI が Ctrl-C のハンドラに同じ `Control` を渡すためである。上限は `Control` が持つので、`RunConfig` に上限の欄は作らない ([オブジェクトモデル](object-model.md) の「実行の制御」)
- `eml_sched`は、`eml_rt`の`Control`、`Limits`、`Stop`、`HostRef`を再公開する。`eml_cli`のlibとbinは`eml_rt`に直接は依存せず (テストは依存する)、これらの名前を`eml_sched`から受け取る
- `eml_cli`は、`run`のfeatureで`eml_vm`、`eml_sched`、`eml_io`、`eml_clink`、`eml_rows`に依存し、それぞれの名前を定義するcrateから再公開する。ただし`eml_rt`の`Control`、`Limits`、`Stop`、`HostRef`は、実行のインタフェースとしてこれらを再公開する`eml_sched`から受け取る。`RunConfig`、`RunStats`、`RuntimeError`、`RunFault`、`SourceLocation`、`Control`、`Limits`、`Stop`、`Sched`、`Clock`、`Signal`、`VirtualSignal`、`Doorbell`、`Finished`、`HostRef`と、`gui`のfeatureでは`ParkFactory`を`eml_sched`から、`Masked`、`stdio_host`、`script_host`を`eml_io`から、`Linked`、`Linker`、`LinkError`を`eml_clink`から、`Capture`、`CaptureHost`、`Written`、`capture_host`、`execute`を`eml_vm`から再公開する。`gui`のfeatureでは、`eml_gui`の型を再公開する`eml_rows::gui`から`Backend`、`Script`と、`park`を`gui_park`として再公開する
- `eml run` は速いモードで動き、`--debug-heap` を付けると検査モードになる。`--stats` も検査モードで動かし、run が誤りなく終わったときに `RunStats` の欄を標準エラーへ1行で書く (`stats: 欄=値 ...`)。UI テストは、いつも検査モードで流してから速いモードでも流す ([テスト戦略](../implementation/testing.md) の「2つのモードで流す」)。Host は `script_host(PathBuf::new(), args)` で、スクリプトの引数と標準入力を持ち、相対パスはカレントディレクトリを基準にする。REPL の Host は `stdio_host(PathBuf::new())` で、引数と標準入力を持たない ([標準ライブラリ](stdlib.md) の「`Stdin`」)
- テストの Host は `CaptureHost` である。標準出力と標準エラーを、それぞれメモリに捕まえる (`output`、`errors`)。引数、標準入力、環境変数は与えたものだけで (既定は、引数なし、空の標準入力、空の環境)、本物の環境は読まない。`Host::open_write` の書き手 (`FileOut` と、その上に書いた `Fs.write_text`) は、ディスクに書かずにメモリに覚え (`Written`)、同じパスの `FileIn.open` はそれを読む。`open_write` の `Truncate` は開いた時点でそのパスを空にし、`Append` は今の中身を残す。子のプロセスは本物を起動する。子の環境は、与えた表、本物の `PATH` (`with_path_prefix` で渡したディレクトリがあれば、それを前に置く)、Windows では本物の `SystemRoot`、`Proc.env` の組をこの順に足したもので、`Env.get` が見るのは与えた表だけで、受け継ぐ標準入力は空、作業ディレクトリはファイルの根 (`Proc.cwd` があればそれをつないだ所) である。どの段の受け継ぐ標準エラーも、最後の段の受け継ぐ標準出力も、pipe にしてスレッドで最後まで読み、それまでの出力を書き出した後で、その段を待ったときに捕まえたそれぞれの出力に足す。段は先頭から待つので、捕まえた出力も段の順に並ぶ。そのため、テストの Host の `wait` (破棄処理の `wait` を含む) は、pipe の書き込む端を持つプロセスがすべて終わるまで戻らない。`sh -c 'sleep 30 & echo hi'` は、`eml run` では `sh` が終われば戻るが、テストの Host では孫の `sleep` が終わるまで待つ。`capture_host(file_root)` は既定の `CaptureHost` と、捕まえた出力を返す

## `CodeBase` と `FnEntry`

`CodeBase::new(control)`は組み込みの命令だけを持つ空の表を作り、`CodeBase::load(&mut self, program: &eml_lir::Trusted, linked: &Linked) -> Result<u32, CompileError>`は空の表にプログラムを読み込んでエントリの関数の番号を返し、同じ形の`unsafe fn CodeBase::extend`は関数を持つ表にプログラムを追記する (「追記」)。1つのプログラムだけを読むときも、空の表に`load`する。呼び出しは関数の番号で指し、VMが`FnEntry`から先頭の位置を引くので、関数の先頭の位置が決まる前に呼び出しを書ける。`CompileError`は、スロットが`u16`に収まらない関数 (`TooManySlots`)、`Heap::freeze`の誤り (`Freeze`)、debugビルドの一致の確かめの食い違いと、すでにある名前のCの関数かハンドルの型と違う項 (`Mismatch`。「Cの関数の命令」)、結果が複数の値のエントリの関数 (`MultiValueEntry`)、`Async`の命令を持つプログラムで名前が引けないランタイムのエントリの関数 (`MissingEntry`。[タスク](tasks.md)の「`Async`のタスク」) である。エントリの`ret`は値1つで ([Core IR](core-ir.md)の「構造体にする型」)、`Finish`は値を1つだけ受けるためである。どれも正しいプログラムでは起きないので、`execute`は位置のない内部の誤り (`internal error: …`) として返す。`eml_vm::compile_error(program, error)`が`CompileError`をその内部の誤りの`RuntimeError`にし (関数を名指さない配置の規則ではエントリの関数の名前を付ける)、`execute`と、REPLの`Machine::extend`の失敗 (`Outcome::Broken`) がこれを使う。

| 欄 | 中身 |
|---|---|
| `functions` | 関数ごとの `FnEntry`。命令の位置の順に並ぶ |
| `tables` | 命令と、命令の位置で引く表の組 (`Tables`)。下の `tables.` の5つの欄を持つ。コード生成は関数をまたいで1つの `Tables` の末尾に書き、逆アセンブラと追記の一致の確かめも同じ形を読む |
| `tables.code` | 全関数の命令列 (`Op`)。先頭に組み込みの命令 `Finish` (位置 0)、`ApplyRest` (位置 1)、`ChildDone` (位置 2) を置く。組み込みの命令は合わせて 3 個 (`BUILTINS`) である |
| `tables.operands` | 長さの変わるオペランド (`u32`の並び)。呼び出しの関数の番号と引数のスロット、externの行の番号と引数、`con`のフィールド、switchの表、`release`のフィールド、`evidence`の操作の数とエントリなど |
| `tables.mask_lists` | `evv_mask` の項目の並び (`eml_rt::MaskItem` の並び。エフェクトの番号、n、m)。`Ctx::evv_mask` が `&[MaskItem]` を受けるので、写さずに渡せるように分けて持つ |
| `constants` | 定数の語。文字列のリテラル、`i32` に収まらない生の `Int` と `Float` の定数 (ビット列)、`box` の定数 (`Int` は 63 ビットに収まれば即値、収まらなければ不死の `BigInt`。`Float` はいつも不死の `Float`)、`empty_mut_array` の不死の空の `MutArray` |
| `region` | 定数を置いた凍結した塊の鎖の先頭 `Option<Arc<Frozen<M>>>`。定数の物体をまだ作っていなければ `None` |
| `tables.locations` | 命令の位置から源の位置 (`Loc`) への表。命令の位置の昇順に並ぶ ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」) |
| `tables.unwinds` | 巻き戻しの表。巻き戻しの地点の命令の次の位置で引く行を、位置の昇順に並べる (「巻き戻し」) |
| `files` | 位置のファイルの表示用のパス。読み込んだ `Program.files` のパスを、初めて現れた順に並べる |
| `index` | 追記で番号を引き直す表。関数の名前、エフェクトの名前、ファイルのパス、文字列と整数と浮動小数の定数の中身、C の関数とハンドルの型の名前から番号を引く (「追記」) |
| `control` | 定数の塊のページを数える `Control`。実行のヒープと同じものである |
| `entries` | ランタイムが名前で呼ぶ `Std.Async.start_task` と `Std.Async.resume_task` の関数の番号。引けるまでは `None` である ([タスク](tasks.md)の「`Async` のタスク」) |
| `c_functions` | `Op::Ffi` が番号で指す C の関数の項 (`CEntry`)。ハンドルの型の番号を付け直した `CFunction` と、`CCall` を持つ (「C の関数の命令」) |
| `c_handles` | C の関数の引数と結果が番号で指すハンドルの型の項 (`CHandleEntry`)。`CHandleType` と dtor を持つ |

- `FnEntry` は、名前、命令列の範囲 `[start, end)`、引数の数 (`arity`)、枠の大きさ (`frame_size`、スロットの数) を公開の欄に持つ。`arity` は開いた後の引数の語の数で、構造体の引数は葉の数だけ数える。クロージャの捕まえた値も引数に数える。`apply` は引数の数だけを見て、部分適用か、ちょうどか、余るかを決める。引数と結果はどれも一様な語なので、シグネチャは要らない ([LIR](lir.md) の「関数の ABI」)
- `FnEntry` は crate の中だけの欄を2つ持つ。引数の語の Repr の並び (`params`) は、クロージャを作るときと入るときに、捕まえた値を走査する語と生の語のどちらに置くかを引くためにある ([オブジェクトモデル](object-model.md) の「クロージャ」)。結果が RC の Repr か (`ret_rc`) は、その関数をエントリとして実行したときに `Finish` が結果を手放すかを決める ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」)
- 定数は、`load`が`Heap::with_control(control)`で作った作業用のヒープに不死の物体として作り、`freeze`で塊にする。文字列のリテラルは、`Program.strings`の順にすべて引く。塊のページは同じ`Control`の確保量に数える。worker 0のヒープは、塊を付け替えてから次のエントリを実行する。ほかのworkerのヒープは、メインのworkerを含め、`Ctx`を作るときに塊を付ける (`CodeBase::worker_ctx`。[オブジェクトモデル](object-model.md)の「凍結した領域」の「付ける」)
- 塊の物体は、検査モードでも参照を数えない。そのため、文字列の定数を読む命令は `acquire_immortal` を呼ばず、語を写すだけにする
- `CodeBase` は実行中は読むだけで、`CodeBase<M>: Sync` を型の assert で固定する。書き換えるのは入力の境目の `load` だけである。`CodeBase` は `M` ごとに作るので、検査モードと速いモードを両方動かすテストは2回変換する

### 追記

REPL (`eml_cli::Repl`) は入力ごとにプログラム全体を lowering し直し、同じ `CodeBase` に追記する。定義ごとに IR を保存して総称な定義の instance をキャッシュする形にしないのは、中段の各パスを純粋な関数のまま保つためである。その代わりに、名前が同じ関数はいつも同じコードになることを、全パスが守る規則にした ([Core IR](core-ir.md) の「変換の規則」)。クロージャは関数の番号を物体の中に持つので、入力をまたいで関数の番号を変えない。REPL のセッションの組み立ては [モジュールと名前解決](modules.md) の「REPL のセッション」に、入力の変換は [Core IR](core-ir.md) の「REPL の入力」にある。

- `Machine<M>` は、`CodeBase<M>` と `Ctx<M>` を入力をまたいで持つ。`Machine::<Fast>::new` と `Machine::<Checked>::new` は `Control` と Host を受け取り、モードごとの確かめを決める。`Machine::with_sched(sched)` は、実行ごとに作るスケジューラの方針を選ぶ。既定は `Sched::Sequential` で、`AnyMachine::new` は `RunConfig` の `sched` を渡す (「タスクとスケジュール」)。`Machine::with_clock(clock)` は時計を選ぶ。既定は `Clock::Virtual` で、`AnyMachine::new` は `RunConfig` の `clock` を渡す ([I/O](io.md)の「時計と driver」)。`Machine::with_driver(driver)` は driver を直接渡す ([I/O](io.md)の「時計と driver」)。`AnyMachine` は、実行の前にモードを選ぶ呼び出し側のための列挙である
- `Machine::load(program, linked)`は、コードを持たない`Machine`にプログラムを読み込む。`CodeBase::load`を呼び、新しい塊があればworker 0のヒープに付け替えて、エントリの関数の番号を`Loaded`で返す。ほかのworkerのヒープは、実行ごとに`Ctx`を作るときに付ける (`CodeBase::worker_ctx`)。コードを持つ`Machine`では、`load`はどのビルドでもpanicする (`internal error: load on a machine that has code; use extend`)。コードを持つ`Machine`にプログラムを追記するのは`unsafe fn Machine::extend(program, linked)`で、空の`Machine`では`load`と同じである。REPLはどの入力も`extend`で読み込む。`load`か`extend`が表を書き始めた後 (Cの表を比べた後) に誤りを返したら、`Machine`は使えなくなり、その後の`load`、`extend`、`run`、`run_shown`はどのビルドでもpanicする (`internal error: a machine is used after a failed load wrote part of its code`)。表は途中まで書いたものだからである。何も書く前の誤り (`MultiValueEntry`、Cの表の`Mismatch`) の後は、`Machine`を使い続けてよい
- `CodeBase::load`は関数を持たない表にだけ読み込み、ほかではpanicする。追記は`CodeBase::extend`で、2つは同じ道を通る。巻き戻しの表は`Trusted`のものを使うので (「巻き戻しの表」)、どちらもverifierを走らせない。`Trusted`は、`Trusted::new`がverifierで確かめたものか、テストが`Trusted::unverified`で作ったものである ([LIR](lir.md)の「エンジンの約束」)
- `Machine::run(loaded)`は、エントリの関数を`()`で実行する。プログラムが始めの関数を持てば ([Core IR](core-ir.md)の「変換の規則」)、先に始めの関数を`()`で実行し、同じrunのうちにその結果をエントリの関数に渡す。始めの関数が誤りか`exit`で終われば、エントリの関数は実行しない。`loaded`は、同じ`Machine`の`load`か`extend`が返した`Loaded`である。`Loaded`は欄を隠し、返した`Machine`の印を持つので、`run`はほかの`Machine`の`Loaded`を、何も実行せずに内部の誤り`a loaded entry of another machine`で断り、その後も`Machine`は使える。runが渡す引数と数の合わない関数も、同じく何も実行せずに内部の誤りで断る。始めの関数がなければ引数を取るエントリの関数 (`the entry function takes parameters`) で、あれば引数を取る始めの関数 (`the start function takes parameters`) と、引数がちょうど1つでないエントリの関数 (`the entry function does not take one parameter`) である ([LIR](lir.md)の「エンジンの約束」のR-17)。`Loaded::entry()`はエントリの関数の番号を読む。統計は`Machine`を作ってからの積算で、`peak_stack`と、実行ごとの登録表が数える`tasks`、`parks`、`timers`、`dropped_failures`、`cancels`だけがその実行の値である (`shared_objects`はヒープの数なので積算である)。検査モードでは、実行の後にヒープの不変条件だけを確かめる。セッションの根は手放さず、次の実行に残す。続けられる誤り (`is_broken`が偽) の後と、`exit`がrunを捨てた後 ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」) は`Ctx::recover`を呼び、根から届く物体を新しいヒープに写して古いヒープを捨てる ([オブジェクトモデル](object-model.md)の「回復」)。スタックと`evv`とyieldの状態に残った語も、残った物体のページも、古いヒープと一緒に消える。回復が成功したら、検査モードでは新しいヒープの不変条件を確かめ、元の誤りをそのまま返す。捨てたrunでは、誤りの代わりに`exit`の終了コードを持つ`Finished`を返す。`eml run` (`execute`) も同じ`run`を通る。根がないので写すものはなく、古いヒープを捨てて届かない`Foreign`の物体を閉じるだけである
- worker 1..N-1を作ったrunでは、返ってきたほかのworkerの`Ctx`を`Machine`が持つ (`Machine::others`)。成功したrunでは終わりの検査の後に落とす ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」)。回復するrunでは、すべてのヒープで受けた解放を取り込んでからworker 0の`Ctx`で`recover`を呼び、その間ほかのworkerのヒープを生かしておき、回復が成功したら落とす。`recover`はほかのヒープのページからも写しうるためである ([オブジェクトモデル](object-model.md)の「回復」)。回復しなかった誤り (`is_broken`の誤りと回復の失敗) の後は、`Machine`を落とすまで持つ。落とす順は、driver、ほかのworkerの`Ctx` (panicしたworkerのものも含む)、worker 0の`Ctx`である (「タスクとスケジュール」)
- 回復が誤りを返すか、検査モードで回復の後の不変条件の確かめが失敗したら、`run`は`RuntimeError::Unrecovered { cause, reason }`を返す。`cause`は元の誤り (捨てたrunでは`Stopped(Stop::Ended)`) で、`reason`は回復の誤り (`HeapError`) である。回復の誤りは、写せない物体に着いた`Unrecoverable`と、検査モードの`UnknownPage` (登録していないページを指す語) と`NotQuiescent` (取り込んだ後も積んでいる途中のスレッドがある) の3つである。どの誤りでも、古いヒープは所有者の表をそのまま持つ ([オブジェクトモデル](object-model.md)の「回復」)。どれでも`Unrecovered`の`is_broken`は真で、REPLは後の入力を受け付けない。表示は元の誤りの後に`\nrecovery failed: {reason}`を足す。根の値は`Unr`で、根を持つセッションはworkerを作らないので、検証を通ったプログラムではどれも起きない
- `unsafe fn Machine::run_shown(loaded, max_chars)`は、文字列を返すエントリの関数を実行し、結果の文字列の先頭`max_chars`文字を写し、`Finished`と組にして返す (`Result<(Finished, Option<String>), RuntimeError>`)。`exit`で終わったときはエントリの結果がないので、文字列は`None`である (下の「`exit`」)。写すかどうかは、`Control`の終わりの欄でなく、タスク自身の`exit`の記録で決める。終わりの欄は、ほかの持ち主が安全な関数 (`Control::clear`、`begin_run`) で開けるためである。REPLが式の入力の値を書いた文字列を受け取るのに使う ([REPL の端末](repl.md)の「結果の表示」)。LIRはエントリが文字列を返すことを印さないので、エントリが文字列を返すことは呼ぶ側の約束 (P4) である。エントリの`ret`がRCのReprでなければ、実行せずに内部の誤りを返す。速いモードで文字列でない語を写さないためである。`Finish`は結果を手放さずに残し、`vm::run`が成功した直後、書き出しの前に`Ctx::copy_string`で写して手放す ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」)。実行時エラーと回復は`run`と同じで、写す前に止まれば、結果は回復で古いヒープと一緒に捨てられる
- `load`と`run`は安全な関数で、`extend`と`run_shown`は`unsafe fn`である。呼ぶ側が守る約束は[LIR](lir.md)の「エンジンの約束」にある。プログラムは`Trusted`である (P1)。`extend`が追記するプログラムは、`Machine`がすでに持つプログラムと同じセッションから作ったものである (P2)。`run_shown`のエントリは文字列を返す (P4)。`with_driver`も`unsafe fn`で、渡すdriverは自分がしたことだけを報告する (R-3、[I/O](io.md)の「時計と driver」)。releaseのビルドは名前が同じ関数の命令列を比べず、根は書いたときの型のまま読むので、P2を破った後の速いモードの振る舞いは未定義である
- `Machine::write_line(line)`は、`Ctx::print_line`でHostの標準出力に1行を書いて書き出す。`AnyMachine`も、`extend`、`run_shown`、`write_line`を持つ
- 割り込みは、次の安全点でその入力を止める。`Control::clear`の後、実行の前に来た割り込み (`Repl`が止める語を読んだ後、`extend`の間) は、`extend`が止める理由のビットを見ないので、ビットに残ったまま実行の最初の安全点まで保留される。前端の検査の間の割り込みは、`Repl`が`extend`の前に読み、入力の種類によらず受け付けない (`Outcome::Interrupted`。[REPL の端末](repl.md)の「割り込み」)。実行の後に来た割り込み (回復の間と、入力と入力の間) も、次の`clear`が捨てる
- `blocking`の呼び出しを見捨てたrunの入力は、同じ終わり方のほかのrunと同じく終わり、セッションは続く。戻らない呼び出しは、セッションの残りの間、driverの`Op::Job`の24本のうち1本を持ち続ける ([I/O](io.md)の「時計と driver」)
- `Machine::close()` は実行の状態を閉じる。根の参照は VM が持つので、`Ctx::take_roots` で取り出して先に手放す。検査モードでは、その後にヒープの不変条件を確かめ、残った物体をリークとして返す
- 名前が同じ関数は、いつも同じコードになる。`extend`はこの規則に頼って、関数を名前で照らす。すでにある名前の関数は前の番号を使い、ない名前の関数だけを変換して末尾に足す。新しいコードの中の番号は、次のように引き直す
  - 関数の番号: 名前で引く
  - 文字列の定数と、生の整数と浮動小数と `box` の整数と浮動小数の定数: 中身で引く。空の `MutArray` は1つだけ作り、その番号を使い続ける。浮動小数はビット列で引くので、`0.0` と `-0.0` は別の定数になる。前に読み込んだ定数は同じ番号を使う。新しい物体があるときだけ、作業用のヒープに今の先頭の塊を付けてから物体を作り、凍結する。新しい塊は前の塊を親に持つので、鎖が伸びる。新しい物体のない入力では塊を作らない。塊は使う大きさの級ごとに少なくとも1ページを持つためである
  - エフェクトの番号: 名前で引き、なければ次の番号を振る。`Program.effects` の添字は HIR の順で決まり、セッションにエフェクトを足すと後ろのエフェクトの添字がずれるためである。`evv_mask` の項目のエフェクトも引き直し、昇順に並べ直す。並べ直すときは、項目 (エフェクト、n、m) を1つの単位として動かす
  - 位置のファイルの番号: パスで引き、なければ `files` の末尾に足す
  - C の関数とハンドルの型の番号: 関数と同じく名前で引き、なければ末尾に足す。プログラムの C の表は使った順に並び、入力ごとに番号が違うためである (「C の関数の命令」)
  - 配置と構造体の形の番号は、命令列を作るときに形を引くだけで、命令列に残らないので引き直さない
  - `Async` のタスクのエントリの番号 (`entries`): まだなければ、ロードごとに名前で引く。`Std.Async` は import したときだけ読み込むので、最初に `Std.Async` を読み込んだ入力の `load` で引ける。`Async` の命令を持つロードで引けなければ `MissingEntry` である ([タスク](tasks.md)の「`Async` のタスク」)
- debug ビルドでは、すでにある名前の関数も同じ引き直しで変換し直し、前の命令列と比べる。比べるのは、逆アセンブラと同じテキストにした命令の並び (巻き戻しの表の行を含む) と、`FnEntry` の `arity`、`frame_size`、`params`、`ret_rc` である。テキストの命令の位置は関数の先頭からの位置で書き、オペランドは指す中身 (呼ぶ関数の名前、エフェクトの番号、定数の番号、位置のパス) で書く。一致しなければ `CompileError::Mismatch` を返す。比べた写しは消す
- `RuntimeError::is_broken()`は、続けて実行できない誤り (ヒープの誤りと内部の誤りとdriverの誤りと中身をエンジンが持つ失敗`Fault::Engine`と`Unrecovered`。ヒープの誤りには、2つのモードで返す根の誤った読み書き`RootMisuse`も入る) で真を返す。この後のヒープは信用できないので、REPLは後の入力を受け付けない。`Machine`はその後も使えるが、失敗したrunの物体とほかのworkerのヒープを、落とすまで持つ。後のrunは失敗するか、壊れたdriverで止まったままになるか、検査モードで数とリークの誤りを返しうる。`close`はいつもどおり根を手放す。これは安全の約束ではない ([LIR](lir.md)の「エンジンの約束」のR-11)

## 命令とフレーム

### スロットとスタック

- 実行の状態は、ワーカーごとの `Ctx<M>` と、タスクごとの `Task` に分ける。`Task` は、スタック `stack: Vec<Word>`、命令の位置 `pc`、今のフレームの `base` と `frame_size`、最後に戻った `Ret` の位置 `last_ret` ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」)、末尾の呼び出しで引数を移す間だけ置く作業用の領域 `scratch`、スタックの容量を伸ばす上限の語の数 `stack_limit`、エントリの関数の番号 `entry` (どの関数にも属さない命令の誤りの名前と、`Finish` が結果を手放すかを決める)、`Finish` が結果を手放さずに残す `keep_result` (「追記」の `Machine::run_shown`)、巻き戻しの間だけ使う `exit` の終了コード `exit` (立っていれば中断が `Finish` まで届き、底が終わりの欄に書く。「`exit`」)、動いていない間に退避した `evv`、論理的な worker ID `worker`、深さの起点 `depth_offset`、開いている子の境目の join `boundaries`、タスクの状態 `state` (「`par` の fork と join」) を持つ。VM の繰り返しは `CodeBase`、`Ctx`、`Task`、`Scheduler` (「タスクとスケジュール」) と、検査モードで数える VM の仕事の回数 (`box`、`unbox`、巻き戻しで外したフレーム、`reuses`) だけを受け、安全点をまたいでほかに状態を持たない
- フレームのスロットはどれも1語である。`obj` と `tobj` の値は語のまま置く。`int` と `enum` は provenance を持たない生のビット列 (`Word::from_bits`) にし、`bits()` で読む。`float` も `f64` のビット列を同じく生の語にする。`unit` は語の値 1 (`Word::UNIT`、値 0 の即値) にする
- スタックを `Vec<u64>` にしないのは、ポインタを整数に戻すと provenance が失われ、Miri の strict provenance に反するためである
- 生のビット列の語は、即値やポインタに見えることがある (偶数の値はポインタの形をしている)。そのため、VM は語の形でなく、コード生成が知っている Repr で値を扱う。RC の命令と、即値かどうかの判定は、Repr が `obj` か `tobj` の値にだけ使う (「RC」と「switch」)
- 関数に入るときと、`ApplyRest` のフレームを積むときに、スタックを `base + frame_size` まで伸ばす。スタックは添字で指すので、`Vec` が伸びて場所が変わってもよい。スロットの読み書きは、境界を確かめる添字で行う。確かめない添字に替えるのは、計測で要ると分かったときだけにし、そのときは Miri のテストで覆う ([テスト戦略](../implementation/testing.md) の「Miri」)。`Vec` の容量は `Task::reserve` が倍に伸ばすが、`min(2 × 今の容量, 上限)` 語で止める (`reserve_exact`)。上限は、タスクの外 (`Limit::Stops`) では `real + u16::MAX + 2`、`Async` のタスクとその中の `par` の子では、それに中断の間の猶予 `LIMIT_HEADROOM` を足した値である (`real` は `max_depth` から深さの起点を引いた値)。深さが今の上限を超えると次の安全点で止まるか中断を起こし、中断の間 (`Aborting`) の深さの上限は `real + LIMIT_HEADROOM` である (「タスクの上限」)。安全点の前には通常、1つの枠と見出し (`u16::MAX + 2` 語) までを積むので、それより大きい容量は見込まない。猶予を容量の上限に足さないと、猶予の間は積むたびに容量を長さちょうどに伸ばし直すことになる。余る引数の適用は、呼ばれる側の枠と同じ安全点の前に `ApplyRest` の枠も積むので、求める長さが上限を超えうる。そのときは容量をその長さちょうどにする
- 深さはスタックの使っている語の数 (`base + frame_size`) に、タスクの深さの起点 `depth_offset` を足した値である。起点はエントリのタスクと `compute` の仕事では 0 で、`par` の右の子では fork のときの親の深さである (「`par` の fork と join」)。安全点は `base + frame_size` を `Ctx::poll` に渡す。起点は `Ctx::switch_task` が `Ctx` の深さの上限から引いてあるので、安全点ごとに足さない ([オブジェクトモデル](object-model.md) の「タスクの切り替え」)
- スタックはヒープの外にあるので、確保量の上限 (`max_bytes`) には数えず、深さの上限 (`max_depth`) で抑える ([スケジューラ](scheduler.md)の「上限と割り込み」)

### フレーム

```
base - 2: 戻り先の命令の位置 (32 ビット) | 結果を書くスロット (16 ビット) | 呼び出し元の frame_size (16 ビット)
base - 1: 呼び出し元の base
base + 0 .. base + frame_size: スロット
```

- 見出しは2語で、関数の番号は持たない。呼ばれる側の base は、呼ぶ側の `base + frame_size + 2` である。`Task` は今のフレームの `frame_size` を持ち、関数に入るときに `FnEntry` から読む。戻るときは、見出しの1語目から呼び出し元の `frame_size` を戻すので、戻り先の命令の位置から関数を引き直さずに済む。見出しの2語はどちらも生のビット列 (`Word::from_bits`) である
- いちばん下には、エントリの関数の結果を受けるスロットを1つ持つ空のフレームを置く。エントリの関数の見出しの戻り先は `Finish` で、結果はこのフレームのスロット 0 に書く
- `ApplyRest` のフレームの形は、スロット 0 が結果、スロット 1 が残りの引数の数 n、スロット 2 から 2 + n - 1 が残りの引数で、`frame_size` は 2 + n である。スロット 1 は生のビット列である。`apply` の引数はどれも一様な語なので、残りの引数もすべて参照の語で、その参照はこのフレームが持つ

### 命令の形

- 命令は `Copy` の `enum Op` で、大きさが 8 バイトであることをコンパイル時に assert する。命令の列を密に保ち、1回の読み込みで命令を取れるようにするためである。スロットは `u16`、命令の位置 (`Pc`) と表の添字は `u32` である。オペランドは次の3つの形のどれかに収める
  - 固定のスロット: `Move { dst, src }`、`IntAdd { dst, a, b }`のように`u16`を3つまで持つ
  - スロットと即値: `LoadRaw { dst, value: i32 }` (生の `int`、`float`、`enum` の値)、`LoadImm { dst, value: i32 }` (即値の語)、`LoadConst { dst, index: u32 }`、`BoxConst { dst, index: u32 }`、`Goto { target: u32 }`
  - スロットと表の添字: `Call { dst, at: u32 }` のように、長さの変わるオペランドを `operands[at..]` に置く。関数の番号、行の番号、引数のスロットの並びは表の側にある
  - スロットを2つと表の添字は 8 バイトに収まらない。そのため、token を定義する `release` (`ReleaseReuse { src, at }`) と token を受ける `con` (`ConReuse { dst, at }`) は、token のスロットを `operands[at]` に置く (「reuse」)
- 複数の値を受ける命令 (`CallN`) と返す命令 (`RetN`) も、スロットの並びを `operands` に置く (「呼び出しと戻り」)。結果のスロットを命令に持たせず、`RetN` が戻り先の直前の命令から読むので、見出しの形は変わらない
- 呼び出し、`apply`、`clause`、extern、`con`、`closure`、`prim` の引数と `return` の値に定数の atom (`Int`、`Float`、`#N`、`&f`、`()`) があれば、命令の前に一時のスロットへ読み込み、そのスロットを渡す。一時のスロットは変数のスロットの後に置き、命令ごとに使い回す。枠の大きさは、変数のスロットの数と、1つの命令が使う一時のスロットの数の最大の和である
- 定数の読み込みは、受ける位置の Repr で分ける。`Int` は `LoadRaw` で、`i32` に収まらなければ `constants` に置いて `LoadConst` で読む。`Float` はビット列を `Int` と同じく読む。`#N` は、`enum` の位置では `LoadRaw`、`tobj` の位置では `LoadImm` である。`&f` は関数の番号の `LoadImm`、`()` は値 0 の `LoadImm` である
- 実行は、`match` で命令を分ける1つのループで、`M: Mode` について総称にする。Rust の再帰は使わない。`ApplyRest` と `Finish` の処理も、ループの中で命令として扱う
- 次のブロックへ進むだけの `jump` には `Goto` を出さない
- 逆アセンブラ (`disassemble`) は、`CodeBase` を関数ごとのテキストにする。テストのスナップショットと、誤りの調べに使う

### スロットの割り当て

- 関数ごとに、文の単位の生存から干渉グラフを作り、色を塗ってスロットを決める。エントリのブロックの引数をスロット 0 から n - 1 に固定し、残りの変数を番号の順に、隣と違ういちばん小さい色で塗る
- 干渉の規則は次のとおりである
  - 変数を定義する文 (呼び出しの結果、`let`、複数の値の `let`、`unpack` のフィールド、構造体の `unbox` の葉) は、同じ文が定義するほかの変数と、その文の後で生きているすべての変数と干渉する。定義した変数が使われずに死んでいても同じである。使われない呼び出しの結果を `Ret` が書いても、生きている値を上書きしないためである
  - ブロックの引数はエントリで同時に書くので、互いと、そのブロックのエントリで生きている変数と干渉する
  - case のフィールドは `switch` で書くので、互いと、行き先のエントリで生きている変数と、scrutinee と干渉する。`unpack` のフィールドも、その値と干渉する。フィールドを1つずつ読んで書く間に、scrutinee のスロットを上書きしないためである
- token の変数も、ほかの変数と同じ規則でスロットを持つ。token を定義する `release` が定義で、token を受ける `con` と `drop_token` が使いである
- 定義する変数は、その文で死ぬオペランドとスロットを共有しうる。そのため、複数の手順に展開する命令 (`con`、`closure`、`apply`、基本操作など) は、オペランドをすべて読み終えてから `dst` を書く
- case と `unpack` のフィールドは、使われるものだけを読んで書く。SSA なので、使われないフィールドは死んでいる
- Repr ごとにスロットを分けない。どの値も1語なので、分けても得るものがないためである。命令の位置ごとの割り当ては静的に決まるので、命令の位置ごとの「生きていて所有しているスロット」の表を作れる。表は生存解析だけでは決まらず、Perceus の所有の状態から作る。巻き戻しの地点の表はこの形で作っている (「巻き戻し」)。安全点ごとの表は作っていない (「並列化への備え」)
- `jump` のブロック引数の並列な代入は、コンパイル時に `Move` の列へ直す。どの代入も、まだ読まれていない値を上書きしない順に並べ、輪になる代入は一時のスロットを1つ通して切る。変数の代入を先に並べ、定数の引数はその後に行き先のスロットへ直接読み込む。定数の書き込み先が、ほかの代入がまだ読む値のスロットでありうるためである
- ブロック引数と実引数に同じ色を付けやすくする合併は行わない。移動の命令を減らす工夫だが、簡潔さを先にした。
- 呼ぶ側のスロットは、呼び出しの間もスタックに残る。そのため、呼び出しの後で使う変数を退避しない。借りた変数が呼び出しをまたぐときは、その持ち主もスロットに残るので、借りた変数は有効なままである ([LIR](lir.md) の「所有を取る時点」)

## 呼び出しと戻り

- VM は `yields` を読まず、`apply` の `yields` も読まない。evidence passing の後の LIR では、yield は普通の戻りと基本操作で表され、VM が `yields` で動作を変える所はないためである
- **直接の呼び出し** `Call { dst, at }`: `operands[at..]` は [関数の番号, 引数の数, 引数のスロット…] である。呼ばれる側の base を `base + frame_size + 2` とし、見出しを書き、引数を呼ぶ側のスロットから呼ばれる側のスロット 0.. へ写して、関数の先頭へ進む。2つのフレームは重ならないので、引数は作業用の領域を通さない。引数の数は呼ばれる関数の引数の数と等しい (verifier が確かめている)
- 貸された引数 ([LIR](lir.md)の「関数の ABI」) も同じに、呼ばれる側のスロットのただの語として渡す。VMは貸された引数と所有の引数を区別しない。所有はLIRのRCの命令に明示されていて、VMが違いを見るのは、所有の引数だけを並べる巻き戻しの表のエントリの行だけである (「巻き戻しの表」)。借用のパスが降格した末尾呼び出しは、ふつうの`Call`か`CallN`で、その後に呼んだ側のRCの命令 (所有していた値の`decref`など) が来て、`Ret`か`RetN`が続く
- 引数をオペランドの表のスロットの並びで渡すのは、直接の呼び出し、`apply`、`clause`、extern で同じである。引数を連続したスロットの範囲で渡すと、引数を連続したスロットへ移す `Move` が引数ごとに要り、色塗りでは連続を保証できないためである
- **戻り** `Ret { src }`: 見出しを読み、呼ぶ側のフレームの結果を書くスロットへ値を書き、base、`frame_size`、命令の位置を戻す
- **末尾呼び出し** `TailCall { at }`: 実引数を作業用の領域 `scratch` へいったん読み、今の base のスロット 0.. に書いてから、呼ばれる関数の先頭へ進む。引数と今のスロットが重なりうるので、作業用の領域を通す。見出しはそのまま使う
- **自己末尾呼び出し** `TailSelf { at }`: 同じ関数への末尾呼び出しは、引数を作業用の領域を通して書いた後、関数の先頭へのジャンプにする。後ろ向きの辺ができるのは自己末尾呼び出しのバイトコードだけで、LIR は Core IR から引き継ぐ R2 (辺はすべて番号の大きいブロックへ向かう) を緩めない ([LIR](lir.md) の「構造の規則」)。このジャンプでも `Ctx::poll` を呼ぶ。呼ばないと `loop n = loop (n + 1)` が呼び出しも戻りも通らず、割り込み、上限、後の協調的なタスクの切り替えのどれも効かなくなるためである
- **複数の値の呼び出しと戻り** `CallN { at }`、`RetN { at }`: `CallN` の `operands[at..]` は [関数の番号, 引数の数, 引数のスロット…, 結果の数, 結果のスロット…] で、`RetN` の `operands[at..]` は [値の数, 値のスロット…] である。開くパスが構造体の結果を葉に開いた呼び出しと `return` から作る ([LIR](lir.md) の「開く」)。`RetN` は、見出しの戻り先の直前の `CallN` から、結果を書くスロットを読む。末尾呼び出しは見出しを引き継ぐので、そのまま動く。`apply` の結果はいつも一様な1語なので、複数の値を受ける `apply` はない。戻り先の直前が複数の値を受ける命令でなければ、内部の誤り (`multiple values return to a place that does not receive them`) にする。`Finish` と `ApplyRest` の位置へ複数の値が戻ることはない
- **`apply`** `Apply { dst, at }`: `operands[at..]` は [呼ばれる値のスロット, 引数の数, 引数のスロット…] である。引数を作業用の領域に読んでから適用する。呼ばれる値は `tobj` である。即値なら関数の値 `&f`、物体ならクロージャである。関数の番号と捕まえた値の数 k は、即値か、クロージャの最初の走査する語の即値に詰めてある ([オブジェクトモデル](object-model.md) の「クロージャ」)。`&f` の k は 0 である。関数の番号が表にない値は内部の誤りにする。引数と結果はどれも一様な語で、捕まえた値より後ろの関数の引数も一様なので、`apply` は引数の数だけを比べ、実行時に Repr を変えない ([LIR](lir.md) の「関数の ABI」)
  - 速い道: 捕まえた値の数と渡す引数の数の和が関数の引数の数と等しければ、新しいフレームを積み、捕まえた値をクロージャから新しいフレームへ直に写し、渡した引数をその後に写して、関数の先頭へ進む
  - 数が合わない道 (`apply_other`): 足りなければ、新しいクロージャを作って `dst` に書く。余れば、`ApplyRest` のフレームを積んで残りの引数を移してから、先頭の分の引数で関数に入る。関数の見出しの戻り先は `ApplyRest` で、結果は `ApplyRest` のフレームのスロット 0 に書く。`ApplyRest` は、スロット 0 の結果に残りの引数を適用する。この適用は `ApplyRest` のフレームの見出しを引き継ぐ末尾の適用で、引数を作業用の領域に通す。部分適用はふつうのプログラムにも現れるので、この道を `#[cold]` にはしない
  - クロージャの中身を取り出すときは、先に `meta` を読んで `lin` ビットを覚えておく。そのうえで、`is_last` なら値を読んでから `free_block` し、そうでなければ参照の値を `dup` してから `decref` する
  - 新しいクロージャの `lin` ビットは元のクロージャのものを写し、元が即値なら立てない。捕まえた値と引数は、関数の引数の Repr で並べる (「データとクロージャ」)
- **`clause`** `Clause { dst, at }`: 節の呼び出しは自分でevidenceを探す。オペランドは[エフェクト, 操作, n, 引数…]で、エフェクトはマシンの番号である。エフェクトで`Ctx::ev_lookup`を、evidenceと操作で`Ctx::ev_clause`を走らせ、読んだエントリのクロージャを、evidenceを先頭に引数を後ろに並べて`apply`と同じに呼ぶ。`ev_lookup`はevidenceを`dup`し、その参照がエントリの最初の引数になる。引数のReprは操作の表の`params`で、エントリの関数の引数と同じReprなので比べない。引数の数はいつもエントリの関数の引数の数と等しく、違えば内部の誤りにする。部分適用で生の`int`をクロージャに入れることもない
- **末尾の位置の `apply` と `clause`** (`TailApply`、`TailClause`): 今のフレームの見出しを引き継ぎ、引数は作業用の領域を通す。足りなければ、作ったクロージャを戻りと同じに返す。余れば、`ApplyRest` のフレームが今のフレームの位置と見出しを受け継ぐ
- **末尾呼び出しの結果**: 末尾の位置の呼び出しは、結果の Repr が関数の `rets` と互換なときだけ `tail` になる ([LIR](lir.md) の「末尾の位置の呼び出し」)。そのため、`TailCall`、`TailApply`、`TailClause` は結果を変えずに見出しを引き継ぎ、結果を変えるフレームはない
- **安全点**: 呼び出し (末尾呼び出し、`apply`、`clause`、`ApplyRest`の適用を含む)、戻り、自己末尾呼び出しのジャンプで、フレームを移した後に`Ctx::poll(深さ)`を呼び、続けて方針に切り替えるかを尋ねる (「タスクとスケジュール」)。中断の巻き戻しでフレームを外すときは呼ばない (「巻き戻し」)
- **関数のエントリの安全点**: `Call`、`CallN`、`TailCall`、`TailSelf`、関数に入った `Apply`、`TailApply`、`ApplyRest`、`Clause`、`TailClause` の後と、`par` の fork の後の安全点では、最上段のフレームが関数の最初の命令の位置で止まっている。`Async` のタスクの深さの上限で `ResourceLimit` を起こすのは、この安全点だけである。ただし、入った関数が EP の補助の関数 `id$`、`compose$`、`prompt$`、`resume$`、`rewind$`、`mask$[..]` (`eml_lir::ep_helper` が真になる名前。[Core IR](core-ir.md) の「EP が作る補助の関数」の表) なら起こさない。`Ret`、`RetN` の後、部分適用を返した `apply` の後、`par` の join の後と、補助の関数のエントリでは保留にして、次の起こせるエントリで起こす。起こせるエントリかどうかは、`Tables::unwind_at(pc)` の行が `UnwindEntry::Raises` かで決める (「タスクの上限」)

## 命令ごとの実行

### 値と定数

| LIR | VM の動作 |
|---|---|
| `Int` の定数 | 生のビット列にする |
| `Float` の定数 | `f64` のビット列を生の語にする |
| `#N` | `enum` の位置では生の N、`tobj` の位置では即値 N |
| `&f` | 即値 (関数の番号) |
| `()` | 語の値 1 |
| `const` (文字列) | `constants` の語を写す |
| `box` | `int` の変数は `alloc_int` (63 ビットに収まれば即値、収まらなければ `BigInt`)、`float` の変数は `alloc_float` (いつも `Float` の物体、`BoxFloat`)、`enum` の変数は即値にする。オペランドが定数なら、コード生成の時点で即値か不死の `BigInt` か `Float` にして `constants` に置き、`BoxConst` で写す |
| `unbox` | 束縛の Repr で命令を分ける。`int` と `enum` (`Unbox`) は、即値なら値を取り出し、物体なら `unbox_int` で読む。`float` (`UnboxFloat`) は `unbox_float` でビット列を読む。ダミーは値 0 の `BigInt` で、`unbox_int` も `unbox_float` も受けるので、どの Repr でも誤りにならず 0 (`float` ではビット列 0 の `0.0`) を返す |

### RC

- `dup x` と `decref x` は、`Heap::dup` と `Heap::decref` を呼ぶ。`drop a` も `decref` で実行する ([オブジェクトモデル](object-model.md) の「核の操作」)。`drop` の結果の `()` は、使われるときだけ書く
- RC の命令は、Repr が `obj` か `tobj` の変数にだけ出す。`drop` の atom が定数か、Repr が `int`、`float`、`enum`、`unit` の変数なら、コード生成は `decref` を出さない。verifier は `drop` に任意の atom を許し、生のビット列はポインタに見えることがあるためである
- scrutinee が `tobj` の変数のタグの `switch` で、フィールドのない case の行き先では、scrutinee は即値と分かる。その行き先がこの case だけから入るブロックなら、コード生成はそのブロックの中の scrutinee の `decref` を出さない。即値の `decref` は何もしないためである。この省略は、フィールドのない構築子の値がいつも即値であることに頼る。`con` は引数を1つ以上取り、フィールドのない構築子の値は `#N` と書く決まりで ([LIR](lir.md) の「ブロックの列」)、LIR の verifier の `con` の検査がこれを強いる。この決まりを緩めると、省略は成り立たなくなる。IR の規則にはしない。IR の規則にすると、verifier に「即値と分かっている」という3つ目の状態が要るためである
- `release x L #t(..)` は、コード生成の時点で形が分かっているので、オブジェクトモデルの展開をそのまま使う。オペランドは、Repr が `obj` か `tobj` のフィールドの物理的な位置と、残すフィールドかどうかの印である

  ```
  is_last(x)
    真: 残さない走査する語を decref → free_block(x)
    偽: 残す走査する語を dup → decref x
  ```

  残す変数は、前の `switch` か `unpack` ですでにスロットにある。そのため `release` はスロットに書かず、参照の数だけを動かす。検査モードでは、展開の前に、語がポインタで、種類が `Data` で、`meta` の tag と走査する語の数が名指したものであることを確かめ、違えば内部の誤りにする。汎用の `Heap::release` が返す `WrongLayout` の見張りを残すためである。共有の物体の `lin` ビットの見張り (`LinShared`) は、展開の中の `decref` が受け持つ

### データとクロージャ

- `con L #t(a..)` は、`LayoutCtor::shape` で宣言の位置を物理的な位置へ写す。そのうえで `alloc_data(tag, 走査する語の数, 生の語の数, lin)` で作り、走査する語を `set_field`、生の語を `set_raw` で書く。`lin` は、束縛する変数の印が `lin` なら真である ([オブジェクトモデル](object-model.md) の「`lin` ビット」)
- 形の位置は論理的な位置で、数の語を数えない。`field`、`set_field`、`raw`、`set_raw`の位置は物理的な添字なので、VMはコード生成の時点で`eml_rt::layout::data_first(scanned, false)`を足しておく ([オブジェクトモデル](object-model.md) の「語の位置」)
- `closure f(a..)` (`Closure { dst, at }`) の`operands[at..]`は [関数の番号, lin, 引数の数k, 引数のスロット…] である。走査する語に`&f`と参照の語 (`f`の引数のReprが`obj`か`tobj`の語) を、生の語にほかの語を、`f`の引数の順に並べて作る。引数のReprは`FnEntry`の`params`で引く。`&f`の即値にはkを詰める (`f | k << 32`)。開いた後の引数を並べるので、構造体の捕獲は葉の数だけ数える。`lin`の決め方は`con`と同じである。位置は`data_first`と`data_raw_first`に、`1 + 参照の捕獲の数`を渡して求める。VMが部分適用で作るクロージャも同じ形である ([オブジェクトモデル](object-model.md) の「クロージャ」)
- 構造体の `unbox` (`UnboxStruct { src, at }`) は、`unpack` と同じオペランドで箱のフィールドを読み、名前を書いた葉のスロットに書く。箱がダミーなら、各スロットに葉のダミー (`word` ならヒープのダミー、スカラーならビット列 0) を書く
- 構造体の `unbox` で葉を借りた箱の `release` (`ReleaseUnboxed { src, at }`) は、`release` と同じ展開で、token のスロットも持てる。箱がダミーなら何もせず、token の形は空の token を書く。ダミーかどうかは、速いモードでは物体の種類で見分ける。ダミーは種類 `BigInt` の物体で、構造体の箱はいつも `Data` である。検査モードでは、加えてヒープのダミーと同じ語であることも確かめ、ダミーでない `BigInt` を内部の誤りにする。1回の実行の中ではダミーは1つで、回復はスタックを捨てるので、語の比べが使える。ふつうの `release` の速い道に確かめを足さないため、命令を分ける ([LIR](lir.md) の「ダミーの値」)

### reuse

token は1語の値で、フレームのスロットに置く ([オブジェクトモデル](object-model.md) の「reuse」)。どの箱を使い回すか、ヘッダを書くか、どのフィールドを書かないかは LIR が決めている。VM は、命令ごとに `eml_rt` の部品を決まった順に呼ぶだけで、実行時に token を探したり溜めたりしない。

- token を定義する `let r = release x L #t(..)` (`ReleaseReuse`) は、`release` と同じく、形の分かっている部品を命令の中に並べる。オペランドは、token のスロットと、`release` と同じ項目である。検査モードの展開の前の確かめも `release` と同じである

  ```
  is_unique(x)
    真: 残さない走査する語を decref → into_token(x) の語を r に書く
    偽: release と同じ展開 (is_last で分ける) → 空の token (ビットが 0 の語) を r に書く
  ```

  token のスロットは `x` のスロットと同じ色でありうるので、`x` を読み終えてから token を書く。`eml_rt` の `release_reuse` も同じ列だが、`eml_vm` からは crate の外の関数なので、速い道に crate をまたぐ呼び出しを入れないために `eml_vm` の関数の中に並べる (「置き場所」)

- token を受ける `con L #t(a..) reuse r [in place]` (`ConReuse`) のオペランドは、token のスロット、タグ、走査する語の数、生の語の数、`lin`、`in place` の印、引数の並びである。引数の並びは `con` と同じ [物理的な位置, スロット] で、書かない引数の位置には `SKIP` のビットを立てる
  - token が空なら、`con` と同じく `alloc_data` で確保し、書かない印の引数も含めてすべてのフィールドを書く
  - 空でなければ、`in place`なら`reuse_in_place(r, meta)`、そうでなければ`con_at(r, 走査する語の数 + 生の語の数, meta)`で箱を得る。`meta`は`eml_rt::layout::data_meta(tag, 走査する語の数, lin)`で、`lin`は`con`と同じく束縛する変数の印で決める。そのうえで、書かない印の引数を飛ばしてフィールドを書く。箱は中身を消さないので、飛ばしたフィールドには元の値が残っている
  - 組になる形は走査する語が`Shape::REUSE_SCANNED_LIMIT`個未満に限る (`Shape::reuse_words`、[オブジェクトモデル](object-model.md) の「ペイロード」)。`eml_vm`のコンパイル時のassertがこの上限を`layout::INLINE_SCAN_LIMIT`以下に保つので、数の語はなく、`data_meta`の前提が成り立つ。前提は実行時には確かめない。守るのは、LIRのverifierのreuseの組の確かめ、コード生成のデバッグビルドのassert、コンパイル時のassertである。`data_raw_first`の前提 (`scanned < usize::MAX`) も実行時には確かめない。呼ぶのは実在する物体と形の走査する語の数だけで、`usize::MAX`には届かない
  - 検査モードでは、空でない token を使った回数を `RunStats` の `reuses` に数える
- `drop_token r` (`DropToken`) は、`Heap::drop_token` を呼ぶ。空の token なら何もしない
- token の命令を1つも持たない関数には、reuse の命令も、その費用も加わらない
- 逆アセンブラは、token のスロットを `release s0 #1 [keep @0] token s3`、`con s1 = #1 (2 scanned, 0 raw) [skip @0 -> s2, @1 -> s4] reuse s3 in place`、`drop_token s3` の形で書く

### switch

- タグの `switch` は、scrutinee の Repr で読み方を分け、命令も分ける。語の形では分けない。生の `enum` の値は即値にもポインタにも見えるためである
  - `enum` (`SwitchEnum`): 生の値をタグにする
  - `obj` (`SwitchObj`): `meta` の tag をタグにする
  - `tobj` (`SwitchTObj`): 即値なら `imm_value` を、物体なら `meta` の tag をタグにする
  - 定数の scrutinee (`#N`、`Int`) は、コード生成の時点で行き先を決めて `Goto` にする
- タグの `switch` は、いつも1つの配置のタグで分ける。タグは 0 から配置のコンストラクタの数 - 1 に収まるので、飛び先の表はいつも密である。そのため、タグの `switch` はいつも表を1回引いて行き先を決める。表にないタグは `default` へ進み、`default` がなければ内部の誤りにする
- フィールドのある case では、検査モードで、語の種類が `Data` で、tag と走査する語の数が case の配置のものであることを確かめ、違えば内部の誤りにする。verifier の R8 は値を作った配置を追わないので、verifier を通った IR でも外れうるためである ([LIR](lir.md) の「構造の規則」)
- フィールドは `field` と `raw` で物理的な位置から読み、スロットに書く (使われるものだけ)。読むだけなので、参照の数は変えない
- `Int` の `switch` (`SwitchInt`) は、生の値を case の値と順に比べる。`String` の `switch` (`SwitchString`) は、scrutinee と定数を両方 `Heap::string` で借りて、バイト列を順に比べる。どちらも手放さない
- 比較と分岐を1つにした命令は持たない。比較の命令が結果を生の `enum` の値としてスロットに書き、`SwitchEnum` がそれで分ける。融合の命令を足すと、`Op` の種類、コード生成の形の照合、逆アセンブラ、テストが増える。簡潔さを先にした。
- `unpack` は、行き先が1つの `switch` と同じ読み方をする。検査モードでは、語がポインタで、種類が `Data` で、tag と走査する語の数が名指したものであることを確かめ、違えば内部の誤りにする

### 基本操作と extern

- `prim`は、基本操作ごとの命令で、`Ctx`の同じ名前のメソッドを呼ぶ。`dummy`は`Heap::dummy`である。`ev_last_state`は`ev_take_state`の命令で、同じ操作の持ち主の行である。`ev_retire`がevidenceを断ると (状態か外側の`evv`が`()`でないとき)、どちらのモードでも基本操作の誤り (`BadEvidence`) でrunが終わる。断ってもヒープは何も変わらないので、安全である。EPの`prompt$`は先に両方を取るのでそこに届かない ([Core IR](core-ir.md)の「handle と `prompt$`」) が、verifierが受け入れる手書きのIRは、たとえば状態を持つ`evidence`の結果を`ev_retire`に渡して届きうる。`empty_mut_array`は、`lin`ビットを立てた長さ0の配列 (VMとネイティブのコードがどちらも`eml_rows::constants::empty_mut_array`で作り、これは`alloc_array_immortal(true)`を呼ぶ。ほかの配列と同じく数の語0を持つ) を凍結した領域の定数として持ち、`LoadConst`でその語を写す。長さが0なので、添字を確かめて読み書きする所はこの物体を書き換えない。`var`の取り出しは経路ごとに1回なので、`freeze`されることもなく、RCの命令は領域の物体に何もしない ([オブジェクトモデル](object-model.md)の「凍結した領域」)。即値 (根の番号) は、コード生成の時点で命令か`operands`に書く。`evv_mask`の項目の並びは`mask_lists`に置く。逆アセンブラは項目をCore IRのテキストと同じ書き方で、エフェクトを番号にして書く (`evv_mask s3, [0@1, 1] s2`)。結果が`unit`の基本操作は、結果のスロットに`()`を書く
- `evidence`は命令`Evidence { dst, at }`である。`operands[at..]`に、エフェクトの番号、操作の数、状態のスロット、外側のリストのスロットを置き、続けてエントリごとに関数の番号、捕獲の数、捕獲のスロットを置く。命令は、各エントリのクロージャを`closure`と同じ道で作り (捕獲のないエントリは関数の値である)、`Ctx::ev_new`を呼び、操作の順にエントリごとに`Ctx::ev_set_clause`を呼ぶ。状態、外側のリスト、捕獲を消費する。逆アセンブラはエフェクトを番号で書く (`evidence s1, E0(s3, s1) [&land$entry]`)
- エフェクトの番号は65535より小さくなければならない。evidenceのtagはエフェクトの番号 + 1だからである ([オブジェクトモデル](object-model.md)の「evidence の3つの物体」)。速いモードの`Ctx::ev_new`はこれを確かめない。コード生成は、これをコンパイラの内部の不変条件としてpanicで確かめ、`CompileError`にはしない
- 算術と比較のexternは、それぞれ専用の命令にする。`Int`の13個 (`+ - * / % negate`、比較6つと`compare`) は`IntAdd`、`IntCompare`など、`Float`の12個 (`+ - * / % negate`と比較6つ) は`FloatAdd`、`FloatNeg`、`FloatLt`など、`Bool`の`==`と`!=`は`BoolEq`と`BoolNe`である。命令は行の`#[inline]`の関数 (下の専用の命令の項) を呼び、その関数は`eml_rt::externs`の`#[inline]`の関数を呼ぶので、どちらも命令の中に展開される。結果は生のビット列でスロットに書く。`Float`の命令は誤りを返さないので、`Panic`へ中断する道 (「`IO` と `Panic` への中断」) を通らない
- `Char` の行には命令を足さない。今ある命令がその行の結果をそのまま計算するときだけその命令に写し、ほかの行は汎用の `Op::Extern` で動かす。規則を1つにして、VM の命令の面 (`op.rs`、`vm.rs`、逆アセンブラ、コード生成) を広げないためである。`Char` の比較の7行 (`==`、`!=`、`compare`、`<`、`<=`、`>`、`>=`) は、語が `Int` と同じ `int` なので、`Int` の同じ命令に写す。`Std.Char.to_int` と `Std.Char.of_byte` は語を変えないので、`Move` に写す。`Std.Char.of_int` と `Show Char` の2行は汎用の extern で動かす。`of_int` は `eml_rt::externs::char_of_int` を呼び、スカラー値でなければ `Panic` へ中断する
- `Byte` の行にも同じ規則を当てる。`Byte` の比較の7行と `/`、`%` は、語が `Int` と同じ `int` で、不変条件の下で結果が `Int` の命令と一致する (`/` と `%` は 0 で失敗するだけで、桁あふれが起こらない) ので、`Int` の同じ命令 (`IntDiv`、`IntRem` を含む) に写す。`+`、`-`、`*`、`negate` は結果の範囲を確かめるので、汎用の extern で動かし、`eml_rt::externs::byte_add` などを呼んで範囲の外なら `Panic` へ中断する。`Show Byte` の `display` は汎用の extern で動かし、`IntShow` と同じ枝が `Ctx::int_show` を呼ぶ。`Std.Byte.to_int` は語を変えないので `Move` に写し、`of_int` と `wrap` は汎用の extern で動かす。`of_int` は `eml_rt::externs::byte_of_int` を呼び、範囲の外なら `Panic` へ中断する。`Bits` の12行 (`Int` と `Byte` の `&&&`、`|||`、`^^^`、`complement`、`<<<`、`>>>`) は `Pure` で、汎用の extern で動かし、`eml_rt::externs` の `int_and`、`int_or`、`int_xor`、`int_complement`、`int_shl`、`int_shr`、`byte_complement`、`byte_shl`、`byte_shr` を呼ぶ。`Byte` の `&&&`、`|||`、`^^^` は、0..=255 の語に対して `Int` の関数の結果が 0..=255 に収まるので、`Int` と同じ関数を使う。`show` は `display` の結果に `u8` を足す形で eml に書く ([宣言](declarations.md) の「Prelude のクラス」の `Show Byte`)
- 配列の行も専用の命令にする。`Std.Array.get` と `Std.MutArray.read` は `ArrayGet { dst, a, b }`、2つの `length` は `ArrayLength { dst, a }`、`Std.Array.set` と `Std.MutArray.write` は `ArraySet { dst, at }` である (`MutArray` の行は、LIR では借りた配列への `length` と `get` で、組は translate が作る)。`ArraySet` は引数が3つで `Op` の8バイトに収まらないため、`operands[at..]` に [配列, 添字, 値] を置く。`ArrayGet` と `ArrayLength` は配列を借りたままにし、誤りのときも手放さない (巻き戻しの表が手放す)。`ArraySet` は配列と値を消費する。誤りは `Int` の算術と同じく命令の繰り返しの誤りの道が `Panic` に届け、`ArrayGet` と `ArraySet` は `Panics` の行なので巻き戻しの地点である。残りの配列の行 (`make`、`empty`、`thaw`、`freeze`、`concat`) と `Prelude.check_index` は汎用の `Op::Extern` で動かす。`check_index` は `Panics` の行なので、範囲の外の誤りは使う所から `Panic` に届く ([Core IR](core-ir.md) の「`var` の変換」)
- `Std.UnboxedArray` と `Std.MutUnboxedArray` の読み書きも専用の命令にする。`Std.UnboxedArray.get` と `Std.MutUnboxedArray.read` は `UnboxedGet { dst, a, b }`、2つの `length` は `UnboxedLength { dst, a }`、`Std.UnboxedArray.set` と `Std.MutUnboxedArray.write` は `UnboxedSet { dst, at }` で、`operands[at..]` に [配列, 添字, 値] を置く。借用、巻き戻し、`Panic` の規則は `Array` の3つの命令と同じである。Float の行と Int の行は命令を共有し、要素は Repr が `float` でも `int` でもスロットの生のビットのまま渡し、受ける。そのため `UnboxedSet` は値のスロットを語ではなく生の値として読む。`make`、`fill`、`empty`、`freeze`、`thaw` は汎用の `Op::Extern` のままで、借用と誤りの扱いはほかの汎用の extern と同じである ([オブジェクトモデル](object-model.md) の「extern」)。よく通る読み書きが、汎用の `Op::Extern` の行の番号の `match` を通らないようにするためである。汎用の extern を通すと1回ごとの命令が増える ([計測の基準](../implementation/benchmarks.md) の「生の要素の配列の専用の命令」)
- `Std.String.byte_at` と `Std.String.byte_length` も専用の命令にする。`byte_at` は `StrByteAt { dst, i, s }`、`byte_length` は `StrByteLength { dst, s }` で、どちらも文字列を借りたままにし、誤りのときも手放さない (巻き戻しの表が手放す)。バイト位置の外は `Panics` の行の `byte_at` だけが `step_failed` から `Panic` に届け、巻き戻しの地点になる。`byte_length` は `Pure` で地点を持たない。バイト単位の走査が文字列の読み出しの大半を占めるため、汎用の `Op::Extern` の行の番号の `match` を通さない
- `Std.Bytes.get` と `Std.Bytes.length` も専用の命令にする。`get` は `BytesGet { dst, i, b }`、`length` は `BytesLength { dst, b }` で、文字列の2つの行と同じく、バイト列を借りたままにし、誤りのときも手放さない。`get` は `Panics` の行で、位置の外を `step_failed` から `Panic` に届けて巻き戻しの地点になり、`length` は `Pure` で地点を持たない。`Show Bytes` を eml で書くために Prelude が持つ `Prelude.bytes_get` と `Prelude.bytes_length` (借用の印も `Ctx` のメソッドも同じ) も、同じ2つの命令に写す
- 専用の命令は、どれも自分の行の`#[inline]`の関数 (`eml_rows::rows`の、一覧でその行の最初の変種の名前を持つ関数) を呼ぶので、2つの実行系は1つの本体を流す。`UnboxedGet`と`UnboxedSet`は`Int`の行の関数を呼ぶ。生の要素の配列の`Float`の行の関数はVMが呼ばず、`call`とネイティブのコードだけが呼ぶ
- ほかのextern (`Float`の`compare`、文字列、表示、`println`、`FileIn`、`Fs`) は`Extern { dst, at }`の1つの命令にする。`operands[at..]`は[行の番号, 引数の数, 引数のスロット…]で、命令は`Panic`と`Exit`の行を自分で流し、ほかの行はすべて`eml_rows::rows::call`に渡す。`call`は行の番号の`match`で行の関数を呼ぶ ([オブジェクトモデル](object-model.md)の「extern」)
- `Std.Async`の37行 (`job_cell`を除く) と`Std.Chan`の6行 (`chan_cell`を除く)、`Std.Atomic`の4行、`Std.Net`の19行、`Std.Stream`の15行、`Std.Exec`の11行、`Std.Tls`の`submit_client`、`submit_push`、`take_conn`、`Std.Gui`の`want_gui_raw`、`open_ui_raw`、`poke_raw`、`abandon_raw`、`is_gui_task_raw` (`Extern::is_async`) は`Async { dst, at }`の命令にする。オペランドは`Extern`と同じ形である。タスクを作って切り替えるか、runのdriverの種類を読むか、今のタスクを読むので`Scheduler`を受ける。そのため、`Scheduler`を受けない汎用の`Extern`の命令と分ける ([タスク](tasks.md)の「`Async` のタスク」)
- VM は `Ctx` の基本操作の合間に、`Ctx` が持つ語とそこからたどれる物体に触れない (`heap_mut()` の前提)
- `Bool`、`Ordering`、`IOErrorKind`のタグの定数が`eml_rt::externs`と`eml_lir`で同じであることを、`eml_native`のテスト (`rows.rs`の`the_tag_constants_agree`) で確かめる。VMの`Bool`と`compare`の命令がこれに頼るためである

## 巻き戻し

中断 (`never` の操作、`try_io` が捕まえる IO の失敗、`try_panic` が捕まえる `Panic`、`exit`) は、継続を組み立てずに、タスクのスタックを宛先のフレームまで巻き戻す ([LIR](lir.md) の「実行の意味」)。外すフレームが持つ値は、コード生成が作る表で手放す。

### 巻き戻しの表

- 巻き戻しの地点は、末尾でない`call`、末尾でない`apply`と`clause`、`faults`のexternの命令 (`exit`、`panic`、`Int`の算術と配列の専用の命令を含む。stdの行では`Pure`でないexternの命令と同じである)、`prim yield_abort`である ([LIR](lir.md) の「巻き戻しの地点」)。呼ばれる側が中断するかは問わない。中断はこのどれかの命令の中か、その呼ばれる側で始まるので、中断が通るフレームはいつも地点の命令の直後で止まっている
- 地点ごとの所有は`Trusted`から取る (`Trusted::unwinds()`。所有の段のverifierの走査が作る)。コード生成は、変換する関数の表を読み、debugビルドの一致の確かめ (「追記」) ではすでにある関数の表も読む。各関数の`Unwinds { entry, points }`の`points`は、`UnwindPoint { block, stmt, owned, tokens, landing }`をブロックの順、文の順に並べる。`entry`は関数のエントリの所有 ([LIR](lir.md)の「巻き戻しの地点」)
  - `owned` は、地点の命令の直後に所有している RC の対象の変数と、その所有の数 (1 以上) の列で、変数の番号の昇順に並ぶ。命令が束縛する変数 (呼び出しの結果、複数の値の結果、extern の行き先) は含めない。命令が戻らなければ、その変数はまだないためである
  - `tokens` は、地点の命令の直後に生きている token の変数の列で、変数の番号の昇順に並ぶ。token は RC の対象でないので `owned` には入れない。token は yield しうる呼び出しの後で生きていないので、着地の印を持つ地点の `tokens` はいつも空である
  - `landing` は、`apply` の着地の印の変数である ([LIR](lir.md) の「着地の印」)
- 所有は、verifier の所有の段の走査そのもので求める ([LIR](lir.md) の「verifier」)。生きている変数をすべて手放すのでなく所有で決めるのは、借りたフィールドが呼び出しをまたぐことがあるためである。持ち主が呼び出しの後も生きていて所有されているとき、借りたフィールドも手放すと、持ち主の解放と合わせて2回手放すことになる ([LIR](lir.md) の「所有を取る時点」)。所有している変数は、所有の規則により後で消費されるので、どれも生きている
- `Trusted`はどの関数にも表を持つので、読み込んだ関数はどれも表を持つ。`Trusted::unverified`が作った`Trusted`では、verifierが拒む関数は、空のエントリの行と、地点ごとに、スロットもtokenも持たず文の着地の印を持つ行を持つ ([LIR](lir.md)の「巻き戻しの地点」)。そういうフレームを中断が通っても何も手放さず、フレームが持っていたものは手放されずに残る。成功で終わるrunでは、検査モードがそれをリークとして報告する
- 表の行 (`Unwind`) は、手放すスロットとその所有の数の列 `slots`、生きている token のスロットの列 `tokens`、着地の印があればその evidence のスロット `landing`、行の種類 `entry: UnwindEntry` を持つ。種類は、呼び出しの行の `No`、起こすエントリの行の `Raises`、起こすのを延ばすエントリの行の `Defers` の3つである。`Tables::unwinds` は、行を地点の命令の次の命令の位置で引けるように、位置の昇順に持ち、二分探索で引く。呼び出しの地点では、その位置がフレームの見出しの戻り先と一致するためである。地点の命令は文の最後に書くので、コード生成は文を書き終えた位置で行を足す
- エントリの行は、すべての関数が持つ。位置は関数の最初の命令の位置で、`entry`が`Raises`か`Defers`、`slots`は関数のエントリで所有している引数 (`Unwinds.entry`。貸された引数は呼んだ側が持つので入らない) と所有の数、`tokens`は空、`landing`は`None`である。コード生成は、ブロック0を書く前に足す。点の命令の後にはいつも同じ関数の終端が続き、終端は地点でないので、エントリの行と呼び出しの行の位置は重ならない。表を仕上げるとき、位置が真に増えていくことと、関数の最初の命令の位置でエントリの行が引けることをdebugビルドで確かめる。引数を所有しない関数と、`Trusted::unverified`の、verifierが拒む関数は、`slots`が空のエントリの行を持つ。エントリの行は、フレームが最初の命令に着く前に中断が通るときのために置く行で、巻き戻しの手順は地点の行と同じに使う
- エントリの行の種類は、関数の名前だけで決める。EP の補助の関数 (`eml_lir::ep_helper` が真になる名前。[Core IR](core-ir.md) の「EP が作る補助の関数」) なら `Defers`、ほかは `Raises` である。2つの違いは、そのエントリでタスクの上限を起こすかだけで (「タスクの上限」)、巻き戻しの手順は種類を読まない。逆アセンブラも `Raises` と `Defers` を書き分けない
- 逆アセンブラは、手放すスロット、token のスロット、着地のスロットのどれかを持つ行を、地点の命令の後に `unwind [s3, s5*2] tokens [s6] land s4` の形で書く。所有の数が 1 なら `*` を書かない。token のスロットがなければ `tokens [..]` を書かない。どの命令が行を持つかは命令の種類で決まるので、空の行は書かない
- エントリの行は、スロットがあれば関数の見出しの行に `fn f (arity 3, frame 4) entry unwind [s0, s2]` の形で書く。命令の行には書かない
- 表の大きさは、地点ごとの所有している変数と生きている token の数の和である。命令の列には解放を書き出さない

### 巻き戻しの手順

中断を始める所は次の3つである。どれも、`pc`を始めた命令の次の位置にしてから巻き戻す。

- `prim yield_abort(ev, c)` (`Op::YieldAbort { ev, clause }`): `never` の節のエントリが呼ぶ。`Ctx::yield_abort` で yield の状態に宛先と節の本体を入れ、`ev` を宛先にして巻き戻す。命令は戻らないので、結果のスロットを持たない
- `exit n`: 下の「`exit`」
- `try_io` が捕まえる IO の失敗と、`try_panic` が捕まえる `Panic`: 下の「`IO` と `Panic` への中断」。VM は `io_failed` か `panicked` の節のエントリを呼ぶだけで、エントリの `yield_abort` が巻き戻す

巻き戻しは次の繰り返しである。宛先と着地の印の evidence は、語の値で比べる。

1. `pc`が`Finish`なら終わる。`exit`の中断なら、`Finish`の命令に進む (下の「`exit`」)。そうでなければ内部の誤り (`an abort reached the bottom of the task`) にする。`pc`が`ChildDone`なら内部の誤り (`an abort reached the boundary of a par child`) にする。子の中のhandlerは子の中に着地するためである
2. `pc` が `ApplyRest` なら、そのフレームが持つ残りの引数 (`rest_arguments`) をすべて `Heap::decref` で手放す。残りの引数はどれも一様な語なので、生の語は混ざらない
3. そうでなければ、`pc` で表の行を引く。行がなければ内部の誤り (`a frame stops outside an unwind point`) にする。`pc` が関数の最初の命令の位置なら、行はエントリの行で、フレームはまだ命令を実行していない。行のスロット (所有している引数) を手放して外す。タスクの上限の `ResourceLimit` を関数のエントリで起こしたときに、そのフレームがこうなる (「タスクの上限」)。行が着地のスロットを持ち、その語が宛先と同じなら、着地する。直前に外したフレームの見出しにある結果のスロットにダミーの物体を書き、`pc` から続けて、巻き戻しを終える。着地しないとき、行が着地のスロットを持てば、まずその evidence の状態を `Ctx::ev_take_state` で取り出して `Heap::decref` で手放す。それから、行のスロットをそれぞれ所有の数だけ `Heap::decref` で手放す。`Lin` の物体でも誤りにならず、`FileIn` はここで閉じる。最後に、行の token のスロットをそれぞれ `Heap::drop_token` で手放す。手放さないと token の箱が残り、検査モードの漏れの検査で見つかる
4. フレームを外す。見出しから戻り先と結果のスロットと呼び出し元の `frame_size` を読み、`base` を呼び出し元のものに戻し、`pc` を戻り先にする。1. に戻る

- 着地の印を持つ `apply` は一様な場所で、呼ばれる関数の一様な位置と合うので、着地した `apply` の結果はいつも `tobj` のダミーで足りる
- 中断を始めたフレームの行は、着地のスロットを持たない。始めた命令は `yield_abort`、extern、算術の専用の命令のどれかで、どれも着地の印を持たないためである。そのため、着地するのはいつも1つ以上のフレームを外した後で、結果のスロットは直前に外したフレームの見出しにある。VM はこれをデバッグビルドで確かめる
- 巻き戻しの間は安全点を置かず、`Ctx::poll` を呼ばない。仕事は外すフレームの数と手放す値の数で終わり、着地の後の `prompt$` の呼び出しで次の安全点に当たる
- 巻き戻しが終わる所 (`exit`の`Finish`、着地) はどれもタスクの上限の猶予を外す所で、そこで`landed`を呼ぶ (「タスクの上限」)
- 巻き戻しの間は物体を作らない。宛先は着地するフレームが所有し続けるので、手放した物体の番地が宛先と取り違えられることはない
- 巻き戻しは `evv` に触れない ([LIR](lir.md) の「`evv` の不変条件」)。外すフレームが持つ evidence、`return` の節のクロージャ、`mask` の包みが覚えた外側の `evv` は、そのフレームの所有のスロットなので表で手放す。パラメータ付き handler の状態は evidence の欄にあるので、着地せずに外す handle と `resume$` のフレームでは、手順の 3. で着地のスロットの evidence から取り出して手放す。状態は値なので退いた evidence にしか届かず、evidence を通る輪はない ([LIR](lir.md) の「evidence」)。ここで取り出すのは、状態を早く解放するためだけである。`prompt$` の状態 3 も同じように状態を取り出す。その handler の継続がほかに生き残っていても、再開は `resume$` で新しい evidence と状態を作るので、取り出した古い状態はもう読まれない
- `multi` の継続を再開した区間のフレームも、普通のフレームとして同じ表で片付ける。共有されたクロージャへの `apply` は捕獲を写すので、区間のフレームは自分の写しを持っている
- 巻き戻しの中で起きた誤り (検査モードのヒープの誤りと、上の内部の誤り) は、中断を始めた命令で起きた誤りとして報告する。始めた命令が `exit` なら、その位置を付ける ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」)
- 検査モードでは、外したフレームの数を `RunStats` の `unwound_frames` に数える。`ApplyRest` のフレームも数える ([スケジューラ](scheduler.md)の「`RunStats`」)

### 中断と実行時エラーの分担

- `never` の操作、`try_io` が捕まえる IO の失敗、`try_panic` が捕まえる `Panic`、`exit` は中断で、巻き戻しで後始末する。外すフレームの値を手放すので、検査モードの漏れの検査も通る
- `Async`のタスクの中の深さの上限の超過も中断で、`try_io`が捕まえる種類`ResourceLimit`のIOの失敗になる (「タスクの上限」)。タスクの外と`par`の子の中の深さの上限は、下のとおり実行時エラーのままである
- 捕まえる `try_panic` のない `Panic` (オーバーフロー、ゼロ除算、妥当でない UTF-8 のバイト列、範囲の外の位置、標準のストリームの2つ目の `open`、利用者の `panic`)、捕まえる `try_io` のない IO の失敗、どちらにも渡さない extern の誤り (書き出しの誤り)、ヒープの誤り、止めたこと (割り込み、タスクの外の深さの上限、確保量の上限) は実行時エラーで、巻き戻さずに評価全体を止める ([LIR](lir.md) の「実行時エラー」)。`eml run` はそのまま終わり、REPL は回復で後始末する (上の「追記」、[オブジェクトモデル](object-model.md) の「回復」)
- 中断の途中では安全点を通らないので、巻き戻しは割り込みや上限で止まらない。着地した後の安全点で止まれば、その実行時エラーになる

## extern の中断

### `IO` と `Panic` への中断

- extern の命令 (`Op::Extern`) か算術の専用の命令が `Fault` を返すと、VM は誤りの種類で届け先を決める
  - `Fault::panics` が真の誤り (算術の誤り、妥当でない UTF-8 のバイト列、範囲の外の位置、標準のストリームの2つ目の `open`。[オブジェクトモデル](object-model.md) の「extern」) のうち、`Pure` でない行のものを `Panic` に届ける。`Pure` の行は巻き戻しの地点を持たないので届けない。`Env.arg` と標準のストリームの `open` の行は `Effectful` だが、範囲の外の位置と2つ目の `open` は `Panic` である。操作は `panicked` で、引数は誤りの文言 (`Fault` の表示) の文字列である
  - `try_io` が捕まえる誤り ([標準ライブラリ](stdlib.md) の「`try_io`」) は、行の `purity` が `Effectful` のときだけ `IO` に届ける。操作は `io_failed` で、引数は `kind` のタグと文言の文字列である。`Effectful` でない行がこの `Fault` を返したら、実行時エラーにする。表にはそういう行はない
  - ほかの誤り (書き出しの誤り、ヒープの誤り、止めたこと) は、実行時エラー (`RunFault::Extern`) にする
- 届けるときは、`ctx.ev_find` でそのエフェクトの evidence を探す
  - なければ、ほかの extern の誤りと同じ実行時エラー (`RunFault::Extern`) にする。文言と位置の表示は、ほかの実行時エラーと同じである
  - あれば、引数の文字列を作り、`Ctx::ev_clause`で節のエントリを得て、`clause`の呼び出しと同じ形で`(ev, 引数…)`を渡して呼ぶ。見出しの結果のスロットは命令の行き先で、戻り先は命令の次の命令である。evidenceがないときは引数の文字列を作らない
- `fail_io kind s` の `Op::Extern` は、文字列 `s` を `Ctx::copy_string` で写して手放し、`Fault::Raised { kind, message }` を返す。`kind` は `IOErrorKind` のタグそのままである。届け先は、上の `try_io` が捕まえる誤りと同じく、行の `purity` が `Effectful` のとき `IO` で、evidence がなければ実行時エラー (`RunFault::Extern`) である。宛先には何も書かない
- `panic s` の `Op::Extern` は、`exit` と同じく VM が自分で実行する。`s` をそのまま `panicked` の引数にして、上と同じく `Panic` に届ける。evidence がなければ、`Ctx::copy_string` で `s` の中身を写して `s` を手放し、`RunFault::Panicked` の実行時エラーにする。表示は `panicked: {message}` で、位置は `panic` の呼び出しの位置である
- エントリは `never` の節のエントリなので、`yield_abort` で巻き戻しを始め、戻らない。誤りを返した命令のフレームはエントリの呼び出し元になり、その命令の地点の表の行で片付く。巻き戻しが `try_io` か `try_panic` の `prompt$` の前の `apply` に着地する (上の「巻き戻し」)。命令の行き先には何も書かない
- `Int` の算術の専用の命令も巻き戻しの地点なので、表の行を持つ。命令は誤りを命令の繰り返し (`run`) に返し、繰り返しの誤りの道が `#[cold]` の関数で `Panic` に届ける。命令の中で届けないのは、速い道の命令の列を変えないためである
- extern の命令の後には yield の確かめがない ([Core IR](core-ir.md) の「IO の extern」)。誤りを返した命令の後へは制御が戻らないので、確かめは要らない。囲む関数は `yields` でなくてもよく、`IO` か `Panic` だけを row に持つ関数の中の誤りも、同じ巻き戻しで `try_io` か `try_panic` に届く
- 節のエントリを呼んだ後に安全点を置かない。エントリは戻らないので、捕まえる誤りと同時に来た割り込み (Ctrl-C) は、着地の後の次の安全点で拾う
- 失敗した extern の引数は、[オブジェクトモデル](object-model.md) の「誤りのときの約束」のとおり、extern がすでに消費している
- `CodeBase` は、`Prelude.IO` と `Prelude.Panic` のエフェクトの番号を、エフェクトの名前の表 (`Index`) から引く。翻訳したプログラムでは、どちらもいつも表にある。手書きの IR で表になければ、いつも実行時エラーにする。`Machine` が入力を足すとき (REPL) は、エフェクトの番号の付け替えと同じく引き直す

### `exit`

- `exit n` の `Op::Extern` は、`n` を `Task` に覚え、`Ctx::exit_abort` で中断を始め、不死のダミーの物体を宛先にして巻き戻す。中断の宛先はそのダミーで、節と κ は `()` である。ダミーの物体はどの着地の印の evidence とも違うので、巻き戻しはエントリの関数のフレームも外して `Finish` まで届く。途中の handle のフレームの evidence と `return` の節は、そのフレームの表の行で手放し、handler の状態はその前に evidence から取り出して手放す (上の「巻き戻しの手順」)。extern の行き先には何も書かない
- `Finish` に着いたとき、`Task` が `exit` の終了コードを持っていれば、次の順に処理する。持っていないのに yield 中なら、`check_finished` の内部の誤りになる
  1. `yield_finish` で yield の状態をなしに戻す
  2. `evv` を空に戻す。中断の途中の `evv` には意味がない ([LIR](lir.md) の「`evv` の不変条件」) ので、ここで整える
  3. `Control::exit(n)` で、終わりの欄に終了コードを書く ([オブジェクトモデル](object-model.md) の「実行の制御」)。欄は run の始めに開いてあり、ほかに書く者はいないので、偽が返れば内部の誤り (`an exit after the end of the run`) にする
  4. その後は、[スケジューラ](scheduler.md)の「誤り、止めること、終わり」の `Finish` の手順 (書き出す、`check_finished`、検査モードの不変条件) のとおりである。エントリの結果は手放さない。巻き戻しは `Finish` のフレームの結果のスロットに何も書かないためである
- 結果は「終了コード `n` で終わった」である ([スケジューラ](scheduler.md)の「`RunStats`」の `Finished`)。`Finished.exit` は、実行の後に `Control::exit_code()` で終わりの欄から読む。`Task` の終了コードは巻き戻しの間の印で、結果には使わない。ネイティブのコードも同じ欄に書いて読むので、終了コードは実行系の型に置かない。`run_shown` で `exit` したときは、エントリの結果がないので `Ctx::copy_string` を呼ばず、表示する文字列はない
- 巻き戻しは安全点を通らないので、`exit` の中断が割り込みや上限で止まることはない (上の「中断と実行時エラーの分担」)

## タスクとスケジュール

- 方針を選ぶ`Sched`と実行の設定`RunConfig`は`eml_sched`の`config.rs`にあり、`Policy`と`Scheduler`は`eml_vm`の`sched.rs`に置く。`Sched`と`RunConfig`はどの実行系も受け取る実行のインタフェースなので共有の層に置き、スケジューラとworkerの表は、それを使う実行系がまだVMだけなので`eml_vm`に残す
- 方針は`Sched`の値で選ぶ。`Normal`、`Sequential` (既定)、`Seeded(seed)`の3つで、`Copy`である。`RunConfig::with_sched`で渡す。`eml run`と`eml repl`はいつも`Normal`で動き、CLIでほかの方針は選べない。`Sequential`と`Seeded`は、決定的なテストのための方針である。ライブラリの既定 (`Sched::default()`、`RunConfig::default()`、`Machine`) を`Sequential`にするのは、`RunStats`とベンチの数を時間に依らないものにするためである
- `Policy`は5つのメソッドを持つ。`tick`は安全点ごとに呼び、真なら切り替えを試みる (真を返すのは`Seeded`だけである)。`reload`は切り替えを試みた後に、次の切り替えまでの予算を詰め直す。`pick`は走れるタスクの列から次に動かす項を取り出す。`wake`は起こしたタスクを列に入れる。`for_worker(k)`はworker `k` (`k` ≥ 1) の`Scheduler`が使う方針を返す。worker 0はrunの方針をそのまま使い、`for_worker(0)`は呼ばない。`Seeded`は作ったときのseedを覚えていて、`Seeded::new(splitmix64(seed ^ k))`を返す。同じseedのrunで、どのworkerも同じ乱数の列を引かないためである。ほかの方針は自分の写しを返す。動くタスクの番号を書くのは`Scheduler::set_current`だけである
- ほかのタスクに切り替えるたびに、ほかのスレッドから受けた解放が溜まっていれば `Ctx::reclaim_if_due` で取り込む ([オブジェクトモデル](object-model.md) の「別のスレッドからの解放」)。溜まっていなければ、`RemoteSink` の2つの欄を読むだけで済む
- VMは、ほかのworkerのために値に印を付ける前にも`Ctx::reclaim_if_due`を呼ぶ。呼ぶのは、`par`と`compute`のforkの頭、`start`が登録表のlockを取る前、`Depot::publish`の中である。タスクを始めるだけのタスクや`try_send`を呼ぶだけのタスクは切り替わらないので、これらの呼び出しがなければ、そのworkerは渡した値の解放を取り込まないためである ([オブジェクトモデル](object-model.md)の「別のスレッドからの解放」)
- `Async`の仕事(タスクを始める仕事、再開する仕事、根のスコープを待つエントリの`Task`の起こし)は、どの方針でも走れるタスクの列の後ろに積む(FIFO)。方針の`wake`は通さない。`wake`を使うのは、joinで待つ`par`の親を起こすときと、`Seeded`が切り替えたタスクを列に戻すときである。seedの方針の`pick`は、ほかの切り替えと同じく列から乱数で選ぶ
- `Normal`は自分からは切り替えない。`tick`は定数の偽で、`reload`は何もしない。`pick`は列の先頭から取り、`wake`は後ろに入れる (FIFO)。タスクは`Async`の操作で待つか終わるまで走る
- runの表`Run` (`eml_vm`の`workers.rs`) は、1回のrunでworkerが共有するものを持つ。`run_scheduled`がrunごとに作り、`Scheduler`を捨てるときに一緒に捨てる。runをまたいで残るものはない。持つのは、workerごとの欄 (`Limits::workers`個)、動いているworkerの数`running`、送った子の知らせのうち終わりの知らせをまだ受け取っていない数`in_flight`、ほかのworkerに置いた子の数`placed`、ほかのworkerに置いた`compute`の仕事の数`placed_jobs`、次に置く`Async`のタスクの持ち主を決める数`next_place`と作ったworkerの数、空きのworkerの集まり`idle`、監視のスレッドの自己パイプ、runを終わらせる誤りの欄`fatal`である。欄は、lockの下の受け箱の状態 (知らせの列、起こされた印`woken`、眠っている印`parked`)、知らせがあることをlockなしで読む旗`has_notices`、条件変数、driverのwaker、別のlockの下の走れるタスクの列を持つ。ヒープの語を持つのは受け箱と走れるタスクの列の中だけで、`Run`はその語に触れずに運ぶ。`Ctx`は持たない。workerの番号は`Scheduler::index`で、止める語と欄の添字である
- `running`は、始めたworkerのうち`parked`が偽のものの数である。`parked`を替えるときに、その欄のlockの下で一緒に替える。runの始めは1で、worker 0は眠っていない。まだ始めていないworkerの欄は`running`に数えない。worker 0はworker `k`を作る前に、欄`k`のlockの下で`parked`を立てて`woken`を下ろしてから、`k`を`idle`に入れる。始めていない欄には`wake_all`の起こした印が溜まりうるためである。新しいworkerは眠って空いている形で始まり、`running`は変わらない。workerを起こす (`Run::wake`) ときは、欄のlockの下で`woken`を立て、眠っていれば`parked`を下ろして`running`に1を足す。lockを放してから条件変数で知らせ、driverのwakerがあれば鳴らす。`Run::wake_all`はすべての欄を起こす。知らせを送る (`Run::send`) ときは、欄のlockの下で知らせを積んで`has_notices`を立て、`wake`と同じく眠っていれば動いている形にする。lockを放してから相手の語に`Control::notice`で`NOTICE`を立て、相手が眠っていたときだけ条件変数とwakerで起こす。眠っていない相手は眠る前に欄のlockの下で受け箱を見るので、起こさなくても取りこぼさない。登録表のlockの下から送る知らせが、たいていはsyscallを伴わないためである。動いている相手は次の安全点で集める。lockが知らせの中身の公開のReleaseとAcquireになる。集める地点は、切り替えのたびに自分の欄の`has_notices`をAcquireで1回読み、立っていれば受け箱の知らせを取り出して処理する
- 知らせは8種類である。`Child`は`par`の右の子と`compute`の仕事を運び、`Joined`は右の子の値を運ぶ (「`par`のforkとjoin」)。`Place`、`Wake`、`Cancel`は`Async`のタスクのため、`Submit`、`CancelIo`、`Completion`はdriverの操作の記録のためのものである ([タスク](tasks.md)の「操作の記録」)。`Child(task)`はforkか`fork_job`がそのworkerに置いた右の子か仕事で、受けたworkerが自分のタスクの番号を振り、走れるタスクの列の後ろに入れる。`Joined { join, value }`は置いた右の子の値で、`join`は受けたworker (親のworker) のjoinの番号である。受けたworkerは節点に値を記録して親を起こし、受け取った後で`in_flight`から1を引く。`Place { cell, worker, closure }`は`start`が受けたworkerを持ち主にしたタスクで、`closure`は`start`がタスクの論理的なID `worker`に印を付けた閉包である。受けたworkerはタスクを始める仕事にして列の後ろに積む。`Wake(woken)`は受けたworkerが持ち主のタスクか待つ`Task`の起こしで、継続を持たない。受けたworkerは登録表のlockの下で`take_wake`を呼び、セルから継続を取り出して再開する仕事を列の後ろに積む。`Cancel(cell)`は受けたworkerが持ち主のタスクの取り消しで、受けたworkerが登録表のlockの下で待ちを外す。送る側は`Place`、`Wake`、`Cancel`をタスクの持ち主に送り、tokenの起こしなら待つ`Task`のworkerに送る。持ち主は`start`が1回だけ書いて変えないので、受けたworkerはいつもその宛先である。`Submit(op)`は、受けたworkerがhostの記録に持ち主が操作を置いたことで、受けたworkerが登録表のlockの下で取り出し、lockを放してから自分のdriverに出す。`CancelIo(op)`はその記録のdriverの操作の取り消しで、記録がまだdriverに出したままのときだけdriverに頼む。`Completion(op)`は、受けたworkerが持ち主の記録にhostが結果を置いたことで、受けたworkerが登録表のlockの下で結果を当てる。語を運ぶのは`Child`、`Joined`、`Place`だけで、ほかの知らせはセルの番号しか持たない。結果を置いた後の記録への`CancelIo`は、何もせずに捨てる。持ち主が送った区間の後に、driverの完了が先に届きうるからである。もう待っていないセルへの`Wake`と、結果のない記録への`Completion`は内部の誤りである。起こしの継続を取り出すのは持ち主の`take_wake`だけで、hostは待つタスクがいるときだけ`Completion`を送り、待つタスクは結果を受けるまで止まっているからである。送る側は、宛先が自分なら知らせにせず、起こしと始める仕事はその場で走らせる仕事にし、取り消しはmailに積み、操作は自分のdriverに出し、結果はその区間で当てる。そのため、1つのworkerの上では実行待ちの列の順とmailの順が、知らせのない場合と同じになる。落ちたハンドルとシグナルの項と、自分のタスクの取り消しはrunのmailに積み、runの表の欄は通らない ([タスク](tasks.md)の「セルと登録表」)
- 置く手順と待つ手順は、次の4つを保つ。I1: `running`は、始めたworkerのうち`parked`が偽のものの数に等しい。I2: 知らせが積まれているか`woken`が立っている欄は`parked`が偽である。積むことと起こすことは、どれも相手を動いている形にする。I3: `in_flight`は、右の子を運んだ`Child`のうち、対の`Joined`をまだ受け取っていないものの数に等しい。仕事を運んだ`Child`は数えない。仕事の終わりは`Joined`でなく、登録表の起こしとして出したタスクに届くためである。I4: `idle`は重なりを持たない。`k`が`idle`にあるのは、`k`が自分の受け箱が空なのを見て自分を入れ、その後まだ取り出されていないときである。置く側は、1回取り出すごとに`Child`を1つ送る。I1とI2から、`running`が0ならどのworkerも動いておらず、どの受け箱にも知らせがない。worker 0が仮想の時計を進めてよいのはこのときだけである。I3から、`in_flight`が0でworker 0の受け箱が空なら、届きうる`Joined`はもうないので、デッドロックの判定が正しい ([I/O](io.md)の「時計とdriver」)。置いた仕事はI1とI2が受け持つ。仕事が動いている間はそのworkerが`running`に数えられ、仕事を終えたworkerは、起こしを出したタスクの持ち主の受け箱に積んで相手を動いている形にしてから眠る ([スケジューラ](scheduler.md)の「`compute`の仕事」)。出したタスクがまだ待っていなければ、仕事のセルに待ち手がいないので起こしは送らない。そのタスクは自分のworkerで動いているか実行待ちにいるので、そのworkerは`running`のままで、タスクは後で`park`したときに仕事の終わりを見つける。`idle`のlock、`fatal`のlock、各欄のlockはどれも葉で、2つを同時に持つスレッドはない
- どの`Scheduler`もworker 1..N-1の状態`Workers` (`Started(n)`、`Denied`、`Peer`) を持つ。worker 0では、runの始めに`begin_run`がworkerを作るかを返し、`run_scheduled`がworkerを作った後で`Started(n)`か`Denied`を決める。worker 1..N-1はいつも`Peer`である。右の子と`Async`のタスクと`compute`の仕事をほかのworkerに置くのは`Started`と`Peer`の`Scheduler`だけである。workerを作るのは、`Limits::workers`が2以上で、監視のスレッドが動いていて、セッションに根がなく、読み込んだコードが根の基本操作 (`root_get`、`root_set`) を持たず、`Machine::with_driver`でdriverを渡していないrunだけである。渡したdriverのrunは時刻をそのdriverに聞くので、driverを持たないworkerは時刻を読めない ([I/O](io.md)の「時計と driver」)。コードの印は`load`のたびに足し、下ろさない。ほかのrunは`Denied`で、worker 0だけで動く。根を使うのはREPLのコードだけなので、REPLのセッションは1つのworkerで動く。`transfer_back`は物体を写さないので、成功したrunの後に、根がほかのworkerのヒープのページを指しうる。runの終わりにそのヒープを落とすので、根に触れる`Machine`にはworkerを作らせない
- workerを作るrunでは、worker 0が`main`の最初の命令の前にworker 1..N-1を一度に作り、runの終わりにjoinする。worker `k`のスレッドの名前は`eml-worker-k`で、スタックはworker 0と同じ8 MiBである。`eml_io::spawn_scoped_masked`で、SIGINTとSIGTERMを塞いで作る ([スケジューラ](scheduler.md)の「上限と割り込み」)。workerは眠って空いた形で始まる。命令をやり直すことはなく、`par`も`start`も`fork_job`もworkerを待たない。worker `k`のスレッドを作れなければ、それより後のworkerは作らず、作れたworkerだけを使う。タスクを置くのも作れたworkerだけで、worker 0は作れた数を、最初の命令の前にrunの表に書く。欄`k`は始めていない形に戻す。1つも作れなければ`Denied`にして、worker 0だけで続ける。`Finished.workers`は作ったworkerの数で、worker 0は数えない。`Finished.placed`はほかのworkerに置いた右の子の数で、どのworkerのforkも数える (「fork」)。`Finished.placed_tasks`は、持ち主を`start`を実行したworkerと違うworkerにした`Async`のタスクの数で、登録表のlockの下で両方のモードで数える ([タスク](tasks.md)の「`Async` のタスク」)。`Finished.placed_jobs`はほかのworkerに置いた`compute`の仕事の数で、どのworkerの`fork_job`も数える ([スケジューラ](scheduler.md)の「`compute` の仕事」)。`placed`は仕事を数えない
- worker `k` (`k` ≥ 1)は、自分のスレッドで`Ctx::for_worker`を呼んで`Ctx`を作り、自分の`Scheduler` (`Scheduler::worker`)を作る。方針は`Policy::for_worker(k)`で、監視のスレッドは持たない。driverは、本物の時計のrunで最初に要るときに自分のスレッドで作る ([I/O](io.md)の「時計とdriver」)。登録表はrunのものを共有する。worker 1..N-1も置かれた`Async`のタスクを動かし、集める地点で受け箱の知らせとrunのmailを処理する ([I/O](io.md)の「時計とdriver」)。眠った形で始め、起こされたら実行の繰り返し (`vm::work`)に入る。繰り返しは、動くタスクのない`Task`から切り替えを始める。その`Task`はスタックも語も持たず、表の`ENTRY`の欄に退避したまま二度と動かさないので、worker 1..N-1は`ENTRY`の番号をどのタスクにも振らない。走れるタスクがなければ、ほかのworkerと同じく`Ctx::reclaim_if_due`の後で空きの待ちに入る。空きの待ちでは、受け箱に知らせがあるか`woken`が立っていれば`woken`を下ろしてすぐ戻る。そうでなければ`idle`に入り、欄のlockの下でもう一度確かめてから、`parked`を立てて`running`から1を引く。引く前が1ならworker 0を起こす。ほかのworkerが動く間、worker 0は仮想の時計を進めずに条件変数で待つので、最後のworkerが眠ったことを知らせる必要がある。driverを持つworkerはdriverの`wait`で眠り、持たないworkerは条件変数で眠る。`wait`の期限は自分の区画のいちばん早い期限で、なければ`u64::MAX`である。仮想の時計のrunのworker 1..N-1はdriverを持たないので、時計を進めるworker 0が、期限の来た区画の持ち主を起こす ([I/O](io.md)の「時計とdriver」)。期限は最後の集める地点が登録表から読んだもので、空きの待ちでは登録表のlockを取らない。`par`だけのrunの空きの待ちにlockを足さないためである。区画に項を足すのはその持ち主だけで、足した後は眠る前に必ず集める地点を通るので、読んだ期限より早い項はない。ほかのworkerの取り消しが項を外すと区画の期限は遅くなりうるが、そのときは早く起きて集め直すだけである。本物の時計のrunで、期限があってdriverをまだ持たなければ、眠った形にする前にdriverを作る。wakerを先に置くので、眠った後の起こしを取りこぼさない。`wait`から戻ったら、起こされていなければ自分で`parked`を下ろして`running`に1を足す。起こされるか時間が来たら`idle`から外れて戻り、止める語を読んでから集める地点で受け箱の知らせを取る。置かれた右の子は`Finish`に着かないので、繰り返しが戻るのはrunを止める誤りのときだけである
- どのworkerも、眠る直前に欄のlockの下で自分の語を読み、止めるビットか`END`が立っていれば眠らずに戻る。呼ぶ側はそのまま止める語を読んで止まる。自己パイプのある監視のスレッドは鳴るまで眠るので、自分の確保で`MEMORY`を立てたworkerがその後に眠ると、ビットに気づく道がないためである。workerを起こす者は次のとおりである。runの中で`END`を立てる書き手 (worker 0の`Control::end_run`、worker `k`の致命的な誤り) は、監視のスレッドに頼らず、自分で`Run::wake_all`を呼ぶ。確保量の上限の`MEMORY`は立てたworkerが起こさず、立てたworker自身が次の安全点か眠る直前に読んで止まる。worker 0ならrunを終えて`END`と`wake_all`に進み、worker `k`なら抜けるときに`wake_all`を呼ぶので、眠っているほかのworkerにも届く。runの外の書き手 (シグナルのハンドラ、RustのAPIから呼ぶ`Control::interrupt`など) はworkerを起こさない。眠るworkerに届けるのは監視のスレッドで、自己パイプを持つ監視のスレッドには書き手が自己パイプを鳴らして知らせる (下の自己パイプの項)
- runの終わりを決めるのは、worker 0の実行の繰り返しか、worker `k`の致命的な誤りか、worker `k`に置いたタスクの`exit`である。worker 0とworker `k`は、runを終わらせる誤りをrunの表の`fatal`に書き、先に書かれていれば捨てる。worker 0は`vm::run`が誤りで戻ると、静かな止まりでなければ、`end_run`の前にその誤りを同じ規則で書き (`Run::record`)、workerを作っていれば`Control::end_run`ですべての語に`END`を立て、`Run::wake_all`ですべてのworkerを起こす。worker `k`は止めるビットか`END`を見たら、何も書かずにほかのworkerも起こし、持つタスクを巻き戻さずに捨てて抜け、`Ctx`をworker 0に返す。止めるビットと`END`を見るのは安全点と空きの待ちだけで、集める地点の途中では見ないので、抜けるworkerはlockの外で行う破棄も終えている。抜ける前に受け箱を最後に1回見て、自分が走らせるはずの知らせ (`Child`、`Place`、継続を取り出せる`Wake`) が残っていれば、`Ctx`と一緒に返す`left`を立てる ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」)。静かでない誤りは、ヒープの誤りと内部の誤りも含めて、`fatal`に書いて`end_run`を呼んでから、同じく起こして抜ける ([スケジューラ](scheduler.md)の「子の誤り」)。抜けるときは、眠っていなければ眠った形にして`running`から引き、`idle`から外す。worker 0はすべてのworkerをjoinしてから`Control::clear_end`を呼ぶ。`fatal`の誤りは、worker 0の成功や静かな結果に優先する。`exit`の`Stopped(Ended)`にも優先するので、そのrunは捨てたrunでなく誤りで終わる。worker 0の結果がすでに持つ静かでない誤り (worker 0が書いた誤りや、`vm::run`より前に返った誤り) は、欄より先に選び、分けたrunの2回目の`settle`でも残る。worker 1..N-1が終わりの欄 (`Control::end`) に書くのは、置いたタスクの底に着いた`exit`だけである ([タスク](tasks.md)の「終わり」)。返ってきた`Ctx`は`Machine`が持ち、成功したrunでは終わりの検査の後に落とし、回復するrunでは回復の後に落とす ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」、[VM](vm.md)の「追記」)
- worker `k`の本体は、`Ctx`を作るところから`catch_unwind`の中で動く。panicしたら、`Ctx`をworker 0に返し、`fatal`に内部の誤り`a worker thread panicked`を書き、`end_run`と`wake_all`を行ってから抜ける。分かれたrunのメインのworkerも同じである。メインのworkerの繰り返しがpanicしたら、`Park`は巻き戻しの間に落とさず、自分の`catch_unwind`の下で落として最初のpanicを残す
- worker 0は、worker 1..N-1を作るところから、joinの後にdriverを静止させるところまでを`catch_unwind`の中で動かす。joinした出口を受け取るところも、自分の`catch_unwind`の中で動かす。そこでpanicしたら、`END`を立ててすべてのworkerを起こし、すべてのworkerをjoinし、`Scheduler`とdriverを静止させずに、ほかの何よりも先に落とす。driverの`Drop`は、記憶を貸した操作を待つか止める。どの道でも`Scheduler`とdriverは`catch_unwind`の中で落とし、そこでのpanicはworkerのpanicと同じく記録する。そのため、作ったworkerがあるときにworker 0のpanicがjoinや`thread::scope`を越えることはなく、runのすべてのworkerがjoinする前に`Ctx`を落とすこともない。その区間より前のworker 0のpanicは、workerを作る前に起きる。分かれたrunでは、それはworker 0のjoinを通って`Machine`のスレッドに届く
- `Machine`はpanicしたworkerの`Ctx`もほかのworkerの`Ctx`と一緒に持ち、最初に記録したpanicを自分のスレッドで`resume_unwind`で起こし直す。runの終わりもpanicしたときは、ヒープを巻き戻しの間に落とさずに`Machine`が持ち、driverの後で落とす。起こし直すのは最初のpanicである。`entry_body`が捕まえる区間の外で起きて`Machine::run`まで届いたpanicも、runのすべてのスレッドがjoinした後なので、同じく起こし直す。panicしたworkerのものも含めてどのworkerのヒープも、ほかのrunの後と同じく`Machine`を落とすときに落ち、破棄処理を呼ぶ。巻き戻しの後もヒープは落とせるためである ([オブジェクトモデル](object-model.md)の「`unsafe` の核」のT7)。呼び手はたいていpanicの巻き戻しの間に`Machine`を落とすので、そのとき破棄処理がpanicすると処理系が止まる。その後の`Machine`は、runのタスクとセルが途中のまま残っているので、`load`、`run`、`close`でpanicする。panicは誤りを返す代わりに巻き戻すので、捕まえた呼び手は`Machine`を持ったままだからである
- 監視のスレッドは`Scheduler`が持ち、`eml_vm`の`monitor.rs`に置く。1 runに高々1本である。眠るdriverのrun (`Clock::Real`のrunと、`with_driver`でdriverを渡したrun) と、`Limits::workers`が2以上のrunは、方針によらず、runの始め (`Scheduler::begin_run`。最初の命令の前) に始める。`begin_run`は、その前にdriverのwakerを自分の欄に置く。ほかのrun (`Clock::Virtual`でworkerが1つのrun) はスレッドを作らない。始めるのはrunに1回だけで、始められなかったときも試し直さない。`Scheduler`を捨てるとき (runの終わり。成功でも誤りでも) に、`Control::set_watched(0)`を呼び、`Control::take_pending`で保留のシグナルを捨て、スレッドを止めて終わるまで待つ。最後の集める地点の後に保留になったシグナルは、runが終わることで消費する。REPLでは入力ごとに高々1本で、入力の間には残らない。スレッドが持つのは`Arc<Control>`、mailを持つ`Arc<Shared>` (登録表のlockは取らない)、`Arc<Run>`、止める旗を持つ共有の欄だけで、ヒープの語も`Ctx`も持たない
- 監視のスレッドの役目は2つある。1つ目はシグナルの中継で、起きるたびに`Control::claim_signals`でまだ中継していない保留のシグナルを取り、あればrunのmailに項を積んでから、すべてのworkerの語に`Control::notice`で`NOTICE`を立てる。シグナルの項はworker 0..N-1のどれが処理してもよいので、最初に集めたworkerが届ける。分かれたrunのメインのworkerは取り出さない (「メインのworker」)。中継済みの印があるので、1回の保留に項は1つだけである。2つ目は起こすことで、項を積んだときと、止める語にビットが立っているときは、`Run::wake_all`ですべてのworkerを起こす。眠っているworkerに止める語を読ませるためで、runの外で止めるビットを立てる側 (シグナルのハンドラ、`Control::interrupt`など) はworkerを起こさない (上の起こす者の項)。
- 自己パイプ (`Doorbell`、`eml_sched`の`doorbell.rs`) は`Machine`ごとに1つで、`RunConfig::with_doorbell`か`Machine::with_doorbell`で渡す。プロセスに1つのstaticにはしない。1つのプロセスで動く`cargo test`の中で、監視のスレッドどうしが起こしを取り合わないためである。unixでは`O_NONBLOCK`と`FD_CLOEXEC`を付けたパイプで、鳴らすことは1バイトの`write`で、`errno`を元に戻す。Windowsでは旗とcondvarである。監視のスレッドは自己パイプを待ち、起きたらたまったバイトを読み切るので、何度鳴っても1回の起床にまとまる。前のrunが残したバイトは、空振りの起床を1回起こすだけである。自己パイプを渡したrunで監視のスレッドが動けば、そのスレッドは自己パイプで眠り、VMは空きの待ちを切らない ([I/O](io.md)の「時計とdriver」)。`Clock::Real`のrun、`with_driver`でdriverを渡したrun、`Limits::workers`が2以上のrunは、runの始めからそうなる。そのため、自己パイプを渡したrunでrunの外から止める語を立てる者 (`Control::interrupt`など) は、時計によらず、続けて自己パイプも鳴らす。鳴らさないと、監視のスレッドは鳴るまで眠ったままなので、眠るworkerに止める語が届かない。シグナルのハンドラはこの手順を守る
- 監視の刻みは10 msで、自己パイプのない監視のスレッドだけが使う。そのスレッドは、方針によらず刻みごとに起き、保留のシグナルと止めるビットを見に行く。シグナルのハンドラは誰も起こせないからで、止まるまでの遅れは刻み1つとOSの遅れまでである。自己パイプのある監視のスレッドは鳴るまで眠る。鳴らすのは、シグナルのハンドラ、GUIの閉じる要求、監視のスレッドを止める側である。自己パイプのある監視のスレッドは、止めるビットのために刻む必要がない。`MEMORY`は動いているworkerが立て、そのworkerが安全点で読んでrunを終え、終えるworkerがすべてのworkerを起こすからである。そのため、`Signal.wait`で待つだけのプログラムはCPUを起こし続けない。スレッドの名前は`eml-monitor`、スタックは64 KiBである。スレッドを始められなければ、監視なしで続ける。そのときの振る舞いはFIFOの逐次と同じで、報告はしない。そうしたrunの空きの待ちは10 msで切る ([I/O](io.md)の「時計とdriver」)
- `Sequential`は自分からは切り替えない。`tick`は定数の偽なので、安全点に分岐が残らない。`pick`は列の先頭から取り、`wake`は先頭に入れる
- `Seeded`は、seedから始めるsplitmix64の擬似乱数を使う。予算は`1 + 乱数 % 16`の安全点である。`tick`は予算を1つ減らし、0になったら真を返す。予算は切り替えを試みたときにだけ詰め直すので、yieldの途中で切り替えなかったときは、次の安全点でまた真を返す。`pick`は`乱数 % 列の長さ`番目を取り、`wake`は列の後ろに入れる
- `Scheduler<P: Policy>`は、タスクの表、動いているタスクの番号、joinの節点の表、方針、方針が始めた切り替えの数、エントリのタスクのworker ID、runの表`Arc<Run>`、workerの番号、worker 1..N-1の状態、driverを持つ。動いているタスクはVMの繰り返しが持ち、表のその欄は空である。切り替えでは、動いていたタスクと次のタスクを入れ替える。`Machine`が実行ごとに作り、`vm::run`が戻ると捨てる。`Scheduler`、`Task`、joinの節点の`Drop`はヒープに触れない。持つ語は数えた参照で、VMのコードが1回入れて1回出す。誤りで止まった実行では、触れずに捨てる
- 走れるタスクの列はrunの表のworkerごとの欄`Slot.ready`にあり、受け箱とは別のmutexの下にある。項は、このworkerの表にあるVMの`Task`の番号(`Ready::Task`。`par`の右の子、`Seeded`が切り替えたタスク、joinで待つ親、根のスコープを待つエントリの`Task`)か、フレームを持たない`Async`の仕事(`Ready::Entry`。始める仕事と再開する仕事で、セルの番号、タスクのID、種類、語を1つ持つ)である。列は1本で、方針の`pick`と`wake`はこの列に対して働く。列に触れるのは、runの表の積む、取る、残すの操作だけである。列のlockを持つ間はほかのlockを取らず、登録表にも触れない。持ち主は`pick`で取った`Entry`からエントリの`Task`を作って入る
- タスクを切り替えるのは、`Seeded`が安全点で強いる切り替えと、`par`の親がjoinで右の子を待つときと、右の子が終わったときと、`compute`の仕事が終わったときと、エントリの`Task`が根のスコープを待つときと、`Async`のエントリの`Task`が終わったときである([タスク](tasks.md)の「`Async`のタスク」)。切り替えは`Ctx::switch_task(次のevv, 次のworker, 次のdepth_offset)`の1回で行い、RCに触れない([オブジェクトモデル](object-model.md)の「タスクの切り替え」)
- 方針は `Scheduler` の型の引数である。`Machine` は `Sched` の値で、方針ごとの `vm::run` の写しを選ぶ。逐次の写しは方針を確かめる命令を持たないので、方針のない繰り返しと同じ仕事で動く。写しごとの補助の関数の置き方は「置き場所」にある
- 安全点では、`Ctx::poll`の後で`tick`を呼ぶ。`tick`が真で、`Ctx::yielding()`が0なら切り替えを試みる。yieldの途中では切り替えない。yieldの途中の状態は`Ctx`が1つだけ持つためである。切り替えを試みると、走れるタスクがあればそれに切り替え、どちらでも予算を詰め直す。走れるタスクがなければ切り替える先がないので、切り替えずに戻る。切り替えたタスクは、`wake`で列に入れる
- 安全点の`poll`は、続ける、切り替えずに集める、深さが今の上限を超えた、の3通りを返す。`Stop::Notice`は、yieldの途中ではビットを立てたままにして続け、次のyieldのない安全点で拾う。そうでなければ`take_notice`で`NOTICE`を下ろしてから`Ctx::poll`をもう一度呼ぶ。2回の`poll`の間に命令がないので、深さは同じで、深さの上限の確認は正確である。間に立った`INTERRUPT`、`TERMINATE`、`MEMORY`は、2回目の`poll`が返すので、集めることより先に勝つ。何も返らないか、間にまた立った`Notice`が返れば、集める地点を走らせて同じタスクを続ける。別の止める理由が返れば誤りとする。`NOTICE`では切り替えない。集める地点が起こしたタスクは、ほかの仕事と同じく走れるタスクの列の後ろに入る。空きのループでは、`wait`の後の`poll`が`NOTICE`を下ろし、続く集める地点が知らせを集める
- 集める地点はどの worker でも同じ形で、最初に `take_notice` で `NOTICE` を下ろしてから受け箱と mail を見る。mail のシグナルの項は、最初に集めた worker が登録表の lock の下でそのシグナルを届け、lock を放してから `Control::settle` で保留から下ろす。届けるときは、種類ごとに、そのシグナルを待つタスクをすべて待ち始めた順に `Woke` で起こし、待ち手の列を空にする。起こしたタスクの持ち主が自分なら再開する仕事を列の後ろに積み、ほかの worker なら `Wake` の知らせでその持ち主へ送る。待つタスクのいない種類は、聞く者のいなかったシグナルになる。満ちた予定の仮想のシグナルも同じに届ける ([タスク](tasks.md)の「時間の待ち」)。集める地点の後に聞く者のいなかったシグナルがあれば、そのビットをすべての worker の止める語に立て (`Control::interrupt` か `Control::terminate`)、`Stop::Interrupted` か `Stop::Terminated` で run を止める。両方なら `Interrupted` である。位置の規則は、空きのループが `INTERRUPT` で止めるときと同じである。`main` の `Finish` は mail だけを処理するので、そこで届けたシグナルは終わった run を失敗させない
- 速い道は`Ctx::poll`が`Ok(())`を返す分岐だけである。残りの扱いは、`#[cold]`と`#[inline(never)]`を付けた関数に置く
- `Finished.preemptions`は、`Seeded`の`tick`が安全点で始めた切り替えの数で、`Normal`と`Sequential`では0である。切り替える先がなかった試みは数えない。joinで待つ切り替えと、子が終わったときの切り替えは数えない。方針の切り替えだけを数えるのは、seedの方針で切り替えが起きたことをテストで確かめるためである
- `Sched`と方針の型は`Send`で、`Sched`は`Sync`でもある。`Sched`のこの性質は、`crates/eml_sched/tests/config.rs`が型のassertで確かめる。`Scheduler`はdriverを持つので`Send`でない ([I/O](io.md)の「時計と driver」)

### メインのworker

分かれたrun (`Seat::Separate`。`execute`か、`with_seat(Seat::Separate)`の`Machine`) は、`Limits::workers`より1つ多いworkerを持つ。増えるのはメインのworkerで、欄`N`にあり、`Machine`を持つスレッドで動く。

- メインのworkerの欄はrunの始めから眠った形である。`Machine`を持つスレッドは、worker 0を作る前に自分の`Ctx` (`Ctx::for_worker(.., N)`) を作り、worker 0を作った後にメインのworkerとして動く。検査モードでは`Ctx`を作るときにページを1枚取って確保量に数えるので、worker 0の後に作ると、その課金とプログラムの確保の前後がスレッドの速さで決まる。決定的な方針では確保量の上限に当たる安全点が確保量だけで決まるためである (「タスクとスケジュール」)。この`Ctx`にもコードの塊を付ける。付けるのは`Arc`を1つ持つだけで何も確保しないので、課金の順は変わらない。worker 1..N-1は今もworker 0が始めた後に自分のスレッドで`Ctx`を作るので、N > 1ではその安全点はスケジュールにもよる
- 空きの集まり`idle`には入らず、`next_owner`も`pop_idle`も選ばない。本物の時計では、worker 1..N-1と同じく最初に要るときに自分のI/Oのdriverを作る。仮想の時計ではworker 0がそのI/Oのhostである
- runの全体の務めは持たない。時計、デッドロックの判定、`END`、監視のスレッドはworker 0に残る
- 待つときは、`idle`を使わずにworker 1..N-1の手順で眠る。欄のlockの下で`parked`を立てて`running`から引き、最後に眠ったworkerならworker 0を起こす。眠る道は替えられる`Park`である (「メインのworkerの待ち」)
- 戻る前に、worker 1..N-1と同じく自分のdriverを自分のスレッドで静止させて落とす
- 固定したタスク ([タスク](tasks.md)の「`Async`のタスク」) はここで、`Park`を通してだけ動く。メインのworkerの繰り返しは`Park::wait`を呼び、タスクは`Pending::run`の中で動く。`Park`が呼ぶときと、`wait`が戻った後にメインのworkerが`Park`の代わりに呼ぶときである。最初の待ちの前には何も動かさないので、どの固定したタスクが動く前にも`Park`が制御を受け取る。`run`の中の`drive`は受け箱の知らせを取り、実行待ちの列が空になるまでタスクを動かす。VMは列が空になった地点で内部の印`HOST_IDLE`によって実行の繰り返しを抜けるので、メインのworkerが待つ間、VMの状態はRustのスタックに残らない。`END`、`INTERRUPT`、`TERMINATE`、`MEMORY`では、worker 1..N-1と同じく何も書かずに抜ける。動いている固定したタスクは、次の安全点で止める語を読む
- 本物の時計では、自分の区画に期限があれば待つ前に自分のdriverを作る。既定の`Park`は、driverがあればdriverで期限まで待つ。driverの待ちの始めに、自分のタスクが落としたハンドルを閉じる
- 監視のスレッドが中継したシグナルをmailから取り出さない。届けるのはworker 0..N-1である。シグナルを届けることはrunの全体の務めで、すぐに戻らないメインのworkerの待ちがそれを遅らせてはならないためである。そのため、workerが1つのrun (`--workers 1`) では、固定したタスクが待つシグナルも、worker 0が集めたときにだけ届く。worker 0が標準入力の読みのような同期の呼び出しで止まっている間はシグナルは届かず、2回目のシグナルはハンドラの規則でプログラムを終わらせる ([スケジューラ](scheduler.md)の「上限と割り込み」)
- 合わせたrun (`eml repl`と`Machine`の既定の`Seat::Merged`) では、worker 0がメインのworkerを兼ね、ここに書いたことは当てはまらない

### メインのworkerの待ち

メインのworkerは`Park` (`eml_sched::park::Park`) を通して待つ。`Park`が替えるのはメインのworkerの眠る道だけである。時計、デッドロックの判定、`END`、監視のスレッド、ほかのworkerのI/Oのhostはworker 0に残る。そのため、すぐに戻らない`Park`も、wakerが鳴ったときに`run`を呼ぶか戻るなら、遅らせるのは固定したタスクとrunの最後の終わりだけである ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」)。wakerが鳴った後にどちらもしない`Park`の下では、メインのworkerが`running`に数えられたままになるので、仮想の時計とデッドロックの判定も止まる。`RunConfig::with_main_park`と`Machine::with_main_park`は`ParkFactory` (`Arc<dyn Fn() -> Box<dyn Park> + Send + Sync>`) を受け取る。分かれたrunは、worker 0を作る前に`Machine`を持つスレッドでこれを1回呼び、runの後にそのスレッドで`Park`を落とす。渡さなければ`DefaultPark`を使う。合わせたrunは`Park`を使わない。

- `Park::wait(timeout, pending)`は、`Park`のwakerが鳴るか、`timeout`が過ぎるか、`run`が`Stopping`を返すまで止まり、その間に`pending.run()`を呼んでよい。それより早く、何も変わらずに戻る`Park`はすぐにまた呼ばれ、メインのスレッドを回し続ける。`timeout`は、仮想の時計と、driverを持たない本物の時計では`None`である。仮想の時計では、期限の来たタイマーのためにworker 0がメインのworkerを起こす。driverを持つ本物の時計では、メインのworkerの区画のいちばん早い期限までの残りで、期限がなければ`None`である。ただし、driverにOSの源がなく保留の操作があれば、多くても10 ms (`MAIN_POLL_CAP`) である (下の`Pending::default_wait`の項)
- メインのworkerを起こすときは、どれも`Slot::ring`を通る。`Slot::ring`は欄の条件変数、driverのwaker、`Park`のwaker (`Park::waker`。runごとに、メインのworkerが繰り返しを始める前に1回だけ置く) を鳴らす。`Run::wake`と`Run::send`は欄のlockを放してから呼ぶ。`wait`を始める前に鳴っても失われない。wakerが鳴った印を残し、その`wait`は戻るか`run`を呼ぶ
- `Pending::run`は`Progress`を返す。`Wait(timeout)`、`Stopping`、`Busy`のどれかである。動かすのは、眠った待ちから呼ばれたときだけである。そのときはメインのworkerを起きた形にし、走れるものがなくなるまで`drive`を動かし、メインのworkerをまた眠らせて、計算し直した期限とともに`Wait`を返す。待ちの外からも`run`の中からも、呼ばれれば`Busy`を返して何も動かさない。メインのworkerが止めるビットか`END`を読むか、タスクが誤りで止めれば`run`は`Stopping`を返し、同じ待ちの中の後の呼び出しにもまた`Stopping`を返す。`Stopping`の後は、`Park`は戻らなければならない。呼び続ける`Park`は、64回目の呼び出しでdebugの確かめに落ちる (`Park::wait ignored Progress::Stopping`)。releaseのビルドでは、runの最後の終わりを遅らせるだけである
- `Pending::default_wait`は既定の眠る道である。driverを持てば期限までdriverで待ち、戻ったらメインのworkerは起きた形になる。完了と期限の来たタイマーは次の集める地点が拾うためである。driverを持たなければ、起こされるまで欄の条件変数で待つ。`Park`が`default_wait`を呼ぶのは1回の`wait`で多くても1回で、呼んだ後は`wait`から戻る。`DefaultPark`はこれを呼んで戻るだけで、積まれた仕事はその後にメインのworkerが代わりに動かす。`Park`はメインのworkerのI/Oのdriverでも待たなければならない。`DefaultPark`は`default_wait`でそうする。ほかの道で待つ`Park`は`Pending::io()`を使う。これはメインのworkerのdriverが待つOSの源 (unixでは`PollSource::Fd`、epollかkqueueのfd) を返す。仮想の時計、Windows、メインのworkerがdriverを作る前は`None`なので、`Park`は待ちのたびに読み直す。fdはdriverのものである。`Park`がそれを見張るのは1回の`wait`の間だけで、`wait`から戻る前に見張りをやめ、閉じることはない。`Park`は源を自分の待ちに加え、源が読めるようになったら`run`を呼ぶ。メインのworkerがdriverを持つ間に`Park`から呼ばれた`run`は、始めに1回、待たずにdriverに問い (期限が今以前の`wait`)、続く集める地点が完了を拾う。源に残った起こしもここで取る。メインのworkerを起こすとdriverのwakerも鳴るので、取らなければ源は読めるままになり、`Park`は`run`を呼び続ける。源がなく、driverに保留の操作があれば、`timeout`と`Wait`の長さは多くても10 ms (`MAIN_POLL_CAP`) である。そのため、期限が過ぎたら`run`を呼ぶ`Park`の下でも、固定したタスクのI/Oは終わる
- 仕事がもう積まれているときに始まる待ち (最初の待ちの前に置かれたタスクなど) は、メインのworkerを眠らせず、メインのworkerが先に`Park`を鳴らすので、その`wait`はすぐに戻るか`run`を呼ぶ。仕事が積まれている間、メインのworkerは`running`に数えたままなので、固定した仕事が積まれたままworker 0が判定することはない
- `wait`が戻った後、メインのworkerが起こされたか、知らせがあるか、もう眠った形でないか、止める語を読んだか、本物の時計で自分の区画の期限を過ぎていれば、メインのworkerは`Pending::run`と同じ規則 (状態、続く`Stopping`、待ちの後に返す誤り) で`Park`の代わりに仕事を動かす。本物の時計では、メインのworkerを自分の期限で起こすものはほかにないので、`Park`が`run`を呼んでいなくてもタイマーを拾う。どれもなければ`Park`はもう一度呼ばれ、メインのworkerは眠った形のままなので、どの数も変わらない。driverの完了はこの理由に含まない。戻るだけの`Park`の下では、メインのworkerが自分のI/Oを拾うのは、欄が鳴ったときか自分の区画の期限を過ぎたときだけである。`Pending::io`と10 msの上限は、源で待ち、源が読めるようになるか`timeout`が過ぎたら自分で`run`を呼ぶ`Park`のためにある
- `Park`は、runの外の待ちを抱えていることを`Pending::set_holds(bool)`で知らせる。待ちの中なら`run`の前でも後でもいつ呼んでもよく、値はすぐに`Run.holds`にReleaseで書く (swap)。`Run.holds`は偽で始まる。ここで書いた真は、メインのworkerの次の眠り (続く`run`の終わりか、次の待ち) の後のどの判定も読む。worker 0が判定するのは`running`が0だと読んだ後だけで、次の眠りの引き算かそのrelease sequenceの後の書き込みから読む読みは、プログラムの順でその引き算より前にあるこの書き込みより後に起きるためである。その眠りより前の判定は見逃しうる。そのため、`Park`はタスクを動かさせる前、つまり`run`を呼ぶ前か`wait`から戻る前に`set_holds(true)`を立て、何も始まらなければ後で下ろす。タスクが始めるrunの外の待ち (窓やモーダルなループ) は、そのタスクが動いた後のメインのworkerの眠りで判定を止める。値が真から偽になったらworker 0を起こすので、先に立てても害はない。worker 0は`idle_wait`の2つのデッドロックの判定で、`running`の後にAcquireでこれを読む。2つの判定は、期限も保留の操作も送った子もないときと、driverが何も進まないと答えたときである。真の間、worker 0は`Deadlock`を返さない。1つ目の判定では下の待ち (本物の時計では自分のdriver) に進み、2つ目の判定では自分の欄の条件変数で眠る
- `Pending::poke(gate)`は`Std.Gui.poke_raw`と同じく、ゲートのセルの旗を立てるか、待つタスクを`Woke`で起こす。`Pending::release_gate(gate)`はゲートを登録表から放す。どちらも`Park`のための入口で、使うのはGUIの`Park`である ([ネイティブの実行系](native.md)の「GUIのPark」)。誤りはrunの誤りになり、続く`run`は`Stopping`を返す
- `Park::wait`が返した誤りはrunを止める。`Pending::default_wait`の誤りはdriverのもので、ほかのworkerと同じく`RunFault::Driver` (`the I/O driver failed: {e}`) で止め、続く`run`は`Stopping`を返す。ほかの誤りは`Park`自身のもので、実行時エラー`RunFault::Park` (`the main worker's park failed: {e}`) で止める。`eml run`では、GUIの`Park`のネイティブのループの誤りである。`Park`は`Pending`を通してだけVMに入るので、`is_broken`は偽である

## `par` の fork と join

`par` (LIRの`Call::Par`) は、左の子を親のタスクのスタックの上で、右の子を新しいタスクで動かす。右の子は、空いているworkerがあればそのworkerに置き、なければ親と同じworkerで動く。`par`の意味は [マルチコア対応の設計](../future/multicore.md) の「`par`の意味」にある。ここではVMの側の手順を定める。

### 命令と境目のフレーム

- `Par { dst, at }`: `operands[at..]`は [左の子のスロット, 右の子のスロット, 組の構築子のタグ] である。組の構築子は2つの`tobj`の欄を持つ`tuple_layout(2)`の`TUPLE`なので、欄の位置は引かずに0と1に書く。`par`は末尾の呼び出しにならず、巻き戻しの地点でもない (「巻き戻しの表」)。位置があれば`locations`に載せる
- 子の境目は、2つのスロットのフレームである。slot 0 が子の結果、slot 1 が join の番号 (生の語) である。左の子の境目は親のスタックに積み、見出しの戻り先は `par` の次の位置、結果のスロットは `par` の `dst` である。右の子は境目をいちばん下のフレームに持つ。その見出しの戻り先は `Finish` だが、そこへは戻らない
- 子の本体は、境目のフレームの上で、閉包に `()` を適用して始める。戻り先は組み込みの命令 `ChildDone` (位置 2、`CHILD_DONE`) で、本体の結果は境目の slot 0 に入る
- `Task` は、開いている境目の join の番号を `boundaries` に持つ。内側が最後に来る。右の子のタスクの先頭は、そのタスクが右の子である join である

### fork

`Par` は、親の文脈で次の順に動く。mask は evidence passing の包みがすでに当てている ([Core IR](core-ir.md) の「`mask` の包み」)。

1. 左の閉包 `f` と右の閉包 `g` を読む。どちらも `par` が消費する参照である
2. `Ctx::reclaim_if_due`を呼んでから、`heap.fork_worker()`で右の子のIDを出す
3. まだ印のないセッションの根の語 `r` ごとに `heap.share(r, child)` を呼び、続けて `heap.share(g, child)` で、右の閉包から届く物体に印を付ける。根に印を付けるのは、右の子が `root_get` で REPL の束縛を読むためである。印は回復まで残るので、`Machine` が印を付け終えた先頭の根の数を実行をまたいで持ち、fork はそれより後ろの根にだけ印を付ける ([オブジェクトモデル](object-model.md) の「セッションの根」)。右の子が閉包を手放すと子の ID の物体を解放しうるので、印付けは右の子が始まる前に送り手の ID で行う ([マルチコア対応の設計](../future/multicore.md) の「印付けの表」)。値から届く evidence は退いたものだけなので、根と `g` の `share` は、親がその場で書き換える evidence とエントリの表に届かない ([オブジェクトモデル](object-model.md) の「evidence の3つの物体」)
4. `ctx.switch_task((), 親のID, 親のdepth_offset)`で空の`evv`を`Ctx`に入れる。返る親の`evv`の参照は、親の上限の状態と一緒にjoinの節点に移し、タスクの状態は左の子のために`Stops`にする。左の子は親のIDで動く
5. 右の子のタスクを作る。workerは`child`、`evv`は`()`、上限の状態は`Stops`、深さの起点`depth_offset`はforkのときの親の深さ、状態は始まっていない (`Unstarted(g)`)、`boundaries`は今のjoinだけである
6. joinの節点を作る。節点は、親と右の子のタスクの番号、右の子のID、親の`evv`と上限の状態、2つの子の結果の欄、`par`の次の位置と`dst`を持つ。節点はRustの構造で、ヒープの物体にしない。節点は親のworkerの`Scheduler`にあり、そのworkerだけが読み書きする
7. 右の子を置く先を決める。worker 1..N-1 を作った run (`Workers` が `Started` か `Peer`) で、`idle` から空いている worker `k` を1つ取り出せれば、右の子をそこに置く。検査モードでは、印を付け終えた根の数が根の表の長さと等しいことを確かめる。根に印を付けるのは worker 0 の fork だけなので、置いた子が読む根にはもう印が付いている。違えば内部の誤り (`a placed child may read an unshared root`) にする。根を持つセッションは worker を作らないので、どちらも 0 である。置くときは、右の子のタスクに親の worker の番号と `par` の位置 (`Task::placed`) を持たせ、節点の右の子の番号を置いた印 (`PLACED`) にし、`in_flight` と `placed` に1を足してから、`Child` の知らせで `k` に送る (「タスクとスケジュール」)。右の子のタスクの番号は、受けた worker が振る。worker を作っていない run と、空いている worker がない fork では、右の子をこの worker のタスクの表に入れる
8. 左の子の境目のフレームを積み、`boundaries` に join を足し、`f` に `()` を適用する。右の子をこの worker の表に入れたときは、走れるタスクの列の後ろに入れる。そして安全点に進む

まだ始まっていない右の子は、閉包の語1つで表す。切り替えでそのタスクに入るときは、`switch_task`で右の子のIDに替えた後で`g`に`()`を適用する。閉包の捕まえた値を取り出すと閉包の物体を解放しうるためである。置いた右の子も同じで、置いた先のworkerが自分の`Ctx`の上で始める。`g`にはforkが印を付けてあるので、置いた先のworkerは共有の物体だけを読み、自分のヒープに確保する。

### 子の終わりと join

`ChildDone` は、境目の slot 1 の join の番号で、どちらの子かを決める。yield の途中で子が終わることはなく、yield の途中なら内部の誤りにする。

- 右の子: 結果を節点に記録し、`heap.decref(ctx.switch_task((), 右の子の ID, 右の子の depth_offset))` で、子の ID のまま子の残りの `evv` を手放してタスクを捨てる。親がこの join を待っていれば起こし (逐次は列の先頭に、seed の方針は後ろに入れる)、次のタスクに切り替える
- 置いた右の子: 置いた先のworkerの上で、子の境目を外して`boundaries`が空になり、`Task::placed`があるときである。joinの節点は親のworkerにあるので、自分のworkerの表を引かない。先に`heap.decref(ctx.switch_task((), 右の子のID, 右の子のdepth_offset))`で子の残りの`evv`を手放し、`ctx.switch_task((), そのworkerのrunの始めのID, 0)`でヒープのworkerを戻す (worker 1..N-1では0、worker 0ではエントリのタスクのID)。そのあとで`Joined { join, value }`の知らせで値を親のworkerに送り、次のタスクに切り替える。手放すのを公開より先にするのは、親が知らせを受けた後にjoinで子のIDを退かせるとき、子のIDの物体を残さないためである。知らせのlockが、子のスレッドの書き込みを親のスレッドに見せる
- 左の子: 結果を節点に記録し、境目のフレームを外し、`heap.decref(ctx.switch_task(親のevv, 親のID, 親のdepth_offset))`で親の`evv`に戻し、節点から親の上限の状態も戻す。右の子が終わっていればjoinを完了し、まだなら親を待つ状態にして次のタスクに切り替える。待っていた親は、起こされて切り替わった後でjoinを完了する。置いた右の子の終わりは集める地点が節点に記録するので、親を待つ状態にして切り替える途中の集める地点が届けることもある。そのとき親はまだ表になく起こせないので、切り替えをやめてその場でjoinを完了する

join の完了は、親の文脈と ID で次の順に行う。

1. 右の子の値を`heap.transfer_back(w, 右の子のID)`で親の局所に戻し、その後で`heap.retire_worker(右の子のID)`でIDを退かせる。右の子が手放し忘れた物体があれば、ここで`TransferLeak`になる。ヒープの誤りはそこで実行を止めるので、退かせることも語を手放すこともしない
2. `alloc_data(tag, 2, 0, lin = false)`で組を作り、`dst`に書いて安全点に進む。組は`lin`ビットを持たない
3. 節点を捨てる
4. ほかのスレッドから受けた解放が溜まっていれば、`Ctx::reclaim_if_due`で取り込む ([オブジェクトモデル](object-model.md) の「別のスレッドからの解放」)。誤りで止めるときも取り込む

join の完了で起きた誤りと、完了の後の安全点で止まったときの誤りには、`par` の命令の関数の名前と、あれば `par` の位置を付ける。まだ始まっていない右の子に入って `g` を適用するときの誤りも同じである。どれもタスクを切り替えた後で起きるので、切り替えを始めた命令の位置は別のタスクのものでありうる。`par` の位置を付ければ、どのスケジュールで親が join に着いても、どのタスクから右の子に切り替わっても、同じ文言になる。

### 深さ

- 右の子の深さは、fork のときの親の深さ `depth_offset` から数える。`Task::depth` は `depth_offset + base + frame_size` で、スタックの容量の上限は `max_depth - depth_offset` から作る。安全点は起点を足さずに `base + frame_size` を `Ctx::poll` に渡し、`Ctx` は `max_depth - depth_offset` と比べる。上限から起点を引くのは切り替えのときの `switch_task` なので、安全点の速い道で足し算をしない ([オブジェクトモデル](object-model.md) の「タスクの切り替え」)。比べる値は同じなので、`par` を通る再帰も `(f (), g ())` と同じく深さの上限で止まる。エントリのタスクの `depth_offset` は 0 である
- `peak_stack` は、タスクごとの `depth_offset + stack.len()` の最大である ([スケジューラ](scheduler.md)の「`RunStats`」)
- すべての子は上限の状態`Stops`で動く (「タスクの上限」)。深さの上限を超えた子は、`Async`のタスクの中でもrunを止める。

### プールの仕事

stdの行は、driverのブロックする呼び出しのプールでRustの処理を走らせられる (プールの仕事)。stdの仕事は入力をすべて値で持ち、結果を値で返すので、プールはヒープの記憶を読まず、記録はヒープの語を持たず、検査モードにもworkerごとのヒープにも別の規則が要らない。`blocking`のCの呼び出しも同じ記録を使うが、`jobs::submit`を通さずに仕事を作り、大きい物体のページにある引数をページを留めてCに貸し、取り出しが`MutUnboxedArray`の写しを書き戻す ([ネイティブの実行系](native.md)の「`blocking` の呼び出し」)。

- 手順は、stdの包みが手で書く3つ組で、`let (w, op) = Async.io_wait (submit_x a1 … an)`に`take_x op w`が続く。どちらの行も`pub`でない。受け付けの行は記録の番号 (`Std.Async.OpId`) を返し、`Unr`の物体の引数を借り、`Lin`の`Foreign`の引数を消費する。取り出しの行は`[Int, Enum]` (tokenと`Wake`) を受ける。どちらの行も`Effectful`である。複数の受け付けの行が、1つの取り出しの行と`JobSource`を共有してよい。`Std.Tls`の`submit_client`と`submit_push`は`take_conn`を共有する。受け付けの呼び出しは`Async.io_wait`のじかの引数で、間に何も置かない。仕事は`io_wait`だけで待ち、`io_wait_until`では待たない。driverは仕事を止められず、期限は呼び手のスコープのもので、仕事が終わってから届くためである
- 受け付けの行は次の順に行う。消費した`Lin`の`Foreign`の引数を、それぞれ`Heap::foreign_take`で箱から移し出し、`decref`で箱を放す (移した後の箱の破棄処理は何もしない。[オブジェクトモデル](object-model.md) の「核の操作」)。`Unr`の入力 (`Bytes`と`String`の中身、スカラー) を写す。それらの持った値だけを捕まえる`move`の閉包を作り、仕事の出どころ (`JobSource`) とともに`jobs::submit`に渡す。`jobs::submit`は、要れば自分のworkerのdriverを作り、呼んだworkerのI/Oのhostに`OpKind::Job`の記録を作って、tokenを書く。閉包の制約`FnOnce() -> T + Send + 'static`が、`Ctx`、タスク、scheduler、登録表を仕事から締め出す。受け付けは`blocking`の呼び出しと同じく取り消しの地点で、投げるなら閉包を走らせずに落とし、記録を取り消しで終わった記録にする
- 仕事はプールのスレッドで走る。`Ctx`、ヒープ、RC、VMのlockのどれにも触れず、同じrunの何も待たない (ほかの仕事を待つ仕事は、24の枠でデッドロックしうる。[宣言](declarations.md)の「`extern "C"`」)。結果は捕まえたものと、触れてよい外の世界だけで決まるので、仮想の時計のrunはどのseedでも同じ結果になる。`T`は`Send + 'static`で、その`Drop`は、runが終わって`Machine`がヒープを放した後も含めて、いつどのスレッドで走っても正しくなければならない。予期した失敗は`T`の中の値にする
- `jobs::submit`は閉包を包み、箱がいつも`Result<T, String>`を持つようにする。仕事の中のpanicはプールのスレッドで捕まえ、`Err(文言)`にする。文言は、panicの中身が`&str`か`String`なら`a job panicked: {中身}`、ほかなら`a job panicked`である。外のcrateのコードはpanicしうるが、panicはプロセスを終わらせない。panicの報告は既定のpanicのhookを通って標準エラーに出るが、runは続き、失敗するのはその1つの操作だけである
- 完了は`Done::Job`で、記録は箱を開けずに持つ ([タスク](tasks.md)の「操作の記録」)。取り出しの行は`jobs::take`を呼ぶ。`jobs::take`は記録を放し、記録の出どころが行のものであること、`Wake`が`Woke`か`Cancelled`であること、箱が`Result<T, String>`を持つことを順に確かめる。外れれば、それぞれ内部の誤り`an op is taken by another function`、`an op is taken with another wake`、`an op completes with another kind of result`である。返すのは`Outcome::Woke(T)`、`Outcome::Failed(e)` (driverが仕事を走らせられなかったか、仕事がpanicした。panicの種類は`Other`)、`T`を落とした後の`Outcome::Cancelled`のどれかである
- 取り出しの行は、`Woke(T)`の`T`を今のタスクのヒープのemlの値にする。`Foreign`の値は`alloc_foreign(_, true)`で作る新しい箱に、バイト列と文字列は新しい物体にし、スカラーはslotに書く。値が複数なら組で返す ([Core IR](core-ir.md) の「組を返す extern」)。`Cancelled`なら、種類`Cancelled`、文言`task was cancelled`のIOの失敗を起こす。`Failed(e)`なら、種類を`e`から決め、文言を`{prefix}: {e}`にしたIOの失敗を起こす。prefixは行ごとに決めた固定の文字列である。どちらも`Effectful`の行として`failed`を通り、どちらでも値は返さない。仕事が`T`の中で返す失敗はその行のもので、行が決めた種類と文言を持つ
- 取り出しは、今のworkerの上で箱を作り直す。操作か仕事を待っているタスクはworkerを替えないので、取り出しは受け付けたworkerの上で動き、移した値がヒープをまたぐことはない。そうしたタスクを動かす変更は、同じ変更で、箱を`with_worker(記録のworker ID)`の下で作り、物体に印を付けるように取り出しを変えなければならない

各時点の`T`のある所と、起きることは次のとおりである。

| 時点 | `T`のある所 | 起きること |
|---|---|---|
| 受け付けの行で移した後 | 閉包 | 箱は`decref`で放され、破棄処理は走らない |
| 受け付けで取り消された (`Registry::point`) | `cells::submit`が落とす閉包 | `T`は受け付けたworkerの上で落ちる。記録は取り消しで終わり、取り出しが`Cancelled`のIOの失敗を起こす |
| 仕事が走る間に、タスクが取り消されたか、スコープが失敗した | プールのスレッド | 仕事は最後まで走り、答えは記録に置かれる。タスクは`Cancelled`で再開し、取り出しが持ち主のworkerで`T`を落として、`Cancelled`のIOの失敗を起こす |
| `Woke`で値がある | 記録の答え | 取り出しが箱を戻し、持ち主のヒープに物体を作り直す |
| `Woke`で誤り (driverが仕事を走らせられなかったか、panicを捕まえた) | どこにもない (プールのスレッドで巻き戻しが落とした) | 取り出しがIOの失敗を起こす |
| 終わった記録を残してrunが終わる (`exit`か誤り) | 記録 | runは片付けないので、登録表を落とすスレッドで、`T`は記録と一緒に落ちる。ヒープの物体は、回復が古いヒープと一緒に捨てる |
| 静止で、予算を過ぎてまだ列にある仕事 | 閉包 (`pool.forget`) | 静止するworkerのスレッドで、走らずに落ちる |
| 静止で、予算を過ぎてまだ走っている仕事 (見捨てる) | プールのスレッド | 答えは、届いたときにdriverのスレッドが捨てるか、driverを落とすときに受け箱と一緒に捨てるか、捨てずにプロセスが終わる。runはほかと同じく終わり、`Machine`はヒープを放す。ヒープは`T`のどの部分も持たない |
| 仮想の時計で、列に仕事を残してrunが終わる | テストのdriverの`quiesce` | 仕事はその場で走り、結果はworker 0で落ちる |

### エントリの `Task`

- エントリの `Task` は、ランタイムが名前で呼ぶ `Std.Async.start_task`、`Std.Async.resume_task`、`Std.Async.resume_io` のどれかから始まる `Task` である。`Task::new` と同じ根のフレームを作り、深さの起点は 0 で、タスクごとに `max_depth` のすべてを使う。スタックは `Scheduler` が持つスタックの集まりから取り、`Task` が終わったら返す
- `Task.cell` はタスクのセルである。`main`、`par` の右の子、`compute` の仕事は持たない。`start_task` のエントリの `Task` は新しいタスクの ID で動く。`resume_task` と `resume_io` のエントリの `Task` は、待っていたタスクのセルを持ち、その ID で動く
- 始める仕事と再開する仕事は、フレームを持たない項 `Ready::Entry` のまま走れるタスクの列に積む。エントリの `Task` は、持ち主がその項を `pick` で取ったときに作る (「タスクとスケジュール」)
- 作ったエントリの `Task` の状態は `Entry` で、動き始めるとき (`resume`) に引数をエントリのフレームの slot 0.. に書く。`start_task` なら、その前に閉包を `transfer_back(閉包, 始めたタスクの ID)` で今の ID に戻す。`par` の join の `transfer_back` と同じ形である
- `CodeBase` は3つのエントリの関数の番号を `entries` に持つ (「追記」)。`entries` がないまま `Async` の命令に着けば、内部の誤り (`the Async entries are not loaded`) にする

### タスクの上限

`Async`のタスクの中で深さの上限を超えると、runを止めずに、そのタスクだけに種類`ResourceLimit`のIOの失敗を起こす ([標準ライブラリ](stdlib.md)の「`Std.Async`」)。1つの接続のタスクが上限に届いても、サーバ全体は止まらない。ただし、起こすには`IO`のevidenceが要る。タスクの外 (rowに`Async`を持たない`main`、`compute`の仕事) と、タスクの中でも`par`の子 (左も右も。子は`Stops`で動く。「深さ」) の超過は、runを止める実行時エラーである ([スケジューラ](scheduler.md)の「上限と割り込み」)。

VM の `Task` は `limit: Limit` を持つ。状態ごとに `Ctx` の深さの上限を決まった値にする。`real` は `max_depth` からタスクの深さの起点 `depth_offset` を引いた値で、`switch_task` が書く値と同じである ([オブジェクトモデル](object-model.md) の「タスクの切り替え」)。

| 状態 | 深さの上限 | 意味 |
|---|---|---|
| `Stops` | `real` | タスクの外 (`par`の子と`compute`の仕事を含む)。超えたらrunを止める |
| `Task` | `real` | タスクの中 |
| `Aborting` | `real + LIMIT_HEADROOM` | `abort_to`から着地まで |

- `LIMIT_HEADROOM`は2^18語 (2 MiB) である。巻き戻しの途中の節のエントリが深くなってもすぐには止めず、それでも暴走すれば猶予の先で止める。`Task`でも、関数のエントリの安全点で深さが`real + LIMIT_HEADROOM`を超えていればrunを止める。補助の関数のエントリでは起こすのを延ばすので、この限度がないと、補助の関数のエントリが続く間は深さを止めるものがないためである
- 状態を上限の値で表すので、`Ctx::poll`、`stop_reason`、`vm::poll`の`Ok`の枝はタスクの上限の状態を知らない。安全点の速い道は2つの比較のままである。`poll`の`DepthLimit`は「深さが今の上限を超えた」を表し、本当の超過か猶予の超過かは冷たい道が決める。`polled_stop`は最初の`poll`と`poll`し直しの`DepthLimit`を`Polled::Limit { collect }`にし、安全点は`limit_hit`を呼んでから方針の`tick`を数える。方針の切り替えの後の`par`の安全点も同じである。`poll`し直す前に`NOTICE`を下ろしていれば、`collect`が立つ。安全点は`limit_hit`の前に知らせを集め、`limit_hit`の後で、`tick`が求めれば切り替えを試みる。中断を起こしたばかりかyieldの途中なら切り替えない。`tick`を飛ばすと、予算で切り替える方針 (`Seeded`) が深さを超えたままのタスクを切り替えなくなる。方針の切り替えの後の`par`の安全点が切り替えを求めたときは、`preempt`の繰り返しがそのまま次のタスクへ進み、Rustの再帰を重ねない。空きの待ちの後の`poll`は関数のエントリでないので、`Stops`か`Aborting`のときだけrunを止め、ほかは続けて次の安全点に任せる
- 作るとき: `Task::new` (`main`) と`compute`の仕事は`Stops`、エントリの`Task`は`Task`である。`par`の子はすべて`Stops`で動く。forkは親の状態をjoinの節点に退避して`Stops`に切り替え、joinが戻す
- 切り替え: `switch_task`は上限を`real`に書き直すので、VMは`switch_task`を包み`switch_to`からだけ呼び、その後で状態の値を当て直す (`Aborting`は`real + LIMIT_HEADROOM`)。`resume`、`par`のforkとjoinのworker IDの切り替え、子の終わり、エントリの`Task`の`Finish`、誤りの後にエントリのタスクへ戻すことも、どれもこれを通る。通さないと猶予が切り替えで消える。核の`with_worker` (ほかのタスクのIDの物体を扱う一時の切り替え) は、切り替える前の上限を`Ctx::depth_limit`で読み、戻した後に`set_depth_limit`で元の値に戻す
- `limit_hit` は次の順に決める
  1. `Stops` か `Aborting` なら、`Stopped(Stop::DepthLimit)` で run を止める。文言は ``the call depth limit is exceeded in `f` `` である
  2. yieldの途中 (`ctx.yielding() != 0`) なら続ける。中断は`Ctx`が1つだけ持つyieldの状態を使うためである
  3. `Tables::unwind_at(pc)`の行がエントリの行 (`Raises`か`Defers`) でなければ、続ける
  4. 深さが`real + LIMIT_HEADROOM`を超えていれば、`Stopped(Stop::DepthLimit)`でrunを止める (硬い限度)。次の手順で延ばす前に確かめるので、補助の関数のエントリでも効く
  5. 行が`Defers` (EPの補助の関数のエントリ) なら、状態も上限も変えずに続ける。補助の関数のエントリの`evv`は、利用者のプログラムのどの地点の`evv`でもなく、そこで起こすとプログラムに見えないhandlerに届く ([Core IR](core-ir.md) の「EPが作る補助の関数」)
     - `prompt$` のエントリでは、終わった handler の evidence がまだ `evv` に残っている。その着地の行は、もう戻った `apply body … prompt ev` の行なので、起こしても着地がない
     - `resume$` と `mask$[..]` のエントリでは、これから入り直す handler の evidence をまだ積んでいない。`resume$` は本体で新しい evidence を積み、`mask$` は本体で項目を飛ばす。起こすと、κ の中の利用者の `try_io` でなく外側の prompt (タスクなら底の `try_all`) に届く
     - `compose$`、`rewind$`、`id$` は、その間の κ の中で動く。κ の中の handler は、鎖が利用者のフレームに着くまで積まれていない
  6. 状態を`Aborting`に、上限を`real + LIMIT_HEADROOM`にする
  7. `abort_to`で、`IO`の`io_failed`の節のエントリを、種類のタグ9 (`eml_lir::IO_RESOURCE_LIMIT`) と文言の文字列`the call depth limit is exceeded`で呼ぶ。結果のスロットは0で、エントリは戻らないので読まれない
  8. IOのevidenceがなければ、状態を`Task`に、上限を`real`に戻してrunを止める
- 起こす道: エントリの安全点では、呼ばれた関数 `g` のフレームが最初の命令の位置で止まっている。`abort_to` はその上に節のエントリのフレームを積み、戻り先を `g` の最初の命令にする。節のエントリの `yield_abort` が巻き戻しを始め、節のフレームを外すと `pc` は `g` の最初の命令に戻る。そこはエントリの行なので `g` の引数を手放して外し、呼び手の呼び出しの行に進んで、`try_io` の着地まで続く (「巻き戻しの手順」)
- 囲み: `abort_to`は状態を変えない。`vm::unwind`が`Ok`で戻るすべての所 (`exit`の`Finish`、着地) で`landed`を呼び、`Aborting`を`Task` (上限`real`) に戻す。そのため、巻き戻しの間と節のエントリの中では深さの超過で失敗しない。すべての着地は`vm::unwind`を通るので、戻すのはここだけでよい
- エントリを待つ間: エントリでない安全点では冷たい道を通り、何もせずに続ける。`Task`の超過は、深さが`real`を超える間だけ冷たい道を通る。`Ret`が続く間も、着地が`real`より深いときだけで、次の呼び出しで起きる。補助の関数のエントリで延ばした超過は、補助の関数でない次の関数のエントリで起きる。再開の途中なら、鎖が κ の中の`f$kN`か`f$jJ`に着いたところで起きる。そこの`evv`は`resume$`と`mask$`が戻したもので、その地点のプログラムが見る`evv`である
- IOのevidenceのない所: 底の`try_all`の外 (`start_task`と`bottom`の`try_all`の前と、`try_all`が返った後) ではevidenceがない。そこのエントリで本当の超過を見たらrunを止める (手順8)
- 節のエントリで起こしたとき: `Clause`と`TailClause`の後の安全点で起こした失敗は、handlerの外側でなく、performした所のいちばん内側の`try_io`に届く。節のエントリが`evv`をhandlerの外側のものに替えるのはエントリの本体の中で、安全点はその前にあるためである。その`try_io`の着地は、節のフレームの下に生きている。VMが`abort_to`で積む`io_failed`と`panicked`のエントリには`Aborting`の間にしか来ないので、そこでは起こさない。一方、利用者が書いた`never`の操作の節は`Clause`で呼ばれ、そのエントリは起こすエントリである。深さの超過がそこで起きると、操作の節を動かす代わりに`ResourceLimit`がperformした所の`try_io`に届く。`compute`の仕事の失敗を親で起こし直すコードのエントリも同じで、深さの超過が失敗の起こし直しに取って代わる。どれも取り消しとの競合 (下) と同じく、先に来た地点が先に巻き戻す
- 取り消しとの競合: 取り消しと上限は、先に地点に来たほうが先に巻き戻す。深さを超えたタスクが取り消されると、`Cancelled`でなく`ResourceLimit` (スコープの失敗) で終わることがある。`Async.shield`は上限の失敗を後に回さない。
- 残る危険: 取り消しと上限の順は上のとおりスケジュールで決まり、利用者に見える結果が変わりうる。タスクの中の`par`の子の深さの超過はrunを止めるので、タスクの中の並列の計算は守られない。再開は、捕まえた利用者のフレーム1段ごとに`compose$`のフレームを積み直すので、再開の後の深さは、yieldの時点の深さに`compose$`のフレームと利用者のフレームの大きさの比を掛けたほどになる (比は測っていない)。上限の近くでyieldしたタスクを再開すると、深さが`real + LIMIT_HEADROOM`を超えて、タスクの失敗でなくrunの誤りで止まることがある。`real`と`real + LIMIT_HEADROOM`の間なら、κ のいちばん内側の`f$kN`で`the call depth limit is exceeded`の`ResourceLimit`が起き、論理的な深さが上限に届いていなくても利用者の`try_io`に見える

## C の関数の呼び出し

利用者の `extern "C"` の関数とハンドルの dtor は、`eml_clink` がプログラムを読み込む前につなぐ。つないだ結果は `eml_cabi::Linked` の値で、C の関数ごとの `CCall` とハンドルの型ごとの dtor を、プログラムの C の関数の表とハンドルの型の表に並びをそろえて持つ。VM は橋渡しの関数を通して C の関数を呼ぶ。`eml_vm` は `eml_clink` にも `eml_native` にも Cranelift にも依存せず、つなぐ処理を持たない。

### C の関数の命令

- つなぐのは`load`の前である。`CodeBase`と`Machine`の`load`と`extend`は、プログラムのCの関数の表 (`Program::c_functions`) とハンドルの型の表 (`Program::c_handles`) に並びをそろえた`Linked`を受け取る。`load`と`extend`は`Linked::fits`で、つないだときの宣言を表と比べる。合わないのは呼び手の誤りなので、assertでpanicする。Cの関数を持たないプログラムには`Linked::default()`を渡す
- `load` は、ハンドルの型、次に C の関数を、名前で `CodeBase` の番号 (`c_functions` と `c_handles`) に振る。すでにある名前なら前の項を使い、`Linked` の新しいポインタは捨てる。ない名前には末尾の番号を振り、項を足す。C の関数の項は、引数と結果のハンドルの型の番号を `CodeBase` の番号に付け直した `CFunction` を持つ。付け直すときは欄を書き換えず、`CFunction::new` で作り直す。行は欄から作るためである
- すでにある名前で、付け直した値が前の項と違えば、`load` は `CompileError::Mismatch` を返す。この確かめは debug ビルドに限らない。`Mismatch` は `CodeBase` に何も書かないうちに返し、C の名前を `index` に入れるのは `load` 全体が通った後である。REPL で同じ名前を宣言し直すと、別のセッションのモジュールの別の名前になるので、この誤りにはならない ([Core IR](core-ir.md) の「translate の配置」)。`Machine` が生きている間、項は外さない
- 命令は `Op::Ffi { dst, at }` である。`operands[at..]` は [`CodeBase` の C の関数の番号, 引数の数, 引数のスロット…] で、引数は行の Repr のとおりにスロットに置く。逆アセンブラは命令を `ffi s{dst} = {正規の名前}({引数})` と書き、`disassemble` は先頭に、C の関数の項ごとに `cfn {正規の名前}` の行を書く。追記の一致の確かめも、この名前で比べる
- 引数を `u64` の slot にする変換と結果を値に戻す変換は、`eml_vm` の `ffi.rs` の1か所が両方のモードで受け持つ。slot の列は呼び出しごとに作る。引数は次のように slot にする

  | 引数 | slot |
  |---|---|
  | `Int` (幅によらない) | 生の語 |
  | `Float` | `double` の bit の並び |
  | `UnboxedArray` | `Heap::unboxed_ptr` が返す要素 0 の位置 |
  | `MutUnboxedArray` | `Heap::unboxed_ptr_mut` が返す要素 0 の位置 |
  | `String`、`Bytes` | `Heap::text_payload` が返す先頭のバイトの位置。終わりの 0 は置かない |
  | ハンドル | `CHandle` が持つ C のポインタ |
  | ただ1つの引数の `Unit` | slot を作らない |

- 物体の位置は、来歴を公開して (`expose_provenance`) slotに入れる ([オブジェクトモデル](object-model.md)の「`unsafe` の核」のT16)。`blocking`の呼び出しがこれらの位置を貸すのは、物体が大きい物体のページにあるときだけである。ほかの物体では、仕事が、自分の持つ配列の写しの要素0の位置か、中身の写しの先頭のバイトの位置を代わりにslotに入れる ([ネイティブの実行系](native.md)の「`blocking` の呼び出し」)
- 範囲の検査は、どのポインタを取るより先に、すべての引数について済ませる。狭める `Int as int|int32_t|size_t` の引数が範囲の外なら、C の関数を呼ばずに `Panic` を上げる。文言は `` argument {i} of `{name}` does not fit in C `{ctype}`: {value} `` である。`i` は 1 から数えた引数の位置、`name` は C の表の正規の名前、`ctype` は `int32_t` か `size_t` で、`int` も `int32_t` と書く
- 結果は、void を `()` に、`Int` と `Float` を生の語に、ハンドルを `CHandle` を持つ `Foreign` の物体にする。`int32_t` の結果は橋渡しが符号を広げ、`size_t` の結果は読み替えたままにする。ハンドルを返す関数が null を返したら、何も確保せずに `` `{name}` returned a null handle `` の `Panic` を上げる
- 2つの `Panic` は `abort_to` で最も近い `try_panic` に届け、なければその文言の実行時エラー (`RunFault::Panicked`) にする。位置は呼び出しの `Loc` である。どちらの `Panic` も起こしうる C の行は巻き戻しの地点を持つので ([LIR](lir.md) の「巻き戻しの地点」)、借りていた引数は巻き戻しの表が手放す。この2つは extern の誤りの振り分け (`failed`) を通さない
- C の行は引数を借り、消費しない。`MutUnboxedArray` とハンドルの引数は呼び手のスロットに残り、translate がそれを結果と組にして返す ([Core IR](core-ir.md) の「組を返す extern」)
- `CHandle`は`lin`の印の`Foreign`の物体の中身で、Cのポインタとその型のdtorを持つ`HandleCell`への共有の参照 (`Arc`) を持つ。ポインタは参照外ししないので、`eml_rows::ffi::handle_new`が来歴を持たせずに作る (`without_provenance_mut`)。ハンドルを引数に取る`blocking`の呼び出しは、それぞれCが戻るまでセルへの参照を持つ。dtorは最後の参照が消えたときに1回だけ呼ぶ。ふつうは物体を解放したworkerのスレッドで呼び、`blocking`の呼び出しが物体より長く生きるときは、Cが戻った直後のプールのスレッドで呼ぶ。dtorのない型では何も呼ばない
- ネイティブのコードは、同じ変換を橋渡しなしに下ろす。範囲の検査を先にすべて済ませ、引数をこの表と同じ位置で貸し、Cの関数を直接呼び、結果を同じく値に戻す。2つの`Panic`の文言も、同じ`Raise::text`が作る ([ネイティブの実行系](native.md)の「Cの関数の呼び出し」)

## 並列化への備え

この形の VM は、`par` の右の子と `Async` のタスクと `compute` の仕事をほかの worker で動かす。スレッドをまたぐキューを入れることも妨げない。

- 実行の状態は、ワーカーごとの `Ctx` と、タスクごとの `Task` に分かれる (「スロットとスタック」)。`CodeBase` は読むだけなので、全 worker で共有しても競合しない
- evidence passing により、`perform` で止まったタスクの続きは、ヒープ上の継続のクロージャになる。このタスクはスタックを持たず、別の worker へ移すことはクロージャの語を1つ渡すことと同じである。まだ始まっていないタスク (`spawn` に渡す閉包、`par` の右の子) も同じである
- 一方、安全点で切り替えたタスク (「タスクとスケジュール」) と、`join` で子を待つ親は、スタックの途中で止まっているので、`Task` ごとスタックを持ち続ける。`join` で子を待つ親の数は `par` の入れ子の深さで抑えられる

VM は次の4つを守る。

1. 自己末尾呼び出しのジャンプも安全点にする (「呼び出しと戻り」)
2. スレッドに局所的な変数を置かない。`CodeBase<M>: Sync` と `Task: Send` を型の assert で固定する ([マルチコア対応の設計](../future/multicore.md) の「VM の並列化の備え」の制約1と2)
3. 呼び出しのスタックは`Task`が持つデータにし、Rustの再帰を使わない。`ApplyRest`と`Finish`もループの中の命令である (制約5)。タスクの切り替えも再帰しない。切り替えた先がjoinを完了したときの`par`の後の安全点は、切り替えを始めた側 (方針の切り替えのループか、子の終わり) が行い、取り消す子孫は作業の列でたどる
4. VMが語をほかのスレッドに渡す経路は、`par`の右の子か`compute`の仕事を置くこと、`Async`のタスクを置くこと、終わったタスクのセルをmailで放すこと、channelの品物、登録表のセルに置いた終わりの語 (仕事の終わりとタスクの結果) を出したタスクが取り出すことの5つである。`Child`の知らせはforkか`fork_job`が印を付けた閉包を持つタスクを運び、`Joined`の知らせは子のIDの結果を運んで、親のworkerのjoinが`transfer_back`で親の局所に戻す (「`par`のforkとjoin」)。仕事の終わりの語は知らせで運ばず、登録表のlockの下で仕事のセルに置き、出したタスクが`take_job`か`drop_job`で取り出して`transfer_back`する ([スケジューラ](scheduler.md)の「`compute`の仕事」)。`Place`の知らせは`start`がタスクのIDに印を付けた閉包を運ぶ。どれもrunの表の受け箱のlockの下で渡す。mailを処理するworkerは、持ち主がタスクのIDを最後に使った後 (登録表のlockで順序が付く) に、`with_worker`でそのIDに替えてセルの語を落とす ([タスク](tasks.md)の「セルと登録表」)。driverの操作をhostへ渡す`Submit`と結果を持ち主へ返す`Completion`は記録の番号しか運ばず、driverの操作 (`Op`) は記録に置く。`Op`は語を持たず、貸した記憶 (`RawBuf`) の位置だけを持つ ([I/O](io.md)の「時計とdriver」)。公開は、次の道の中で`eml_rt`の`share`と`transfer_back`を呼んで、[マルチコア対応の設計](../future/multicore.md)の「印付けの表」の扱いを通すものだけにする。`par`のforkとjoin (「`par`のforkとjoin」) と、`compute`の`fork_job`と`take_job`、`drop_job` (同じ節の[スケジューラ](scheduler.md)の「`compute`の仕事」) と、`Async`のタスクを始める道 (登録表の`start`の`share`と、`start_task`のエントリの`Task`に入るときの`transfer_back`) と、タスクの結果を受け取る道 (登録表の`take`の`transfer_back`) と、channelの送りと受け取り (`push_raw`と`pop_raw`の行が登録表のlockの外で行う`share`と`transfer_back`) である ([タスク](tasks.md)の「`Async`のタスク」)。`Word`は`Send + Sync`なので型では守れず、文書の決まりにする。破った場合は、検査モードの所有者の検査が見つける

安全点ごとの「生きていて所有しているスロット」の表は作らない。走っている子を安全点で取り消す形 ([マルチコア対応の設計](../future/multicore.md) の「未決の論点と将来の拡張」の `par` の子の取り消し) では、後始末にこの表を使える。スロットの割り当てが静的なので、この表は作れる。ただし、生きているスロットには借りた語もあるので、表は生存解析だけでは決まらない。Perceus の所有の状態 (verifier の所有の段と同じ計算) から作る。巻き戻しの表 (「巻き戻し」) は、同じ計算を巻き戻しの地点についてだけ行ったものである。

スレッドをまたぐキューのうち、ランタイムのキュー (work stealingのdeque、スケジューラの実行待ち) は、スケジューラが`eml_rt`の上に持つRustの構造で、数えた参照で語を持つ。dequeの`par`の子はforkで印を付けた閉包で、実行待ちの待った継続には印を付けない ([マルチコア対応の設計](../future/multicore.md)の「印付けの表」)。言語のキュー (channelなど) も、Rustの構造が数えた参照で語を持つ形にする。その形は、[マルチコア対応の設計](../future/multicore.md)の「Rustの側が持つ語」にある。

`Registry` は run に1つで run の lock の下にあり、channel のセルもその中にある ([タスク](tasks.md)の「セルと登録表」)。送り手は lock の下で積む。待ち手を起こすときは、その項を列から外し、そのタスクのセルの持ち主の worker の受け箱へ `Wake` の知らせを送る。継続 `k` を取り出すのは持ち主である。`reserve_*` と `push_raw`、`pop_raw` の間は lock の外なので、枠と品物の予約の数を `ChanCell` に、確定に要るものを worker の hold に持つ ([タスク](tasks.md)の「channel」)。ハンドルは添字の即値のまま変わらない。ロックフリーのキューに替えるときは `ChanCell` の中身だけを替える。
