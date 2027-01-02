# ネイティブの実行系

位置づけ: 規範。ツールチェーンの群に属する。

## 範囲

この文書は、コード生成器が出すネイティブのコードと、そのコードが呼ぶネイティブの実行系 (crate `eml_runtime`) との間の約束を定める。エントリ、LIRからのコードの下ろし方、タスクのエントリ、Cの関数の呼び出し、GUIの`Park`で、crateでは`eml_runtime`、`eml_native`、`eml_jit`、`eml_cabi`、`eml_clink`である。実装した部分ごとに1つの節を置く。語、物体、ヒープ、`Ctx`は[オブジェクトモデル](object-model.md)が、workerとrunの手順は[スケジューラ](scheduler.md)が、タスクのセルと登録表は[タスク](tasks.md)が、driverと時計は[I/O](io.md)が定める。ネイティブのコードが読む`Ctx`の欄は[オブジェクトモデル](object-model.md)の「欄」に、テストは[テスト戦略](../implementation/testing.md)の「`eml_runtime`の検証」に、計測は[計測の基準](../implementation/benchmarks.md)の「今の数値」にある。

### 用語

この文書が定める用語:

- エントリ: 生成したコードが呼ぶ実行系の関数。どれもマクロ`eml_runtime::entries!`で宣言する
- `Image`: JITのホストが作る、プログラムについての事実の表。ネイティブの実行系は、プログラムについての事実をここからだけ得る

ほかの文書から借りる用語:

- 語: 8バイトの値`Word`。下位ビットが1なら即値、0なら物体のヘッダを指すポインタである ([オブジェクトモデル](object-model.md))
- `Ctx`: 実行文脈`Ctx<M>`。workerごとに1つあり、ヒープと、`evv`とyieldの状態を持つ ([オブジェクトモデル](object-model.md))
- 検査モード: `Heap`のモード`Checked`。解放した領域を使い回さず、前置きに状態を書き、生きている物体を数えて誤りを見つける。もう1つのモードは速いモード`Fast`である ([オブジェクトモデル](object-model.md))
- worker: OSのスレッド1つと、それが持つ`Ctx`、ヒープ、受け箱、準備のできた列、開いた一覧、deckと、本物の時計ではI/Oのdriverの組 ([スケジューラ](scheduler.md))
- 項: `Exec::enter`が終わりか次の待ちまで動かすもの。`main`、タスクのエントリ、結果の項、取った仕事である ([スケジューラ](scheduler.md))

## エントリ

エントリは、生成したコードが呼ぶ実行系の関数である。どのエントリもマクロ`eml_runtime::entries!`で宣言する。このマクロは、関数とその記述子の行を一緒に出す。

### エントリのABI

- 呼び出し規約は、対象のCの既定の規約 (`extern "C"`) である
- 最初の引数は`ctx: *mut Ctx<M>`で、コードが動いているworkerの`Ctx`である。`M`はモードで、どのエントリも`M`について総称な関数である (「記述子の表」)。ネイティブのコードを動かすJITのホストは、マシンの`RunConfig`の`mode`でモードを選ぶ (「コンパイルモード」)
- ほかの引数は、機械の型ではどれも`i64`か`f64`である。語のABIの語 (物体、即値、Unit、列挙のタグ) は`i64`で、`Float`は`f64`で渡す。Rustのシグネチャでは、物体の語 (`obj`、`tobj`、`token`) と、領域の名札 (`region`) の型は`Word`である。`Word`は`repr(transparent)`のポインタで、対象のどのABIでも`i64`と同じ渡し方なので、語のprovenanceが入口をまたいで残り、エントリは整数からポインタを作らない。ハンドルの型のdtorを受ける引数 (`dtor`) の型は`Option<eml_runtime::rows::handle::Dtor>`である。関数ポインタの`Option`はポインタと同じABIを持ち、nullが`None`なので、語はキャストも`transmute`もなしに、ABIだけで関数ポインタになる
- 結果は、`i64`か`f64`が高々1つか、結果なしか、戻らない (`!`) かである
- 構造体を値で渡すことも返すことも、狭い整数の型を使うこともしない。だからどの対象でも、引数は同じ規則で1つのレジスタか1つのスタックの枠に入る
- 記号の名前は接頭辞で分ける。`eml_x_*`はstdのexternの行と利用者のCの関数の呼び出しの補助 (`eml_x_c_*`)、`eml_rt_*`はそれ以外のエントリである。`eml_rt_*`のうち、ネイティブの実行系のサービスは`eml_rt_failed`、`eml_rt_flush`、`eml_rt_fork`、`eml_rt_join`、`eml_rt_landed`、`eml_rt_left`、`eml_rt_pap`、`eml_rt_safepoint`の8つで、残りは共有の実行系の操作である。接頭辞のない記号は、Rustからだけ呼ぶ`eml_enter`と、`eml_fatal`と、実行系のライブラリのCの`main` (「アプリの始まり」) だけである。`eml_runtime`の外で宣言するテストだけのエントリは`eml_t_*`にする。エントリの記号はその関数の識別子そのもので、上書きする手はない

### 記述子の表

- `entries!`は、行ごとに、モード`M`について総称な関数1つ (`fn name<M: Mode>(ctx: *mut Ctx<M>, ..)`) と`Entry`の行1つを宣言し、表には関数`NAME::<M>() -> &'static [Entry]`を宣言する。`const NAME = "接頭辞";`の形では、エントリの記号は接頭辞に関数の識別子を続けたものになり、`const NAME;`の形では識別子そのものになる。`Entry`の欄は、`symbol` (記号)、`address` (モード`M`での関数のアドレスを返す関数。捕まえるもののない閉包なので、表は各モードの`const`である)、`params` (`ctx`の後の引数の`Kind`)、`result` (`Option<Kind>`)、`class` (`Class`。`Alloc`、`Free`、`RcSlow`、`Share`、`Reuse`、`Audit`、`Row`、`Task`、`Service`のどれかで、エントリがどんな仕事かをツールのために表す。生成したコードは読まない) である。`Class`は`#[repr(u8)]`で、番号と`name()`が固定である。ツールが書くファイルがそれを持つためである
- `Kind`は`I64`か`F64`である。型のトークンは`i64`、`f64`と、行の表が書くReprの名前`obj`、`tobj`、`token`、`unit`、`int`、`enum`、文脈のRepr`ev`、`cev`、`rev`、`evv`、`mask` (どれも`I64`)、`float` (`F64`) である。`obj`、`tobj`、`token`と、`mask`のほかの文脈のReprのRustの型は`Word`、`unit`、`int`、`enum`は`i64`、`float`は`f64`である。引数の位置では、ほかに、指す先を各エントリが自分の前提で決めるポインタ`ptr` (語の並び、`eml_rt_release`のバイト)、ハンドルの型のdtor`dtor`も受ける。どれも`Kind`は`I64`である。`ptr`のRustの型は`*const Word`なので、それを通して読む語はprovenanceを保ち、ほかのものを読むエントリはキャストする。`mask`のRustの型は`*const Word`で、指す先は`DATUM_MASK`の行の`items`である (「エフェクト」)。`region`は`std.Arena`の領域の名札で、Reprは参照を数えない`int`だが、語は領域の物体の番地なので、Rustの型は`Word`である (「エントリのABI」)。引数にも結果にも書ける。`dtor`のRustの型は`Option<eml_runtime::rows::handle::Dtor>`である (「エントリのABI」)。結果の位置では、ほかに`!` (戻らない)、`never`、またはなしも受ける。`!`は`plain`の形だけが使う。`shim`の本体は`Result<R, E>`を返し、安定版のRustでは`R`に`!`を書けないためである。先へ進まない`shim`のエントリは`never`を使う。`never`は先へ進まない行 (`exit`、`panic`など) の種類で、関数は`()`を返してふつうに戻り、行には結果がなく、生成したコードは呼び出しの後で無条件に冷たいブロックへ分岐する。ほかのトークンはコンパイルの誤りになる
- エントリを宣言するmoduleは、自分の表を`eml_runtime/src/lib.rs`の`eml_runtime::entries::<M>()`に足す。表は17ある。`enter.rs`の`ENTRIES` (`eml_fatal`だけ)、`services.rs`の`SERVICES`、`heap.rs`の`HEAP`、`rows/sync.rs`の`SYNC_ENTRIES`、`rows.rs`の`ROWS`、`rows/task/atomic.rs`の`ATOMIC_ENTRIES`、`rows/task/async_.rs`の`ASYNC_ENTRIES`、`rows/task/chan.rs`の`CHAN_ENTRIES`、`rows/task/stream.rs`の`STREAM_ENTRIES`、`rows/task/exec.rs`の`EXEC_ENTRIES`、`rows/task/net.rs`の`NET_ENTRIES`、`rows/task/tls.rs`の`TLS_ENTRIES`、`rows/task/gui.rs`の`GUI_ENTRIES`、`effects.rs`の`EFFECTS`、`closures.rs`の`CLOSURES`、`c.rs`の`C`、`par.rs`の`PAR`である。`eml_runtime::entries::<M>()`はモード`M`でそのすべてをたどる。2つのモードの行は`address`だけが違い、単体テストがそれを確かめ、別の単体テストが各行の`class`を確かめる。単体テストが、どの記号も上の接頭辞か名前を持ち、同じ記号が2度現れないことを確かめる
- 生成したコードは、エントリを記号で取り込み、呼び出しの型を行だけから作る。宣言が1つなので、関数と呼び出しの型が食い違うことはない
- 上の17の表は、`entries!`でなく`eml_runtime`の中だけのマクロ`table!`で、`const`の前に印`export`を書いて宣言する (`pub(crate) export const ROWS = "eml_x_";`)。`table!`は監査 (`Audit`) でない行ごとに、速いモードの関数を呼ぶだけの`extern "C"`の包みも出し、行の記号の名前で公開してから、表を`entries!`で宣言する。包みを出すのは`eml_runtime`の中だけのマクロ`export_row!`で、名前は`#[unsafe(export_name)]`で付ける。どちらのマクロも`#[macro_export]`でなく、ほかのcrateが書ける`entries!`には印の形がない。安全なcrateが展開したマクロで任意の記号 (たとえば`malloc`) を定義できると、安全なコードが未定義の動作に届くためである。テストの表 (`SAMPLE`や`eml_t_*`の表) には印を付けない。公開する記号がどれも`eml_x_`か`eml_rt_`で始まるか`eml_fatal`であることは、`export_row!`が展開ごとにコンパイル時の`assert!`で確かめる。単体テスト`the_table_has_only_named_prefixes`は、表の記号が互いに違うことと、同じ頭の規則を確かめる。記号は表の行と同じ`concat!`で作るので、総称の関数、表の行、公開の名前が1つの宣言から出る。事前コンパイルのアプリのオブジェクトはエントリを記号で取り込み、システムのリンカがそれを実行系のライブラリの包みに結び付ける。JITは公開の名前を使わず、エントリのアドレスを記号の名前で表から引く
- 包みにも表にも`#[used]`は付けない。包みはどれも自分のセクションに入るので、アプリが呼ばないエントリの包みはリンクで落ちる。監査の行を公開しないのは、速いモードのコードが監査のエントリを呼ばないためで、アプリには監査の記号が残らない。`eml_enter`は公開しない。呼ぶのはRustだけである
- `eml_runtime`で`Checked`を名指すのは`mode.rs`だけである。`Fast`を名指すのは、`mode.rs`のほかに、包みを出す`entries.rs`の`export_row!`と、識別子の文を書く`abi.rs`である (「ABIの識別子」)。事前コンパイルのアプリは速いモードだけを使うので、検査モードのコードを持たず、監査のエントリもリンクしない

### 包みの本体

- 形は2つある。`plain`では、本体がそのまま関数の本体になり、`ctx`は生の`*mut Ctx<M>`である。`shim`では、本体は`catch_unwind`の中で`ctx: &mut Ctx<M>`を受けて走り、型は`E: Raise`である`Result<R, E>`である
- `shim`の規則はマクロの中に1度だけ書く。`Ok(v)`なら`v`を返す。`Err(e)`なら`Raise::park(e, ctx)`を呼ぶ。`park`は中身を`Ctx`に置き、`Fatal { code, site }`を返す。その後`eml_fatal(ctx, code, site)`を呼ぶ。panicを捕まえたら、その中身を落として`eml_fatal(ctx, FATAL_PANICKED, 0)`を呼ぶ。`Ctx`の借用は閉包の中と`park`の中で終わり、`eml_fatal`をまたぐ借用はない。`Drop`がpanicする中身は、`extern "C"`の境でプロセスを止める
- `Raise`の実装は3つある。`Fault`は`Ctx::set_fault`で置き、符号`FATAL_FAULT`、site 0を返す。`HeapError`は`Fault::Heap`として置く。`Fatal`は自分を返す (誤りをもう記録したエントリのためである)。`Fault`と`HeapError`の`Raise`はここにだけ実装する。`park`は安全な関数なので、実装が使ってよいのは`Ctx`だけである。workerの構造体へ移すべき誤りは、エントリ自身が`worker::record`で記録し、それが返す`Fatal`を返す。`park`は`catch_unwind`の外で走るので、panicしてはならない
- `shim`の速い道に費用はない。panicを受ける着地の場所 (landing pad) は速い道の外にあるためである。だから任意のRustを走らせうるエントリはすべて`shim`にする。`plain`のエントリには、panicしない理由をここに書く
- `plain`のエントリは`eml_fatal`だけである。`eml_fatal`は致命的な誤りの道そのもので、戻らず、デストラクタを持つ値を持たない。利用者のRustも走らせない。panicしうるのは内部の不変条件の確かめ (符号が0でないこと、`site`の範囲、`ctx.jmp`がnullでないこと) だけで、それが破れるのは処理系の誤りである。`extern "C"`の関数の中のpanicはプロセスを止めるので、回復できる誤りの道にはならない

### 失敗の手順

生成したコードから見た、接頭辞ごとの手順は次のとおりである。

- `eml_rt_*` (下の7つのサービスを除く): 致命的な誤りだけで終わる。`services.rs`の`eml_rt_no_case`と`eml_rt_misplaced_yield`もここに入る。前者は合うcaseのない`switch`の、後者はyieldを受ける用意のない所へ戻ったyield (「巻き戻しの地点」「関数の値」) の内部の誤りを記録し、いつも致命的な誤りで終わる。`Err`や捕まえたpanicは、`shim`が置いてから`eml_fatal`で終わる。生成したコードは呼び出しの後で何も確かめない
- `eml_x_*`: 失敗しうる行 (`faults`の行) は、失敗を`Ctx`に置き (`set_fault`)、仮の値を返す。生成したコードは、呼び出しのすぐ後でfaultの語 (`CTX_FAULT`) を確かめる。ほかの誤りは内部の種類のもので、捕まえたpanicと同じく`shim`の致命的な誤りの道で終わる。包みの本体は`eml_fatal`を名指さない。利用者のCの関数の呼び出しの補助`eml_x_c_*`は行ではなく、利用者のpanicを`worker::park_panic`で置き、ほかの誤りは記録して致命的な誤りの道で終わる (「externの失敗」)
- `eml_rt_failed`、`eml_rt_flush`、`eml_rt_fork`、`eml_rt_join`、`eml_rt_landed`、`eml_rt_left`、`eml_rt_pap`、`eml_rt_safepoint`: サービスは、生成したコードが分岐に使う行動の語を返すか、失敗の道が致命的な誤りだけなら値の語を返す。`eml_rt_flush`は結果を持たない

速いモードでヒープの操作が`Err`を返すのは、次の場合だけである: `WrongKind` (`foreign*`の種類か、型の食い違い)、`StaleToken` (空のtokenへの`reuse_in_place`。生成したコードは`reuse_in_place`を呼ばず、tokenの語をそのまま箱にする。「データ」を見る)、`RootMisuse`と`Unrecoverable` (根と回復の操作)、`NoHandler` (探すevidenceが`evv`にない`ev_lookup`と`evv_mask`)、`ev_retire`の`BadEvidence` (状態か外側の`evv`が`()`でないevidence。EPの`prompt$`は先に両方を取るので届かないが、verifierが受け入れる手書きのIRは、たとえば状態を持つ`evidence`の結果を`ev_retire`に渡して届きうる。断ってもヒープは何も変わらない)。どれも生成したコードからは回復できない。だからヒープのエントリは致命的な誤りだけで終わる。

### ヒープのエントリ

ヒープのエントリは、`eml_runtime/src/heap.rs`の表`HEAP`にある。`eml_rt_release`のほかは、`eml_heap`のヒープの操作1つずつの薄い包みである。workerの構造体に触れない (`eml_rt_audit_count`と`eml_rt_audit_code`は読み、`eml_rt_audit_data`はそこへ誤りを記録する。この3つはrunの中でだけ呼べる) ので、生きている`Ctx`を持つコードならどこからでも呼べる。語の引数と結果は`Word`である (物体は`obj`、即値も取りうる所は`tobj`、reuseのtokenは`token`。空のtokenは0の語)。`tag`、`scanned`、`raw`はふつうの整数で、`lin`は真なら0でない値である。どれも`shim`で、`Err`は致命的な誤りでrunを終える。

| 記号 | 引数 -> 結果 | 包む操作 |
|---|---|---|
| `eml_rt_alloc_data` | `tag, scanned, raw, lin` -> 語 | `Heap::alloc_data` |
| `eml_rt_alloc_int` | `n` -> 語 | `Heap::alloc_int` |
| `eml_rt_alloc_float` | `x: f64` -> 語 | `Heap::alloc_float` (`x`のビット列) |
| `eml_rt_dup_slow` | `w` -> なし | `Heap::dup_body` (速いモードでは`Heap::dup`と同じ) |
| `eml_rt_decref` | `w` -> なし | `Heap::decref` |
| `eml_rt_decref_slow` | `w` -> なし | `Heap::decref_body` (速いモードでは`Heap::decref`と同じ) |
| `eml_rt_is_last` | `w` -> 0か1 | `Heap::is_last` |
| `eml_rt_free_block` | `w` -> なし | `Heap::free_block` |
| `eml_rt_release` | `x, keep, n` -> なし | `Heap::is_last`、`Heap::scanned`、`Heap::decref`、`Heap::free_block`、`Heap::dup`の列 |
| `eml_rt_con_at` | `token, tag, scanned, raw, lin` -> 語 | `Heap::con_at` (語の数は`scanned + raw`) |
| `eml_rt_drop_token` | `token` -> なし | `Heap::drop_token` |
| `eml_rt_into_token` | `w` -> 語 | ポインタでない語は`WrongKind`、そうでなければ`Heap::into_token` |
| `eml_rt_reuse_in_place` | `token, tag, scanned, lin` -> 語 | `Heap::reuse_in_place` (`meta`は`layout::data_meta(tag, scanned, lin)`) |
| `eml_rt_audit_dup`、`eml_rt_audit_decref` | `w` -> なし | ポインタでない語は`WrongKind`、そうでなければ`Heap::audit_dup`、`Heap::audit_decref` |
| `eml_rt_audit_field`、`eml_rt_audit_raw` | `w, i` -> なし | 即値は`WrongKind`、そうでなければ`Heap::field`、`Heap::raw` (値は捨てる) |
| `eml_rt_audit_store`、`eml_rt_audit_store_raw` | `w, i, v` -> なし | 即値の`w`は`WrongKind`、そうでなければ`Heap::set_field`、`Heap::set_raw` |
| `eml_rt_audit_unique` | `w` -> なし | ポインタでない語は`WrongKind`、そうでなければ`Heap::is_unique` (値は捨てる) |
| `eml_rt_audit_header` | `w` -> なし | 即値は`WrongKind`、そうでなければ`Heap::meta` |
| `eml_rt_audit_code` | `w, expect` -> なし | `Heap::meta`と`Heap::scanned(w, 0)`。`w`が`Data`の物体で、0番の走査する語が即値で、そのアドレスが`Image.entries`にあり、その行の署名の語が`expect`に等しいときだけ通る。`expect`が`CODE_OF_TAG`なら、物体のタグがその語である (0は断る)。ほかは`WrongKind` |
| `eml_rt_audit_box` | `w, float` -> なし | `float`が0でなければ`Heap::unbox_float` (ポインタでない語は`WrongKind`)、0なら`Heap::unbox_int` (即値でもポインタでもない語は`WrongKind`) |
| `eml_rt_audit_data` | `w, tag, scanned, what` -> なし | `Heap::meta`と`Heap::scanned_len`。`w`が`tag`と`scanned`個の走査する語を持つ`Data`の物体でなければ、`what` (`DATA_UNPACK`、`DATA_SWITCH`、`DATA_RELEASE`、`DATA_STRUCT_UNBOX`) が選ぶ文言の内部の誤りをworkerの構造体に記録する |
| `eml_rt_audit_count` | `which` -> なし | workerの構造体の数え`counts[which]` (`COUNT_BOXES`、`COUNT_UNBOXES`、`COUNT_UNWOUND_FRAMES`、`COUNT_REUSES`) に1を足す |
| `eml_rt_text_payload` | `w` -> 番地 | `Heap::text_payload` |
| `eml_rt_unboxed_ptr` | `w` -> 番地 | `Heap::unboxed_ptr` |
| `eml_rt_unboxed_ptr_mut` | `w` -> 番地 | `Heap::unboxed_ptr_mut` |

速いコードは、`eml_rt_audit_*`のエントリも`eml_rt_into_token`と`eml_rt_reuse_in_place`も呼ばない。これらは検査モードのコードのためにある。ヒープの表でworkerの構造体に触れるのは、`eml_rt_audit_count`と`eml_rt_audit_code` (読む) と`eml_rt_audit_data` (誤りを書く) の3つである。

- `eml_rt_release`のほかのどのエントリも、包む関数の前提をそのまま持ち、生成したコードがそれを守る。`eml_rt_con_at`の`scanned`は、`Data`の`meta`が数の語を要しない範囲にある (`eml_rt_alloc_data`は数の語を持つ物体も作れる)。debugのビルドでは、`tag`が16ビットに収まることと、`scanned`、`raw`が負でないこと、`eml_rt_con_at`の`scanned`が上の範囲にあることを確かめる
- `eml_rt_release`は、操作1つの包みではなく、ほかのエントリが包むヒープの操作の列である。`is_last(x)`なら、走査する語`i`を小さい順に見て、`keep[i]`が0のものに`decref(scanned(x, i))`を行い、その後に`free_block(x)`を行う。そうでなければ、`i`を小さい順に見て、`keep[i]`が0でないものに`dup(scanned(x, i))`を行い、その後に`decref(x)`を行う。子は`Heap::scanned`で読む。これは走査する語の番号で読むので、走査する語が数の語の後ろに並ぶ構築子 (255個以上) でも正しい位置を読む。`n`は構築子の形の走査する語の数である。生成したコードは`n`を`keep`の並びの長さとして作るので、物の大きさと`n`は作り方で一致する。`keep`はmoduleのデータの物`k:` (「値と定数」) のアドレスで、走査する語ごとに1バイトを持つ。バイトは、`release`が変数に束縛する欄なら1、ほかは0である。速いモードはtagを読まないので、エントリはtagを受け取らない。「残さない子を手放してから`free_block`」の順は、Verusの事前条件の連なりではなく、[オブジェクトモデル](object-model.md)の「核の操作」のモデルの前提 (残さない子は呼ぶ側の参照と数える) に頼る。ネイティブのコードは今`share`を呼ばないので、このエントリの共有の数の状態に届くのは`eml_runtime`の単体テストだけである
- `eml_rt_release`は`n`を`usize::try_from`で変え、失敗は致命的な誤り (`WrongLayout`) にする。`keep`はバイト (`&[u8]`) として読むので、どのバイトの値でも未定義の振る舞いにはならない。debugのビルドでは、`x`が走査する語を`n`個持つ`Data`の物体であることと、`keep`のどのバイトも0か1であることを確かめる。エントリは自分の前提を自分のdocコメントのSafetyに書き、実行系のcrateの関数を名指して済ませない。どの欄も`decref(x)`より前、呼ぶ側の参照が`x`を生かしている間に読み、残す子は箱を手放す前に`dup`する
- `eml_rt_con_at`と`eml_rt_drop_token`が受けるtokenは、生成したコードが一意な箱の語をそのまま移した語か、空の語である。速いモードのtokenは箱の語なので、これは`Heap::into_token`が返す語と同じである ([オブジェクトモデル](object-model.md)の「検査モードの token」)
- `eml_rt_text_payload`、`eml_rt_unboxed_ptr`、`eml_rt_unboxed_ptr_mut`は、利用者のCの関数に貸す位置を、来歴を公開した番地 (`expose_provenance`) で返す ([オブジェクトモデル](object-model.md)の「`unsafe`の核」のT16)。どれも借りた物体を`Heap`から1度読むだけで、確保も解放もせず、参照の数も変えない

### `eml_enter`

- `eml_enter(ctx, thunk, entry, argv) -> u64`。thunkが戻れば0を返し、結果は`argv[0..]`にある。`eml_fatal`で切られたら、その符号とsiteを`(code << 32) | site`にして返す。符号は0でない。`Fatal::entered`は、これを`Result<(), Fatal>`に直す。runも、runの外でエントリを試すテストも、この関数で読む
- `Thunk`は既定の規約の関数`unsafe extern "C" fn(ctx, entry, argv)`である。thunkは`argv`から引数を読み、`entry`を呼び、結果を`argv`に書き戻す。stubはthunkをCの規約で呼び、emlのコードの規約については何も知らない
- thunkは`eml_native`が作る。本体を書くのは`thunk::build`で、下ろしと`lower_thunk`がそれをほかの関数と同じ手順で定義する。引数の数ごとでなく、引数の種類と結果の種類の並びごとに1つである。emlの関数のCraneliftのシグネチャは`tail (ctx, 葉...) -> 葉...`で、`tail`の呼び出し規約を使い、最初が`ctx`の語、続くそれぞれの葉が`i64`か`f64`で、結果も葉である。Rustからemlの関数に入るのはthunkを通してだけである。thunkは引数iを`argv[i]`から読み、関数を間接に呼び、結果jを`argv[j]`に書く。`tail`の規約を書くのは`abi::tail_signature`だけ、importを宣言するのは`abi::declare_import`だけである。Cの関数のimportのシグネチャは`eml_native::bridge::c_signature`が作る
- emlのコード、adapter、moduleの補助の関数、thunk、Cの橋渡しの関数は、どれも1つの関数`abi::isa`のフラグでコンパイルする。`opt_level`は`speed`である。ループの中で変わらない計算を外へ出す最適化 (`enable_licm`) は切る。Craneliftはアドレス (`symbol_value`と`func_addr`) を使う所で作り直さないので、ループの外へ出したアドレスは、ループの間レジスタかスタックに残る。違うアドレスをたくさん持つループでは、そのためにレジスタ割り当ての仕事が大きさの2乗を超えて伸びる。切るのはコンパイルの時間のためで、メモリ安全はこのフラグに頼らない。`eml_native`のロードは、フラグの値によらず`readonly`も`can_move`も持たず (「行の下ろし方」)、印のないロードを、Craneliftは見張りより前へ動かさない。`preserve_frame_pointers`を立てるのは、生成したコードからRustの呼び出し元までフレームポインタの鎖をたどれるようにするためである。Rustの関数の側が鎖を保つ保証は、プロファイル用のビルドにだけある (下のフレームの記録)。stack probeはinline (`enable_probestack`と`probestack_strategy=inline`) にし、1ページより大きいフレームがガードページに順に触れるようにする。Windowsはスタックをガードページ1枚ずつ伸ばすので、これが要る。Craneliftのverifier (`enable_verifier`) は、debug assertionsを持つビルドでだけ走らせる。devのプロファイルはdebug assertionsを持つので、どのテストもCIのどのジョブも、すべての関数を確かめる。Core IRとLIRのverifierと同じ規則である。verifierはCLIFの形が正しいことを確かめるもので、メモリ安全の境界ではなく、生成したコードはこれに頼らない。フラグを組むのは`abi::isa(cpu, imports)`だけで、CPU (`isa::Builder`) はホストが渡す。`abi::Imports`は生成したコードのimportを誰が結ぶかを表し、下ろしがホストについて知るのは`Module`とこれだけである。JITのホストは`Absolute`で、読み込みのときにimportをプロセスのアドレスに結ぶ。組んだアプリのobjectは`Linked`で、リンカがimportを同じimageの中に結ぶ。どちらのホストも`is_pic`を立てない。`is_pic=false`でも、moduleが定義する関数とデータの物への参照はPC相対になるので、コードは位置によらない。`is_pic`を立てると、どの参照もGOTからの読み込みになり、COFFにはGOTがない。importの呼び出し (エントリ、Cの関数) を`colocated`にしてPC相対の`call`で呼ぶのは、`Linked`の下ろしである。下ろしは関数を定義する前に、その関数が名指すどの関数も`colocated`にする (「関数の形」)。フラグ`use_colocated_libcalls`はCraneliftが自分で呼ぶlibcallだけに効き、`Linked`だけが立てる。今の下ろしはlibcallになる命令を出さないので、このフラグは今のコードを変えない。JITでは、ローダーはPC相対のアドレスの参照を、x86-64でもaarch64でも±2 GiBの中でだけ解決する。1つのmoduleのコードとデータはすべて、`eml_jit::JIT_REGION_BYTES` (128 MiB) の1つの予約した領域 (cranelift-jitの`ArenaMemoryProvider`) に置き、`eml_jit::jit_builder`がその領域を`eml_jit::host_isa` (このプロセスのCPUと`Absolute`) のISAと一緒に作る。だから`is_pic=false`が出すデータの物と関数へのPC相対の参照は、いつも届く。128 MiBはaarch64の`bl`の届く範囲なので、moduleの中の呼び出しにveneerは要らない。Windowsは予約の全体をコミットするので、領域をこれより大きくしない。領域が尽きたら、読み込みは誤りで失敗する。`Absolute`のimport (`eml_runtime`のエントリ、libcall、Cの関数) は絶対アドレスで参照するので、領域の近くになくてよい。関数ごとにフラグを上書きする手も、大きさで`opt_level`を下げるしきい値もない。`blocking`の呼び出しが使うCの橋渡しの関数は、JITのホストではどのマシンにも属さない自分のmoduleにあり、既定のmemory providerで置く。そのコードは記号を名指さず、受け取ったアドレスを通してCの関数を呼ぶので、領域の規則は要らない (「橋渡しの関数」)
- stubにも生成したコードにも、どの対象でも巻き戻しの情報を登録しない。Rustのpanicがそれらをまたいで巻き戻ることはない。`shim`がエントリの中で捕まえるためである (上の「包みの本体」)
- `JmpBuf`はstub自身のフレームの一部で、`prev`、`ctx`と、呼ばれる側が保存するレジスタを持つ。stubは入るとき、呼ばれる側が保存するレジスタをすべてここに保存し、`buf.prev = ctx.jmp`、`ctx.jmp = &buf` (`CTX_JMP`の位置の欄) とつないでからthunkを呼ぶ。ふつうに戻るときとlongjmpの側では、`ctx.jmp`を`prev`に戻す。入れ子の`eml_enter`はそれぞれ自分のバッファを持ち、`prev`でつながる。asmの中のずれはすべて、`JmpBuf`の`size_of`と`offset_of!`、`CTX_JMP`から求めた`const`のオペランドで、asmの文字列に配置の数を書かない
- 保存するレジスタはABIごとに決まる。AAPCS64ではx19〜x28、x29、x30、d8〜d15、SysV x86_64ではrbx、rbp、r12〜r15、Win64ではrbx、rbp、rdi、rsi、r12〜r15と、xmm6〜xmm15の128ビット全部である。制御のレジスタ (FPCR、x86-64のMXCSR) は保存しない。生成したコードも`eml_heap`もそれを変えないためである
- フレームの記録: stubはどれも、thunkを呼ぶ前に標準のフレームの記録を作る (AAPCS64では、x29がバッファの中に保存したx29とx30の組を指す。SysV x86_64とWin64では下の配置のとおり、rbpが呼び出し元のrbpと戻り番地の組を指す)。だからフレームポインタをたどると、生成したコードからthunkとstubを通ってRustの呼び出し元へ着く。emlのコードの中では、フレームポインタのレジスタをほかの目的に使わず、スタックも切り替えない。ワークスペースのRustのコードがフレームの記録を持つと言えるのは、プロファイル用のビルドだけである。そのビルドは`.cargo/prof.toml`で`cfg(eml_prof)`と`-C force-frame-pointers=yes`を組にして立てる。x86_64のLinuxの既定のビルドは、Rustの関数にフレームの記録を作らない。`hooks::the_frame_chain_reaches_eml_enter`はstubの記録だけを見るのでどちらのビルドでも通り、Rustの関数を挟んでも鎖が`eml_enter`に着くことを確かめる`hooks::frames::the_frame_chain_crosses_a_rust_frame`は、プロファイル用のビルドにだけある。このテストは、フラグなしに`cfg`だけを立てたビルドでは落ちる
- SysV x86_64のフレームの配置: stubはまず`push rbp`と`mov rbp, rsp`をするので、rbpは呼び出し元のrbpと戻り番地の組を指す。`JmpBuf`はその組のすぐ下にあり、stubがthunkを呼ぶときのrspがそれを指す。`push rbp`の後のrspは16の倍数で、`JmpBuf`の大きさも16の倍数なので、thunkを呼ぶ`call`でSysVの揃えが保たれる。`JmpBuf`のrbpの欄はstub自身のrbpで、呼び出し元のrbpは、ふつうに戻るときもlongjmpの側も、その組から`pop rbp`で戻す
- Win64のフレームの配置: stubはSysV x86_64と同じく、まず`push rbp`と`mov rbp, rsp`をする。Win64では呼ぶ側が、スタックポインタのすぐ上に呼ばれる側のための32バイトのshadow spaceを取る。そのため`JmpBuf`は、stubがthunkを呼ぶときのrspの32バイト上、組のすぐ下にあり、`ctx.jmp`はそれを指す。longjmpの側は、`ctx.jmp`から32を引いた値をrspに戻す。xmm6〜xmm15は`movaps`で128ビット全部を保存して戻し、`movaps`は16バイトに揃った番地を求める。`push rbp`の後のrspは16の倍数で、shadow space、枠の大きさ、xmmの欄のずれもどれも16の倍数なので、xmmの欄もthunkを呼ぶ`call`も揃ったままになる
- 入り直しの規則: emlのコードに入り直すRustのエントリは、生の`ctx`を渡し、`eml_enter`や`eml_fatal`をまたいで、`Ctx`への`&`や`&mut`、workerの構造体への参照、`Drop`を持つ値を持たない
- ポインタの規則: スケジューラのループは、workerの`NativeExec` (`crates/eml_runtime/src/exec.rs`) に、runのcallbackが受け取った1つの生のポインタを通してだけ届く。`Exec::with`も`Exec::enter`もどのエントリも、workerの構造体、その核、`Ctx`に、そのポインタから導いたポインタを通して届く。規則は次の5つである
  1. `ctx.runtime`は、そのポインタの欄の場所 (`&raw mut`) から作ったポインタで、最初の項の前に1回だけ置く。ループが戻るときには、巻き戻るときも含めて、guardがそれを下ろす
  2. 置いている間、持ち主への参照はない。`&mut NativeExec`を作らず、`NativeExec::run`は持ち主を名前で読み書きしない
  3. `with`は、核と`Ctx`への2つの`&mut`を欄の場所から作り、2つは閉包が戻ると終わる。`enter`は`eml_enter`をまたいで参照を持たない。タスクの項を開く`cells`の呼び出しは`eml_enter`の前に、`cells::finish`と`WorkerCore::set_end`は後に、それぞれ別に作った借用で行う
  4. workerの構造体は`Ctx`を持たず、`Ctx`もworkerの構造体を持たない。だから、エントリが`ctx.runtime`から作るworkerの構造体への`&mut`と、エントリの`&mut Ctx`は重ならない
  5. `exec.rs`のテストでないコードに`&mut *this`と`&*this`はない。`eml_runtime`のテストでないコードで`eml_enter`を呼ぶのは`exec.rs`の1か所だけで、`set_runtime`で置く所と下ろす所も`exec.rs`に1か所ずつである (`crates/eml_native/tests/placement.rs`)
- ポインタの規則が守るもの: エントリは`ctx.runtime`からworkerの構造体全体への`&mut`を作る。だから、持ち主から作った参照とエントリをまたいで持った参照は、その後で使うとRustのどちらの借用のモデルでも未定義の動作になる。参照を通して作ったポインタを`ctx.runtime`に置いたときも同じである。Miriは`exec::tests::with_then_an_entry_then_with`を両方のモデルで流す ([テスト戦略](../implementation/testing.md)の「`eml_runtime`の検証」)。`with`の中で`this`から作って`with`の中で終わる借用は、どちらのモデルでも未定義の動作ではない。それでも5は、エントリをまたぐ参照がないことを文字の検索で確かめられるように、それを禁じる。Miriは`eml_enter`を動かせないので、`enter`の側の3はplacementのテストとレビューが守る。`Halt::Panicked`の後は`Ctx`を読まず、guardが`ctx.runtime`を下ろすことが、それへのただ1つの書き込みである
- `detached(ctx)`は、`jmp`と`runtime`がどちらもnullであること、つまり`Ctx`がどの`eml_enter`の外にもあり、ほかのスレッドへ移せる状態であることを返す ([オブジェクトモデル](object-model.md) の「`unsafe` の核」のT18)
- stubのあるABIは、AAPCS64 (macOSとLinux)、SysV x86_64 (Windowsでないx86_64)、Win64 (Windowsのx86_64) である
- 速い道の費用: 生成したコードは、`Native`の欄を`ctx + CTX_*`のロード1つで読む。エントリの呼び出しはCの直接の呼び出しで、間に包む層はない。速い道では`shim`と`plain`の費用は同じである。`eml_enter`の1回の往復は約36命令で、Rustがemlのコードに入るたびに払い、emlの関数どうしの呼び出しのたびには払わない ([計測の基準](../implementation/benchmarks.md)の「今の数値」)
- 諦めた最適化: `Ctx`の`heap`を先に置くこと (理由は[計測の基準](../implementation/benchmarks.md) の「`Ctx`の欄の順」にある)。`catch_unwind`を使わない、失敗しうるエントリの形 (`shim`の速い道にはもう費用がないので、2つ目の失敗の手順を足すだけになる)。stubが保存するレジスタを減らすことや、フレームの記録を省くこと (致命的な誤りのlongjmpは呼ばれる側が保存するレジスタをすべて戻さなければならず、プロファイラはフレームの記録をたどる)。3つのstubのほかのasm
- 見直す条件 (戻り): longjmpの側の手で書いた`ret`は、CIのどの対象もRustのバイナリにshadow stack (CET、GCS) やbranch protectionを強いないことを前提にする。rustcは、windows-msvcでは`/CETCOMPAT`を渡さず、aarch64のLinuxでは`branch-protection`を有効にしない。ある対象がこれらを強いると、その対象でだけ`fatal::`のテストが落ちる (Windowsでは終了コード`0xC0000409`、ほかではその`ret`でのSIGILLかSIGSEGV)。原因は保存するレジスタの一覧ではなく、この方針である。そのときはstubを設計し直す
- 見直す条件 (巻き戻しの情報): `shim`の中の`catch_unwind`が捕まえるpanicは、その上のフレーム (stubと生成したコード) の巻き戻しの情報を要しない。要する対象があれば、その対象で`a_shim_cuts_to_enter_on_an_error_and_on_a_panic`が落ちる。そのときの代わりの手は、`shim`が生成したコードの確かめる状態を返し、生成したコードが`eml_fatal`を呼ぶ形である。変わるのは`eml_rt_*`の手順だけである

### `eml_fatal`

- `eml_fatal(ctx, code: i64, site: i64) -> !`は`plain`のエントリである。`code`が0でないことをどのビルドでも`assert!`で、`site`が32ビットに収まることと`ctx.jmp`がnullでないことを`debug_assert!`で確かめ、いちばん内側の`eml_enter`へlongjmpする。その`eml_enter`は`(code << 32) | site`を返す。cfg `eml_asan`を立てたAddressSanitizerのビルドでは、longjmpの前に`__asan_handle_no_return()`を呼び、飛び越えるフレームのスタックの印を消させる。ただし、使っているスタックが64 MiBを超えると、compiler-rtはこの呼び出しを無視し、警告を1回だけ出す ([テスト戦略](../implementation/testing.md)の「AddressSanitizer」)
- 何も記録しない。誤りを見つけたコードは、`eml_fatal`を呼ぶ前に、符号が決める場所へ中身を移す。入れ子の`eml_enter`をまたいで投げ直すのは、同じ符号とsiteでの`eml_fatal`の呼び出しである
- `Fatal { code: u32, site: u32 }`。`eml_enter`を呼んだRustのコードは、`Fatal::entered`で`Err(Fatal { code, site })`を受け、符号ごとに中身を読む。エントリの中の入れ子の`eml_enter`も同じで、内側の呼び出しはそのエントリに`Fatal`を返し、エントリがどうするかを決める
- 符号0は致命的な誤りの符号にならない。0を通すと、`eml_enter`の結果の語が0になり、`Fatal::entered`がふつうに戻ったと読むためである。`eml_fatal`は冷たい道なので、releaseのビルドでもこれを確かめる
- 符号の表。符号を足すときは、これらの隣、`eml_runtime/src/enter.rs`に定め、中身のありかと一緒にここへ行を足す

| 符号 | 名前 | 中身 |
|---|---|---|
| 1 | `FATAL_PANICKED` | なし。`shim`がRustのpanicを捕まえた (内部の誤り) |
| 2 | `FATAL_FAULT` | `ctx.take_fault()`が`Some(fault)`を返す。`HeapError`は`Fault::Heap`として届く |
| 3 | `FATAL_RECORDED` | workerの構造体にある誤り。`worker::record`が記録する (「実行の始めと終わり」) |

- 致命的な誤りの規則: longjmpがまたぐのは、emlのコードのフレーム、thunk、誤りを見つけた1つのエントリと`eml_fatal`のRustのフレームだけである。そのRustのフレームは、呼び出しの時点でデストラクタを持つ値を持たない。戻らない移動は、この致命的な誤りのlongjmpだけである
- `eml_runtime`のライブラリ (`src/`) の中で`eml_fatal(`が現れてよいのは、`src/entries.rs` (マクロの`shim`の腕) と`src/enter.rs` (宣言) だけである。テストは直接呼んでよい。包みの本体は`eml_fatal`を名指さない

### 対象

`eml_runtime::SUPPORTED`は、stubのある対象、つまりWindowsでないaarch64と、x86_64 (SysVとWin64) で真である。ほかの対象 (Windowsのaarch64と、aarch64でもx86_64でもないISA) では偽で、そこでも`eml_enter`はあるが、呼ぶとプロセスが止まる (panicは`extern "C"`の境を越えられない)。ネイティブのコードを走らせる側は、`eml_enter`を呼ぶ前に`SUPPORTED`を見て断る。ライブラリはどの対象でもビルドできる (stubのテストは、stubのある対象でだけ組める)。

## `Image`

ネイティブの実行系は、プログラムについての事実を`Image` (`eml_runtime::image`) からだけ得る。ここの型はどれも`#[repr(C)]`である。読み込み1つの`Image`は、その読み込みが新しく定義した関数、値、PAPのアダプタ、関数の値のエントリと、`c:`のslotを新しく定義した`blocking`のCの関数だけを行に持つ。実行系は、マシンのすべての読み込みの`Image`を、増えるだけの1つの列`eml_runtime::Loads`から引く。位置のファイルは読み込みごとの`files`にあり、行はその読み込みの`files`を引く。ほかの読み込みのファイルの番号には付け直さない ([LIR](lir.md)の「追記」)。

`App`と`Image`の表は、下ろし (`lower::program`) がmoduleのデータとして書く。書くのは`eml_native`の`image.rs`の`emit`だけで、行の型ごとに書く関数が1つある。どの関数も、その型の欄をすべて並べた分解の形を持つので、欄が増えればコンパイルできない。番地はどれも再配置 (`write_function_addr`と`write_data_addr`) で書き、空の配列と文字列はnullのポインタを持つ。表と、文字列とCの引数の類の番号を置く塊は、名前のない読み取り専用の物である。値のslotは0で埋めた書ける物のままで、名前で引く (「値と定数」)。根の`App`は宣言せずに`Lowered.root`で返す。JITのホストはそれを名前のない読み取り専用の物として宣言して定義し、finalizeの後に`get_finalized_data`の番地から`&App`を読む。表は読み込みの後に変わらず、動かず、moduleの領域とともにマシンが終わるまで生きる。出どころの表 (「出どころの表」) は`Image`に入れず、`FnRow.sites`と`files`は入れる。

`emit`は、読み戻しが比べるもの (`image::Readback`) も返す。書いた欄の列、塊に置いた中身の元のバイト、根でない物それぞれの番地とバイト数である。欄1つは、型の名前、行の添字、欄の名前と、書いた値 (整数、関数の番地、データの物の番地と足す数、nullのどれか) である。中身1つは、`Str`か`Slice<u8>`の欄と、塊に置く前の元のバイト (名前、文字列、Cの引数の類の番号そのもの) である。塊から切り出したバイトと比べると、置き場所や長さの誤りが両方に同じく現れるので、元のバイトと比べる。debugビルドのJITのホストは、読み込みのたびに、finalizeした`App`を`walk.rs`で読み戻す。どの行もその型の欄をすべて並べた分解の形で読み、欄ごとに書いた値と比べる。`Str`と`Slice`は、指す範囲が`emit`の定義した物1つの中にあり、行の型に揃うことを確かめてから読む。nullにならない関数のポインタ (`CCall.bridge`) は、語のまま比べてから行を読む。塊の中身 (関数とファイルの名前、文字列の定数、Cの関数の名前と引数の類の番号) はバイトで比べる。違えばpanicする。だから`emit`の置き場所の誤りは、表の欄でも塊の中身でも、その読み込みで見つかる。コード生成器とホストのcrate (`eml_native`、`eml_jit`) の`src/`で行の型 (`App`、`Image`、`Doors`、`DoorRow`、`FnRow`、`SiteRow`、`DatumRow`、`MaskRow`、`PapRow`、`CodeRow`、`CRow`) を`<型> {`と書くのは、`eml_native`の`image.rs`と`eml_jit`の`walk.rs`の`let`の分解の形だけである (`eml_native`の`tests/image.rs`の`image::one_producer`)。

- `Image { functions: Slice<FnRow>, files: Slice<Str>, data: Slice<DatumRow>, paps: Slice<PapRow>, entries: Slice<CodeRow>, c: Slice<CRow>, panic_effect: u32, io_effect: u32 }`。`Str { ptr, len }`はUTF-8の文字列、`Slice<T> { ptr, len }`は配列で、空の配列はnullのポインタを持ちうる
- `panic_effect`と`io_effect`は`core.Prelude.Panic`と`std.Prelude.IO`のマシンの番号で、プログラムのエフェクトの表にそのエフェクトがなければ`NO_EFFECT` (`u32::MAX`) である。下ろしが`lower::State`の表から名前 (`ExternEffect::{Panic, Io}`の行の名前) で引いて書く。実行系がこれを読むのは`eml_rt_failed`だけである (「externの失敗」)
- `FnRow { name, code, size, sites, value }`は関数1つで、名前、コードの範囲`[code, code + size)`、その関数自身のfaultの地点 (文の順)、その関数の静的なクロージャを持つ`DATUM_FN`の行のslot (なければnull。「関数の値」) を持つ。地点は、関数のコードのアドレスと、その関数の`sites`の添字の組で表す。だからプログラムのほかの部分で変わる番号はコードに現れない
- `SiteRow { file, line, column }`は地点のソースの位置で、失敗を上げる文の出どころの位置である ([LIR](lir.md)の「出どころ」)。`file`は`files`の添字で、`NO_FILE` (`u32::MAX`) は位置のない地点を表す
- 実行系は、コードのアドレスから関数を、`code`の順に並べた行の二分探索で探す。並べるのは読み込みごとに1回で、探すのは冷たい道だけである。どの行の範囲にもないアドレスは、関数`<native code>`として報告する
- `DatumRow { kind, bits, text, code, slot, items }`は読み込み時の値1つである。`kind`は`DATUM_STRING` (0。中身は`text`)、`DATUM_BIG_INT` (1。`bits`を`i64`として読む)、`DATUM_FLOAT` (2。中身は`bits`)、`DATUM_FN` (3。静的なクロージャで、`bits`は引数の数、`code`はエントリのコード。「関数の値」)、`DATUM_EMPTY_MUT_ARRAY` (4。空の`MutArray`で、中身はない)、`DATUM_EFFECT` (5。エフェクトのマシンの番号で、`bits`)、`DATUM_MASK` (6。マスクの項目で、`items`。「エフェクト」)、`DATUM_SIG` (7。`sig_word`が書けないエントリの署名の語で、`bits`。下の`CodeRow`)、`DATUM_C` (8。`blocking`のCの関数の`CRow`の、このimageの`c`での添字で、`bits`。下の`CRow`) のどれかである。`items`は`Slice<MaskRow>`で、`MaskRow { keep, skip, effect }`は項目1つで、型は`eml_heap::MaskItem`そのものであり、`effect`はマシンの番号である。ほかの種類の`items`は空である。`slot`はmoduleの書けるデータの物で、8バイトにそろい、どの種類でも8バイトである。1回だけ読み込むマシンでは、実行系はrunごとに、最初のエントリの前に、ヒープの種類 (0から4) の値を凍結した領域に不死の物体として作り、その塊をworkerのヒープに付けて、それぞれの語をそのslotに書く。`DATUM_EFFECT`と`DATUM_SIG`のslotには`bits`をそのまま書き、`DATUM_C`のslotには`c[bits]`の行の番地を書き、`DATUM_MASK`のslotにはその行の`items`の番地を書く (「データ」)。2つの番地は、provenanceが残るように、整数でなくポインタとして書く。`c`に行のない添字の`DATUM_C`があれば、どのslotも書く前に内部の誤りで断る。定数は、`eml_runtime::constants`の関数と、文字列には`alloc_string_immortal`で作る。生成したコードは、値をそのslotからのロード1つで読む。セッションは、runごとでなく読み込みごとに1回だけ作って書く (下の「セッション」)
- `PapRow { rest, code }`は、`rest`個の引数を待つPAPのアダプタ1つのコードである (「関数の値」)
- `CodeRow { code, sig }`は、このimageが作りうる関数の値のエントリのコード1つである。`entries`は、そのすべて、つまりクロージャのエントリ`c<k>:<f>`とPAPのアダプタを、署名の語`sig`と一緒に持つ。語は`sig_word`のもの (クロージャの後の引数の数に、`F64`の結果なら1ビット、`F64`の引数ごとに1ビットを足したもの) である。`sig_word`が書けない署名 (添字47以降に`F64`の引数を持つもの、引数が65535個より多いもの、引数が65535個でそのどれかか結果が`F64`のもの) は、このimageだけの語を持つ。その下の16ビットはすべて1で、上のビットも立ち、`sig_word`の書く語ともタグとも等しくない。下ろしは、その語を`lower::State`の1つの表から取り、`entries`の行と、データの物`w:`のslot (`DATUM_SIG`の行。runは`bits`をそのまま書く) に入れる。`entries`は検査モードの下ろし方が埋め、速いモードは空のままにする (速いモードのimageは`DATUM_SIG`の行も持たない)。読むのは`code`の監査だけである (「ヒープのエントリ」)
- `CRow { name, params, ret, call, dtor }`は、`blocking`のCの関数1つである。宣言の名前 (`Str`)、引数ごとの類の番号 (`Slice<u8>`)、結果の類の番号 (`u8`)、橋渡しと呼ぶ先 (`CCall`。これも`#[repr(C)]`である)、結果がハンドルならその型のdtorを持つ。下ろしは、橋渡しを宣言の署名の橋渡しのimport`eml$bridge$<引数>$<結果>`への再配置で、呼ぶ先を宣言の記号のimportへの再配置で、dtorをdtorの記号のimportへの再配置で書く (「橋渡しの関数」)。どの欄も静的なデータで書けるように、宣言 (`CFunction`) へのポインタは持たない。引数の類は`C_PARAM_INT`、`C_PARAM_FLOAT`、`C_PARAM_UNBOXED_ARRAY`、`C_PARAM_MUT_UNBOXED_ARRAY`、`C_PARAM_TEXT`、`C_PARAM_HANDLE`、`C_PARAM_NO_ARG` (0から6)、結果の類は`C_RET_VOID`、`C_RET_INT`、`C_RET_FLOAT`、`C_RET_HANDLE` (0から3) で、`eml_extern::CParam`と`CRet`の変種の順である。`Int`の類は幅を持たない。`blocking`の呼び出しは`Int`の引数を生の語のまま渡し、狭める確かめは生成したコードが済ませるためである。宣言から番号を作るのは`c_param_class`と`c_ret_class`である。`blocking`の呼び出しのエントリが読むのは、名前、類、`call`、`dtor`だけである。`c`は、その読み込みが`c:`のslotを定義した関数の行を、slotの順に持つ。`DATUM_C`の行と`c`の行を並べるのは`lower/root.rs`の`datum_rows`だけである。新しく定義した値を順にたどり、`DATUM_C`の値ごとに`c`に行を1つ足して、その添字を`bits`にする。生成したコードは`blocking`の関数を`DATUM_C`のslotの値 (行の番地) で名指し、受け付けと取り出しのエントリは、その番地をマシンのすべての読み込みの`c`の中の行として引く。`c:`のslotは名前ごとに1つなので、関数の行は、そのslotを定義した読み込みの`c`に1つだけある (「Cの関数の呼び出し」)
- slotを書いた後、`Image`は読むだけになる。だから`Image`は`Sync`で、呼ぶ側が待っている間にworkerのスレッドがそれを読む。slotと定数を書くのは、runごとに、そのrunの最初のエントリの前である。1つの`Image`のrunは重ならない (`run`の約束で、`NativeMachine`の`run`と`call`は`&mut self`を取る) ので、書く間にslotを読むコードはない。コードはslotと、それが指す定数を同期なしに読むので、runのコードを動かすネイティブのどのworkerのヒープも、コードを動かす前にそのrunの塊を付ける。runは`sequence::run`の前にslotを書いて塊を作り、どのworkerのfactoryも、自分のヒープにそれを付けてからループを動かす。どの項も、すべてのworkerの`Ctx`ができるまで始まらない ([スケジューラ](scheduler.md)の「runの手順」の始まりの柵)
- `Entrances { main, argv, result_rc, root_result, start, resume, resume_io, job }`は、runがコードに入る所である。`Door { thunk, code, params }`は`eml_enter`が呼ぶ関数1つで、`thunk`を`code`と項の`argv`で呼ぶ。`params`は`thunk`が`argv`から読んで渡す語の数で、ふつうは`code`の関数の仮引数の数である。`job`の`Door`だけは、`thunk`が読んだ1語の後に`()`を足す。また、始めの関数のないrunの`main`では、呼ぶ側が引数を自分で`argv`に置いてよく、そのとき`params`は0である (`NativeMachine::call`がそうする)。`main`と`argv`は根の項の`eml_enter`の引数で、`result_rc`はエントリの結果がrunの手放す数える語かどうかである。そのエントリは、`root_result`があればそれで、なければ`main`である。`root_result`があれば、`main`は始めの関数で、`root_result`は根の`Task`を受け取るエントリである。runは、`root_result`があれば、`main`の後の結果の項でそれを呼ぶ。下ろしは、プログラムに始めの関数があれば、それを`main`に、エントリを`root_result`にする。`start`、`resume`、`resume_io`、`job`は、タスクの項と仕事の項がコードに入る所である。どれも、入る先のコードをmoduleに読み込んだときだけある。下ろしは、プログラムが`std.Async`を読み込むとき、`start`、`resume`、`resume_io`を、コンパイルした`std.Async.start_task`、`resume_task`、`resume_io`の`Door`にする。プログラムが`par`か`std.Async.fork_job`を持つとき、`job`を`eml$apply$1`の`Door`にする。`job`のthunk`eml$thunk$job`は`argv[0]`の語を読み、`()`と一緒に`eml$apply$1`に渡して、結果を`argv[0]`に書く。`params`は1である。下ろしの`State`は、どれかの読み込みが要したこの4つの入る所を覚え、後の読み込みは、そのプログラムが要さなくても、それを書く。thunkと入る先は、moduleがすでに定義した物を名前で宣言し直して指す。セッションでは、前の入力のコードがセッションの根から届いたまま、入力ごとのプログラムは入口の届くものだけを持つ。たとえば前の入力の束縛に残した閉包が`compute`の仕事を出すとき、後の入力のプログラムは`fork_job`を持たないが、runはその仕事の項に入る。AOTのホストの読み込みは1つなので、これは何も変えない。thunkは`argv`の語をそのまま仮引数に渡すので、`load`はどのビルドでも、3つの関数の引数と結果のReprが`eml_extern::RuntimeEntry`の決まった形と同じかを確かめ、違えば何も作らずに`LoadError::Door`で断る。下ろしは、根の項の`main`と`root_result`、3つのタスクの項、`job`のthunkを、プログラムの関数と同じ手順で定義し、同じ1回のfinalizeに入れる。thunkは種類の並びごとに1つで (3つのタスクの項は`[i] -> [i]`、`[ii] -> [i]`、`[iii] -> [i]`)、並びの同じ入る所は1つのthunkを使い、すでにある名前のthunkは定義し直さない。runは、`Door`のない入る所に入る項を、`cells`もヒープも使う前に内部の誤りで止める (「実行の始めと終わり」)。タスクの項と仕事の項は`argv`でなく、workerの自分の3語で入る (「実行の始めと終わり」)。`start`は、タスクを始めるときに入る所である。`argv[0]`はタスクの閉包で、始める行が`Registry::start`に渡した語を、タスクのIDへ移し戻したものである。`std/Async.em`では、これは`std.Async.start_task`の引数で、型は`Unit -> <IO, Async> Unit`なので、動かすには`Async`のハンドラが要る。`resume`は、待っていたタスクを`Resume`の項で再開するときに入る所である。`argv[0]`は継続である。`argv[1]`は起こしで、`Wake`の生のタグ (`cells::WOKE`、`cells::CANCELLED`) を`enum`のReprで持つ。これは箱に入れた語ではない。継続は関数の値なので、引数を箱に入れて受け取る。`argv[2]`は`()`で、継続は起こしを取る。これらは`std.Async.resume_task`の引数を、その仮引数のReprで並べたものである。`resume_io`は、操作の待ちからタスクを`ResumeIo`の項で再開するときに入る所である。`argv[0]`と`argv[1]`は`resume`と同じで、`argv[2]`は操作の番号を生の`int` (`OpId`のRepr) で持ち、継続は`std.Async.resume_io`が作る、起こしと操作の組を取る。これらは`std.Async.resume_io`の引数を、その仮引数のReprで並べたものである。項の種類ごとに入る所を分けるので、どの`Door`も自分の仮引数に合わない項を受けない。`job`は、仕事の項が入る所である。`argv[0]`は仕事の閉包で、`Door`は仕事の終わりを`argv[0]`に残す。下ろしたコードが作る仕事の項は、ほかのworkerが取った`par`の右の子と、`compute`の仕事だけである (「`par`」、「タスク」)。どちらの閉包も、1つの`()`を待つ関数の値である
- `Doors { main, root_result, start, resume, resume_io, job, result_rc, argv }`は、1回のrunの入る所を、静的なデータで書ける形にしたものである。`DoorRow { thunk, code, params }`は`Door`を書いた行で、`thunk`が`None`ならその入る所はない (`DoorRow::ABSENT`は`thunk`がなく、`code`がnullで、`params`が0の行である)。`result_rc`は0でなければ真で、`argv`は根の項の`argv`に要る語の数で、0にならない。`Doors::entrances(argv, shown)`は、それに当たる`Entrances`を作る。テストの外で`Entrances`を作るのはこの関数だけで、`main`がなければpanicする。下ろしは読み込みごとに`Doors`を`App.doors`に書く。`argv`は、`main`と`root_result`の関数のそれぞれで仮引数の数、結果の数、1の最大を取り、その大きいほうである。`result_rc`は、エントリの結果がちょうど1つで数える語のときに1である。JITのホストは、根の項に入るたびに、`Loaded`が指す読み込みの`App.doors`でこの関数を呼ぶ。例外は`NativeMachine::call`だけである。これは`unsafe`でテストのためだけの関数で、最後の読み込みの`Doors`から作った`Entrances`の`main`を、自分で書いた`Door`のリテラル (`params`は0) に置き換え、`root_result`と`result_rc`も置き換える。テストの外で、`Doors::entrances`のほかに`Door`を作るのはここだけである
- `App { abi, image, doors }`はアプリの根で、組み込んだ実行系のABIの印への番地`abi`と、`Image`と`Doors`を持つ。`abi`は、importのデータ`eml_abi_<ID>` (`abi::SYMBOL`) への再配置である (「ABIの識別子」)。どの欄も`pub`で`#[repr(C)]`なので、静的なデータとして書ける
- `Options { census, stack }`。`census`は`Census::Skip`か`Census::Check`で、`stack`はrunが始めるworkerのスレッドのスタックに予約するバイト数である。既定は`Skip`と`WORKER_STACK`である。`eml_runtime`は自分ではOSのシグナルの関数を呼ばない。どのスレッドがSIGINTとSIGTERMを塞ぐかは、`eml_sched`のrunの手順が決める ([スケジューラ](scheduler.md)の「runの手順」)

## ABIの識別子

アプリのオブジェクトはコンパイラに組み込んだ`eml_runtime`に合わせて作り、アプリは、それとは別にビルドした実行系のライブラリの`eml_runtime`とリンクする。2つが同じABIを持つかは、`eml_runtime::abi`の識別子で確かめる。識別子は`<前半>_<後半>`の形で、どちらも小文字の16進16桁である。前半は下の文`text()`の識別子で、後半は実行系の閉包のソースの要約である。

- `abi::text()`は、生成したコードと、そのコードを作る下ろしやパスが頼る事実を、1行に1つずつ決まった順に書いた文である。行は次の種類で、この順に並ぶ
  - `eml <版>` (workspaceの版)
  - `heap <名前>=<値>`。`eml_native`の`mem.rs`が`eml_heap`から取り込む定数と、取り込んだ型やmoduleの項目 (`Word::IMM_TAG`、`Meta::KIND_SHIFT`、`Kind`の変種の番号、`layout::WORD_BYTES`など) の値である。本体の語の位置 (`layout::BODY_LENGTH_WORD`、`BODY_FIRST`、`UNBOXED_COUNT_WORD`、`UNBOXED_FIRST`、`COUNT_WORD`、`EXTENDED_FIRST`) もここに入る。`layout::data_first(n, array)`、それを渡した`slot_byte_offset`、`layout::data_scan(n, array)`は、`n`が0、1、255、256のときを、`array`の両方の値で書く
  - `ctx <名前>=<値>`。`CTX_YIELD_TARGET`、`CTX_YIELD_ABORT`、`CTX_FAULT`、`CTX_STOP`、`CTX_STACK_LIMIT`、`CTX_JMP`、`CTX_CLOCK`である
  - `layout <型>.<欄>=<ずれ> size=<大きさ> align=<そろえ> type=<型の名前>`と`layout <型>=<大きさ>`。`image.rs`の`#[repr(C)]`の型すべて (`App`、`Doors`、`DoorRow`を含む) と`eml_cabi::CCall`について書く。`MaskRow`は`eml_heap::MaskItem`の別名だが、ほかの行と同じく欄を並べる。欄は型を`..`なしで分解して並べるので、欄が増えると`abi.rs`がコンパイルできない。欄の型の名前 (`std::any::type_name`) は、大きさの変わらない型の変更 (`Slice<A>`から`Slice<B>`、ポインタから整数) も見せる。名前はRustのコンパイラの版で変わりうるので、版を変えたら識別子を書き直すことがある
  - `const <名前>=<値>`。`image.rs`の公開の定数すべて (`C_PARAM_*`と`C_RET_*`を含む)、`PAR_RECORD_BYTES`、検査モードの監査の語 (`worker`の`COUNT_*`と`DATA_*`) と、`eml_native`が名指す型に付いた定数と変種 (`DoorRow::ABSENT`、`Kind::I64`、`Kind::F64`。`const <型>::<名前>=<値>`と書く) である。監査の語はアプリのコードに現れないが、`eml_native`が名指す定数を1つの規則で載せる
  - `encode <呼び出し>=<値>`。コンパイラの側が値を作り、ライブラリの側が読む関数の標本である。`at_word`、`sig_word` (`sig_word`が書けない境の形も含む) と、`c_param_class`と`c_ret_class`の変種ごとの値を書く。`eml_extern`と`eml_cabi`の関数もこの種類に入り、今は`CInt::code`の変種ごとの値を書く。コンパイラがコードに書き、ライブラリが`CInt::from_code`で読むためである。関数の本体の規則は定数の行に現れないので、値で書く
  - `tag <名前>=<値>`。標準ライブラリのデータの型のタグと番号のうち、実行系の本体が値を作るか読むときに使うものである。`Bool` (`FALSE`、`TRUE`)、`Ordering` (`LT`、`EQ`、`GT`)、`IOErrorKind` (`IO_*`)、`std.Async.Wake` (`WOKE`、`CANCELLED`)、操作の記録の結果 (`FAST_*`、`OUTCOME_*`) を書く。標準ライブラリはコンパイラに組み込まれ、本体はライブラリにあるので、並びを変えれば識別子も変わる。実行系は組 (タプル) を作らないので、組のタグの行はない
  - `entry <記号> <引数> <結果> <類>`。速いモードのエントリすべてを、記号の順に書く。引数は`Kind`ごとに`i`か`f`を並べたもので、引数がなければ`-`である。結果は`i`、`f`、`-`のどれかである
  - `extern fn`、`extern type`、`extern effect`、`extern entry`。`eml_extern`の`Extern::ALL`、`ExternType::ALL`、`ExternEffect::ALL`、`RuntimeEntry::ALL`の行を、表の順に書く。書くのは`eml_extern::text::rows()`で、継ぎ目の要約値([継ぎ目](seam.md)の「要約値」)も同じ行を使う。行の型(`FunctionRow`、`TypeRow`、`Address`、`EffectRow`)は`..`なしで分解するので、欄が増えると`rows`がコンパイルできない。誰が語を手放すか(`borrowed`、`held`)、Repr、印のどれかが変われば、識別子も変わる
- 識別子`abi::ID`の前半は、`text()`のFNV-1a-64で、`abi.rs`にリテラルで書く。単体テスト`abi::tests::the_id_is_the_hash_of_the_text`が`text()`から計算し直して前半と比べ、違えば貼る値を示して失敗する。記号の名前はリテラルでなければならないので、`const`の計算にはしない
- 後半は、`eml_runtime`の`build.rs`が計算する要約で、環境変数`EML_RUNTIME_SOURCE`でcrateに渡す。`text()`には入らない。入力は、workspaceの根の`Cargo.toml`と`Cargo.lock`と、閉包のcrate (`eml_heap`、`eml_extern`、`eml_io`、`eml_cabi`、`eml_sched`、`eml_steps`、`eml_runtime`、`eml_tls`、`eml_gui`、`eml_prof`、`eml_rtlib`) のディレクトリの下のファイルすべてである。crateの直下の`tests`、`examples`、`benches`と、名前が`.`で始まるものは読まない。ファイルごとに、workspaceの根から見て`/`で区切ったパス、NUL、8バイトのリトルエンディアンの長さ、中身を、パスのバイトの順に並べ、そのFNV-1a-64を取る。ない入力があれば、ビルドが失敗する
- 閉包のcrateはfeature、対象、profile、`cfg(eml_prof)`によらずすべて読むので、要約もそれらによらない。絶対のパスは入らないので、同じ木を別の場所にチェックアウトしても要約は同じである。閉包のディレクトリに、ふつうのファイルとディレクトリのほかのもの (シンボリックリンク、FIFO、ソケット) があれば、そのパスを示してビルドが失敗する。gitが追跡していないファイルを閉包のディレクトリに置いても要約は変わるが、そのときは識別子が合わないという誤りになり、黙って通ることはない。build scriptは、ルートの`Cargo.toml`と`Cargo.lock`、読んだファイルすべてと、crateの直下より下の歩いたディレクトリを`rerun-if-changed`に出す。crateのディレクトリそのものは出さないので、`tests`の下を編集しても`eml_runtime`は組み直されない。見張るディレクトリの下に`.`で始まるファイル (エディタのスワップファイルや、instaの`.pending-snap`) を置くと、要約は変わらないがbuild scriptが流れ直し、`eml_runtime`から上が組み直される。費用が増えるだけである
- 要約は`eml_runtime`のbuild scriptが計算し、閉包のcrateはそれぞれ別にコンパイルされる。cargoはこの2つが新しいかを別々に記録するので、要約が組んだコードのソースを表すのは、次の2つが成り立つときである。1つは、要約が読むファイルを変えると、そのファイルの更新時刻が、同じtargetのディレクトリで前にcargoを流したときより新しくなること。もう1つは、cargoが走っている間に要約が読むファイルが変わらないことである。このとき、要約が読むファイルを変えると、cargoは同じ実行の中でbuild scriptを流し直してcrateを組み直し、どちらも今の木を読む。新しいtargetのディレクトリや新しいチェックアウトでは、1つ目がいつも成り立ち、cargoが走っている間に編集しなければ2つ目も成り立つ。`nix build`とCIはこれに当たる。成り立たないとき (残したtargetのディレクトリの下でファイルを更新時刻の古いものと入れ替えたときや、ビルドの間に編集したとき) は、cargo自身の成果物が古いソースと新しいソースを混ぜることがあり、要約も同じ限りを持つ。新しいtargetのディレクトリで組み直せば、保証は戻る。crateの直下に新しく置いたファイルやディレクトリも、条件の外にある。要約には入るが、build scriptは流れ直さない。コンパイルに入るのは読むファイルがそれを名指したときで、その編集が流し直しを起こすので、コードとの食い違いにはならない。それでも要約は木と食い違ったままで、`target/debug`と`target/rtlib`で要約が違うこともある。そのときは、そのcrateの`Cargo.toml`の更新時刻を新しくするか、`cargo clean -p eml_runtime`する。`eml_runtime`の結合テスト`source::the_second_half_of_the_id_is_the_digest_of_the_tree`は、木から要約を計算し直して、テストのバイナリの`abi::ID`の後半と比べる。見つかるのは、そのtargetのディレクトリとprofileで組んだ要約が木より古いときだけである。`target/rtlib`のライブラリや配った`eml`の要約は見ない。build scriptが流れ直して要約は木と合うのに、crateが組み直されなかった食い違いも見つからない
- 閉包のcrateのコンパイルの入力は、どれも要約が読むファイルでなければならない。ライブラリの実際の入力を要約の読むファイルと比べるのは`nix/runtime.sh`で、変種ごとに、cargoがアーカイブに書くdep-info (rustcが読んだファイルと、build scriptが名指したパス) を読み、外れたパスがあれば止まる。dep-infoに現れない入力は、この検査の外にある。build scriptが名指さずに読むファイル、手続きマクロが読むファイル、コンパイルのときの環境変数 (`env!`、`option_env!`)、コンパイラの構成だけが組むファイルである。`nix/crate-graph.sh --check`は次の3つを確かめる。`build.rs`の閉包の表が、すべてのfeatureで、既定のビルドとプロファイル用のビルドのどちらでも、`eml_rtlib`からnormalとbuildの辺で届くworkspaceのcrateと同じであること。閉包のcrateの読むファイルが、`include!`、`include_str!`、`include_bytes!`、`#[path]`で`../tests/`、`../examples/`、`../benches/`の下のファイルを取り込まないこと。これは文字の上の検査なので、コンパイラの構成だけが組むファイルも見るが、見るのはこの3つのディレクトリだけである。閉包のcrateが`build.rs`を持つのは、`Cargo.toml`に`build = "build.rs"`の行があるときだけであること。build scriptはcrateの直下に新しく置いたファイルでは流れ直さないので、build scriptを足せば、見張っている`Cargo.toml`も変わる
- 実行系は、`static MARK: u8`を記号`eml_abi_<ID>` (`abi::SYMBOL`) で公開する。`App.abi`はこの記号の番地である。コンパイラの`eml_runtime`とライブラリの`eml_runtime`の識別子が違えば、オブジェクトが取り込む記号をライブラリが定義せず、リンクが失敗する。JITのホストは、エントリの表を引く関数で、記号`eml_abi_<ID>`にどちらのモードでもそのプロセスの`MARK`の番地を答える
- 前半が示すのは、コンパイラの`eml_runtime`とライブラリの`eml_runtime`が同じ`text()`を持つことである。後半が示すのは、上の条件の下で、ライブラリの閉包がコンパイラのものと同じソースを持つことである。`eml_native`はコンパイラの`eml_runtime`と同じcargoのビルドで組むので、別々に組むのはこの2つの`eml_runtime`とその閉包だけである。呼ぶエントリの名前も、同じ仕組みで1つずつ確かめる。呼んだエントリはどれも未定義の記号で、ライブラリが定義しなければリンクが失敗する
- 識別子をcrateの版かgitのrevisionだけから作る形は採らない。版は開発の間に変わらず、revisionにはbuild scriptと`.git`が要る。ABIを始まりにだけ確かめる形も採らない。合わないアプリは、その前に合わないコードをリンクしている。だから確かめはリンクの時に行う
- 文に書けないことは、前半には現れない。thunkのシグネチャ、`tail`の呼び出し規約、ISAの旗、slotの種類やimageの欄の意味、エントリの本体が引数にすることのうちexternの行が書かないこと、名前の付いた定数を通さずに標準ライブラリのデータの型のタグや構築子の並びに頼る本体である。このうちthunkのシグネチャ、`tail`の呼び出し規約、ISAの旗は`eml_native`に書いてあり、閉包の外にある。コンパイラの側は、同じcargoのビルドで組むコンパイラ自身の`eml_runtime`と合う。要約が覆うのは閉包の側だけで、閉包の側の変更はソースの変更なので、上の条件の下では後半が変わる。ソースが同じなら、前半のリテラルも同じファイルにあるので同じになり、同じ条件の下では、リンクのときに前半だけが違うことはない。それでも前半を名前に残すのは、手で書いてテストする値なので、要約と別に失敗できるからである
- 後半が示すのは同じソースであって、同じコードではない。feature、profile、`cfg`は、コンパイラのビルドとライブラリの変種で違い、要約に入らない。ほかにも識別子に入らないものがある。ツールチェーン (`rust-toolchain.toml`、`flake.lock`)、`.cargo/rtlib.toml`と`.cargo/prof.toml`、`eml_gui/build.rs`が機械から取るもの (qmake、Qtのヘッダ、C++のコンパイラ)、プロファイル用の双子である。双子は既定のライブラリと同じ`ID`を持つ。これらは生成したコードとの境の事実ではない。境は`extern "C"`と`#[repr(C)]`の形で、前半がその形を固定するのは、`abi::`のテストを流した構成についてだけである。利用者のcargoの設定にあるソースの置き換え (`paths`、`[patch]`、`[source]`) と、任意の`CARGO_TARGET_<三つ組>_RUSTFLAGS` (`--cfg`や、ABIを変える`-C target-feature`) は、どちらの半分も変えずに境の事実を変えうる。これらも識別子の外にある。開発シェルがリンカを選ぶために立てる`CARGO_TARGET_<三つ組>_RUSTFLAGS`は、境の事実を変えない。`nix build`では、nixpkgsのcargoのhookがソースの木の`.cargo/config.toml`に、ホストの対象のリンカ、`-Cforce-frame-pointers=yes`、`[source]`の置き換えを書く。置き換えの先は、`Cargo.lock`の版とchecksumで中身の決まるcrateのディレクトリである。リンカとフレームポインタはコードの生成とリンクだけを変え、置き換えたcrateは`Cargo.lock`と同じ中身なので、どれも`text()`の事実を変えない。ただし、この構成で`abi::`のテストを流すのは、`nix build`の中のreleaseのprofileと`gui-native`のテストだけで、profile `rtlib`の4つの変種では流さない。構成が違っても`text()`が前半と合うことは、識別子のテストを変種ごとに流して確かめる (下の最後の項目)。対象 (OSとISA) も文に入れない。ほかの対象のライブラリはリンクできず、オブジェクトより高いCPUの基準で組んだライブラリは、ABIの違いではないためである
- どの事実を書くかは、機械的に決まる。`crates/eml_native/tests/abi.rs`の`abi::the_text_names_every_shared_item`がソースを読み、次のものの行が文になければ失敗する。`mem.rs`が`eml_heap`から取り込む名前とその項目。`eml_native`が`eml_runtime`のどのmoduleからでも取り込むか名指す大文字の定数と、型に付いた定数と変種。`image.rs`の公開の定数すべて。`eml_extern`と`eml_cabi`の公開の関数のうち、整数か整数の`Option`を返すもの。コンパイラの側がコードかデータに書く値を作る関数は整数を返すので、このどれもが、`encode`の行を持つ符号の一覧か、符号でない関数の一覧に、理由とともに載っていなければならない。`eml_native`が`offset_of!`、`size_of::<`、`align_of::<`、`Layout::new::<`に渡す型で、パスで書いた呼び出し (`std::mem::size_of::<`) も読み、総称の引数、組、配列の中の型も数える。`image.rs`の`#[repr(C)]`と`#[repr(C, ..)]`の型。ただし`SUPPORTED`は除く。ネイティブのコードを走らせる対象かというホストの事実で、ライブラリを組む対象ではいつも真だからである。`abi`のmoduleの名前も、識別子そのものなので除く。`eml_native`が名指す`eml_runtime`の関数は、完全なパスで、`encode`の行を持つ符号の一覧か、値を作らない関数 (`eml_runtime::entries`、`eml_runtime::run::run`) の一覧に載っていなければならない。テストは、走査が見落とす書き方を断る。`eml_runtime`を含むが`eml_runtime::`で始まらない`use`の木の葉 (crateの別名`use eml_runtime as rt;`を含む)、`eml_runtime`を含む`extern crate`、globの取り込み、`X::`で使うmoduleの取り込み、`as`の別名、型を書かない`size_of_val`、識別子を含まない配置の問い合わせの引数である。`::eml_runtime::`で始まる木と`{…}`の木は読む。`c_param_class`と`c_ret_class`を通して使う類の番号のように、`eml_native`が名指さない定数も、コンパイラの側が書いてライブラリの側が読むので、`image.rs`の定数として入る。externの表は`ALL`をたどるので、走査は要らない
- `cfg`で切り替えるエントリの行はないので、1つのリテラルがどの対象、feature、プロファイル、プロファイル用のビルドにも当てはまる。識別子のテストは、ふつうのテストとプロファイル用のビルドのテストで流し、CIのジョブ`aot`では、実行系のライブラリを組むprofile `rtlib`で、ライブラリの4つの変種のfeatureごとに流す (「実行系のライブラリ」)

## 実行の始めと終わり

コードを追記するエンジンのセッションのrunも、同じ手順で動く。違いは、ヒープをrunをまたいで持つことと、読み込み時の値をrunごとに作らないことで、下の「セッション」にある。

`eml_runtime::run::run::<M>(loads, entrances, config, host, options, driver) -> Result<Finished, RuntimeError>`がプログラムをモード`M` (`eml_runtime::mode::Engine`を実装する`Fast`か`Checked`) で、スケジューラのrunの手順 (`eml_sched::sequence::run`。[スケジューラ](scheduler.md)の「runの手順」) の上で走らせる。これは`unsafe fn`で、呼ぶ側は、`entrances`のthunkとそれが呼ぶエントリ (`entries::<M>()`) がどれもモード`M`のものであること、`loads` (`eml_runtime::loads::Loads`。マシンの読み込みごとの`Image`の列) のどの`Image`の表も呼び出しの間生きていること、どのslotもほかの誰も使わない、その種類の大きさの書ける領域であること (同じ`Image`のほかのrunと重ならないことを含む)、`entrances.main`を`entrances.argv`で呼ぶことが`loads`の`Image`のためにコンパイルしたコードへの正しい呼び出しであること、`start`、`resume`、`resume_io`、`job`のうちあるものを「`Image`」の`argv`で、そこに書くReprで項のIDの下で呼ぶことも同じであること、どの`Door`の`params`もその`code`の関数の仮引数の数であること、それらのthunkが`cells`と核を[スケジューラ](scheduler.md)の「信頼の一覧」のSM-7のとおりにだけ使い、`WorkerCore::schedule`には`cells`の関数が返した`Runnable`をそのまま1回だけ渡すか、自分のセルとIDで語が即値の`Runnable`だけを渡し、渡した語の物体と、それだけが生かす物体への数えないポインタを持たず、`argv[0]`の参照を取り、タスクの終わり方と仕事の終わりを決めたとおりに残すこと (`run`の`# Safety`のK-1からK-4)、どの`Image`の`c`のどの行も、ある`blocking`のCの関数の宣言の行で、`name`と`params`が呼び出しの間生きていて変わらず、類の番号がその宣言のものであり、`call`がその宣言のためにつないだ橋渡しと呼ぶ先でどのスレッドから呼んでもよく、プロセスが終わるまで有効なコードを指し、`dtor`がその結果のハンドルの型のdtorでプロセスが終わるまで呼べること (K-5。見捨てた`blocking`の呼び出しの結果は、runの後に壊れることがある)、`entrances.argv`が根の項の引数と結果の場所で、エントリの結果の数によらず少なくとも1語の、読めて初期化された場所を指し、runがworker 0のスレッドの上で根の項の間だけそれを使い、その間ほかのスレッドがそれに触れないこと、`start`、`resume`、`resume_io`、`job`のうちあるものが、workerの自分の`argv`へのポインタを、戻った後にも切られた後にも持たないこと、`driver`を渡すならそれがR-3の全体を守ること ([LIR](lir.md)の「エンジンの約束」) を約束する。手順は次のとおりである。

1. どのスレッドも始まる前に、合わせた席なら呼ぶスレッドのスタックを1回だけ測り (`stack::caller`。下の「安全点」)、読み込み時の値を作ってslotを書く (上の「`Image`」)。`Image`を引く表 (コードのアドレスから関数を、`rest`からPAPのアダプタを、アドレスからエントリの署名の語を引く表) は、マシンが読み込むときに`Loads`が作ってある。だからworkerのfactoryは、項のループの外で失敗することをしない
2. 席は`config.seat`で、runはなぜその席かで分かれない。`NativeMachine`は、runごとに、そのrunが持っていくdriverで席を決め、渡された設定の席は使わない。driverを持っていかないrunは分かれた席で、呼ぶスレッドがメインのworkerで、worker 0は`options.stack`を予約したrunのスレッドで動く。`NativeMachine::with_driver`に渡したdriverを持っていく次のrunは合わせた席で、呼ぶスレッドがworker 0で、そのdriverがworker 0のdriverになる。そのマシンのその後のrunは、設定の時計で分かれた席で流れる。合わせた席のrunはworkerを1つ持ち、Nが2以上なら、`sequence::run`が何も始めずに内部の誤り`an injected driver runs one worker`で断る。合わせた席のrunは、呼ぶスレッドのスタックが`base`と`top`の間に4 MiBより多くを持たないか、それを測れなければ、`sequence::run`の前に内部の誤り`the calling thread's stack is too small for main-thread tasks`で終わる。こうして断られたrunもdriverを持っていくので、その後のrunは分かれた席で流れる。`NativeMachine`のrunはどれも自分の時間の基準を持つ。仮想の時計はどのrunでも0から始まり、予定のシグナルはそのrunの始まりから数える ([スケジューラ](scheduler.md)の「時計」)。分かれた席では、runの始めに呼ぶスレッドを測らない。メインのworkerがコードを動かすのは固定したタスクのためだけなので、メインのworkerは最初の項を開くときに自分のスレッドを測る (「メインのworker」)。それまでの上限は、どのコードも動かさない値である (下の「安全点」)。固定したタスクを始めないrunは、呼ぶスレッドが小さくても流れる
3. 各workerのスレッドで、factory (`NativeWorkers::on_worker`) は、runの所有者の表の上に`Ctx::for_worker`で`Ctx`を作り、作ったときから`ManuallyDrop`に入れて持つ。巻き戻しが、ほかのworkerの動く間にヒープを落とさないためである ([スケジューラ](scheduler.md)の「panic」)。スタックを測って組を`WorkerCore::set_stack`で書き、`stack_limit`を類`Stops`で置き (下の「安全点」「タスクの上限」)、読み込み時の値の塊をヒープに付け、workerの核を取ってworkerの構造体を作り、`NativeExec`でループを動かす (「`eml_enter`」)。検査モードでは、runごとに新しい所有者の表を作るので、同じ`Control`の前のrunが所有者の数に何を残しても、0から数える ([オブジェクトモデル](object-model.md)の「論理的なworker ID」)。リークか失敗の手順で終わったrunの後でも、`NativeMachine::run`と`call`はもう一度呼んでよく、`RunConfig`の写しで別のrunを流してもよい。そうしたrunが立てたままにした止めるビットは、呼ぶ側が下ろす (`Control::clear`)
4. `NativeExec::enter`は項をその種類で開き、入口を1つ呼ぶ (「`eml_enter`」)。`Item::Root(Root::Main)`は`entrances.main`を呼ぶ。その前に、どのビルドでも、入る関数がrunの渡すものを取るかを`Door.params`で確かめる。`root_result`がなければ`main`はエントリで、仮引数を取れば内部の誤り`the entry function takes parameters`である。あれば`main`は始めの関数で、仮引数を取れば`the start function takes parameters`、`root_result`の関数がちょうど1つ取らなければ`the entry function does not take one parameter`である。タスクの項と仕事の項の`Door`があれば、同じときにその`params`も確かめる。`enter`の渡す語の数 (`start`と`job`は1つ、`resume`は2つ、`resume_io`は3つ) と違えば、`a task or job door does not take the words of its items`である。文言は[LIR](lir.md)の「エンジンの約束」のR-17のとおりで、誤りは関数をそのコードのアドレスで名指す。根の項の最初は`main`なので、プログラムのコードはまだ何も動いていない。`entrances.root_result`があれば`main`は始めの関数で、その結果の根の`Task`はworker 0のworkerの構造体が持ち、`Item::Root(Root::Result)`がそれを`argv[0]`に入れて`root_result`を呼ぶ。この項で捕まえられなかった失敗は、エントリの関数の`root_result`が起こし直した根のタスクの失敗である。その失敗は位置を持たず、`entry$`を除いたエントリの関数の名前を付ける ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」)。この項で失敗しうるのが`root_result`の呼び出しだけであることは、verifierの規則でなく、変換が作るエントリの形による。変換は、根を待つエントリの関数を`root_result`の呼び出しと`return`だけにする ([Core IR](core-ir.md)の「変換の規則」)。手書きのLIRのエントリがほかの失敗を起こせば、名付けだけが違う。根の項は`entrances.argv`で入り、それを使うのは根の項を動かすworker 0のスレッドだけである。タスクの項と仕事の項は、`enter`のフレームの3語を`argv`として入る。workerどうしは同時にそうした項に入りうるからである。タスクの項 (`Item::Entry`) は`cells`で開く ([スケジューラ](scheduler.md)の「workerのループ」)。`EntryKind::Start`では、`enter`は`Registry::started`を呼び、その呼び出しが返すIDから、タスクのIDの下で閉包を移し戻して (`Heap::transfer_back`) から、`start`を呼ぶ。再開では`Registry::resumed`を呼び、その呼び出しが返す起こしを、`Resume`の項なら`resume`に、`ResumeIo`の項なら`resume_io`に渡す。取り消したタスクでは、それは項の起こしと違う。仕事の項 (`Item::Job`) は、仕事の閉包を`job`に渡す。`Job.site`は読まない。下ろしたコードが作る仕事の項は、取られた`par`の右の子と`compute`の仕事だけである。`enter`は、項が入る所の`Door`がなければ、`cells`もヒープも使う前に内部の誤りでrunを止める。項の語は、失敗したrunのヒープとともに捨てる。`NativeMachine`は`par`か`fork_job`を持つプログラムにだけ`job`を渡し、代役のテストは自分のRustの関数を渡す。項を開くとき、`enter`はどのビルドでも、workerの構造体が底までの中断の理由を持っていないことを確かめる。持っていれば、前の項の理由をこの項の中断と取り違えるので、内部の誤り`an abort to the bottom is left from an earlier item`で止める。エントリがふつうに戻ったときは次のとおりである
   - 仕事の項は、取られた`par`の子 (`Done::Join`) も`compute`の仕事 (`Done::Cell`) も、「`par`」の境目の確かめ (`boundary`) を通る。仕事は閉包を、左の子のない`par`の右の子と同じく空の`evv`で動かす ([スケジューラ](scheduler.md)の「`compute`の仕事」)。捕まえない`Panic`の底までの中断で戻ったなら、確かめが中断を終え、メッセージと位置を返し、バックトレースを`Worker.aborted`に置く。項はrunを止めず、それらを下の仕事の終わり (`End::Panic`) にする。トレースは開いたものにして入れる (「バックトレース」)。`Bottom::Exit`と理由のない中断は内部の誤り`an abort reached the boundary of a par child`である。取られた`par`の子の中の`exit`は、その場で動いた子と同じく、runを終える`exit`にならない (「`par`」)
   - 根とタスクの項が中断の途中 (`ctx.yielding() != 0`) で戻ったなら、巻き戻しがどのフレームも片付けてある。workerの構造体から底までの中断の理由を取る。`Bottom::Panic`なら、`yield_finish`で中断を終え、`evv`を空に戻してから、上げた所の文と位置の誤り (「externの失敗」) でworkerを`Halt::Stopped`で止める。`Bottom::Exit(code)`なら`yield_finish`で中断を終え、`evv`を空に戻し、`control.exit(code)`で終了コードを書き、workerを`Halt::Stopped`で止める。先に書いた者がいれば、その終了コードが勝つ。理由のない中断は内部の誤り`an abort reached the bottom of the task`である
   - 捕まえない`Panic`で止めるとき、失敗した項のフレームは、誤りを記録する前に、失敗したworkerの上で持つ値を手放している (`Child`のkillと待ち、`FileOut`の書き出し、利用者のCのデストラクタ、タスクのハンドル)。デストラクタも順番も、そのフレームから`exit`したときと同じである。ほかの項とほかのworkerは巻き戻さない。それらが持つ物は、失敗したrunのヒープとともに消える。誤りは底に着いたときに記録するので、runの「最初に記録した止まりが勝つ」規則を通る。項が巻き戻る間にほかのworkerが誤りを記録したら、そちらを報告する。巻き戻しには安全点がないので、その間に立った止めるビットは巻き戻しを止めない
   - 根の項で`entrances.result_rc`が真なら、エントリの結果 (`argv[0]`) を手放す
   - 続けて`check_finished`が偽なら、項を内部の誤り`the evidence list or a yield is left at the end`で止める
   - タスクの項は、workerの構造体の`Current`に預けた終わり方を`cells::finish`に渡し、それが起こすタスクを`WorkerCore::schedule`で準備のできた列に積む。終わり方を預けるのは、終わり方の行のエントリ (「タスク」) か、テストの代役である。何も預けずに戻ったタスクの項は、待ちに入ったので終えない。仕事の項は、終わり (`eml_sched::job::End`) を`WorkerCore::set_end`で置く。panicしなかった仕事では`argv[0]`の結果の`End::Value`で、panicした仕事では境目の確かめが返したメッセージと位置の`End::Panic`である。panicした仕事の`argv[0]`は後始末の仮の値なので、どこにも入れない
   - runの最後の根の項、つまり`Item::Root(Root::Result)`か、`main`が根を置かなかったときの`Item::Root(Root::Main)`の終わりで、エンジンは`Registry::left_at_end`で登録表を確かめる。runの終わりはworker 0を数えないので、worker 0のループが根の規則で戻るときに残すタスク、driverに出したままか置いたままの操作、仕事のセルは、この確かめが見つける ([スケジューラ](scheduler.md)の「runの終わり」)。残っていれば、項を内部の誤り`a task is left at the end`で止める。`main`の項が根を置いたかは、その項の`Current`が持つ。`exit`はこの確かめに着かない
5. エントリが`eml_fatal`で切られたときは、誤りを符号が決める場所から読み (「`eml_fatal`」の表)、workerを`Halt::Stopped`で止める。`FATAL_RECORDED`ならworkerの構造体に記録した誤り、`FATAL_FAULT`なら`ctx.take_fault()`のfaultを持つ`RunFault::Extern(fault)`である。`FATAL_PANICKED`なら内部の誤り`a runtime entry panicked`をworkerの構造体に記録し、`Ctx`から何も読まずに`Halt::Panicked`を返す

書き出しの規則: `Halt::Stopped`でworkerを止める項は、戻る前にそのworkerの出力を書き出し、書き出しの誤りは捨てる。失敗したrunでも、出力と誤りの順を保つためである。エントリがpanicしたworkerの項は、その`Ctx`を使わないので書き出さない。

マシンの呼び出し側は、`eml_jit::execute_with`で、実行の前にマシンを見られる。`execute_with(program, linked, config, host, options, seen)`は`execute`と同じ手順で、`supported`、読み込み、入る所の読み出し (`prepare`) の後、コードに入る前に`seen(&machine)`を1回だけ呼ぶ。`load_only`のときも、実行を飛ばす前に1回呼ぶ。`supported`、読み込み、`prepare`のどれかが失敗したときは呼ばず、`execute`と同じ誤りを返す。`seen`が見るマシンは、記号 (`symbols()`) と出どころ (`origins()`) をすべて持つ。入る所のthunkは読み込みが定義し、runは何も定義しないので、`seen`の後に記号は増えない。`seen`は読むだけで、実行の手順は`execute`と同じ1つである。`execute`は`execute_with`に何もしない`seen`を渡したものである。

`sequence::run`が戻ったときには、すべてのスレッドをjoinしてある。runの結果は、最初に記録した止まり (`Outcome.stop`)、止めたworkerの持つ誤り、終了コード (`Outcome.exit`) から、次の表で決める。

| `Outcome.stop` | 止めたworkerの誤り | `Outcome.exit` | 結果 |
|---|---|---|---|
| なし。どのworkerも`ran == Ok(())`で、どのdriverも保留を残していない | - | どれでも | 成功 (下)。終わりの確かめをする |
| なし。それ以外 | - | どれでも | 内部の誤り`a run ended with no stop but not every worker ended cleanly`。どのヒープでも解放を取り込まず、確かめず、どの`Ctx`も読まず、書き出さない |
| `Cause::Halt` | あり | どれでも | その誤り (止めるビットの止まりなら、場所は下の文のとおり)。確かめはしない |
| `Cause::Halt` | なし | `Some(n)` | `Finished { exit: Some(n), .. }`。終わりの確かめも片付けもしない |
| `Cause::Halt` | なし | `None` | 内部の誤り`a worker halted without an error` |
| `Cause::Fault(RunFault::Deadlock)` | - | どれでも | `RuntimeError::Deadlock`。どの関数も名指さない ([I/O](io.md)の「時計とdriver」) |
| `Cause::Fault(f)` (ほかの`f`) | - | どれでも | `<native code>`を名指す`f` (止めるビットの止まりなら、場所は下の文のとおり) |

最初に記録した止まりが、runを終える止まりを決める。ほかのworkerが後で記録した誤りは報告せず、先に記録した誤りは後の`exit`に勝つ。例外が1つあり、それは場所だけを変える。その止まりが止めるビットの止まり (割り込み、終了の求め、確保量の上限) なら、同じ止まりでコードの中で止まったworkerのうち番号のいちばん小さいもの (メインのworkerは最後) の誤りを報告し、そういうworkerがなければ`<native code>`を名指す。最初の記録が`Cause::Fault(RunFault::Stopped(s))`のときも、止めたworkerの誤りが`Stopped(s)`かその`Extern`の形である`Cause::Halt`のときも同じである。止めるビットはどのworkerの語にも同時に立つので、どのループかworkerが先に記録するかはスケジュールで決まる。その止まりでコードの中で止まったworkerが同じなら、報告する誤りはそれによらない。2つのビットが一緒に立ったときにどちらの止まりが先になるかと、ビットを読んだときにworkerがコードの中にいたかは、スケジュールで決まる。このためにrunが読むのは各workerの誤りだけで、ヒープは読まない。

どれかのworkerの`Retiree.driver_kept`が真なら、結果はヒープを読まずに決めた表の行のとおりで、runはすべての`Ctx`を漏らす ([スケジューラ](scheduler.md)の「runの終わり」)。ヒープを読むか落とすかは、`Retired.ran`と`driver_kept`だけで決め、`Outcome.stop`や`Outcome.exit`だけからは決めない。

`sequence::run`を呼んだrunは、どの終わり方でもHostを1回だけ書き出し、書き出しの誤りは成功の行でだけrunの誤りになり、エントリがpanicしたworkerの`Ctx`は使わない。合わせた席で呼ぶスレッドが小さすぎるときと、読み込み時の値を作れなかったときは、`sequence::run`の前にrunを断る。そのrunは何も動かしていないので、何も書き出さない。

止まりのないrunは、どのヒープでもほかのスレッドから受けた解放を取り込み (`Ctx::reclaim`。呼ぶスレッドのworkerのヒープを最後にする)、次の順で終わりを確かめる。Hostを1回書き出し (`HostRef::flush`。誤りはそのfaultになる)、どのヒープでも`check_finished` (偽なら内部の誤り`the evidence list or a yield is left at the end`)、置いたままのfaultの確かめ (置いたpanicも含む。あれば内部の誤り`a fault is left parked at the end`) をし、最後にすべてのヒープの上で1回、モードごとの終わりの検査 (`Engine::end`) をする。速いモードでは`Census::Check`ならcensus、検査モードでは各ヒープの`Ctx::check_invariants`、runのすべてのヒープについての`Owners::check`、`Ctx::leaks`で、`Ctx::leaks`が空でなければ`RuntimeError::Leak`である。

エントリがpanicしたworkerは、自分の`Ctx`をrunの終わりに任せ、runの終わりはそれを漏らす。落とさず、たどらず、確かめない。ヒープを落とすとそのブロックをたどるが、panicはヒープの操作を途中で止めたかもしれないからである ([スケジューラ](scheduler.md)の「panic」)。そのヒープの`Foreign`の物体の破棄処理は走らず、その記憶はプロセスが終わるまで残る。ほかのworkerのヒープは、すべてのスレッドをjoinした後で落とす。

結果の`Finished`の`stats`はworkerごとの数の和で、回数は足し、最大は大きい方を取る。`exit`は`Outcome.exit`である。`workers`、`placed_tasks`、`pinned_tasks`、`holds_raised`、`holds_lowered`、`claims`、`join_waits`、`reorders`は、スケジューラが数えたもの (`Outcome.counts`。[スケジューラ](scheduler.md)の「runの手順」) である。速いモードでは`stats`は`RunStats::default()`である。検査モードでは、`Ctx::stats`の`evidence_steps`、`yields`、`yield_frames`、`string_bytes_copied`と、`Heap::stats`の`rc_increments`、`rc_decrements`、`allocations`、`peak_objects`、`shared_objects`と、検査モードのコードが`eml_rt_audit_count`で数える、workerの構造体の`boxes`、`unboxes`、`unwound_frames`、`reuses`と、昇格が数える`promotions`を持つ。タスクの数 (`tasks`、`parks`、`dropped_failures`、`cancels`、`timers`、`channel_ops`、`channel_waits`、`channels_swept`、`completions`) は、登録表が数えたもので、runの終わりの値 (片付けるrunでは片付けの後の値) を`Outcome.counts.tasks`から写す。写すのは検査モードだけである。worker 0のほかのworkerの数は、factoryがそのヒープを作った後の仕事だけである。

駆動が自分で作る誤りは、関数の名前を`<native code>`とし、位置を持たない。

workerの構造体 (`eml_runtime::worker::Worker`) は、workerが`Ctx`の外に持つものである。workerの核 (`WorkerCore<Standard>`)、根の`Task`、動いている項の冷たい状態 (`Current`)、底までの中断の理由 (`Bottom`。`exit`の終了コードか、捕まえない`Panic`)、置いたpanic (`Parked`。メッセージの語と、最初に上げた位置と、運んだバックトレース)、記録した誤り、検査モードの数、runの表への参照を持つ。`eml_runtime`の中で`ctx.runtime`を置くのは`NativeExec`だけで、置くのはworkerのループの間である。

- `Current`は、項の種類と、タスクの項ではそのセルと、項が預けた終わり方と、項が根を置いたかを持つ。`enter`は項を開くときにそれを書き、エントリが戻った後に終わり方を取る
- `worker::record`、`worker::park_panic`、`worker::park_carried`と、`ctx.runtime`からworkerの構造体を得る関数は`unsafe fn`である。前提は、`ctx.runtime()`が生きている`Worker`を指し、呼び出しの間ほかの誰もそれを読み書きしないことである。`Ctx::set_runtime`は安全な関数で、ほかのコードも任意のポインタを置けるので、この前提は型では守れない。`NativeExec`は、ループの間だけworkerを置き、ポインタの規則 (「`eml_enter`」) を守ることで、この前提を満たす
- `worker::record(ctx, fault, at) -> Fatal`は`RuntimeError::Fault`を作る。関数の名前は、`at.function`をコードの範囲に含む`FnRow`から、位置はその地点`at.site`から取る。位置のない地点なら位置はなく、`at`がないか、アドレスがどの行にもなければ、関数は`<native code>`である。作った誤りをworkerの構造体へ移し、`Fatal { code: FATAL_RECORDED, site: 0 }`を返す。誤りは`Err`が`shim`に届く前に移す。致命的な誤りのlongjmpは、デストラクタを持つ値を持たないフレームしかまたがないためである
- workerの構造体を使うエントリ (`eml_rt_failed`、`eml_rt_flush`、`eml_rt_fork`、`eml_rt_join`、`eml_rt_landed`、`eml_rt_left`、`eml_rt_pap`、`eml_rt_safepoint`のサービスと、`eml_rt_root_set`と、`worker::of`、`worker::record`、`worker::park_panic`、`worker::park_carried`のどれかを呼ぶ行) は、この前提が成り立つ間だけ呼べる。runの中では、それはちょうど`NativeExec::enter`が`eml_enter`で入ったコードである。致命的な誤りの道を通りうるエントリは、さらに`ctx.jmp`が置いてあること、つまり`eml_enter`の中で呼ぶことを要する (「`eml_fatal`」)。テストは、自分の`Worker`を`ctx.runtime`の後ろに置いて、そうしたエントリを呼んでよい。呼び出しが致命的な誤りの道を通りえなければ直接呼び、通りうるなら`eml_enter`を通して呼ぶ。`runtime`にほかのものを置くテストは、これらのエントリに届いてはならない
- `worker::park_panic(ctx, message)`は、メッセージの語を位置なしでworkerの構造体に置き、`Fault::Engine`を`set_fault`で`ctx`に置く。だから中身が`Fault`でもエンジンの持つものでも、`ctx.native.fault`が0でないのは、ちょうど失敗を置いている間である。呼ぶ側は次を約束する。`message`は、この`ctx`のヒープか、それに付けた塊の生きている文字列である。呼ぶ側の持つ参照1つがworkerの構造体へ移り、呼ぶ側はその後この語を使わず手放さない。失敗を置いていない (破ると前の語が漏れるが、未定義の動作にはならない)。語を取り出したサービスがその参照を持ち、手放すか、底までの中断の理由へ移す。runの終わりに置いたままの語と、理由や記録が持ったまま致命的な道に入った語は手放さない。ヒープはrunとともに終わり、セッションは失敗したrunのヒープを捨てるためである ([オブジェクトモデル](object-model.md)の「回復」)。`worker::park_carried(ctx, message, at, trace)`は`park_panic`と同じだが、panicを最初に上げた位置`at`と、そこで記録したバックトレース`trace`も置く。約束も`park_panic`と同じである。`park_carried`を呼ぶのは、子のpanicを置く`eml_rt_join`と、仕事のpanicを置く`AsyncTakeJob`の`aside`である (「`par`」「タスク」)

censusは、速いモードのrunの、参照の数の安全網である。検査モードのrunには、代わりに漏れの検査がある。`Census::Check`のrunが成功したら、ほかのスレッドから受けた解放を取り込み (`reclaim`)、runのどのヒープでも生きている物体を列挙し (`Heap::live_objects`)、不死でない物体 (`Heap::is_immortal`) を種類の名前ごとに数える。ダミーや定数のような不死の物体は数えない。数が空でなければ`RuntimeError::Leak`で、`memory leak: objects were not freed: 1 Data`と表示する。テストのネイティブのrunは、速いモードならcensusで、検査モードなら検査モードの終わりの検査で終わる。

### プロファイルの登録

プロファイル用のビルド (`cfg(eml_prof)`) では、runのどのworkerも、runの設定に記録があればその記録に登録され、生きている間ずっと登録されたままである。既定のビルドには、設定の欄も登録もない ([プロファイラ](profile.md))。

- 設定の欄は`RunConfig.prof: Option<eml_prof::Sampler>`で、既定は`None`である。`RunConfig::with_prof`で入れる。写した設定は、同じ`Control`を分け合うのと同じく、同じ記録を分け合う。写した設定で2つのrunを同時に動かすのは設定の規則に反するが、記録があっても安全である。どちらのrunのworkerも登録され、登録はそれぞれファイルの中で自分の番号を持つので、2つのrunのworkerは分かれたままである ([プロファイラ](profile.md)の「ファイル」)。`eml_sched`はこの型を名指すだけで、何も呼ばない。REPLのセッションのrunは記録しない
- `run`は設定の記録を`NativeWorkers`に写す。`on_worker`は、workerの核を取った後のすべての文を1つの閉包として書く。`drop(env)`と`Worker::new`から、`NativeExec`のループ、workerの構造体を落とすこと、数と誤りを読むことを経て、`Retired`を作るまでである。記録があれば、閉包を`Sampler::registered`の中で動かす。記録がないときと既定のビルドでは、同じ閉包をそのまま呼ぶ。workerの構造体を落とす間や結果を読む間の採取も、そのworkerの時間である
- 登録の`id`は核の番号`k` (`WorkerCore::index`) で、メインのworkerではNである。状態の閉包は核の`Signs`の`Arc`の写しだけを持ち、`signs.phase(k) as u8`を返す。atomicを1つ読むだけで、lockを取らず、核もrunも借りない。samplerのスレッドは表のmutexの下でこれを呼ぶ。そのとき、workerが持ちうるlockを待つことはない ([スケジューラ](scheduler.md)の「lockの順位」)
- 状態の数は`Phase`の数で、`eml_runtime`は`Phase::Run as u8 == eml_prof::RUN`をコンパイルの時に確かめる。採取するかは、刻みで読んだ状態で決まる。読んだ状態が`Run`ならSIGPROFを送る。送った後で状態が変われば、採取は`Run`の外で取られることがある ([プロファイラ](profile.md)の「workerの状態」)
- スタックの組は、登録の前に`on_worker`の枠で測る。始めたスレッドの`top`はその枠のスタックポインタなので、`registered`とその下のworkerの枠はどれも`top`より下にある
- `Ctx`は登録の前に`ManuallyDrop`に入れて作り、閉包へ移す。閉包の中の巻き戻しも、`registered`の中の巻き戻しも、ほかのworkerが動いている間にヒープを落とさない ([スケジューラ](scheduler.md)の「panic」)

## アプリの始まり

`eml build`で組んだアプリでは、Cの`main`は実行系のライブラリにあり、`eml_runtime::process::start(&eml_app, argc, argv)`を呼ぶだけである。objectは`main`も始まりのコードも持たず、名前で定義するデータの物は`eml_app: App { abi, image, doors }`だけである (「`Image`」、「AOTのobject」)。`start`も、名前で読むのはこの`App`だけである。Cの`main`をobjectに作る形は、objectにABIと始まりのコードが増えるので採らない。

`start`と`run_app`は`unsafe fn`である。約束を受け持つのは`eml build`で、`eml_lir::Trusted`のプログラムから、このライブラリのABIのためにobjectを書く。ABIが合うことは、「ABIの識別子」の条件の下で、リンクの時に記号`eml_abi_<ID>`で確かめ、`run_app`も始めに番地で確かめ直す (「ABIの識別子」)。`image`と`doors`が、JITのホストと同じ`run::run`の約束 (K-1からK-5) を満たすことは、型では運べない。これが`run_app`の`# Safety`である。手で書いた`eml_app`を定義するobjectは、この約束の外にある。

`start`は次の手順を、1つの`catch_unwind`の中で順に行う。Rustのpanicを捕まえたら、既定のhookがメッセージを書いた後で、終了コードは101になる。捕まえたpanicのpayloadは2つ目の`catch_unwind`の下で落とし、その落とし方のpanicのpayloadは忘れるので、どのpanicも`start`の外へ巻き戻らない。panicせずに手順を終えたときは、標準出力のbufferを流し、流せなくても誤りにしない。Cの`main`の下では、Rustが終わりに行う流しが動かないためである。このときrunのスレッドはどれも終わっているので、標準出力のlockを待っても止まらない。panicを捕まえたときは流さない。runのスレッドが標準出力に書く途中で止まっていることがあり、lockを待つと戻れないためである。そのため、最初のスレッドのpanicで終わるアプリでは、bufferに残った出力が失われうる。

0. 対象がネイティブのコードを動かせなければ (`!eml_runtime::SUPPORTED`)、`error: native code is not supported on this machine`を書いて2を返す。文言と値は`eml run`と同じである。`eml build`はそういう対象を先に断るので、インストールしたライブラリではこの手順に来ない。この手順があるので、ライブラリのcrateはコンパイルの時の確かめを持たない
1. feature `gui-native`の下では、`eml_gui::claim_first_thread()`を呼ぶ。WindowsのWinUIのbackendは、ここで記録したスレッドでだけ窓を開く
2. `eml_io::process::adopt()`で、プロセスの状態を整える (下の「Cの`main`の下のプロセス」)。整えられなければ`error: {e}`を書いて2を返す
3. 引数を作る。unixでは`argv[1..argc]`のバイトを、そのまま`OsString`にする。Windowsでは`argc`と`argv`を使わず、`std::env::args_os()`の2つ目からを使う。Windowsの`argv`はANSIのコードページで書かれていて、stdは`main`を誰が書いても`GetCommandLineW`から読むためである。どの引数も、変えずにプログラムに渡す
4. `workers_from_env()`でworkerの数を決める。誤りなら`error: {message}`を書いて2を返す。文言と値は`eml run`と同じである
5. `Process::install(Limits { workers, ..default_limits() }, Mode::Run)`で、シグナルのハンドラを入れる
6. `process.config()`をrunの設定にする。feature `gui-native`の下では、`process.gui_park(Backend::Native)`をメインのworkerの`Park`にする
7. `eml_io::script_host(PathBuf::new(), args)`でHostを作る。相対パスはカレントディレクトリを基準にする
8. `run_app`で走らせ、その結果を`process::exit_code`で終了コードにする

`run_app(app, config, host)`は、まず`app.abi`が`abi::MARK`の番地かを確かめ、違えばほかの欄を読まずに内部の誤り`the app does not match its runtime`を返す。合えば`app.doors.argv`語の`argv`を用意し、`app.doors.entrances(..)`と`Loads::one(&app.image)`を作り、`run::run::<Fast>`を分かれた席 (`Seat::Separate`) で1回呼ぶ。アプリは速いモードでだけ動く。

アプリが読む設定は、環境変数`EML_WORKERS`だけである。意味、読み方、誤りは`eml run`と同じである。`--debug`、`--stats`、`--load-only`、`--gui`、`--prof`に当たるものはない。`gui-native`のライブラリと組んだアプリはいつもnativeのbackendを使い、`EML_GUI`は読まない。上限は`default_limits()`で、`eml run`と同じく、確保量の上限は物理メモリの80%である。上限であって、予約ではない ([スケジューラ](scheduler.md)の「上限と割り込み」)。

### 終了コード

アプリの終了コードは次の表のとおりである。同じrunの結果なら`eml run`と同じで、ほかにアプリの始まりにだけある行を持つ。0、`n & 255`、1、130、143は、`eml run`と同じ関数`process::exit_code`が作るので、`eml run`と組んだアプリで違うことはない。OSの例外でプロセスが終わったとき (下の「Cの`main`の下のプロセス」) は、この表の値にならない。

| 値 | いつ | 標準エラー |
|---|---|---|
| 0 | `main`が戻り、`exit`を呼ばなかった | 実行系は何も書かない |
| `n & 255` | プログラムが`exit n`を呼んだ | 実行系は何も書かない |
| 1 | runが実行時エラーで終わった。`the app does not match its runtime`や、workerのスレッドを始められないといった内部の誤りも含む | `runtime error: {e}` |
| 2 | runの前に始まりを断った。`EML_WORKERS`がworkerの数でないとき、対象がネイティブのコードを動かせないとき (手順0)、閉じた標準の記述子に`/dev/null`を開けないとき (手順2) である | `error: EML_WORKERS: {message}`、`error: native code is not supported on this machine`、`error: cannot open /dev/null as the standard descriptor {n}: {e}`のどれか。記述子2が閉じたままなら何も書かない |
| 130 | runが割り込まれた (SIGINT。WindowsではCtrl-C) | `eml run`と同じ |
| 143 | runが終わらされた (SIGTERM。Windowsでは閉じることとシャットダウン) | `eml run`と同じ |
| 101 | 最初のスレッドの上で、runが自分で捕まえないRustのpanicが起きた (emlの欠陥)。始まりの手順か、`exit_code`の中のpanicである。エントリ、worker、`Park`のpanicはrunが捕まえて実行時エラーにするので、1になる | panicのメッセージ |

### Cの`main`の下のプロセス

Rustの実行時の始まりがすることのうち、emlが頼るのは2つで、`eml_io::process::adopt()`がそれを代わりに行う。unixでは、閉じている記述子0、1、2に`/dev/null`を開き、SIGPIPEを`SIG_IGN`にする。Cの`main`の下では、SIGPIPEは`SIG_DFL`のままだからである ([オブジェクトモデル](object-model.md)の「子のプロセス」)。閉じた番号を、その番号の`/dev/null`で埋められなければ、`adopt`は誤りを返し、`start`は始まりを断って2を返す。番号を閉じたまま続けると、後で開くファイル、自己パイプ、ソケットがその番号を取り、標準出力に書いたものがそこへ行くためである。記述子は0から順に埋め、最初の失敗で止める。Rustの実行時はここでプロセスを止めるが、`eml_io`はプロセスを止めず、誤りを返す。Windowsでは何もしない。`adopt`は安全な関数で、何度呼んでもよい。

Rustの実行時の始まりがすることのうち、アプリが持たないものは次のとおりである。

| Rustの実行時の始まり | アプリでは |
|---|---|
| 最初のスレッドに`main`と名付ける | 名前はない。そのスレッドのRustのpanicのメッセージは`thread '<unnamed>'`と書く。`thread::current()`は使える |
| ガードページのハンドラを入れる (`sigaltstack`、SIGSEGVとSIGBUS) | 入れない。emlの上限の外でネイティブのスタックがあふれると、OSの例外でメッセージなしにプロセスが終わる。emlのコードはそこに届かない。上限は`hard`にあり、`base`より2 MiB上である。エントリの下の実行系のRustのフレームは、`eml run`と同じく、この2 MiBの余白の中で動く (「安全点」) |
| 終わりに標準出力のbufferを流す | panicせずに終わったときだけ`start`が流す。最初のスレッドのpanicで終わると、bufferに残った出力は失われうる |
| `argc`と`argv`を記録する | `start`が受け取る |

シグナルのハンドラと塞ぎは`eml run`と同じである。`Process::install`は、どのスレッドもできる前にハンドラを入れ、最初のスレッドでSIGINTとSIGTERMの塞ぎを外す。`sequence::run`は、worker 0を始めた後で最初のスレッドを塞ぐ ([スケジューラ](scheduler.md)の「上限と割り込み」)。違いが1つある。ライブラリの初期化が`main`の前に始めるスレッドは、emlの塞ぎの外にある。JITのホストはCのライブラリを開く間シグナルを塞ぐが、アプリにはその機会がない。そういうスレッドにシグナルが届くと、worker 0のブロックする読みは`EINTR`で戻らず、止める語は次の安全点か起きたときに読まれる。

### スレッドとスタック

どのスレッドが何を動かすかは、`eml run`と組んだアプリで同じである。

| スレッド | 動かすもの | スタック |
|---|---|---|
| `eml-worker-0` | `main`、固定しないタスク、`par`の子、`compute`の仕事 | 1 GiBの予約 |
| `eml-worker-k` (k = 1..N-1) | 固定しないタスク、`par`の子、`compute`の仕事 | 1 GiBの予約 |
| プロセスの最初のスレッド (メインのworker) | 固定したタスクだけ。`start_on_main`、`run_on_main`、`std.Gui.run`と、それらが始めるタスクと、それらの`par`の子のうち`par`を呼んだスレッドで動くものである。どの一覧からも仕事を取らない | Linuxは`RLIMIT_STACK` (既定は8 MiB)、macOSは64 MiB、Windowsは8 MiB |

深い再帰はworker 0からN-1が受け持つ。メインのworkerが使える深さは、スタックから`real`より下に残す4 MiBを引いた分で、LinuxとWindowsでは約4 MiB、macOSでは約60 MiBである (「メインのworker」)。アプリのリンクは、macOSでは`-Wl,-stack_size,0x4000000`を、Windowsでは`/STACK:8388608`を渡す。`eml`自身の`crates/eml_cli/build.rs`と同じ値である。最初のスレッドは、worker 0にはならない。

### 実行系のライブラリ

アプリがリンクする実行系のライブラリは、crate `eml_rtlib`のstaticlibである。`eml_rtlib`は`eml_runtime`だけに依存し、`eml_app`の宣言と、`start`を呼ぶCの`main`だけを持つ。`cfg`もコンパイルの時の確かめも持たないので、ネイティブのコードを動かせない対象でも組め、そういう対象では`start`が手順0で断る。変種は次の4つで、cargoのfeatureで分ける。

| 変種 | feature | 持つもの |
|---|---|---|
| `base` | なし | 実行系、エントリのstub、名前で書き出すすべてのエントリ。`std.Tls`と`std.Gui`の行の本体は、TLSとtoolkitのコードに届かない |
| `tls` | `tls` | `base`に加え、`eml_tls`、rustls、aws-lc、`std.Tls`の腕 |
| `gui` | `gui` (`eml_runtime`の`gui-native`) | `base`に加え、nativeのtoolkitのbackendを持つ`eml_gui`、GUIの`Park`、LinuxではQtのshim |
| `tls+gui` | `tls,gui` | 両方 |

どの変種も、workspaceのprofile`rtlib`で組む。releaseを継ぎ、fat LTO、`codegen-units = 1`、`opt-level = 3`、`panic = "unwind"`である。LTOがないと、どの根からも届かない検査モードのコードがライブラリに残る。LTO、codegen unitの数、opt-levelは、候補を測って選んだ ([計測の基準](../implementation/benchmarks.md)の「実行系のライブラリのprofile」)。`target-cpu`もほかのtargetの機能も立てないので、ライブラリは対象ごとのrustcの基準のCPUに合わせて組まれる。ライブラリは`#[used]`の項目を持たず、`main`とエントリから届くコードは、エントリの表 (`entries::<M>()`)、`abi::text()`、検査モード、テストのdriver、`Clock::virtual_time`を名指さない。アプリのリンカが、objectの参照しないエントリと、それだけが届くコードを落とせるようにするためである。

Windowsの`tls`と`tls+gui`は、aws-lcのCPUのjitter entropyを組まずに組む。`.cargo/rtlib.toml`が、aws-lc-sysの変数`AWS_LC_SYS_NO_JITTER_ENTROPY_<対象>`をWindowsの2つの対象で立てる。aws-lcの同梱するjitterentropyは、静的なビルドでも関数を`__declspec(dllexport)`で宣言するので、そのオブジェクトの`.drectve`に`/EXPORT:`の指示が入る。この指示があると、`link.exe`はアプリにexportの表を作り、`.lib`と`.exp`を実行ファイルの隣に書く ([ビルド](build.md)の「利用者のライブラリ」)。jitterentropyのマクロ`JENT_PRIVATE_COMPILE`はこの宣言を外すが、関数を`static`にするので、aws-lcの別のファイルからの呼び出しが解けなくなり、使えない。jitter entropyがなければ、aws-lcは種をOSの乱数 (Windowsでは`ProcessPrng`) から取り、2つ目の源としてRDRANDかRNDRを使い、どちらもなければOSの乱数を使う。`eml run`の`eml.exe`はこの設定なしに組むので、jitter entropyを持つ。種の取り方は、組んだアプリと`eml run`で違う。ほかの対象では、jitter entropyを組んだままにする。ELFでは`--exclude-libs`が名前を実行ファイルの外に出さず、Mach-Oの実行ファイルはもともと定義をexportするので、外しても何も変わらないためである。

アプリのリンクに入るRustのstaticlibは、このライブラリ1つだけである。Rustのstaticlibは`rust_eh_personality`を接頭辞なしで書き出し、stdの写しをまるごと持つ。そのため、`link`の項目がほかのRustのstaticlibを名指すことには対応しない。リンクが重複した記号で失敗することもあれば、成功してstdの2つの写しが黙って混ざることもある。`eml build`は利用者のアーカイブを開かないので、これを見つけない。Rustのcdylibは、Cの共有ライブラリと同じように使える。このライブラリに、`String`を確保する関数を持つ2つ目のstaticlibを足し、その関数を呼ぶ実行ファイルをリンクすると、リンカごとに次のようになった。どの結果でも、対応しないことは変わらない。

| リンカ | 結果 |
|---|---|
| GNU ld (x86_64とaarch64のLinux) | `multiple definition of 'rust_eh_personality'`で失敗する |
| `link.exe` (Windows) | LNK2005とLNK1169で失敗する |
| ld64 (macOS) | `rust_eh_personality`の重複を警告してリンクし、実行ファイルは動く |

ライブラリが名前で定義する大域の記号は、次の2種類に分かれる。ここでの名前は、修飾した名前 (C++と古い形のRustの`_Z`、Rustの`_R`、MSVCのC++の`?`で始まる名前) を除いたもので、Mach-Oでは先頭の`_`を1つ除いて読む。どれも利用者のCの名前と1つの名前空間に並ぶ ([unsafeの機能](unsafe.md)の「Cの名前の規則」)。種類は、名前の一覧でなく、名前が何を意味するかで決める。ツールチェーンや同梱したコードが名前を足しても、種類の決め方は変わらない。

- 予約した名前。宣言はE1061で断るので、利用者の名前とは重ならない。emlの名前は、`main`、エントリ (`eml_x_*`、`eml_rt_audit_*`を除く`eml_rt_*`、`eml_fatal`)、`eml_abi_<ID>`、Rustの実行時の`rust_eh_personality`と`__rust_*`、Linuxの`gui`のQtのshimの橋渡しの名前 (`eml_gui$cxxbridge1$*`) である。プロファイル用のビルドで組んだライブラリは、ほかに`eml_prof_on_sigprof`を定義する。ツールチェーンと同梱したコードの内部の名前も予約した名前で、次の一覧がそのすべてである
  - LLVMが作る名前。`anon.*`、ELFの`DW.ref.*`、COFFの弱い外部の名前の既定の定義`.weak.<名前>.default`と、その後ろに`.`と別の記号の名前が付いた形
  - Mach-Oのoutline atomicsの`_aarch64_*`
  - COFFの取り込みの部品`*_NULL_THUNK_DATA`
  - `tls`の、aws-lcの`aws_lc_0_*`と、接頭辞の付かないアセンブリの名前`mldsa_*`、`sha3_keccak*`、`aes_xts_*`
  - Linuxの`gui`の、cxxの`cxxbridge1$*`と`rust_link_cplusplus`、Qtの`qt_version_tag_use`
- 種類P (プラットフォームの名前)。対象のCの処理系が意味を決めている名前で、ISO Cの関数、対象のCのライブラリとシステムのライブラリの関数、それに`__`で始まる名前 (`__rust_*`を除く) がこれに入る。この種類の関数の名前では、ライブラリの定義はその関数そのものである。Cの署名どおりに実装するか、COFFではWindowsのシステムのDLLからその関数を取り込む。今のツールチェーンでは、次の名前を定義する
  - Cの数学の関数。Rustのcompiler-builtinsの定義で、名前は対象の形式で違う
    - ELF (x86_64とaarch64のLinux): `cbrt`と`cbrtf`、それに`ceil`、`copysign`、`fabs`、`fdim`、`floor`、`fma`、`fmax`、`fmaximum`、`fmaximum_num`、`fmin`、`fminimum`、`fminimum_num`、`fmod`、`rint`、`round`、`roundeven`、`sqrt`、`trunc`と、そのそれぞれの`f`、`f16`、`f128`の形 (`sqrtf`、`sqrtf16`、`sqrtf128`など)
    - Mach-O (aarch64のmacOS): `ceil`、`copysign`、`fabs`、`fdim`、`floor`、`fma`、`fmax`、`fmin`、`fmod`、`rint`、`round`、`sqrt`、`trunc`の`f16`と`f128`の形と、`roundeven`、`fmaximum`、`fminimum`、`fmaximum_num`、`fminimum_num`と、そのそれぞれの`f`、`f16`、`f128`の形。`sqrt`、`floor`、`fma`のような倍精度と単精度の名前は、ほかには定義しない
    - COFF (x86_64のWindows): Mach-Oと同じ名前と、`lgamma_r`、`lgammaf_r`。この2つは対象のCのライブラリにない名前で、glibcとBSDの再入できるlgamma (`double lgamma_r(double, int *)`と、その`float`の形) を実装する
  - `__`で始まる名前 (emlの名前の`__rust_*`を除く)。compiler-builtinsの関数 (`__udivti3`など) とELFのaarch64のoutline atomics (`__aarch64_*`) のほかに、関数でないものもある。`__aarch64_cpu_features`などのデータ、`gui`のMach-OのObjective-Cのclassのstatic (`__CLASS_*`、`__IVAR_OFFSET_*`、`__DROP_FLAG_OFFSET_*`)、COFFの定数 (`__real@*`、`__xmm@*`) と取り込みの部品 (`__imp_*`、`__IMPORT_DESCRIPTOR_*`、`__NULL_IMPORT_DESCRIPTOR`) である
  - Mach-Oの、C11の`<stdatomic.h>`の関数`atomic_flag_clear`、`atomic_flag_clear_explicit`、`atomic_flag_test_and_set`、`atomic_flag_test_and_set_explicit`、`atomic_signal_fence`、`atomic_thread_fence`
  - COFFの、raw-dylibで取り込むWindows APIの関数の名前 (`Sleep`、`CreateFileW`、`socket`など)。定義は、WindowsのシステムのDLLのその関数の取り込みである
  - COFFの`tls`の、CRTとWinsockのヘッダがインラインで定義する関数`fprintf`、`snprintf`、`sscanf`、`vsnprintf`、`time`、`_vfprintf_l`、`_vsscanf_l`、`gai_strerrorA`、`RtlSecureZeroMemory`。aws-lcのCのコードが持ち込む

ELFとCOFFでは、種類Pの数学の関数の定義は弱い定義である。ELFでは、実行系自身の`floor`、`fmod`、`trunc`、`ceil`、`rint`の呼び出しが、すでにこの定義に結び付く。アプリのリンクの順は、object、ライブラリ、利用者のライブラリである。objectと実行系が参照する名前のうちライブラリが定義するものは、ライブラリの定義に結び付く。共有ライブラリが同じ名前を定義していても、その定義に替わることはない。スタティックライブラリの部品が、すでに定義のある名前のために読み込まれることもない。ただし、リンクの行のオブジェクトか、ほかの名前のために読み込まれたスタティックライブラリの部品が同じ名前を強い定義で持つと、弱い定義はそれに置き換わり、実行系の呼び出しもその定義に結び付く。この順は健全さのための決まりである。宣言した種類Pの名前が、利用者のライブラリでなくライブラリの定義に結び付くことは、順を変える理由にしない。

ELFでは、アプリのリンクに`--exclude-libs`を実行系のライブラリのファイルの名前で渡すので、ライブラリが定義する名前は実行ファイルの外に出ない。リンクした共有ライブラリが同じ名前を定義していても参照していても、その中の呼び出しはライブラリの定義に結び付かない。Mach-OとCOFFでは、実行ファイルの定義が共有ライブラリの名前に替わることは、もともとない。

ライブラリの名前がどちらの種類にも入らなければ、上の決め方で種類に入れる。内部の名前かどうかは、宣言を断るのと同じ関数`eml_extern::c_symbol`で決める。新しい内部の名前の族は、この関数の表とこの節を一緒に変える。宣言する側の約束と、`eml run`との違いは[unsafeの機能](unsafe.md)の「Cの名前の規則」にある。

テスト`aot::library::*`は、4つの変種のアーカイブを読み、どの名前もちょうど1つの種類に入ることを、名前ごとに確かめる。COFFでは、どのメンバーの`.drectve`もexportの指示を持たないことも確かめる。CIは4つの対象のすべてでこのテストを流す ([テスト戦略](../implementation/testing.md)の「組んだアプリのテスト」)。

## AOTのobject

アプリのobjectを書くのはcrate `eml_aot`の`object(&Trusted) -> Result<Object, BuildError>`で、JITのホストと同じ下ろし`eml_native::program`を使う。`Object`はobjectのバイトである。`BuildError`は3つで、`Unsupported`はコンパイラの対象が下の対象の表にないとき、`Shape(Failure)`は下ろしがプログラムを断ったとき、`Module(String)`はCraneliftがmoduleかobjectを作れなかったときである。下ろしの失敗のうち`Failure::Module`は`Module`になり、ほかはどれも`Shape`になる。`eml_aot`は`Failure`を再公開する。`BuildError`は`Display`を持ち、`Unsupported`の文言は`eml run`と同じ`native code is not supported on this machine`である。`Shape`は検査を通ったプログラムでは起きない内部の誤りなので、`Failure`の形をそのまま書く。`object`は安全な関数で、`eml_aot`は`unsafe`を持たない (`#![forbid(unsafe_code)]`)。`Trusted`の約束は、JITのホストと同じく`Trusted`を作った側が1回だけ負う ([LIR](lir.md)の「エンジンの約束」)。`object`はコードを動かさず、リンカも呼ばない。

手順は次のとおりである。対象の表の行からCPUを作り、`abi::isa(cpu, Imports::Linked)`でISAを作る。`cranelift-object`の`ObjectBuilder`を、名前`eml`とCraneliftの既定のlibcallの名前で作る。関数ごとに節を分けるのは表がそう書く対象だけで、巻き戻しの表は作らない。`State::default()`と`Lowering { checked: false, origins: false, compare: false, keep_clif: false, imports: Linked }`で下ろし、`Symbols::app`で根`eml_app`を宣言して`Lowered.root`を定義する。最後にobjectのバイトにする。objectは1回で書くので、`State`はその後捨てる。

- アプリは速いモードでだけ動く。`eml_aot`はいつも`checked: false`で下ろすので、生成したコードは`eml_rt_audit_*`を呼ばず、`Image.entries`は空である。検査モードのアプリはない
- objectが名前で定義するデータの物は、根`eml_app`だけである。`Linkage::Hidden`の読み取り専用の物で、宣言するのは`names::Symbols::app`だけである。名前`eml_app`は実行系の記号と同じく`eml_`で始まるので、moduleが定義する関数の記号とも利用者のCの記号とも重ならない。ほかのデータの物 (値のslot、定数、`d:`のslot、`Image`の表と塊) は記号を持たず、objectの中ではCraneliftが付ける局所の名前 (`.Ldata<n>`) で置かれる (「記号の名前」)
- 関数の記号とリンケージはJITと同じである。LIRの関数は`Hidden`で、ほかの関数は`Local`である。`Export`と`Preemptible`の記号はないので、objectは何もexportしない。リンカへの指示の節 (COFFの`.drectve`など) も、ライブラリの名前も持たない
- objectが名指すmoduleの外の記号は、生成したコードが呼ぶエントリの記号 (監査の行のものはない)、ABIの印`eml_abi_<ID>`、宣言したCの関数とdtorの記号、それにCraneliftのlibcallの名前だけである。今の下ろしはlibcallになる命令を出さないので、libcallの名前は現れない。実行系がobjectを読むのは`eml_app`を通してだけである
- 橋渡しの関数は、`blocking`の行の`CSignature`ごとに1つ、objectが`Local`の関数として定義する (「橋渡しの関数」)。同じ署名の`blocking`の関数が2つあっても、`eml$bridge$..`は1つである

対象の表は次のとおりで、コンパイラ自身の`cfg`で1行だけを選ぶ。ビルドするマシンのCPUは調べない (`cranelift_native`も`is_*_feature_detected`も使わない)。Linuxの行はglibcの環境 (`target_env = "gnu"`) だけで、muslなどほかの環境は表にない。表にない対象では`TRIPLE`が`None`で、`object`は`Unsupported`を返す。ほかの対象のためのobjectは書かない。Craneliftはコンパイラの対象のbackendだけを持つためである。

| コンパイラの`cfg` | `TRIPLE` | Craneliftに渡す三つ組 | 足すISAの機能 | object |
|---|---|---|---|---|
| linux、x86_64、gnu | `x86_64-unknown-linux-gnu` | 同じ | なし (Craneliftの基準のSSE2) | ELF |
| linux、aarch64、gnu | `aarch64-unknown-linux-gnu` | 同じ | なし (`std.Atomic.add`はLL/SCのループ) | ELF、関数ごとの節 |
| macos、aarch64 | `aarch64-apple-darwin` | `aarch64-apple-macosx11.0.0` | `has_lse` | Mach-O、最小の版は11.0 |
| windows、x86_64、msvc | `x86_64-pc-windows-msvc` | 同じ | なし | COFF |

どの行も、`sign_return_address`、`use_bti`、`has_pauth`を立てず、巻き戻しの表を作らない。Mach-Oの`LC_BUILD_VERSION`の最小の版は、Craneliftに渡す三つ組の版から入る。Mach-Oはどの記号にも頭に`_`を1つ付ける。`eml_app`、エントリ、Cの記号は、RustとCの名前と同じ付け方になる。ELFのobjectは`.note.GNU-stack`を持つ。

`Imports::Linked`では、リンカがimportを同じimageの中に結ぶ。下ろしは、関数を定義する前に、その関数が名指すどの関数も`colocated`にする (「`eml_enter`」)。だからエントリとCの関数の呼び出しは、x86_64では`call rel32`、aarch64では`bl`になる。どちらのホストも`is_pic`を立てない。それでもmoduleが定義する関数とデータの物への参照はPC相対になるので、objectはPIEにリンクできる。ここから次の再配置の規則が出る。

- GOTの再配置はない
- コードの節の再配置は、PC相対のもの (x86_64の`R_X86_64_PC32`やCOFFの`REL32`、aarch64の`adrp`と`add`の組) と、分岐のものだけである。番地をそのまま書く再配置は、データの節にだけある
- コードの節でmoduleの外の記号を名指す再配置は、どれも分岐である。importの番地は、データの再配置としてだけ現れる。dtorの番地は`d:`のslotから読み (「Cの関数の呼び出し」)、`CRow`の番地の欄は`eml_app`の表のデータの再配置である

`eml_aot`のテスト (`crates/eml_aot/tests`) は、objectを`object` crateで読み、リンカを使わない。`symbols`は上の記号の規則を、`relocations`は再配置の規則を確かめる。`image`は小さなプログラムの`eml_app`を、根から再配置をたどって読み、番地の欄ごとに行き先の物と足す数を、整数の欄ごとに値を、inlineのsnapshotで固定する。読む側の配置は`eml_runtime::image`の`offset_of!`と`size_of`だけから取る。名前のない物は、`image::Readback`の札 (表は行の型の名前、塊は`blob`) で書く。`image`の読みは、データの節のどの再配置も根からたどった欄にあることも確かめる。`relocations`と`symbols`は、浮動小数点の定数、関数の値、部分適用、`par`、アトミックな加算を持つプログラムでも流す。COFFでは、`object` crateがGOTの再配置を`.refptr.<記号>`の局所の物で書くので、`relocations`はその物と節がないことと、コードの再配置が指す定義した記号がmoduleの関数かデータの物であることも確かめる。`sections`は、巻き戻しの表の節 (`.eh_frame`、`.pdata`、`.xdata`、`__compact_unwind`) がないこと、ELFが`.note.GNU-stack`を持つこと、Mach-Oが`LC_LINKER_OPTION`を持たないことを確かめる。`clif`は、`Linked`のCLIFでエントリとCの関数の呼び出しとハンドルを作る呼び出しが`colocated`であることと、署名ごとに橋渡しが1つであることを確かめる。テストのための`#[doc(hidden)]`の`listing`は、`object`と同じobjectに、定義した関数のCLIFと、データの物の記号ごとの名前か札を添えて返す。CLIFを残しても、コードは変わらない。`listing`のテストは、`listing`のobjectのバイトが`object`のものと同じで、同じプログラムの`object`が毎回同じバイトになることを確かめる。`image`と`clif`は`listing`のobjectを読むので、これで`eml build`が書くobjectを確かめたことになる。

組んだアプリの実行の費用を、JITと比べると次のようになる。

| 項目 | JIT (`Absolute`) | アプリ (`Linked`) |
|---|---|---|
| エントリの呼び出し | x86_64は`movabs`と間接の`call`、aarch64はリテラルの読み込みと`blr` | `call rel32`か`bl` |
| `blocking`でないCの呼び出し | 番地による間接の呼び出し | 直接の呼び出し。共有ライブラリの関数には、Cと同じくリンカのstub (間接の飛び越し1つ) が入る |
| slot、定数、関数の値のエントリの番地 | PC相対の`lea`か`adrp`と`add` | 同じ命令 |
| dtorの番地 (ハンドルを作るとき) | `d:`からの読み込み1つ | 同じ |
| `std.Atomic.add` | ホストのCPUのもっともよい命令 | macOSはLSE、Linuxのaarch64はLL/SC |
| 始まり | コンパイル | imageの番地の相対の再配置と、読み込み時の値の初期化 |

アプリが手放すものは、表の基準を超えるCPUの機能、始まりの処理なしに作る定数、巻き戻しの表とdebugの情報、戻り番地の署名とBTI、検査モード、実行系のエントリの生成したコードへのインライン化である。測った費用は3つある ([計測の基準](../implementation/benchmarks.md)の「`bench/aot.sh`」の表)。1つ目は始まりで、動的ローダーが全記号を結ぶ約400,000命令が、アプリのプロセスに固定でかかる。2つ目はエントリの呼び出しで、実行系のライブラリは位置独立のコードなので、巻き戻しの後始末がTLSのパニックの数を減らすときに`__tls_get_addr`を呼ぶ。この呼び出しがレジスタを壊すので、後始末を持つエントリは通常の道でも2つのレジスタを余分に退避し、呼び出しごとに4命令増える。`eml`の中の同じエントリはTLSを直接読むので増えない。3つ目はCPUの基準で、浮動小数点が中心のプログラムでは、JITのAVXに対してSSE2の2オペランドの命令になり、`mandelbrot`の生成したコードで7.2%増える。ほかに1.02を超える行があるのは、生成したコードの命令がアプリのほうが少し多いためで、命令ごとの原因は確かめていない。emlのコードはどれも1つのimageにある。x86_64の`rel32`は2 GiBまで届く。aarch64の`bl`は128 MiBまでで、それを超えるとリンカが入力の節の間に中継 (veneer) を置くので、aarch64のELFでは関数ごとに節を分ける。macOSのaarch64では節を分けない。`cranelift-object`はMach-Oのobjectにいつも`MH_SUBSECTIONS_VIA_SYMBOLS`を立てるので、ld64は記号ごとの塊 (atom) の間に中継 (branch island) を置ける。中継はx16とx17を壊すが、Craneliftの`tail`の規約はこの2つに値を置かない。中継を置くほど大きなコードのアプリは、まだ確かめていない ([実装の状況](../implementation/status.md))。

## セッション

`eml_jit::NativeSession`は、コードを追記するエンジンのセッションである。JITのマシン1つと、runをまたいで生きるヒープ1つ (`eml_runtime::session::Session<M>`) を持つ。関数は`new(config, host)`、`unsafe fn extend(program, linked)`、`run(loaded)`、`unsafe fn run_shown(loaded, max_chars)`、`is_usable()`、`symbols()`、`close(census)`である。`extend`は、マシンにコードを追記し ([LIR](lir.md)の「追記」)、その読み込みの`Image`を`Session::attach`でヒープに付ける。何も書く前に断った追記の後は、マシンもヒープも元のままで、後の`extend`もできる。

どのrunも、合わせた席の1つのworkerで動く。呼ぶスレッドがworker 0で、メインのworkerでもあるので、固定したタスクもそこで動く。`Park`はなく、GUIのスロットもない。`new`は設定の席を合わせた席にし、`main_park`を使わない。`Start.session`を渡すのはセッションのrunだけである ([スケジューラ](scheduler.md)の「runの手順」)。セッションのrunはdriverを渡さず、設定の時計のdriverをrunごとに作る。

| もの | 持ち主 | 生きる間 |
|---|---|---|
| JITのmodule、コードの領域、読み込みの列`Loads` (読み込みごとの`Image`)、thunk | `NativeSession`の中の`NativeMachine` | セッション |
| ヒープの`Ctx<M>`と根の表。所有者の表は、runごとに`ctx.heap().owners()`から取る | `Session<M>` | セッション。ヒープを失った後はない |
| 読み込み時の値の塊の鎖の先頭`Arc<Frozen<M>>` | `Session<M>`。ヒープも自分の写しを持つ | セッション |
| 印を付け終えた先頭の根の数`marked` | runの外は`Session<M>`、runの間はworker 0の`Worker.marked` | セッション |
| 時計と登録表のgeneration (`Carried`) | `Session<M>`。`Start.session`と`Outcome.carried`でrunを通る | セッション |
| 止める語と確保量の数 (`Control`) | `RunConfig.control` | セッション |
| 登録表、I/Oのdriver、監視のスレッド、プール | `sequence::run` | 1回のrun |

`NativeSession`は、ヒープをマシンより先に落とす。ヒープの物体の破棄処理が動く間、コードと読み込みの表がまだあるようにするためである。`close`も同じ順に閉じる。

`Session::attach(image)`は、`image`の値の行の読み込み時の値を、塊の鎖の先頭を親に持つ作業用のヒープで作る。新しい物体があるときだけ凍結し、新しい先頭をヒープに付けて、行のslotを1回だけ書く ([オブジェクトモデル](object-model.md)の「塊の鎖」)。セッションのrunはslotを書かない。値を作れなければslotを書かず、ヒープを落とし、`extend`は`LoadError::Heap`を返す。

`run`は次のとおりに動く。

1. ヒープがなければ、内部の誤り`the session has no heap`で断る。ヒープがこのrunの`config.control`の上に作ったものでないとき、根の項の`Door`が渡す語の数を取らないとき ([LIR](lir.md)の「エンジンの約束」のR-17)、呼ぶスレッドのスタックが小さすぎるとき (`TOO_SMALL`。上の「実行の始めと終わり」)、`run_shown`の入口が結果を数える語で返さないときも、何も動かさずに断る。始めのものは、[スケジューラ](scheduler.md)の「信頼の一覧」のSM-9が求めることである
2. `Ctx`と`marked`をworkerのfactoryに預ける。worker 0は`Ctx::for_worker`の代わりにそれを使い、`Worker.marked`を`marked`から始める。workerが終わると、どちらも`Retired`で戻る
3. `sequence::run`を`Start.session`で呼ぶ。返った`Carried`は、断られたrunでも次のrunに渡す
4. runの結果は、1回だけのrunと同じ表で決める (上の「実行の始めと終わり」)。ヒープをどうするかは、次の表の上から最初に当たる行で決める。選ぶのは純粋な関数`eml_runtime::session::disposal`だけである

| # | 条件 | すること | 返すもの | その後のセッション |
|---|---|---|---|---|
| 1 | runが項を動かす前に断られた | 何もしない。`marked`も変えない | 内部の誤り | 使える |
| 2 | どれかのdriverが操作を残した (`driver_kept`)。または、worker 0のエントリがpanicした (`Halt::Panicked`) | `Ctx`を`mem::forget`で漏らす。落とさず、たどらず、確かめない | runの結果 | ヒープを持たない |
| 3 | 止まりがなく、どのworkerもきれいに終わった | 終わりの確かめ (`reclaim`、Hostの書き出し、`check_finished`、置いたままのfault、検査モードでは不変条件と`Owners::check`) をする。漏れは数えない。すべて通れば、ヒープを残し、`marked`を戻った値にする。どれかが誤り`e`で失敗したら、`e`で終わったrunとして表をもう1度引く | `Finished`か`e` | 使える。失敗したら、引き直した行のとおり |
| 4 | `exit`で終わった。または、続けられる誤り (`is_broken`が偽。externの誤り、上限、割り込み、デッドロック、終わりの書き出しの`Output`の誤り) で終わった | `Ctx::recover()`で、根から届く物体を新しいヒープに写す。検査モードでは、新しいヒープの不変条件も確かめる。どちらも通れば`marked`を0にする。どちらかが理由`r`で失敗したら、ヒープを落とす。どちらも通っても、置いたままのfaultがあれば、3の行と同じ内部の誤り`a fault is left parked at the end`で失敗とし、ヒープを落とす | 通れば、`exit`の終了コードを持つ`Finished`か、runの誤り。失敗したら`Unrecovered { cause, reason: r }`。置いたままのfaultで失敗したら、その内部の誤り。ただし`exit`の後は、失敗しても終了コードを返す | 通れば使える。失敗したらヒープを持たない |
| 5 | ほか | ヒープを落とす | runの結果 | ヒープを持たない |

3の行のほかでは、ヒープを扱う前にHostを書き出し、書き出しの誤りは捨てる。回復の失敗は表の入力でなく、4の行の続きである。後のどの入力も、回復していないヒープを使わない。

4の行の回復の前に、セッションの側で静止させるものはない。`sequence::run`は、戻る前にrunのdriverを静止させて落とし、登録表も落としている。静止の後も保留の操作を残したdriverは`driver_kept`で、2の行がヒープを漏らす。見捨てた`blocking`の呼び出しは`driver_kept`に数えない。その呼び出しに貸したページは留めてあるので、古いヒープを落としても残る ([オブジェクトモデル](object-model.md)の「回復」)。回復したヒープは塊の鎖の先頭をそのまま持つので、付け直すものはない。所有者の表は回復で新しくなるが、`run`は表をrunごとにヒープから取るので、古い表を持ち越さない。検査モードの`peak_objects`は、回復で捨てたヒープの最大と、今のヒープの最大の大きい方である ([スケジューラ](scheduler.md)の「`RunStats`」)。

`run_shown(loaded, max_chars)`は、`run`と同じく動き、入口の結果の文字列を写して返す。`Entrances.shown`に写す文字の数を置くと、根の結果の地点 (入口の結果を手放す所) は、結果を手放す代わりに`Ctx::copy_string`で先頭の`max_chars`文字を写し、worker 0の`Retired`で返す。結果を写すのはこの地点だけである。この地点に届くのは入口が戻ったときだけなので、`exit`で終わったrunは何も写さない。写した文字列は、表のどの行でも、runが`Finished`を返すときにだけ一緒に返る。`unsafe fn`なのは、速いモードが結果を確かめずに文字列として写すためである ([LIR](lir.md)の「エンジンの約束」のP4)。

ヒープを失ったセッションでは、`is_usable()`が偽を返す。その後の`run`は、どのビルドでもpanicせず、何も動かさずに内部の誤り`the session has no heap`で断られる。`extend`は`LoadError::Unusable`を返す。`close`は何も確かめずに`Ok(())`を返す。

2の行が`Ctx`だけを漏らし、マシン、読み込みの列、塊の鎖の先頭を普通に落としてよいのは、次のためである。マシンを落とすと、コードの領域を返す (`free_memory`)。

1. runの後、マシンのコードを実行するスレッドも、そこへ戻るスレッドもない。`sequence::run`は始めたスレッドをすべてjoinしてある。worker 0は呼ぶスレッドで、ネイティブのフレームをすべて出ている。panicはrunの境目で捕まえ、`eml_fatal`が切ったフレームには戻らない
2. 漏らした`Ctx`は落とさず、たどらないので、破棄処理は動かず、その中のコードの語、静的なデータの語、表の番地は読まれない
3. まだ動きうるのは、操作を残したdriverのカーネルの操作かプールのスレッドと、見捨てた`blocking`の呼び出しである。前者は貸されたbufferにバイトを書くだけである。貸されたbufferは、漏らしたヒープのページ (返さない)、留めたページ、凍結した塊のどれかにある。塊は、漏らしたヒープが持つ自分の`Arc<Frozen>`が祖先とともに生かすので、`Session`は自分の先頭を落としてよい。見捨てた呼び出しの閉包が持つのは、`CCall` (JITのホストのプロセスに1つの表の橋渡しと、呼ぶ先で、どちらもプロセスとともに生きる)、引数の写し、留め、`Arc<HandleCell>`、dtor (プロセスとともに生きる) だけである (「`blocking` の呼び出し」)。どちらもマシンのコードとデータの記憶を読まない
4. これは、1回だけのrunがヒープを漏らした後で、安全なコードが`NativeMachine`を落とすときと同じ状態である

`close(census)`は、ヒープがなければ`Ok(())`を返す。あれば、根をすべて取り出して手放し (`take_roots`)、3の行と同じ終わりの確かめをしてから、1回のrunの終わりと同じ検査をする。検査モードは不変条件、`Owners::check`、漏れ (`RuntimeError::Leak`) を確かめ、速いモードは`census`が`Census::Check`ならcensusを数える。その後でヒープと塊の鎖を落とし、マシンを閉じる。根は物体を生かすので、runごとの確かめは漏れを数えず、漏れを数えるのは根を手放した後の`close`だけである。

## 止める手順

runは最初に記録した止まりで終わり、どのworkerもループを出てから、runの結果が決まる ([スケジューラ](scheduler.md)の「runの終わり」)。止まりは、N個のworkerに次のように届く。

- 止めるビット (`INTERRUPT`、`TERMINATE`、`MEMORY`) は、すべてのworkerの止める語に一緒に立つ。眠るworkerは、監視のスレッドかビットを立てた者が起こす ([スケジューラ](scheduler.md)の「シグナルと監視のスレッド」)。コードの中のworkerは、次の安全点でビットに当たり、その関数の入口での`RunFault::Stopped`を記録して、`eml_fatal`で項を出る (「安全点」)。ループの中のworkerは、次の`Stop`の手順でビットに当たり、止まりがまだ記録されていなければ記録して、ループを出る ([スケジューラ](scheduler.md)の「workerのループ」)
- `Halt::Stopped`か`Halt::Panicked`で終わった項は、そのworkerのループをすぐに終える。`exit`、workerが記録した誤り、止めるビットがそうした項を作る。runの手順は最初の止まりを記録し、すべてのworkerの止める語にENDを立て、すべての欄を終えてすべてのworkerを起こす。`exit`は終了コードを書くだけで止めるビットを立てないので、`exit`を動かしたworkerの止まりは、ほかのworkerがENDに当たるより先に記録される
- ENDに当たったworkerは、止めるビットと同じく、コードの中なら次の安全点で`RunFault::Stopped(Stop::Ended)`で止まり、ループの中なら次の`Stop`の手順で何も記録せずにループを出る。`par`のjoinで待つ親は起きて止まりを記録し、致命的な誤りの道で終わる (「`par`」)。ENDを立てたのは先に記録した止まりなので、ENDの止まりはrunの誤りにならない。例外はrunの外から立てたENDで、それにコードの中で当たったworkerがあれば、`Stop::Ended`が最初の記録になり、runの誤りになる ([スケジューラ](scheduler.md)の「runの終わり」)
- workerが止まりに当たるのは、安全点とループの手順だけである。`blocking`でないCの関数の中のworkerは、その関数が戻るまで動き続ける。自分への末尾呼び出しのループは回るたびに安全点を通るので、終わらない仕事や`par`の子も止まる
- ループが戻ったworkerは、最後の取り出しをし、自分のdriverを静止させる。期限までに戻らない`blocking`の呼び出しは見捨てる (「Cの関数の呼び出し」)。呼ぶスレッドはすべてのスレッドをjoinし、runの結果は「実行の始めと終わり」の表のとおりに決まる。`eml_fatal`が切ったフレームは巻き戻さず、その参照は手放さない。止まったrunのヒープは、終わりの確かめをせずに落とすか漏らす

## 関数の形

コード生成器 (crate `eml_native`) は、LIRの関数1つをCraneliftの関数1つに下ろし、JITのホスト (crate `eml_jit`) の`NativeMachine`がそのコードを持つ。

- LIRの関数はどれも、`lower::signature_of`を通して、`abi::tail_signature`が作る`tail`のシグネチャ`(ctx, 葉...) -> 葉...`を持つ。最初の引数は`ctx`の語で、LIRの関数の引数と結果はそれぞれ葉1つである
- `Float`の葉の型は`F64`で、ほかのRepr (`obj`、`tobj`、`unit`、`int`、`enum`、`token`と文脈のRepr) の型は`I64`である。開いた後には構造体の値はない。LIRは変数を1回だけ束縛するので、変数1つがCLIFの値1つになり、LIRのブロックの引数はCLIFのブロックの引数になる。定数は使う所ごとに、その位置のReprで作る。`int`はその値、`float`はそのビット、`()`は語`Word::UNIT`で、タグは`enum`の位置ではその番号、`tobj`の位置ではその即値の語である ([LIR](lir.md)の「値の表現」が、タグをこの2つの位置にだけ置く)。`mask #N`は、表の行の番地である (「データ」)。`unit`の変数を読む所も、この定数と同じである。コードは`Word::UNIT`を作り、束縛した値を使わない ([LIR](lir.md)の「値の表現」)
- `return`は葉を順に返し、`jump`は引数をブロックの引数として渡す。`int`の`switch`は、値をcaseのパターンと比べる。caseのどのパターンも、そのcaseのブロックへ進む。パターンが1つのcaseがちょうど2つで、鍵が隣り合う(差が1)ときは、鍵の順に定数との等値の比較と分岐を2回出し、2回目の分岐の外れる辺は`default`か、`default`がなければ合うcaseのない辺に行く。比べる値の型はscrutineeの型で、`int`は`I64`である。ほかの形は`cranelift_frontend::Switch`が出すとおりである。タグと文字列の`switch`は「データ」にある。`default`のない`switch`の、合うcaseのない辺は、冷たいブロックへ進む。そのブロックはエントリ`eml_rt_no_case`を呼び、その後にtrapを置く。エントリは内部の誤り`a switch has no case for its value`を記録して、致命的な誤りの道で終わる。どのビルドとモードでも同じである([LIR](lir.md)の「エンジンの約束」のR-19)。ただし、caseのパターンの数が配置のコンストラクタの数と同じタグの`switch`では、そのブロックはエントリを呼ばずにtrapだけを持つ。そこに来るのは別の配置で作った値だけで、「実行の前提」を破るためである。定数の`switch`は、コンパイルの時点で行き先を決める。合うcaseも`default`もなければ、同じくエントリを呼んでtrapする
- 直接の呼び出しは呼ぶ先の関数の記号への`call`で、直接の末尾呼び出しは`return_call`である。ただし自分への直接の末尾呼び出しは、同じ関数の中のループの頭への`jump`にする (「安全点」)。`ctx`に続く各引数は、呼ぶ先の引数のReprで作る。複数の値を返す呼び出しは、結果の葉を順に変数に束縛する。呼ぶ先はどれもmoduleが定義する関数なので、Craneliftはそれを`colocated`にする。エントリはmoduleの外から取り込む記号なので、JITのホスト (`Imports::Absolute`) では`colocated`にならない。組んだアプリのobject (`Imports::Linked`) では`colocated`にする (「`eml_enter`」)。それが正しいのは、どちらのホストでも次の2つが成り立つからである。importの関数は`call`の呼ぶ先にだけ使い、`func_addr`はmoduleが定義する関数だけを取る。コードはimportのデータの物を名指さず、ABIの印を指すのは根のデータだけである。`Linked`のPC相対の参照は、共有ライブラリにある記号には届かないことがある。debugビルドの下ろしは、関数を定義するたびに2つを確かめる。`return_call`は呼ぶ側のフレームを呼ぶ先のフレームに置き換え、ループの頭への`jump`は今のフレームを使い続ける。だから末尾呼び出しの連鎖 (自分への末尾呼び出しを含む) は一定のスタックで動き、呼ぶ先は呼ぶ側より多くの引数をスタックで受けてよい。末尾でない呼び出しの後には「巻き戻しの地点」の`Call`の確かめを出す。末尾呼び出しの後には何も確かめない。呼ぶ先が戻ったときに、呼ぶ側の呼び手が確かめるからである
- どの関数とthunkも名前を持ち、moduleにはその名前から作った記号で宣言する (「記号の名前」)。名前はLIRの名前と種類だけで決まり、読み込みの順やアドレスにはよらない。だから追記は、マシンがすでに定義した名前の関数を定義し直さず、新しい名前のものだけを定義する ([LIR](lir.md)の「追記」)。LIRの関数は`f:<名前>`、thunkは`eml$thunk$<引数>$<結果>`で、種類はそれぞれ`i` (`I64`) か`f` (`F64`) と書く。置いた失敗を上げる関数は`eml$raise`である (「巻き戻しの地点」)。関数の値のエントリは`c<k>:<名前>`、`apply`の補助の関数は`eml$apply$<m>`、PAPのアダプタは`eml$pap$<r>`である (「関数の値」)。橋渡しは`eml$bridge$<引数>$<結果>`だが、JITのマシンのmoduleはこれを定義しない (「橋渡しの関数」)。moduleは、`eml$raise`と`eml$apply$<m>`を、プログラムの関数より前に決まった順で宣言する。エントリは、生成したコードが初めて名指したときに`eml_runtime::entries::<Fast>()`の表から宣言する (2つのモードの表は、記号と種類が同じである)。そのためmoduleが宣言するのは、コードが名指すエントリだけである。関数の値のエントリは、データの物と同じく本体が初めて使うときに宣言し、すべての本体の後で定義する。PAPのアダプタはコードが名指さず`Image.paps`だけが指すので、最後に宣言して定義する。moduleが定義する関数はどれも`Linkage::Hidden`か`Linkage::Local`を持つので、直接の呼び出しは領域の中のPC相対の呼び出しになる。`NativeMachine::symbols()`は、マシンが定義したすべての関数 (`eml$raise`、関数の値のエントリ、`apply`の補助の関数、PAPのアダプタを含む) とthunkの名前とコードの範囲を返す。`Image.functions[i].{code, size}`と合わせて、コードのアドレスから名前を引ける
- 下ろしの確かめ (`lower::check`) は、どのビルドでも、プログラムの`core.Prelude.Panic`が`obj`を取って戻らない (`never`) 操作をちょうど1つ持ち、`std.Prelude.IO`が`enum`と`obj`を取って戻らない操作をちょうど1つ持つことを確かめる。`load`は、すでに読み込んだマシンかと使えないマシンかを見た後に下ろしの確かめをし、その中では、`State`が使えるかと関数の名前の重なりの次に、ほかのどの確かめよりも前にこれを確かめる。`Linked`の確かめとmoduleを作ることは、その後である。そうでなければ何も作らずに、そのエフェクトを名指す`LoadError::Prelude { effect }`を返す。プログラムのエフェクトの表にないエフェクトは確かめない。`eml$raise`はこれらの操作の節を決まったシグネチャで呼ぶからである (「externの失敗」)
- `NativeMachine::load`は1回だけ読み込む。2回目の`load`は、1回目が失敗していても`LoadError::Loaded`を返す。`load`と`NativeSession::extend`は1つの内部の追記を使い、`extend`はこの1回だけの決まりを持たない ([LIR](lir.md)の「追記」)。マシンは最初の追記で、`eml_jit::jit_builder`により自分のJITのmodule 1つと領域1つを作る。ビルダーには、エントリの名前からマシンのモードの`eml_runtime::entries::<M>()`でアドレスを引く関数と、Cの関数とdtorの記号をマシンの記号の表から引く関数を渡す (「Cの関数の呼び出し」)。追記はどれも、どの関数を定義するよりも前にプログラムのすべての関数を宣言し、1回finalizeする。ビルダーがこれらの関数を呼ぶのはfinalizeが記号を解決するときだけで、エントリを引く関数は、ABIの印の記号`eml_abi_<ID>`には`abi::MARK`の番地を答え (「ABIの識別子」)、ほかのエントリでない名前を断る。実行の入口は`float`でない結果の葉をちょうど1つ持たなければならず、そうでなければ`LoadError::Entry`である。始めの関数も同じで、そうでなければ`LoadError::Start`である。`execute`はこれらの誤りを、そのせいの関数を名指す内部の誤りにする。`Linked`がプログラムの表に合わなければ`LoadError::LinkMismatch`である。領域が尽きたとき (`ModuleError::Allocation`) は`LoadError::RegionFull`で、ほかのCraneliftの誤りは`LoadError::Module`である。ただし宣言は領域を使わず、データの物、エントリ、関数の値のエントリの宣言が失敗するのは下ろしの誤りなので、そのときは下ろしがpanicする。ハッシュの形の記号の重なりは誤りで、`LoadError::SymbolClash`になる (「記号の名前」)。書き始めた後の追記が1つでも失敗したら、マシンはその後何も定義せず、finalizeもしない。途中まで定義したmoduleをfinalizeするとpanicするためである。その後の追記は`LoadError::Unusable`を返す ([LIR](lir.md)の「追記」)。入る所のthunkは、読み込みがプログラムの関数と一緒に定義する (「`Image`」)。`call`と`entry_of`は、ほかの関数に入るthunkを、初めて要るときに`eml_native::lower_thunk`で定義してfinalizeする。`lower_thunk`は下ろしと同じ`State`の定義した名前を通るので、同じ名前のthunkを2度定義しない。その定義で領域が尽きたときも、誤りの文は同じである
- `load`はプログラムを信頼する。プログラムは実行の前提を満たさなければならない ([LIR](lir.md)の「実行の前提」)。速いネイティブのコードは、[オブジェクトモデル](object-model.md)の「受け入れる制約」が挙げることを実行時に確かめないので、満たさないプログラムの振る舞いは未定義である。検査モードのネイティブのコードは「検査モード」が述べることを確かめる。verifierはこの前提の一部しか確かめない。`load`は`&eml_lir::Trusted`を取る安全な関数で、前提を約束するのは`Trusted`を作った側である ([LIR](lir.md)の「エンジンの約束」)。`load`はverifierを走らせない。`Trusted`は、`Trusted::new`がすでに確かめたものか、P6の下で`Trusted::unverified`が作ったもので ([LIR](lir.md)の「エンジンの約束」)、`load`は巻き戻しの表をそこから取る
- マシンのworkerはそのmoduleと領域を共有し、プロセス全体のmoduleはない。マシンは、`close`でも`Drop`でも、終わるときに領域を`free_memory`で返す。どのrunもworkerのスレッドが終わってから戻るので、そのとき領域のコードを実行しているものはない
- `NativeMachine::run(loaded, options)`は入口を実行する。`loaded`は、同じマシンの`load`が返した`Loaded`である。`Loaded`は欄を隠し、返したマシンの印を持つので、`run`はほかのマシンの`Loaded`を、何も実行せずに内部の誤り`a loaded entry of another machine`で断る。入口は引数を取らない (取れば内部の誤り`the entry function takes parameters`を返す)。`eml_jit::execute`は、マシンを作り、プログラムを読み込んで実行し、マシンを閉じる。読み込みの誤りは、入口の関数を名指す内部の誤りになる。その文は、領域が尽きたときは`the native code region is full`、ほかのmoduleの誤りでは`the native code cannot be built`である。`eml_runtime::SUPPORTED`が偽の対象では、`execute`は読み込む前に、`NativeMachine::run`はコードに入る前に、`call`と`entry_of`はthunkを作る前に、内部の誤り`native code is not supported on this machine`を返す

### 入りのブロックへの移動

下ろしは、プログラムの関数を定義する前に、純粋な命令を根のブロックへ移す(`lower/hoist.rs`)。根は、`function.rs`が関数ごとに決めるブロックの並びである。浅い順に並び、どの根も次の根を支配する。プログラムの関数の根は、入りのブロックと、ループの頭を持つ関数ではその頭である(「安全点」)。ループの頭も根にするのは、そういう関数の本体が読む引数は頭の引数で、それに依る命令を入りのブロックへは移せないからである。CraneliftのGVNは、表にない純粋な節点を入れるたびに、その節点を使えるブロックを支配木の道のスタックから線形に探す。失敗しうる呼び出しとガードはどれもブロックの境なので、長い関数では道が関数の長さとともに深くなり、深いブロックの節点を入れるたびに、その深さに比例する手間がかかる。根の節点なら、探しは深くまで進まない。

- 移すのは、次をすべて満たす命令である。結果が1つである。読み込み、書き込み、trap、ほかの副作用、呼び出し、分岐、終端、`return`のどれでもない。`get_stack_pointer`、`get_frame_pointer`、`get_return_address`、`get_pinned_reg`のどれでもない。どの引数も、別名を解いた値が根のどれかで定義されている(根の引数か、すでにそこにある命令の結果)
- 移す先は、どの引数も使える最も浅い根である。引数のない命令は最初の根へ移る。すでに移す先か、それより浅い根にある命令は動かさない
- 置くのは移す先の終端の直前で、レイアウトの順に移す。だから移した命令はその根のどの定義よりも後にあり、先に移した命令を引数に持つ命令はその後に来る。費用は命令の数に比例する
- 移すのは副作用がなくtrapしない純粋な命令だけなので、移してもプログラムの振る舞いは変わらない。移した値を最後にどこへ置くかは、Craneliftのegraphが使う所に合わせて決め直す(elaboration)
- 移すのは、CLIFの文と読み込みをまたいで比べるハッシュ(「出どころの表」)を取った後で、位置を消した写しを取る前である。だからCLIFの文は下ろしが出したとおりの形を書き、写しは定義するものと同じ形を比べる
- 補助の関数(`eml$raise`、クロージャのエントリ、`eml$apply$<m>`、`eml$pap$<r>`、thunk、橋渡しの関数)は根を持たず、何も移さない

### 記号の名前

moduleが定義する関数とデータの物は、どれも名前を持つ。名前は`lower/names.rs`が作る文字列で、CLIFの文、`Symbol.name`、出どころの表、プロファイルのファイルが運ぶ。記号は、moduleに関数を宣言するときに渡すリンクの名前である。名前と記号は同じものの2つの書き方で、名前から記号を作るのは`names::symbol`だけである。

- 関数の記号は、`eml$`の後に、名前のUTF-8のバイトを1つずつ書いたものである。`[A-Za-z0-9_.]`のバイトはそのまま書き、ほかのバイトは`$`と小文字の16進2桁で書く。たとえば`f:map@[Int, String]`の記号は`eml$f$3amap$40$5bInt$2c$20String$5d`である。JITもAOTも同じ記号を使う
- LIRの関数の名前がパッケージの前置きを持てば、記号にもそのまま入る。名前のあるパッケージのモジュールの関数`compiler.Base.Vec.len`は、名前`f:compiler.Base.Vec.len`と記号`eml$f$3acompiler.Base.Vec.len`を持ち、出どころの表ではソースの名前`compiler.Base.Vec.len`で現れる ([LIR](lir.md)の「出どころ」)
- この1対1の形が1024バイトを超えるときは、ハッシュの形を使う。ハッシュの形は、`eml$`、印の`$$`、名前のバイトのFNV-1a-128を小文字の16進32桁で書いたもの、`$`、1対1の形から`eml$`を除いた残りの頭の部分を、この順に並べたもので、239バイト以下である。頭の部分は200バイト以下でもっとも長いもので、`$xx`のエスケープを途中で切らない。インスタンスの名前は型の引数とともに長くなり、エスケープで3倍まで伸びるので、上限を置いて記号の長さをリンカの受け付ける範囲に収める
- 1対1の形では、`$`の後にいつも16進の数字が2つ続く。だから`eml$`の後が`$$`で始まる1対1の形はなく、2つの形は重ならない
- `names::name`は1対1の形の記号を名前に戻す。`eml$`で始まらない記号、ハッシュの形の記号、16進でないか大文字のエスケープ、エスケープしないバイトのエスケープ、エスケープするはずのバイト、UTF-8でない名前、1024バイトを超える記号は断る。だから`names::name`が返した名前の記号は、元の記号と同じである
- ハッシュの形は1対1でない。マシンは下ろしの`lower::State`を1つ持ち、その中の`names::Symbols`が、追記をまたいで、moduleが定義する関数の記号ごとに名前を覚える。ほかの名前がすでに持つ記号を宣言しようとすると、下ろしはどのビルドでもそれを断る。読み込みは`LoadError::SymbolClash`で失敗し、マシンはその後使えなくなる。記号の重なりは読み込みの失敗になり、別の関数に結び付くことはない
- リンケージは名前の種類で決まり、`names::Symbols::declare`が選ぶ。LIRの関数 (`f:`) は`Linkage::Hidden`である。`Hidden`の記号はimageの中のリンクで結び付くが、imageの外からは見えない。関数の値のエントリ、`eml$raise`、`eml$apply$<m>`、`eml$pap$<r>`、thunkは`Linkage::Local`である。moduleは何もexportしない
- データの物は記号を持たない。どの物も`declare_anonymous_data`で宣言し、`names::Symbols`が名前から物を引く。`Image`の表と塊と、JITのホストの根の`App` (「`Image`」) は名前も持たず、`Symbols::anonymous`で宣言する。記号を持つデータは、importのABIの印`eml_abi_<ID>`と、組んだアプリの根`eml_app` (「AOTのobject」) だけである。だから同じ名前の物は、前の追記で宣言した物でも同じ物である。`s:`の名前は文字列の定数の中身をすべて持つので、記号にすると、エスケープした長い文字列がリンクの記号の表に入ってしまう。`NativeMachine::data_symbols`はこの対応から名前を返す。書けるかどうかも名前の種類で決まるので、同じ名前の物を書ける物と書けない物の両方として求めるのは下ろしの誤りで、下ろしはpanicする
- importは、記号を作らずにそのものの名前で宣言する。エントリの記号は`eml_x_*`、`eml_rt_*`、`eml_fatal`で、`eml_`で始まる。利用者のCの関数とdtorの記号は宣言に書いたままで、`eml_extern::c_symbol`の規則により`eml_`でも`eml$`でも始まらない (「Cの関数の呼び出し」)。moduleが定義する関数の記号は`eml$`で始まるので、3つは重ならない。橋渡しのimport`eml$bridge$<引数>$<結果>` (「橋渡しの関数」) も`eml$`で始まるが、いつも`$`と1文字で終わり、これは完全なエスケープにならない。1対1の形では`$`の後にいつも16進の数字が2つ続き、ハッシュの形は1対1の形の頭の部分で終わり、エスケープを途中で切らないので、moduleが定義する関数の記号とは重ならない。ABIの印のimportは、`abi::declare_mark`がデータとして宣言する

## 巻き戻しの地点

生成したコードは、LIRの巻き戻しの地点 (`Trusted::unwinds()`の地点。[LIR](lir.md)の「巻き戻しの地点」) を、その命令と、その後の`after_unwind_point(point, after)`に下ろす。この関数は、命令が失敗したかを確かめる熱いコードと、フレームを抜ける冷たいコード (Craneliftの冷たいブロック) を出す。`After`は、地点がどの種類の命令かを表す。

| `After` | 使う所 | 熱いコード | 冷たいコード |
|---|---|---|---|
| `Call` | 着地の印のない、末尾でない呼び出しのうち、LIRのyieldの確認が続くか、そのまま`return`するもの (`eml_lir::reuse::may_yield`) | yieldの状態の`abort`のバイト (`CTX_YIELD_ABORT`) を8ビットでロードし、0でなければ冷たいコードへ分岐する。呼び出しの後でこの確かめを出すのは`unwind::if_aborting`だけである | 後始末へ進む |
| `Quiet` | 着地の印のない、末尾でない呼び出しのうち、`Call`でないもの | yieldの宛先 (`CTX_YIELD_TARGET`) をロードし、`()`でなければ冷たいコードへ分岐する | 後始末へ進む。関数の終わりが中断かを確かめる (下) |
| `Land { result, value }` | 着地の印を持つ、末尾でない`apply` | `Call`と同じである。熱いブロックは呼び出しの結果`value`を引数に受け、`result`をその引数に1回だけ束縛する | 着地の確かめ(下) |
| `Faults { site, purity }` | `faults`の行で、戻るものの呼び出しと、`par`の`eml_rt_join`の呼び出し (`purity`は`Panics`) | faultの語 (`CTX_FAULT`) をロードし、0でなければ冷たいコードへ分岐する | `eml$raise(ctx, self, at)`を呼び、後始末へ進む。`at`は`site`と`purity`を詰めた語である (「externの失敗」) |
| `Arith` | 失敗するインラインの行 (`IntAdd`、`IntSub`、`IntMul`、`IntDiv`、`ByteDiv`、`IntMod`、`ByteMod`、`IntNeg`) | なし。行を展開したコードが、失敗の条件で冷たいコードへ分岐する | `at`に地点と原因`CAUSE_ZERO`か`CAUSE_OVERFLOW`を詰めて`eml$raise(ctx, self, at)`を呼び、後始末へ進む。算術の失敗はサービスが置く。失敗の種類ごとに冷たいブロックが1つあり、後始末は1つを共有する |
| `Never { raise }` | 戻らない行の呼び出し。`exit`は`raise`なし、`panic`は自分の位置の行と純粋さを持つ | なし。無条件に冷たいコードへ分岐する | (`raise`があれば`eml$raise(ctx, self, at)`を呼び) 後始末へ進む |

- `self`は関数自身のコードのアドレス (自分の記号の`func_addr`) で、冷たいコードだけがそれを作る。`site`は、関数自身の`FnRow.sites`での位置の行の添字である。この組が場所を表すので、プログラムのほかの部分で変わる番号はコードに現れない (「`Image`」)
- 位置の行 (`FnRow.sites`の`SiteRow`) は、失敗を上げる文ごとに1つある。`Faults`、`Arith`、上げる`Never`で下ろした`extern`の文と、`par`の文で、文の順 (ブロックの順、ブロックの中の文の順) に並ぶ。行は文の出どころの位置を持ち、出どころが位置を持たなければ`file`は`NO_FILE`である ([LIR](lir.md)の「出どころ」)。だから位置の行は巻き戻しの地点の一部にだけある。何も上げない地点、つまり`exit`と、`par`を除く末尾でない呼び出しは、位置の行を持たない
- 後始末は、表の鎖([LIR](lir.md)の「巻き戻しの地点」)をたどる冷たいブロックの列である。地点の冷たいコードは、地点の鎖の最初の節点のブロックへ飛ぶ。鎖を持たない地点は、関数の終わりへ飛ぶ。節点のブロックは、並びの変数ごとにその数だけ`eml_rt_decref`を呼び、並びのtokenごとに`eml_rt_drop_token`を呼んでから、親の節点のブロックへ飛ぶ。根の節点のブロックは関数の終わりへ飛ぶ。関数の終わりは関数に1つの冷たいブロックで、検査モードでは`unwound_frames`を1つ数え、関数の結果ごとに仮の値を返す。仮の値は、`float`では0.0、`obj`、`tobj`、`unit`と`mask`のほかの文脈のReprではUnitの語、`int`と`enum`では0、`token`では空のtoken (0)である。関数は`mask`を返さないので ([LIR](lir.md)の「verifier」)、`mask`の仮の値はない。呼んだ側は中断か置いた失敗を見るので、仮の値を使わない
- 1つのフレームが手放す順は鎖の順である。地点の節点から根へ進み、1つの節点の中では、参照を`VarId`の昇順に手放してからtokenを捨てる。この順は関数自身のLIRだけで決まり、変数の番号の順ではない。言語はこの順を決めない([unsafeの機能](unsafe.md)の「扱わないもの」)
- 節点のブロックと関数の終わりは、初めてそこへ飛ぶときに作る。すべてのLIRのブロックを下ろした後に、届いた節点のブロックだけを埋める(`FnLower::fill_chains`)。そのときの変数の表は最後のものである。節点の並びの変数は、その節点を鎖に持つどの地点でも所有されているので、その定義はそれらの地点を支配する。節点のブロックへ入る道は、そういう地点の冷たいコードか子の節点のブロックだけなので、定義は節点のブロックも支配する。下ろしは変数ごとに値を1つだけ持ち、`FnLower::bind`は、束縛した変数をもう一度束縛するとどのビルドでもpanicする。例外は、ループの頭を持つ関数の引数だけである(「安全点」)。入口の安全点を出し終えた後に1回だけ、変数の表の値を頭の引数に置き換える(`FnLower::rebind_params`)。入口の値を読むのは入口の安全点とその後始末だけで、本体と節点のブロックは頭の引数、つまり今の周の値を読む。だから節点のブロックは、それを通るどの地点からも同じ値を読む。届かない節点は埋めないので、下ろしていない地点だけが所有する変数を読むことはない
- Craneliftのverifierはdebugビルドでしか走らないので、埋め方の規則もどのビルドでも確かめる。埋めるときに、節点の親の添字が自分の添字より小さいことを確かめる。埋めるのは添字の大きい方からなので、埋める間に作った親のブロックも後で埋まる。埋めた後に鎖のブロックを求めればpanicする。節点のブロックと関数の終わりへ飛ぶのは、地点の冷たいコード、子の節点のブロック、入口の安全点の後始末(「安全点」)、区切った末尾の`apply`の手放しの鎖の終わりだけである
- 着地の印`v`を持つ地点の冷たいブロックは、`yielding.target`をロードして`v`と比べる。等しければ、中断はこのフレームに着地する。サービス`eml_rt_landed(ctx) -> obj`を呼び、それが返すヒープのダミーを持って熱いブロックへ飛ぶ。`apply`の変数は熱いブロックの引数に束縛してあるので、着地したフレームはダミーを値として`prompt$`の呼び出しへ進む。`abort`のバイトは立ったままで、`prompt$`の`yield_finish`が中断を終える。等しくなければ、中断はこのhandleを外す。`eml_rt_ev_last_state(ctx, v)`でhandlerの状態を取り出して`eml_rt_decref`で手放し、その後に地点の後始末へ進む。速いモードの`ev_take_state`は`v`がevidenceであることを前提にするので、これは`v`のReprが`ev`であるという、どのビルドでも確かめるverifierの規則に頼る([LIR](lir.md)の「verifier」)。`target`をロードするのは冷たい道だけなので、熱い道の費用は`Call`と同じである
- `eml_rt_landed`は`services.rs`の表`SERVICES`にあり、ヒープのダミーを返すだけである。印を持つ`apply`の結果の語として、着地したフレームにダミーを渡すためである ([LIR](lir.md)の「着地の印」)
- `Never`の行の後のLIRの続きはどこからも届かない。下ろしは、前のブロックのない新しいブロックで続け、行の変数をそのReprの仮の値に束縛する。だからブロックの残りもふつうに下ろせる
- `never`の操作の節の呼び出しは、末尾の位置でも末尾呼び出しにせず、その後に`unwind::if_aborting`の確かめが続き、熱い側はtrapする。続きは`Never`と同じく仮の値で下ろす (「関数の値」)
- 区切った末尾の`apply` (「関数の値」)では、最後でない区切りの間に中断が来ると、所のフレームはまだスタックにあり、中断がそれを外す。だから手放しの鎖の終わりは関数の終わりへ飛び、そこで`unwound_frames`を1つ数えて、関数の結果の仮の値を返す。最後の区切りは末尾呼び出しで、所のフレームを置き換えるので、その中の中断はこのフレームを数えない。`never`の節の末尾の位置の呼び出しと同じく、中断が見つけたフレームだけを数える決まりである
- `eml$raise(ctx, function, at) -> class`は、moduleに1つある`tail`の関数である。同じ引数と4語の領域で`eml_rt_failed`を呼び、サービスが返した節を呼んで、サービスの類を返す (「externの失敗」)。地点の後のコードは類を読まない
- `abort`のバイトは、ちょうど中断の途中の間だけ0でない。検証した`YieldState::wf`により、`target`がUnitなら`abort`は偽で、それを立てるのは`yield_abort`と`exit_abort`だけだからである。`exit_abort`は底までの中断を始める。宛先は不死のダミーなので、どのフレームにも着地せず、動いているものの底まで巻き戻る。呼ばれた側で中断が始まると (`exit`)、呼ばれた側は自分の後始末で仮の値を返し、呼んだ側はこの確かめで自分の後始末へ進む。だから中断は、フレームを1つずつ、ふつうに戻って抜ける
- yieldは`abort`のバイトを立てないので、呼ばれた側がyieldした`Call`の呼び出しは、呼ばれた側のダミーを持って熱い道で戻る。その後のLIR自身の`prim yielding()`が遅い道へ進む。正しいプログラムでyieldが戻るのは、LIRのyieldの地点、末尾呼び出し、着地の印を持つ`apply`を通るときだけだからである。この戻りと確かめの間に、巻き戻しの地点はない ([LIR](lir.md)の「yieldの確認までの間」)
- `Quiet`の呼び出しからyieldが戻るのは、`yields`の印が足りないときである。呼ばれた側のダミーを値として続けることのないように、エンジンはrunを終える。`Quiet`の地点か、引数を区切った末尾の`apply` (「関数の値」) を持つ関数では、関数の終わりが`abort`のバイトを1回だけ確かめる。0でなければ中断なので、ほかの関数と同じく仮の値を返す。0なら、エントリ`eml_rt_misplaced_yield`を呼ぶブロックへ進む。このブロックは関数に1つで、呼び出しの後にtrapを置き、末尾でない区切った`apply`の、手放しの鎖の終わりもここへ飛ぶ。エントリは内部の誤り``a yield returned to code that does not expect it ``を記録して、致命的な誤りの道で終わる。どのビルドとモードでも同じである。それまでに通った節点の後始末は中断のときと同じで、二重には手放さない
- この確かめは1つの不変条件に頼る。着地から`yield_finish`までの間に、呼び出しの巻き戻しの地点を通らないことである。着地の印を持つ`apply`のすぐ後には`prompt$`の呼び出しが続き、その間にほかの呼び出しもexternの行もほかの巻き戻しの地点も`yield_to`もない ([LIR](lir.md)の「着地の印」)。`prompt$`は、yieldと中断の道で`yield_finish`の前に、巻き戻しの地点 (呼び出し、失敗しうるexternの行、`yield_abort`など) も`yield_to`も走らせない ([Core IR](core-ir.md)の「handle と `prompt$`」)。どちらの半分も、どのビルドでも`Trusted::new`のverifierが確かめる ([LIR](lir.md)の「着地の印」)。前半は下ろしも確かめる。下ろしはブロックを下ろしながらverifierの規則をもう1度assertする。破ればverifierと同じ文でpanicする。着地と`yield_finish`の間の呼び出しは中断が立ったまま走り、そこでの`yield_to`が中断を消すので、着地したフレームはダミーを値として続けてしまう
- `unwind::if_aborting`は確かめのただ1つの出し手のまま、呼び出しのような命令のどの後にも使える。emlのコードを走らせうる行の呼び出しの後には、`Faults`の確かめに加えて`Call`の確かめも続く。今の下ろしが下ろす行に、emlのコードを走らせるものはない
- ガードした行の巻き戻しの地点は、遅い道のエントリの呼び出しにだけある。エントリが失敗しなければ、`Faults`の確かめの後の続きは合流のブロックへ飛び、文の後のコードへ戻る (「行の下ろし方」の「ガードした行」)
- 速い道の費用: `Call`は、`abort`のバイトのロード1つと、通らない分岐1つだけを足し、比較を持たない。`Quiet`は、yieldの宛先のロード1つと、`()`と比べて通らない分岐1つを足す。`Faults`は、faultの語のロード1つと、通らない分岐1つだけを足す。`par`では、この確かめは`eml_rt_join`の後の1つだけである。`Never`はロードを持たない。`Arith`は、行の展開が持つ失敗の条件の通らない分岐のほかに何も足さない
- `Arith`では、行の展開が今のブロックを熱い続きへの分岐で終えてから`after_unwind_point`を呼ぶ。Craneliftは、埋めていないブロックから別のブロックへ移ることを許さないからである

## 出どころの表

ネイティブのコードは、debugモードのマシンならどの読み込みでも、releaseモードのマシンなら設定が求めたときだけ、読み込みごとに出どころの表を1つ作る。表は、その読み込みが定義したプログラムの関数ごとに、コードのバイトのオフセットの範囲から点を引く。点は、文か終端の出どころ ([LIR](lir.md)の「出どころ」)、命令の役割、呼び出し命令なら入る先の組である。プロファイラやバックトレースのように、戻りアドレスや命令のアドレスをソースの位置に戻す道具が読む。

- 表を作るかを決めるのは`RunConfig::builds_origins`で、`RunConfig.origins` (`with_origins`。既定は偽) が立っているか、`mode`がdebugなら真である。それを読むのはJITのホスト`eml_jit`だけで、下ろしには`Lowering.origins`として渡す。偽なら、下ろしはソースの位置を置かず、表のために何も確保しない。`Image`は、表を作るかによらず同じである
- 下ろしが文と終端の出どころを読むのは、builderに置く点、位置の行 (`SiteRow`) の中身 (「巻き戻しの地点」)、マシンが読み込みをまたいで比べるダイジェスト ([LIR](lir.md)の「追記」) の3つのためだけである。出どころはコードを変えず、関数の出どころは関数の名前で決まる
- 点を作るのは`lower/origin.rs`だけである。下ろしは、文か終端を下ろす前と、入口とループの頭の安全点の前に`FnLower::at(at, role)`を呼ぶ。この2つの安全点の出どころは、根のスコープの位置のない出どころで、役割は`Check`である。`at`は今の出どころを覚え、失敗を上げる文の位置の行はそれを読む。表を求めたときは、出どころ、役割、入る先の組に関数の中で番号を振り、その番号をbuilderのソースの位置 (`set_srcloc`) にする。組が同じなら1つの点を分け合う。番号は既定の位置の`0x7fff_ffff`にならない。Craneliftは位置を関数の基準の位置からの差で持ち、差が`0x7fff_ffff`になる位置を既定の位置と見分けられないので、表を求めた下ろしは基準を点0に決める。だから番号は、置いた順によらずそのまま読み戻せる。builderの位置を置くのはこのファイルだけである (`tests/placement.rs`)
- 根のブロックへ移した命令は、移す前の点を持ったまま移る(「入りのブロックへの移動」)
- 巻き戻しの鎖の節点のブロックと関数の終わりは、多くの地点が分け合うので、根のスコープの位置のない出どころを持ち、役割は`Yield`である。地点の冷たいコードの、鎖へ飛ぶ`jump`は地点の文の出どころを持つ。だから共有の後始末の中の標本は、地点の行でなく関数の根に数える。失敗の位置は地点の文の位置である。`eml$raise`の呼び出しは地点の冷たいコードにあるからである([LIR](lir.md)の「出どころ」)
- 欄のあるcaseの行き先のブロックは、最初の文より前に、caseの欄を読むコード (検査モードではその監査も) を持つ。このコードは`switch`のものなので、下ろしはその前に`switch`の出どころを役割`Code`で置く
- 役割は、命令が文の中のどの部分かで決まる。`at`が置くのは文の最初の部分の役割で、文の種類で決まる。下ろしは、文の中で別の部分に移るときに`FnLower::role`で役割を変える。出どころは変わらない。次の一覧が名指さない部分は、文の最初の部分の役割を受ける
  - `Code`: 文が計算する命令。インラインの行とアトミックな行、ガードした行の見張りと速い道 (速い道の`dup`と`decref`を除く)、算術と比較、`unpack`、欄の読み出し、文字列の定数、空の`MutArray`の定数 (`empty_mut_array`)、`return`、`jump`、`switch`
  - `Call`: 引数の用意と呼び出し。直接の呼び出し、`apply` (`eml$apply$<m>`の呼び出しと、区切った`apply`の区切りと`eml_rt_pap`の呼び出しを含む)、節の呼び出し、末尾呼び出し (ループの頭への`jump`を含む)、`par` (`eml_rt_fork`、`eml_rt_left`、`eml_rt_join`と子の適用)、呼ぶ行、ガードした行の遅い道のエントリの呼び出し、Cの関数、`blocking`の受け付けと取り出し
  - `Alloc`: `con`、`closure`、`evidence`。確保の呼び出し、欄の書き込み、tokenの確かめ、その場での構築を含む
  - `Rc`: `dup`、`decref`、`release`、`drop_token`、`drop`、ガードした行の速い道の`dup`と`decref`。インラインの部分と遅い道の呼び出しを含む
  - `Box`: `box`、`unbox`、構造体の箱を開く文。箱の確保の呼び出しを含む
  - `Ev`: 節の呼び出しでevidenceと節のエントリを読む部分 (`ev_lookup`と`ev_clause`)、yieldでない基本操作 (`evv`の入れ替えとマスクなど)
  - `Yield`: yieldの基本操作、呼び出しの後の中断の確かめと着地、地点の後始末のブロック、鎖の節点のブロックと関数の終わり、区切った`apply`の最後でない区切りの後の確かめ、その手放しの鎖(「関数の値」)
  - `Check`: 入口とループの頭の安全点、インラインの行の失敗の分岐とその`eml$raise`の呼び出し、呼ぶ行とガードした行の遅い道と`eml_x_c_handle_new`と`eml_x_c_take`と`par`の`eml_rt_join`の後のfaultの語の確かめ、Cの関数の引数の範囲の確かめとその冷たい道、検査モードの監査と数の呼び出し。検査モードのアトミックな行、ガードした行、セルの行はエントリを呼ぶが、その呼び出しは文の役割`Code`のままで、エントリを入る先に持つ。速いモードのセルの行では、slotの読み書きは`Code`で、`get`の`dup`と`set`の`decref`は`Rc`である。それぞれの遅い道の呼び出しも`Rc`である。速いモードのガードした行では、見張りと速い道の読み書きは`Code`である。`Get(Elem::Boxed)`の速い道の`dup`と`Set(Elem::Boxed)`の速い道の`decref`は`Rc`で、それぞれの遅い道の`eml_rt_dup_slow`と`eml_rt_decref_slow`の呼び出しも`Rc`である。行自身のエントリを呼ぶのは遅い道だけで、その呼び出しの役割は`Call`である。ガードした行の合流は、自分の命令を出さない
- 呼び出し命令の点は入る先を持てる。`FnLower::calling`は、閉包が出す呼び出し命令1つを、今の出どころと役割に入る先を加えた点に置き、その後で前の点に戻す。閉包がブロックを変えても戻す。`call_entry`と監査が出すランタイムのエントリの呼び出しは`Callee::Entry` (エントリの記号)、利用者のCの関数の呼び出しは`Callee::C` (正規の名前`Module.name`)、失敗の分岐の`eml$raise`の呼び出しは`Callee::Helper("eml$raise")`を持つ。emlの関数どうしの呼び出しは入る先を持たず、いつも`Call`の部分で出す。監査と数は役割を`Check`に変えて出し、出した後で前の役割に戻す。補助の関数が出す監査 (`Glue`) は点を持たない。戻る呼び出しを出す下ろしを足すときは、その呼び出しを`Call`の部分で出すか、`calling`で入る先を名指す。そうしなければ、下の確かめが読み込みを断る
- `lower::program`は関数を定義した後、コンパイルしたコードのソースの位置 (`get_srclocs_sorted`) から関数の行を作る。行は、オフセットの範囲と点の番号の組である。既定の位置の範囲と空の範囲は行にならず、隣り合う同じ点の範囲は1つの行になる。補助の関数 (`eml$raise`、クロージャのエントリ、`eml$apply$<m>`、`eml$pap$<r>`、thunk) は位置を置かず、表を持たない
- CLIFの文 (マシンの`clif`と、読み込みをまたいで比べるハッシュ) はソースの位置を書かない。だからCLIFのスナップショットと比べるハッシュは、表を作るかによらない
- Rustのdebugビルドで、`RunConfig.origins`が表を明示して求めた読み込みは、関数ごとに、ソースの位置を消した写しを別の`Context`でもう一度コンパイルし、コードのバイトと再配置の列を比べる。写しは、コンパイルが関数を書き換える前に取る。違えば、読み込みは関数の名前を名指す`LoadError::OriginCheck`で失敗し、マシンは使えなくなる。同じ読み込みは、Craneliftが記録した呼び出しの地点 (`call_sites`) の戻りアドレスごとに、その1つ前のバイトが、役割が`Call`か入る先のある点の行にあることも確かめる。地点の数が、コンパイルした関数の呼び出しの命令 (`call`、`call_indirect`、`return_call`、`return_call_indirect`) の数と同じであることも確かめる。どちらかが崩れれば、読み込みは同じ誤りで失敗する。戻りアドレスをたどる道具は、これで呼び出しとほかの命令を見分けられる。末尾呼び出しも地点が記録され、同じく確かめる。末尾呼び出しはどれも`Call`の部分で出すので、確かめを通る。ループの頭への`jump`は呼び出しの命令でないので、地点を持たない。2回目のコンパイルをするのは表を明示して求めた読み込みだけで、debugモードの読み込みは、それがなくても表を作る。呼び出しの地点の確かめは、表を作るどの読み込みでもする。Rustのreleaseビルドは2回コンパイルせず、呼び出しの地点も確かめない
- 表は`eml_native::Origins`で、`NativeMachine::origins()`と`NativeSession::origins()`が読み込みの順に返す。表を求めた設定では、成功した読み込みごとに1つあり、後の読み込みは前の表を変えない。表はIR、マシン、ほかの読み込みの番号を持たず、コードを記号の名前 (`Symbol.name`) とオフセットだけで名指す。関数ごとに、点が届くスコープとその親だけを元の順で持ち、ソースとパスも点が届くものだけを持つ
- `Origins::functions()`は、この読み込みが定義したプログラムの関数を定義の順に返し、`Origins::function(symbol)`は記号の名前で引く。関数の表`FnOrigins`は、`symbol()`、関数そのもののソース`root()`、オフセットの点`resolve(offset)`、行`rows()`を持つ。行はオフセットの昇順に並び、重ならない。点`Point`は`role`、`callee`、`frames()`を持つ。`frames()`は内側から外側の順に並び、空でなく、最後は根のスコープのフレームである。フレーム0は点のスコープのソースと点の位置で、フレームi+1は親のスコープのソースと、スコープを展開した呼び出しか`perform`の位置である。`Source`は名前、種類、`std`、範囲を持ち、範囲 (`SourceSpan`) はパスで書く。`Role`の番号と名前は決まっていて、`Code` = 0 (`code`)、`Call` = 1 (`call`)、`Alloc` = 2 (`alloc`)、`Rc` = 3 (`rc`)、`Box` = 4 (`box`)、`Ev` = 5 (`ev`)、`Yield` = 6 (`yield`)、`Check` = 7 (`check`) である。`Callee`は、ランタイムのエントリの記号 (`Entry`)、利用者のCの関数の名前 (`C`)、補助の関数の記号 (`Helper`) である
- `Origins::encode()`は表をバイト列にし、`Origins::decode(bytes)`がそれを表に戻す。プロファイルのファイルのように、表を別のプロセスで読むためである。戻した表は、読み手が見るもの (関数、行、点の役割と入る先、フレーム) がどれも元の表と同じである。バイト列は版の1バイトで始まり、文字列の表、パス、ソース、入る先の名前、関数ごとのスコープと点と行を続ける。ソースの種類の番号は、`function` = 0、`local` = 1、`lambda` = 2、`handle` = 3、`clause` = 4、`return` = 5、`generated` = 6、`guard` = 7である。数はLEB128で、差はzigzagにしたLEB128で書く。`decode`は、`encode`が作らないバイト列をどれも`Malformed`で断り、panicしない。途中で切れたもの、版の違うもの、範囲の外の添字を持つもの、行が昇順でないか重なるもの、同じ表を別の形で書いたものがそれに当たる。別の形を断るのは、`encode`の決まりを読みながら確かめるからである。たとえば、文字列の表の値はどれも違い、表には初めて指された順に並ぶ。数は最も短いLEB128で書く。要素の数は、残りのバイトで抑えてから確保する。文字列の表の値はそれぞれ1つの`Arc<str>`になり、指すたびに写したり比べたりしない。だから`decode`が使うメモリと時間は、バイト列の長さにほぼ比例する。2つの関数の記号が同じでないかも、文字列の番号で確かめる。戻した表の上でも、`function`、`resolve`、`rows`、`frames`はpanicしない。`Source`の名前、`SourceKind`の名前、`SourceSpan`のパスが`Arc<str>`なのも、このためである
- 戻りアドレス`ra`は次のように引く。`NativeMachine::symbols()`から、`[address, address + size)`が`ra - 1`を含む`Symbol`を探し、`function(symbol.name)`が`Some`を返す読み込みの表で`resolve(ra - 1 - address)`を引く。どの表の`function`も`None`なら補助の関数で、`resolve`が`None`なら前置きか後始末の命令である。標本にした命令のアドレス`pc`は`pc - address`で引く。表は記号もアドレスも持たないので、記録する側が、読み込みの表とその読み込みが足した記号を組にする

## バックトレース

debugモードのマシンでは、捕まえない失敗の誤り (`RuntimeError::Fault`) がバックトレースを持つ。バックトレースは、失敗した地点から根の方へ呼び出しの連なりを`at f (file:l:c)`の行で挙げ、誤りに最も近い利用者のフレームに印を付ける。releaseモードのマシンは何も記録せず、表も作らない。どちらのモードでも、誤りの`Display`はバックトレースを含まない。

- 受け渡し: 検査モードの下ろし方でだけ、`eml$raise`は`eml_rt_failed`を呼ぶ前に、自分のフレームポインタ (`get_frame_pointer`) を`out`の語0に書く。CLIFでは、`out`の領域のアドレスの`stack_addr`と、そこへの`store`になる。位置の行で上げるときも`ENTRY_AT`で上げるときも同じである。速いモードの`eml$raise`はこの書き込みを持たない
- 記録する所: サービス`eml_rt_failed`の、捕まえるハンドラのない腕である。`limits::settled`の後、底までの中断 (`to_bottom`) か記録 (`uncaught`) の前にたどる。捕まえないと分かるのはここだけで、フレームはまだ残り、巻き戻しは始まっていない。`ENTRY_AT`の上げも含む。捕まえた上げと、安全点の停止 (判断が`Err`を返すもの) はたどらないので、捕まえた失敗は何も払わない。記録はモードの型引数`M::CHECKED`で守り、Miriの下とエントリのstubのない対象ではコンパイルしない
- 範囲: `sp`をサービスの今のスタックポインタ、`lo`を`out`のアドレス、`jmp`を`ctx.jmp`とする。`lo`が8にそろい、`sp <= lo`で、`lo + 32 <= jmp`のときだけ記録する。読み手`Live`は`[lo, jmp)`の語だけを読み、8にそろわない番地と範囲の外の番地には`None`を返す。読みは1語ずつのasmのロード (`arch::load_word`) で、Rustの読みにしない。古い値や壊れた連なりは、範囲の中でも書いていない語やパディングを読むことがあり、Rustの読みではそれが未定義の動作になるためである。asmのロードなら、どの語もただの値である。`eml$raise`からstubまでの間、ほかのスレッドはこのworkerのスタックに書かない。`par`の記録を書くのは持ち主のworkerだけで、取られた子の終わりはスタックでなく知らせの受け箱から届くためである。ほかのスレッドが親のフレームに書く設計にするなら、この読み手を見直す
- たどり方: 始まりの記録は`live.word(lo)`で読んだ受け渡しの語で、それが`lo + 32`より下なら何も記録しない。下端を`sp`でなく`out + 32`にするので、呼んだのが生成したコードなら、どのロードも`out`より下にある実行系のRustのフレームに触れない。3つのABIのCraneliftのフレームでは、フレームの記録がフレームのいちばん上にあるので、本物の`eml$raise`のフレームでは`out + 32 <= fp`が成り立つ。記録`fp`から、次の記録`[fp]`と戻り先`[fp + 8]`を読む。次の記録の番地が`jmp < next && next <= jmp + size_of::<JmpBuf>()`を満たせばそれは`eml_enter`のstubの記録で、そこで止まり、その記録は読まない。読めない記録と、`fp < next`を満たさない番地は壊れた連なりで、印を1つ置いて終わる。たどる記録は多くとも4,000,000で、超えたら印を置いて終わる
- 残す枠: 戻り先`ra`は、それを含む関数がどれかの読み込みにあるとき (`Loads::function(ra - 1)`) だけ残す。前に残した`ra`と同じ`ra`は、枠を取らず回数を1つ増やす。枠は`TRACE_SLOTS` (64) 個で、内側の48と、輪で持つ外側の16である。枠を落としたときは、その間に印 (`ra == 0`) を置く。印は枠に数えない。印のほかに枠が残らなければ、何も記録しない
- 型: 記録は`eml_sched::error::Trace`で、枠 (`Slot { ra, times }`) を内側から順に持つ。底までの中断は`Bottom::Panic`の`trace`にそれを入れて運び、底が誤りを作るときに`RuntimeError::Fault.trace`へ`Trail::Raw`として入れる。根のタスクの失敗 (`root_error`) は位置を持たないので、バックトレースも持たない。語はコードの番地で、比べるだけで参照外しをしない
- 解き方: 記号と出どころの表の両方を持つのはエンジンだけなので、`NativeMachine`と`NativeSession`がrunの誤りを返す前に解く(`eml_jit`の`trace::resolve`)。回復の失敗(`Unrecovered`)では元の誤りを解く。枠ごとに内側から、印は`Gap`の行にし、ほかは「出どころの表」の手順で`ra - 1`の点を引き、点のフレームを内側から並べた組を`TraceLine::Frames`の行にする。行は枠の回数を持つ。位置のない生成した関数のフレーム(`entry$main`、`resume$`、`compose$`、`root$…`)は組に入れず、位置のある生成した関数のフレーム(`$externN`、`var`の範囲)は自分の名前で出す。解けない番地は飛ばす。その後、回数が1の組は1フレームずつの行に分け、同じフレームの組が続けば回数を足して1行にし、続く`Gap`を1つにし、先頭の`Gap`を除く。だから、インライン化で1つの枠に入った複数のフレームは、2回以上続いたときだけ組のまま残る。フレームが残れば`Trail::Lines`の`Backtrace`になり、残らなければバックトレースを消す。`RuntimeError::backtrace()`は、解いた行のときだけ`Some`を返す
- 名前: 行の名前と、利用者のフレームかは、プロファイラと同じ付け方 (`Source::frame_name`、`Source::is_user`。[プロファイラ](profile.md)の「道具の表示」) で決める
- 表示: `Backtrace`の行を`\n`でつなぎ、最後に改行を付けない。フレームは`  at {name} ({path}:{line}:{column})`の1行で、位置がなければ`  at {name}`である。1つのフレームの組は、回数が2以上なら` ({times} times)`を続ける。2つ以上のフレームの組は、フレームを内側から1行ずつ回数なしで書き、その下に`  (the {n} frames above, {times} times)`の1行を置く。フレームごとに回数を付けると、インライン化した関数どうしの再帰で、交互に並ぶ呼び出しが2つの別々の再帰に見えるためである。利用者のフレームのうち最も内側のものの行には`  <- nearest user frame`を続ける。ただし、それが1行目なら付けない。`Gap`は`  ...`である。最初の行は、`Display`の書く`at`の位置を繰り返す。バックトレースを`Display`と別の塊にするのは、モード、workerの数、種の間の比べを誤りの文のままにし、releaseとAOTの出力を変えないためである
- 持たないもの: 末尾呼び出しで消えたフレームは出ない。debugモードも末尾呼び出しを普通の呼び出しにしない。`Async`をrowに持つ`main`の捕まえない失敗はバックトレースを持たない。その失敗は、捕まえて上げ直すことを繰り返した後、値として根のタスクの底を越え、捕まえない上げになるのは`entry$main`の`root_result`だけだからである。深さの上限での停止もバックトレースを持たない。停止は`depth_limit`から`worker::record`へ進み、捕まえない失敗の腕を通らない
- `par`の子からの運び: 子の中で捕まえない上げは、親の`try_panic`が後で上げ直しを捕まえるとしても、子の中でたどる。そのトレースを親の上げ直しへ運び、子のフレームを失わないようにする。子の境目の確かめ (`boundary`) は、底までの中断の理由からトレースを取り、workerの`Worker.aborted`に置く。戻り値に入れないのは、`Drop`を持つ値がpanicしないfork、left、joinの道に後始末の命令を足すためである。この欄を読む所は、どれも同じ道の上で先に書く所を通る。`boundary`の中断の道か、取られた子を待つjoinか、左の子のトレースを取るjoinが書く。だから前の項の値を読むことはない。その場で動いた右の子のトレースは、joinが置くpanic (`Parked.trace`) へ移る。その場で動いた左の子のトレースは、64バイトの記録に空きがないので、workerのスタック`Worker.traces`に記録のアドレスを鍵として積む。joinは、いちばん上の鍵が自分の記録なら取り、違えば何も取らない。このスタックの中身は、走っている項の、左がpanicしてまだjoinしていない記録で、入れ子の順に並ぶ。生成したコードは致命的な道のほかでは同じ記録で`eml_rt_left`、`eml_rt_join`の順に呼び、項は入れ子にならないので、これが成り立つ。項の始め、昇格前のforkを残して戻った項の誤り (`returned`)、致命的な戻りは、昇格前のforkの輪と同じ所で、検査モードのときにこのスタックと`Worker.aborted`を空にする。仕事の項が`boundary`の後に内部の誤りで戻ると、`Worker.aborted`は次の項の始めまで残る。ほかのworkerが取った子のたどりは、その仕事の項の`eml_enter`のstubで止まり、親のフレームを持たない。そこで仕事の項の底は、トレースを開いた (`open`) ものにして`End::Panic`に入れる。joinは、待った終わりのトレースを`Worker.aborted`に移し、その場で動いた右の子と同じく置く
- 運んだpanicの上げ直し: 捕まえるハンドラのない腕で、置いたpanicがトレースを持ち、それが閉じていればそのまま使う。その場で動いた子のたどりは、親のフレームを通って同じstubまで届いているためである。開いていれば、印を1つ置き、上げ直した所から親のフレームをたどって足し、閉じる。足すたどりの枠の数は、`TRACE_SLOTS`から印でない枠の数を引いたもので、引けなければ0である。置いたpanicがトレースを持たなければ、上げ直した所からたどる。`compute`の仕事の`Panic`は、`AsyncTakeJob`が仕事のトレースを捨てるので運ばれない。仕事を待つタスクは`Async`をrowに持ち、その失敗は値として根のタスクの底を越えるので、バックトレースなしで書かれる (「持たないもの」)。releaseモードでは、どのトレースも作らないので、運ぶものはない
- 対象: SysV x86_64 (LinuxとmacOS)、Win64、AArch64 (LinuxとmacOS)。`unsupported.rs`の対象はネイティブのコードを走らせない (「対象」)

記録は2つの前提に頼る。

- (i) 項は、`eml_enter`から、それが呼ぶどのエントリまでも、切れ目のない1つのスタックの上で走る。項の中でスタックを切り替える設計は、同じコミットで記録の取り方を変える
- (ii) `eml$raise`とstubの間にある生成したコードのどのフレームも、フレームの記録を持つ (`preserve_frame_pointers`)。そうでない連なりは、誤りにならず、`...`で終わる短いバックトレースとして出る

## 安全点

- workerのスタックは、`Options.stack`がほかの値を決めなければ`WORKER_STACK` (1 GiB) を予約する。ページはスタックが伸びるにつれて確定する。予約そのものは、メモリもコミットの量も取らない。glibcのスタックはコミットに数えられ、glibc 2.42以降をLinux 6.13以降で使うとガードを写しの中に置く (`MADV_GUARD_INSTALL`) ので、隣り合うスタックが1つの数えられた写しにまとまり、そのままではworkerの多いプロセスがforkできなくなる (`vm.overcommit_memory = 0`のLinuxのforkは、1つでRAMとswapの和より大きい数えを断る)。そこでLinuxでは、`eml_io`の`threads.rs`がスタックを`MAP_NORESERVE`で自分で写し、その下に64 KiBの`PROT_NONE`のガードの領域を置いて、`pthread_attr_setstack`でスレッドをその上で始める。ガードは予約の大きさの外にある。厳しいovercommit (`vm.overcommit_memory = 2`) のLinuxはこの印を無視し、スレッドを始めるときに予約の全体を数える。数えられなければ、下のアドレス空間の上限と同じく、runは`RunFault::Spawn`で終わる。macOSとWindowsは、もともと予約を数えない。runが始めるworkerのスレッドはどれもこの大きさを予約する。`eml run`の呼ぶスレッドはプロセスの最初のスレッドで、この予約を持たない (「メインのworker」)。だからN個のworkerのrunは、およそN GiBのアドレス空間を予約する。アドレス空間の上限 (`ulimit -v`) がそれより小さいと、workerのスレッドを始められず、runはどの項も動かさずに`RunFault::Spawn`で終わる ([スケジューラ](scheduler.md)の「runの手順」)。表示は`cannot start a worker thread: ...`である
- runが始めたスレッドでは、スタックの最も低いアドレス`base`を、スレッドの始めのスタックポインタから予約の大きさを引いた値とし、`hard = base + STACK_HARD_MARGIN` (2 MiB) とする。合わせた席のworker 0は呼ぶスレッドで動き、`base`はrunの始めに`stack::caller`が測った値で、`hard = base + CALLER_HARD_MARGIN` (2 MiB) とする。どちらも`real = hard + LIMIT_HEADROOM_BYTES` (2 MiB) である。分かれた席のメインのworkerも呼ぶスレッドで動き、最初の項を開くときに`stack::caller`で測って、合わせた席のworker 0と同じ`hard`と`real`を取る (「メインのworker」)。測るまでの`stack_limit`は`usize::MAX`である。どのスタックポインタもそれより下にあるので、測る前にコードが動けば、どの安全点も冷たいコードへ分岐し、runを止める。サービスは先に止める語を見るので、待っている止まりがあればその止まりを報告し、なければ深さの上限の誤りになる。4つの定数は`crates/eml_runtime/src/run.rs`で1回だけ定める。始めたスレッドのスタックポインタはスタックの最も高い所より少し下にあるので、求めた`base`は本当の値より、その上にあるフレームの分だけ低いことがある。その差は余白に収まる。局所変数のアドレスでなくスタックポインタを読むのは、アドレスを外に出す局所変数がAddressSanitizerの偽のスタックに移りうるためで、安全点が比べるのも同じスタックポインタである
- `stack::caller`は、スタックポインタを`top`とし、`base`をOSに尋ねる。Linuxでは`pthread_getattr_np`、macOSでは`pthread_get_stackaddr_np`と`pthread_get_stacksize_np`、Windowsでは`GetCurrentThreadStackLimits`である。報告された`base`が低すぎると、溢れは深さの誤りにならずに、ガードページでプロセスが止まり、高すぎると、偽の深さの誤りになる。glibcはプロセスの最初のスレッドの`base`をrlimitから求めるので、それはカーネルのガードの隙間の中にありうる。`ulimit -s unlimited`ではずっと下になるので、最初のスレッドでは`base = max(報告, top - 8 MiB)`とする。だからLinuxでは、limitによらず、最初のスレッドの範囲はrunの始めのスタックポインタから下へ多くても8 MiBである。Windowsが報告する低い端は、ガードページを含む予約の底である。macOSの最初のスレッドの大きさは、リンクのフラグが決める。aarch64のmacOSの最初のスレッドでは、報告された`base`は使える最も低いアドレスより16 KiB下にある (その頁は読めない)。その差は`hard`より下の余白に収まる
- `stack_limit`を書くのは`limits::set`だけである (「タスクの上限」)。置く値は、まだ測っていないworker (最初の項を開く前の、分かれた席のメインのworker) では類によらず上の`usize::MAX`である。ほかのworkerでは、類が`Stops`か`Task`なら`real`、`Aborting`なら`hard`である。`real`より下には少なくとも4 MiBがあり、emlのフレーム1つと、実行系のどのエントリもそこに収まる。`apply`の補助の関数は自分のフレームを作ってから上限を確かめる (`n < m`の腕) か、確かめない (ほかの腕) ので、`real`より下には`eml$apply$m`のフレーム1つ (`m`は16以下で、x86_64でおよそ0.5 KB) も来うるが、それも同じ4 MiBに収まる。`eml$apply$m`の`n < m`の腕は、入れ子にする前に、入口の安全点と同じくスタックポインタを`stack_limit`と比べ、下なら自分のコードのアドレスで`eml_rt_safepoint`を呼ぶ。そこで補助の関数は`callee`と引数を所有し、後始末の道を持たないので、EPの補助の関数の入口と同じく失敗を起こさないサービスを呼ぶ。このサービスは上限の表を`Defers`で引き、表はそこで失敗を起こさないので (「タスクの上限」)、サービスは続けるかrunを終えるかのどちらかで、結果を持たない。入れ子の補助の関数のフレームは、いちばん内側に入るまでどのemlの関数もスタックを確かめない。入れ子は多くても15段で、どの段のフレームもx86_64でおよそ0.5 KBなので、合わせて8 KB未満である。これは`real`より下の4 MiBにも、`hard`と`base`の間の2 MiBにも十分収まる。入れ子にするときにスタックがすでに上限より下にあれば、この確かめが深さの上限の誤りでrunを終える。補助の関数は`Image.functions`に行を持たないので、誤りは`<native code>`を名指す。サービスは止める語も読むので、待っている割り込みや止める要求も、ここで`<native code>`の誤りになりうる。`hard`より下にある量は、呼ぶスレッドでは2 MiBである。runが始めたスレッドでは2 MiBから、測った`top`より上にあるフレームの分を引いた量である
- 深さの上限は、コードを走らせるスレッドのスタックである
- `max_bytes`は、確保と止める語を通して働く。上限を超えると`MEMORY`が立ち、次の安全点がそれでrunを止める

LIRの関数はどれも入口の安全点で始まる。自分への直接の末尾呼び出しを持つ関数は、入口の後にループの頭を持ち、そこにも安全点を置く。ループの頭を持たない関数では、Craneliftの関数の入口のブロックとそれに続く2つのブロックは安全点だけを持ち、その後LIRの入口のブロックへ進む。LIRの入口のブロックはどの辺の行き先でもないので、引数は入口のブロックの値のままで、どのブロックからも使える。

- 熱いコードは3つの確かめを順に行い、それぞれ自分の分岐で、共有する冷たいコードへ進む。まず時計 (`CTX_CLOCK`) をロードして1を引いてストアし、引いた値が負なら分岐する (「時計」)。次に、止める語へのポインタ (`CTX_STOP`) と、それを通して32ビットの止める語をロードし、語が0でなければ分岐する。最後に`stack_limit` (`CTX_STACK_LIMIT`) をロードしてスタックポインタを読み、スタックポインタが`stack_limit`より下なら分岐する。ロード4つ、ストア1つ、引き算1つ、スタックポインタの読み1つ、比較3つ、分岐3つである。スタックポインタは関数が自分のフレームを作った後に読むので、比べる値はこのフレームを含む
- 確かめを`bor`で1つの分岐にまとめないのは、時計のストアとその後のロードの間の依存を熱い道に入れないためである。分岐を分ければ、その依存は分岐の予測の後ろに隠れる
- 止める語は、ほかのスレッドが`Relaxed`で書く`AtomicU32`である。どの対象でも、そろった32ビットの普通のロードは`Relaxed`のロードと同じ命令である。下ろしは、語のロードに`volatile`の印を付ける。Craneliftは印のあるロードを消さず、ほかの読みとまとめないので、どの安全点も語を読み直す。印を付けても、命令は普通のロードのままである。語へのポインタ (`CTX_STOP`) のロードには付けない
- 失敗を起こしうる入口の冷たいコードは、`eml$raise(ctx, self, ENTRY_AT)`を呼ぶ。`self`は「巻き戻しの地点」と同じく関数自身のコードのアドレスである。`eml$raise`は`eml_rt_failed`に尋ね、サービスは`ENTRY_AT`では先に安全点として判断する。止める語を読み、`stack_limit`より下なら上限の表を`Entry`で引く。何も起こさなければ、`eml$raise`は`RAISE_NONE`を返し、関数は本体へ進む。起こしたときは、サービスが失敗を置いてそれを入口で純粋さ`Effectful`で上げ、`eml$raise`は節を呼んでその類を返し、関数は入口の後始末へ進む。後始末は、関数が入口で所有する引数(`Unwinds.entry`)ごとに`eml_rt_decref`を1回呼んでから、関数の終わり(「巻き戻しの地点」)へ飛ぶ。関数の終わりが、関数の結果ごとに仮の値を返す。入口では関数はその引数のほかに何も所有しないので、後始末の後に残る参照はない。handlerが捕まえれば、関数が戻るときには中断が進んでいて、呼んだ側は自分の巻き戻しの地点でそれを見る。捕まえるものがなければ、`eml$raise`は戻らない
- 失敗を起こさない入口は`eml_rt_safepoint(ctx, self)`を呼んで本体へ進み、後始末の道を持たない。このサービスは`Defers`で決め、結果を持たない。そういう入口は、EPの補助の関数 (`eml_lir::ep_helper`) と、プログラムのエントリの関数 (`eml_lir::entry_function`) と、`eml$apply$m`の`n < m`の腕である。プログラムのエントリの関数は根の項として`Stops`の下でだけ動き、上限の表はそこで地点を読まない。どの呼び出しも関数の値もプログラムのエントリの関数を名指さないことは、verifierが確かめる ([LIR](lir.md)の「verifier」)
- 冷たいコードが作る定数は`ENTRY_AT`だけで、呼び出しの前に定義した値を呼び出しの後で使わない。分岐が読むのは呼び出しの結果だけである。Craneliftは関数の中の等しい定数を1つの値にし、本体へ戻るブロックに先に置いた定数を本体で作り直さないので、本体と同じ定数は本体の呼び出しをまたいでレジスタに残りうる。`ENTRY_AT`は`i64::MIN + 2`で、下ろし方が自分では出さない負の値である。地点を詰めた語は負にならず、整数の割り算と符号の反転は、確認のために`i64::MIN`を作る。本体がこの値を作るのは、プログラムがこの値を書いたときだけである
- ループの頭を持つ関数は、3つの確かめを入口と頭に分ける。入口は`stack_limit`だけを比べる。スタックポインタが下なら上の2つの形のどちらかの冷たいコードへ、そうでなければ頭へ進む。失敗を起こさなかった冷たいコードも頭へ進む。頭は関数の引数をブロックの引数として受け取り、時計と止める語をこの順に確かめて、LIRの入口のブロックへ進む。自分への直接の末尾呼び出しは、新しい引数を渡す頭への`jump`である。だから時計と止める語は、関数に入るときに1回、回るたびに1回確かめる
- 頭は`stack_limit`を比べない。フレームは回る間に動かず、大きさも変わらないので、入口の確かめで足りる。頭の冷たいコードは、地点`Defers`で決める`eml_rt_safepoint(ctx, self)`を呼んで本体へ進む。だから頭は上限の失敗を起こさず、後始末も持たない。サービスはスタックを自分のフレームの中で測るので、類が`Stops`なら、`stack_limit`からサービスのフレーム1つ分の内にある頭はrunを止める (「時計」)

安全点の判断は、実行系のサービスがする。`eml_rt_safepoint(ctx, function)`は地点`Defers`で、`eml_rt_failed(ctx, function, ENTRY_AT, out)`は地点`Entry`で決める (「externの失敗」)。`function`は呼んだ関数自身のコードのアドレスである。2つのサービスは、同じ判断のコードをインラインで持つ。

- サービスは止める語を`Ctx::poll`で読む。知らせ (`Stop::Notice`) ではrunを止めない。サービスは自分のworkerの語 (核の番号`WorkerCore::index`の止める語) の`NOTICE`を下ろし、もう1度確かめる。何も集めず、知らせはそのworkerが次に受け箱を取るとき (`Inbox`か集め) に受け取る ([スケジューラ](scheduler.md)の「workerのループ」)。ほかの止める理由は、関数の入口での`RunFault::Stopped(stop)`として記録し、致命的な誤りでrunを終える。止めるビットの止まりでは、ほかのworkerのループが同じ止まりを先に記録していても、runの誤りは、同じ止まりでコードの中で止まったworkerのうち番号のいちばん小さいものの誤りである (「実行の始めと終わり」)。その誤りは関数を名指すが、そのworkerが実行系のエントリの中でビットに当たった`Extern`の形なら、`<native code>`を名指す。止める理由の優先順位は`eml_heap`のもの (`stop_reason`) である
- 止めるビットが立っていなくても、サービス自身のスタックポインタが`stack_limit`より下にあれば、上限の表で答えを決める (「タスクの上限」)。サービスのスタックポインタは、サービス自身のフレームの分だけ呼んだ関数のものより下にある。`eml_rt_failed`のスタックポインタは、さらに`eml$raise`のフレームの分だけ下にある。だから、`stack_limit`より下にあるスタックポインタをサービスが見落とすことはない。そのフレームを続けるかは、上限の表の答えで決まる (「タスクの上限」)。一方で、上限よりそれらのフレームの分以内だけ上にある呼び手について、上限を報告することはある。そのバイト数は`real`より下の4 MiBに収まる
- 知らせを項の中で集めないので、1つの項の中にいるworkerは、項が終わるまで、ほかのworkerが回した操作も、完了も、中継したシグナルも受け取らない。ほかのworkerが眠っていればそのworkerが集め、workerが1つか、どのworkerも項の中にいれば待つ。だから、1つのworkerで長い計算をしている間にシグナルを待つタスクがあるとき、Ctrl-Cの最初のシグナルは項が終わるまで待つ。同じ種類の2回目のシグナルは、すぐにプロセスを終える (そのときまとめて持っている出力が失われることは、[標準ライブラリ](stdlib.md)の「`FileOut`」が述べる)。長い項の中にいるworkerがストリームを受け持つタスクも、その項が終わるまで待つ
- どちらでもなければ何も起こさない。ただし時計が負なら、戻る前に拍を打つ (「時計」)。`eml_rt_safepoint`は戻り、`eml_rt_failed`は`RAISE_NONE`を返す。2つのサービスの判断の違いは、上限の表に渡す地点だけである
- 関数の入口は、地点と同じ意味での場所で、関数のコードのアドレスと地点なしの組 (`CodeAt { function, site: None }`) で表す。そこで記録した誤りは関数を名指し、位置を持たない (``interrupted in `f` ``)。ループの頭で記録する誤りも、同じ組で表す。`eml_rt_failed`の`at`では、入口は`ENTRY_AT`である。入口で上げる失敗の純粋さは`Effectful`である

## 時計

`Native`の10番目で最後の語`clock` (`i64`、`CTX_CLOCK`) は、workerが通った関数の入口を数える時計である。時計と止める語についていう入口は、関数に入ることと、自分への直接の末尾呼び出しでループの頭に戻ること (「安全点」) で、どちらも1回と数える。深さの上限についていう入口は関数に入ることだけで、頭に戻ることは入らない。

- 入口の安全点を持つ関数 (LIRの関数のすべてで、EPの補助の関数とプログラムのエントリの関数を含む) は、入口でほかの確かめより先に時計を1減らして書き戻す (「安全点」)。減らした値が負なら、冷たいコードへ進む。ループの頭を持つ関数では、スタックの確かめの後の頭で数えるので、入口で上限の失敗を起こして戻るときは数えない。昇格前のforkがある間の上限の類は`Stops`で、そういう入口はrunを止めるので、昇格の集合には関わらない。`eml$apply$m`の`n < m`の腕のスタックの確かめは数えない
- 冷たいコードのサービスは、止める語を見て、スタックポインタが`stack_limit`より下でないとき (何も求めない戻り) にだけ、時計が負なら拍を打つ。上限の失敗を置く道と止まる道は拍を打たず、時計も戻さない。時計で冷たいコードへ進んだ入口を、生成したコードはそこではスタックで確かめていないので、サービスはスタックを自分のフレームの中で測る。そのため類が`Stops`なら、`stack_limit`からサービスのフレーム1つ分の内にある入口はrunを止める。生成したコードの確かめだけなら通った入口である。止まり方は深さの上限の誤りで、同じスタックなら決まっている。止める語で冷たいコードへ進んだ入口にも、同じ幅がある。`stack_limit`より下の入口は、類が`Stops`ならrunを止める。ほかの類では輪が空で、時計は`BEAT`より大きい。だから拍を見送っても、時計が負のまま回り続けるループはない。止める語で冷たいコードへ進んだ入口は、時計が負でなければ拍を打たない
- 拍は、workerの輪 (「`par`」) が空でなく、yieldの途中でなければ、いちばん古いforkを1つ昇格する。その後、輪が空でなければ時計を`BEAT` (4096) に、空なら`IDLE` (`i64::MAX`) にする。`Ctx`は`IDLE`で始まる。`IDLE`から減り続けても、時計は2^63 − 4096回の入口の間`BEAT`より上にとどまるので、逐次のコードは拍を打たない
- 生成したコードが走る間、輪が空であることと、時計が`BEAT`より大きいことは同値である。これは費用と決定性のための規則で、安全の前提ではない。時計を書くのは、入口の数え、項の始めと致命的な戻りの後 (`IDLE`)、空の輪に入れる`eml_rt_fork` (`BEAT`)、輪を空にする`eml_rt_left` (`IDLE`)、拍 (`BEAT`か`IDLE`)、`eml_rt_flush` (`IDLE`) だけである
- 昇格の集合はプログラムだけで決まる。時計が意味を持つのは輪が空でない間だけで、その間に走るのは1つの項の中の`<Panic>`のコードである。時計は、輪が空から空でなくなったforkで`BEAT`になり、そこからこのworker自身の入口だけを数える。昇格した右の子は、取り戻されても盗まれても空の輪で始まる。取り戻すときは、それより古いforkはどれも昇格していて、新しいforkはどれもjoinしているからである。盗まれたときは、取ったworkerの項の始めが輪を空にする。拍を見送るのは、プログラムで決まるyieldの途中だけである。昇格前のforkがある間の上限の類は`Stops`なので、`stack_limit`より下の入口はrunを止め、拍に届かない。止める語で冷たいコードへ進んだ入口は、時計が負でなければ拍を打たないので、知らせの届く時点は結果に入らない。だから`RunStats.promotions`は、止まらずに終わるrunではworkerの数によらない ([スケジューラ](scheduler.md)の「`RunStats`」)
- 時計の値は安全の前提にしない。どの値を書いても、拍が早まるか遅れるだけである。Rustの側は`Ctx::clock`と`Ctx::set_clock`だけで時計を読み書きし、どちらも`verus!`の中の安全な関数である。`unsafe`のコードは時計の値に頼らない
- 生成したコードが時計にストアするのは`mem::tick`だけで、それを呼ぶのは、入口とループの頭の安全点が分け合う`lower/safepoint.rs`の1か所だけである。時計を読むのは、`mem::tick`と、`blocking`でない利用者のCの関数を呼ぶ前の確かめの`mem::clock_due`だけで、`clock_due`を呼ぶのは`lower/c.rs`だけである (「Cの関数の呼び出し」)。時計のロードとストアは`ctx`のほかの欄と同じフラグで出し、実行系のエントリも時計を書くので`readonly`を付けない。`eml_enter`のstubは時計を書かない

## タスクの上限

項はどれも、上限の類 (`eml_steps::limit::Limit`) の下で動く。`NativeExec::enter`は項を開くときに類を置く。根の項と仕事の項は`Stops`、タスクの項は`Task`である。前の項が残した類は、ここで消える。項の中の`par`の子は、項の種類によらず`Stops`の下で動き、joinが親の類を戻す (「`par`」)。

- 類と`stack_limit`を書くのは`limits::set` (`crates/eml_runtime/src/limits.rs`) だけである。`Stops`と`Task`は`real`を、`Aborting`は`hard`を置く (「安全点」)。測っていないworker、つまり最初の項を開く前の分かれた席のメインのworkerは、類によらず`usize::MAX`を置く。呼ぶのは、スレッドの始めのfactory (`Stops`)、`enter`、サービス`eml_rt_safepoint`、`eml_rt_failed`、`eml_rt_landed`と、`par`のエントリ`eml_rt_fork` (`Stops`) と`eml_rt_join` (記録にある親の類) である
- 測ったworkerは、スタックの組`(base, top)`を`WorkerCore::set_stack`で1回だけ書く。runが始めたスレッドでは`top`はスレッドの始めのスタックポインタで、`base = top - Options.stack`である。合わせた席のworker 0と分かれた席のメインのworkerでは、`stack::caller`が測った組である。メインのworkerは最初の項を開くときに書くので、それまでほかのスレッドは`Signs::stack`で`None`を読む ([スケジューラ](scheduler.md)の「フック」)
- 安全点のサービスは、スタックポインタが`stack_limit`より下なら、`eml_steps::limit::hit`に類、yieldの中か (`Ctx::yielding`)、地点 (`eml_rt_safepoint`なら`Defers`、`eml_rt_failed`なら`Entry`)、スタックポインタが`hard`より下か、`real`より下かを渡す。答えは次の3つのどれかである
  - `Stay`: 何も起こさない (「安全点」)。タスクの項では、yieldの中の入口はいつも続け、`Defers`の入口は`hard`より上なら`real`より下でも続ける。`Aborting`の項は`hard`より上で続ける
  - `Stop`: 関数の入口での`RunFault::Stopped(Stop::DepthLimit)`を記録し、致命的な誤りでrunを終える。根の項と仕事の項は`real`より下で、どの項も`hard`より下で止まる。測っていないworkerはいつも止まる
  - `Raise`: タスクの項で、`real`より下、`hard`より上の入口である。サービスは類を`Aborting`にして、上限を`hard`に下げる。`IO`のエフェクト (`Image.io_effect`) のhandlerが`ev_find`で見つかれば、種類`ResourceLimit` (タグ9) と文言`the call depth limit is exceeded`の`Fault::Raised`を置く。`eml_rt_failed`は、それをほかの置いた失敗と同じく入口で上げる (「externの失敗」)。見つからなければ、類を`Task`に戻して、深さの上限の誤りで止める
- `Aborting`の間、コードは`real`と`hard`の間で動く。そのため、節と巻き戻しは、もう1度起こさずに`real`より下でフレームを得る。`eml_rt_landed`は`Aborting`を`Task`に戻し、失敗を捕まえるhandlerがないときの`eml_rt_failed`も同じく戻す。ほかの類はそのままである
- `real`と`hard`の間で回るループは、類が`Task`に戻っても、次に関数に入るまで回り続ける。ループの頭は上限の失敗を起こさないためである (「安全点」)。フレームは回る間に伸びないので、`real`より下にあるのは、入口の確かめを通ったフレームだけである
- `Aborting`の間に入るフレームは、自分の入口の安全点で`hard`と比べる前に作られる。だから`hard`より下に来うるのは、確かめる前のフレーム1つと、そこから呼ぶサービスのフレームである。節のコードが呼ぶCの関数のスタックは「Cの関数の呼び出し」が述べる。`eml$apply$m`のフレーム (`m`は16以下で、x86_64でおよそ0.5 KB) は、サービスのフレームを足しても、`hard`より下の2 MiB (「安全点」) より十分小さい。それでも`base`を越えるフレームは、Craneliftのインラインのprobestackとrustcのスタックの確かめにより、ガードページに触れてプロセスを止める。予約の外へ書くことはない
- タスクの項では、`eml$apply$m`の`n < m`の腕の安全点 (`Defers`) は、`real`を越えても`hard`まで続け、`hard`を越えれば止める。入れ子の補助の関数のフレームは多くても15段で、合わせて8 KB未満であり、`real`から`hard`までの2 MiBよりずっと小さい。だから入れ子だけで`real`の上から`hard`の下まで届くことはない。入れ子に入るときにスタックがすでに`hard`の近くにあれば、引数が余る適用は、捕まえられる`ResourceLimit`を上げずに、runを深さの上限の止まり (`DepthLimit`) で終えうる (「関数の値」)
- 上限の失敗を起こすのはタスクの項の中だけで、生成したコードは入口の安全点で、それを`eml$raise`の類として受ける (「安全点」)。節のエントリも入口の安全点を持つので、タスクの項でスタックが`real`の近くにあるときに上げたふつうの失敗は、節のエントリが上げる上限の失敗 (`ResourceLimit`) に置き換わりうる。そのとき節のエントリは引数を所有したまま入口で上げ、後始末がそれを手放す
- 取り消しとの競合: 取り消しと上限は、先に地点に来たほうが先に巻き戻す。深さを超えたタスクが取り消されると、`Cancelled`でなく`ResourceLimit` (スコープの失敗) で終わることがある。`Async.shield`は上限の失敗を後に回さない
- 残る危険: 取り消しと上限の順はスケジュールで決まり、利用者に見える結果が変わりうる。タスクの中の`par`の子の深さの超過はrunを止めるので、タスクの中の並列の計算は守られない。再開は、捕まえた利用者のフレーム1段ごとに`compose$`のフレームを積み直すので、再開の後の深さは、yieldの時点の深さに`compose$`のフレームと利用者のフレームの大きさの比を掛けたほどになる (比は測っていない)。上限の近くでyieldしたタスクを再開すると、深さが`hard`を超えて、タスクの失敗でなくrunの誤りで止まることがある。`real`と`hard`の間なら、κのいちばん内側の`f$kN`で`the call depth limit is exceeded`の`ResourceLimit`が起き、論理的な深さが上限に届いていなくても利用者の`try_io`に見える

## externの失敗

行のエントリ`eml_x_<Variant>`は、行の一覧の展開`rows!` (`eml_runtime/src/rows.rs`) が作る。一覧は行のmoduleごとに1つある。スケジューラに触れない行は`eml_runtime/src/rows/sync.rs`の一覧に書き、その表は`SYNC_ENTRIES`である。タスクの行は「タスク」の一覧に書く。展開は、一覧の行の変種ごとに`shim`のエントリを1つ作る。表は接頭辞`eml_x_`を持ち、エントリの関数は変種の名前を持つので、記号は`eml_x_`に変種の名前を続けたものになる。引数と結果の種類には行の種類のトークンをそのまま使い、展開はそれが`eml_extern`の表の行の種類と等しいことをconstで確かめる。エントリは一覧の行の本体`body::<Variant>`を呼ぶ。`|`でつないだ変種は1つの本体を共有する。行の本体は一覧にだけ書き、生成したコードはエントリを通してそれを呼ぶ。

- 本体が`Ok(v)`を返したら、エントリは`v`を返す。`unit`の行はUnitの語を返し、`never`の行は結果なしでふつうに戻る
- 本体が`Err(RunFault::Extern(fault))`を返し、行の`faults`が真なら、エントリは`ctx.set_fault`でfaultを置き、仮の値 (語の結果ならUnitの語、整数なら0、`float`なら0.0) を返す。生成したコードは呼び出しのすぐ後でfaultの語を確かめ、仮の値を使わない
- ほかの`Err`は内部の類である。エントリは`worker::record(ctx, fault, None)`でそれを記録して、返った`Fatal`を返し、`shim`は`FATAL_RECORDED`で致命的な誤りの道からrunを終える。誤りは関数を`<native code>`と名指し、位置を持たない。包みの本体は`eml_fatal`を名指さない
- `eml_x_Exit(ctx, code: int) -> never`と`eml_x_Panic(ctx, message: obj) -> never`は、本体がworkerの構造体に直接書くので、一覧に置かず`eml_runtime/src/rows.rs`の表`ROWS`に手で書く。`eml_x_Exit`は理由`Bottom::Exit(code)`をworkerの構造体に置き、`exit_abort`で底までの中断を始めて戻る。`eml_x_Panic`は`worker::park_panic`でメッセージを置いて戻るので、faultは`Fault::Engine`になる。`eml_x_Panic`は`message`を消費する。呼ぶ側の参照1つがworkerの構造体へ移るので、生成したコードは、地点の後始末も含めて、呼び出しの後で`message`を手放さない
- 行のエントリは、サービスと同じく、`run`が入ったコードからだけ呼ぶ
- 生成したコードは、`Called`の行 (「行の下ろし方」) をどれも`eml_x_<Variant>(ctx, 引数...)`の呼び出しに下ろし、各引数を行の引数のReprで作る。戻る`faults`の行の後には「巻き戻しの地点」の`Faults`のコードを、`faults`のない行の後には何も出さない。結果が`never`の行の後には`Never`のコードを出す。`eml_x_Exit`の後は何も上げずに後始末へ進み、`eml_x_Panic`の後は行の純粋さで上げる。`eml_x_Panic`に渡したメッセージは、行が消費するので地点の所有に入らず、後始末はそれを手放さない

利用者のCの関数の呼び出しの補助`eml_x_c_narrow`、`eml_x_c_handle_ptr`、`eml_x_c_handle_new`、`eml_x_c_submit`、`eml_x_c_take`は、接頭辞のない`eml_runtime/src/c.rs`の表`C`にある。ネイティブのコードは、利用者のCの関数の呼び出しの前後でこれらを呼ぶ (「Cの関数の呼び出し」)。externの行の一覧の行ではない。`Image`の表を読むのは、受け付けと取り出しが`Image.c`を読むことだけである。関数の名前を受ける補助は、それを読み込み時の値の文字列 (`s:<名前>`。「値と定数」) の語で受けて借り、何も手放さない。どれも`run`が入ったコードからだけ呼ぶ。

- `eml_x_c_narrow(ctx, name: obj, arg: int, int: int, value: int) -> never`は、関数`name`についての`eml_runtime::rows::handle::Raise::Narrowing { arg, int, value }`の文言を`worker::park_panic`で置いて戻る。だから、`eml_x_Panic`の後と同じくfaultは`Fault::Engine`になる。`arg`は、引数のない関数のUnitの引数も含めて関数の引数を1から数える。`int`はCの幅の番号 (`CInt::code`。`I64`は0、`I32`は1、`SizeT`は2) である
- `eml_x_c_handle_ptr(ctx, handle: obj) -> i64`は、借りたハンドルの物体が持つCのポインタ (`Heap::foreign::<CHandle>`) を返す。読むだけで、確保も解放もせず、参照の数も変えない
- `eml_x_c_handle_new(ctx, name: obj, dtor: dtor, ptr: i64) -> obj`は、`eml_runtime::rows::handle::handle_new`でハンドルの物体を作る。`ptr`がnullなら何も作らず、`Raise::NullHandle`の文言を`worker::park_panic`で置いて、仮の値としてUnitの語を返す。生成したコードは、呼び出しのすぐ後でfaultの語を確かめる。`ptr`と`dtor`については`handle_new`の約束を持つ`unsafe`のエントリで、生成したコードは、宣言した結果がそのハンドルの型である関数の呼び出しの結果と、その型のdtorかnullを渡す
- `eml_x_c_submit(ctx, cfn: i64, argv: ptr) -> int`と`eml_x_c_take(ctx, cfn: i64, token: int, wake: enum, argv: ptr, out: ptr) -> unit`は、`blocking`のCの関数の受け付けと取り出しである (「Cの関数の呼び出し」)。`cfn`は関数の`DATUM_C`の値で、`Image.c`の中の行を指さなければ内部の誤りである。本体は`eml_runtime/src/rows/blocking.rs`にある。どちらも本体の前に`WorkerCore::spend`で項の予算を1つ使い、その答えは読まない。受け付けは失敗を上げない。取り出しは失敗をfaultの語に置き、`out`にUnitの語を書いて戻る
- 文言は`Raise::text`が作る。生成したコードはそれを、Cの関数の行の純粋さで上げる。ほかの`Err`は、行のエントリと同じく内部の類で、`worker::record`で記録する

行が`ctx`に置いた失敗は、生成したコードが`eml$raise`を通して、サービス`eml_rt_failed(ctx, function, at, out) -> class`で上げる。`function`は呼んだ関数のコードのアドレスである。`at`は1語で、関数の入口では`ENTRY_AT` (`i64::MIN + 2`。「安全点」)、ほかでは`site << 3 | cause` (`image::at_word`) である。`site`はその関数の`FnRow.sites`の中の地点の添字で、その行は失敗した文の出どころの位置を持つ。原因`cause`は、失敗した行の純粋さ`CAUSE_PURE` (0)、`CAUSE_PANICS` (1)、`CAUSE_EFFECTFUL` (2) (`eml_extern::Purity`の宣言の順) か、算術の失敗`CAUSE_ZERO` (3)、`CAUSE_OVERFLOW` (4) である。`par`の文も、`eml_rt_join`が置いた失敗を同じ道で上げる。`par`は行でないので、原因はいつも`CAUSE_PANICS`である (「`par`」)。算術の失敗では、サービスが自分で`Fault::Arith`を置き、純粋さ`Panics`で上げる (「行の下ろし方」)。`out`は書ける4語を指し、`eml$raise`のスタックの領域である。種類`ptr`のRustの型は`*const Word`なので、サービスは`*mut`にキャストして書く。定数はどれも`eml_runtime::image`にある。debugのビルドでは、サービスは原因がこのどれかであることと、地点が32ビットに収まることを確かめる。入口の判断の後でyieldが進んでいないことは、どのビルドでも確かめる。進んでいれば、内部の誤り`a failure is raised while a yield is in flight`を地点の位置で記録してrunを終える (下の窓の段落)。

`ENTRY_AT`では、サービスは先に安全点として判断する (「安全点」)。何も起こさなければ`RAISE_NONE` (0) を返し、ほかに何もしない。起こしたときは、置いた上限の失敗を入口で純粋さ`Effectful`で上げる。

サービスは次の順で動く。

1. 置いたfaultを`ctx.take_fault()`で取り出す。だからサービスの後のfaultの語は0である。何も置いていなければ、誤りは内部の誤り`a failure was raised with nothing parked`である
2. `Fault::Engine`は、中身 (`panic`の行とCの関数の呼び出しの補助が置くメッセージ) をworkerの構造体が持つことを表す。その類は純粋さによらず`Panic`である。workerの構造体がメッセージを持たなければ、誤りは内部の誤り`a parked panic has no message`である。置いたpanicが位置を持てば (`Parked.at`)、失敗の位置は上げた地点でなくその位置である。上げ直したpanicも、最初に上げた位置を保つためである
3. ほかのfaultは、`fault.panics()`が真で純粋さが`Pure`でなければ類`Panic`、`fault.io_error_kind()`が`Some`で純粋さが`Effectful`なら類`IO`で、そうでなければ類を持たず、捕まえられない
4. 類がないとき、類のエフェクトの`Image`の番号が`NO_EFFECT`のとき (このときevidenceを探さない)、`ctx.ev_find`がそのエフェクトのevidenceを見つけないときは、捕まえるハンドラがない。debugモードでは、サービスはまずフレームの記録をたどってバックトレースを作り、下の理由か誤りに入れる (「バックトレース」)。類が`Panic`なら、サービスは底までの中断を始める。理由`Bottom::Panic { fault, message, at, trace }`をworkerの構造体に置き、`ctx.exit_abort()`で`exit`と同じ中断を始めて、`RAISE_BOTTOM` (3) を返す。`message`は`Fault::Engine`のときだけ`Some`で、workerの構造体から取り出したメッセージの語の参照を1つ持つ。`at`は上の位置で、`trace`はdebugモードでたどったバックトレースである。releaseモードでは`None`である。サービスは、動いているものが根の項か、タスクの項か、`par`の子か、`compute`の仕事かを見ない。中断は動いているものの底まで巻き戻り、底が理由を取る。根とタスクの項の底は誤りにし、`par`の子と仕事の項の底はpanicを親へ運ぶ (「実行の始めと終わり」、「`par`」)。類が`Panic`でなければ、誤りを`CodeAt { function, site }`で`worker::record`により記録し、`FATAL_RECORDED`でrunを終える。だから誤りは地点の位置を持ち、地点が位置を持たなければ関数を名指す

   誤りの作り方は、上げた所で記録するときも、底で記録するときも同じである (`services::panic_error`)。`Fault::Engine`では、メッセージの語を文字列に写し (`copy_string`。語は手放す)、誤りは`RunFault::Panicked(text)`で、`panicked: <text>`と表示する。語は`park_panic`の約束により文字列なので、速いモードでは写すことは失敗しない。ほかのfaultは`RunFault::Extern(fault)`になる。根の結果の項の失敗は、根のタスクの失敗として名付ける (「実行の始めと終わり」)。だから、失敗するworkerが1つのrunでは、誤りの文と位置は、上げた所で記録したときと同じである
5. 見つけたら、`ctx.ev_clause(ev, 0)`で節を取り、`out`に`[節, ev, 文言]` (`RAISE_PANIC`) か`[節, ev, 種類, 文言]` (`RAISE_IO`) を書いて類を返す。文言は、`Fault::Engine`ではworkerの構造体から取り出したメッセージの語、ほかではfaultの文の新しい文字列である。種類は`fault.io_error_kind()`の生の整数で、`enum`の葉の値である。どの語も参照を1つ持ち (`ev_find`と`ev_clause`が`dup`する)、それは節のエントリへ移る。エントリは`clo`と`ev`と引数を消費する。サービスは何も持たず、workerの構造体にも何も残さない

`RAISE_PANIC` (1)、`RAISE_IO` (2)、`RAISE_BOTTOM` (3) は`eml_runtime::image`にある。`eml$raise`はどのプログラムでも同じコードで、何も決めない。サービスを呼び、`RAISE_PANIC`ならクロージャ`out[0]`を`(ctx, out[0], out[1], out[2])`とシグネチャ`uniform(2)`で、`RAISE_IO`なら`(ctx, out[0], out[1], out[2], out[3])`と`uniform(3)`で呼ぶ (どの葉も`I64`)。間接の呼び出しは、節の呼び出しと同じ補助`apply::call_closure_code`を通る (「関数の値」)。ほかの類 (`RAISE_BOTTOM`を含む) では何も呼ばない。決まったシグネチャは、サービスが返しうるどの節のエントリのシグネチャとも同じである。`load`は`Prelude`の操作が決まった形と違うプログラムを断り (`LoadError::Prelude`。「関数の形」)、節のエントリのシグネチャは操作から決まるからである。節は戻らない操作の節なので、中断を始めて戻る。呼び出しの後で`eml$raise`は、呼び出しの巻き戻しの地点と同じ確かめ (`unwind::if_aborting`) で`abort`のバイトを読み、立っていなければtrap (`user1`) する。`eml$raise`はどの道でもサービスの類を返す。入口の安全点はそれで分岐し、地点の後のコードは読まない。`eml$raise`が戻ると、地点は後始末へ進む。中断は、節が始めたものならほかの中断と同じく`try_panic`か`try_io`のhandleに着地し、底までの中断なら項の底まで巻き戻る (「巻き戻しの地点」)。

サービスが失敗を上げるのは、yieldも中断も進んでいないときだけである。節のエントリの`yield_abort`はyieldが進んでいないことを前提にし、速いモードではyieldの状態を手放さずに上書きするからである。これは、3つの窓に巻き戻しの地点がないので成り立つ。後始末は行を走らせず、着地から`yield_finish`までの間に巻き戻しの地点 (失敗しうる行を含む) がない (「巻き戻しの地点」)。yieldしうる呼び出しが戻ってから、そのフレームの`prim yielding()`の確認 (確認のない呼び出しでは`return`) までの間にも、巻き戻しの地点がない ([LIR](lir.md)の「yieldの確認までの間」。`Trusted::new`のverifierがどのビルドでも確かめる)。サービスは、入口の判断の後で、この前提をどのビルドでも確かめる。破れていれば、節の`yield_abort`が前のyieldを上書きし、底までの中断なら前の中断の理由を上書きするためである。関数の入口 (`ENTRY_AT`) では、yieldが進んでいることがある。サービスは先に安全点として判断し、上限の表はyieldや中断の中では失敗を起こさないので、そのときは何も上げず、`RAISE_NONE`を返すかrunを終える。

## 行の下ろし方

`Par`のほかのどの行も、エントリ`eml_x_<Variant>`をちょうど1つ持つ (「externの失敗」)。`rows/sync.rs`の一覧の行、手で書く`eml_x_Exit`と`eml_x_Panic`、タスクの行の一覧 (`std.Atomic`の4つの行と、「タスク」の97の行)、`rows/region.rs`の`std.Arena`の9つの行のエントリを合わせて、エントリは345ある。`Par`はエントリを持たない。行のエントリと、利用者のCの関数の呼び出しの補助`eml_x_c_narrow`、`eml_x_c_handle_ptr`、`eml_x_c_handle_new`、`eml_x_c_submit`、`eml_x_c_take` (「externの失敗」) のほかに、`eml_x_`で始まる記号はない。一覧は、ネイティブのコードが行をどう下ろすかの印を持たない。eml_nativeの`rows::lowering(ext) -> Lowering`が規則で決め、どの行にも答える。`rows::INLINE`の49の行は`Inline`、`rows::ATOMIC`の3つの行 (`std.Atomic`の`add`、`load`、`store`) は`Atomic`、`rows::GUARDED`の24の行は`Guarded`、`rows::CELL`の3つの行 (`std.Arena`の`get`、`set`、`swap`) は`Cell`、`Par`は`Par`、ほかの266の行は`Called`である。`Inline`の行もエントリを持つが、生成したコードはそれを呼ばない。`Atomic`の行と`Cell`の行のエントリを呼ぶのは検査モードのコードだけである。`Guarded`の行のエントリを、速いコードは遅い道でだけ呼ぶ。どのエントリも、記述子の種類は行の種類と等しい (`float`は`F64`、ほかは`I64`、`never`は結果なし)。`eml_runtime`は、行の本体も一覧も再エクスポートしない。eml_jitのテストは、エントリを記述子の表`eml_runtime::entries`から読む。

- `rows::INLINE`は、CLIFの演算としてインラインに下ろす49の行である。`Int`の`+ - * / % negate`、比較6つと`compare`、`Float`の`+ - * / negate`と比較6つ、`Bool`の`==`と`!=`、`Char`と`Byte`の比較6つと`compare`、`Byte`の`/`と`%`、語を変えない`std.Char.to_int`、`std.Char.of_byte`、`std.Byte.to_int`、`std.Chan`の`ChanToCell`と`std.Async`の`AsyncJobCell` (どちらも`Int`を`Int`のまま返す)、`std.Arena`の`arenaAfter` (持ち主の語をそのまま返す) と、`Ref`の`==` (2つの番地の語を比べ、記憶を読まない) である。`Char`と`Byte`の語は`Int`と同じ`int`なので、比較は`Int`と同じ演算になる。`Byte`の`/`と`%`も、不変条件の下で結果が`Int`の演算と一致する (0で失敗するだけで、桁あふれが起こらない)。語を変えない6つの行は値を写すだけである。結果の範囲を確かめる`Byte`の`+`、`-`、`*`、`negate`と、`std.Char.of_int`、`std.Byte.of_int`、`wrap`、`Show`の行、`Bits`の12行は呼ぶ行である。Craneliftの`LibCall`には`fmod`がないので、`Float`の`%` (`FloatMod`) も呼ぶ行にする。`std.Arena`の`arenaNew`、`arenaOpen`、`close`、`ref`は、どちらのモードでも呼ぶ行である ([オブジェクトモデル](object-model.md)の「領域とchunk」)。`get`、`set`、`swap`は`rows::CELL`の行である
- `rows::ATOMIC`の行は、速いコードではアトミックな命令に、検査モードのコードではエントリの呼び出しに下ろす。`rows::GUARDED`の行は、速いコードでは見張りと速い道に、検査モードのコードではエントリの呼び出しに下ろす (下の「ガードした行」)。`rows::CELL`の行は、速いコードではslotのインラインの読み書きに、検査モードのコードではエントリの呼び出しに下ろす (下の`std.Arena.Ref`の段落)。`rows::INLINE`にも`rows::ATOMIC`にも`rows::GUARDED`にも`rows::CELL`にもない、`Par`でない行は、エントリ`eml_x_<Variant>`の呼び出しとして下ろす。`Par`の行はexternの文にならず`Call::Par`になり、`Call::Par`は下ろす (「`par`」)
- 預かる引数を持つ行はどれもタスクの行で、その預かる引数は、ほかの引数と同じく下ろす (「タスク」)
- 行のエントリは、Rustからemlの閉包を呼ばない。関数を引数に取るstdのexternはタスクの行と`std.Par.par`だけで、下ろすタスクの行は閉包を登録表に渡すだけである。始めた閉包を呼ぶのは、タスクの項が入る`start`の`Door`の`start_task`である

生成したコードは、`rows::INLINE`の行を、その文の位置でCLIFの命令に展開する。結果は、行の本体が呼ぶ`eml_heap::externs`の関数の結果とビット単位で等しい。

- `IntAdd`、`IntSub`、`IntMul`は`sadd_overflow`、`ssub_overflow`、`smul_overflow`で、桁あふれなら桁あふれの失敗へ分岐する
- `IntDiv`と`ByteDiv`は`sdiv`、`IntMod`と`ByteMod`は`srem`である。その前に、割る数が0なら0除算の失敗へ、割られる数が`i64::MIN`で割る数が-1なら桁あふれの失敗へ分岐する。`sdiv`はどちらの場合もtrapし、`srem`は0で割るとtrapする。`srem`は`MIN % -1`を0にするが、`eml_heap::externs`の関数はこれを桁あふれとするので、どちらの命令の前でも確かめる
- `IntNeg`は、引数が`i64::MIN`なら桁あふれの失敗へ分岐し、そうでなければ`ineg`である
- `Int`、`Char`、`Byte`の比較は符号付きの`icmp`で、結果を0か1 (`FALSE`か`TRUE`) に広げる。`BoolEq`と`BoolNe`は、タグを`icmp`で比べる。`Ref`の`==`も、番地の語を`icmp`で比べる。`compare`は`(a > b) + (a >= b)`で、これが`LT`、`EQ`、`GT`のタグ (0、1、2) になる
- `CharToInt`、`ByteToInt`、`CharOfByte`は引数そのものである
- `FloatAdd`、`FloatSub`、`FloatMul`、`FloatDiv`、`FloatNeg`は、演算の後でNaNの結果を正のquiet NaN (`f64::NAN`) に置き換える (`fcmp uno`と`select`)。`eml_heap::externs`の`canonical_nan`と同じく、結果のビットは対象によらない
- `Float`の比較は`fcmp`で、結果を0か1に広げる。`!=`は`NotEqual`で順序のないときも真であり、ほかの比較はNaNが絡むと偽である
- 失敗の分岐の先は冷たいコードで、`eml$raise`の呼び出し1つである。`at`は地点と原因`CAUSE_ZERO`か`CAUSE_OVERFLOW`を詰めた語で、サービスが`Fault::Arith`を置き、純粋さ`Panics`で上げる (「巻き戻しの地点」の`Arith`、「externの失敗」)。誤りは文の位置を持ち、文が位置を持たなければ関数を名指す
- 失敗しない行は巻き戻しの地点を持たず、熱いコードに分岐を足さない

`std.Atomic.Counter`の語は、ネイティブでは`eml_sched::counters`の表の欄の番地である ([スケジューラ](scheduler.md)の「`std.Atomic`の数の表」)。`new`のエントリは表に欄を作ってその番地を返し、表が満ちていれば内部の誤りである。生成したコードは`new`の行を、ほかの呼ぶ行と同じく、このエントリの呼び出しに下ろす。速いコードは`rows::ATOMIC`の行を、呼び出しも巻き戻しの地点も地点の語も持たないアトミックな命令1つに下ろす。

- `add n c`は`atomic_rmw add`で欄の前の値を得て、それに`n`を`iadd`で足す。64ビットで巻き戻る
- `load c`は`atomic_load`である
- `store n c`は`atomic_store`で、結果は`()`である
- メモリの印は`trusted`である。Craneliftのアトミックな命令は順序の引数を持たず、逐次一貫である。表の`SeqCst`の操作と同じ順序になる
- 命令を出すのは`eml_native`の`mem::counter_add`、`mem::counter_load`、`mem::counter_store`だけである

速いコードは語を確かめない。語が`new`の返したものであることは、LIRの前提である ([LIR](lir.md)の「実行の前提」)。検査モードのコードは、3つの行もほかの呼ぶ行と同じくエントリ`eml_x_<Variant>`の呼び出しに下ろす。エントリはどちらのモードでも語を表で探す。語が0なら`a counter word is 0`、表になければ`a counter is not in the table`の内部の誤りを記録し、`eml_fatal`でrunを止める。

`std.Arena.Ref`の語は、ネイティブではchunkのslotの番地である ([オブジェクトモデル](object-model.md)の「領域とchunk」)。速いコードは`rows::CELL`の行を、エントリを呼ばず、巻き戻しの地点も持たないslotの読み書きに下ろす。

- `get r`はslotの語を1つロードし、インラインの`dup`で数える。ロードから`dup`の終わりまでの呼び出しは、`dup`の遅い道`eml_rt_dup_slow`だけである。この呼び出しはemlのコードを走らせず、slotに書かず、巻き戻しの地点でもyieldの地点でもない。戻るか、致命的な誤りでrunを終える
- `set r x`は古い値をロードし、`x`をストアし、古い値をインラインの`decref`で手放す。結果は`()`である
- `swap r x`は古い値をロードし、`x`をストアし、古い値を返す。数には触れない
- メモリの印は`trusted`で、ずれは0である。slotのロードとストアを出すのは、`eml_native`の`mem::slot_load`と`mem::slot_store`だけである

速いコードは語を確かめない。slotが生きていて、それに触るのが今のworkerだけであることは、型の規則が守る ([オブジェクトモデル](object-model.md)の「`unsafe` の核」のT19)。検査モードのコードは、3つの行をエントリ`eml_x_<Variant>`の呼び出しに下ろし、エントリが番地を確かめてから読み書きする。速いモードのエントリも同じコードだが、生成したコードはそれを呼ばない。呼ばれれば、記憶を読まずに内部の誤りを返す。

### ガードした行

速いコードは`rows::GUARDED`の行を、見張りとインラインの速い道と遅い道に下ろす。遅い道は、行自身のエントリ`eml_x_<Variant>`の呼び出しである。エントリの結果は、ブロックの引数で速い道の結果と合流する。

- 約束: 見張りは十分であればよい。どの見張りも通るとき、速い道は行の結果と所有の効果をそのまま作る。見張りが1つでも外れれば、遅い道が同じ引数でエントリを呼ぶ。だから失敗と稀な場合の結果は、どれもエントリのものとビット単位で等しい
- 失敗はエントリが置き、呼ぶ行と同じ`Faults`の確かめで上げる (「巻き戻しの地点」)。生成したコードは失敗を組み立てず、原因も足さない
- 見張りのないロードは、行が自分のstdの型の値を受け取ることに頼る ([LIR](lir.md)の「実行の前提」)。速いモードのエントリと同じである
- 形 (`rows::Guarded`) と見張りは次のとおりである。`i`は添字、`len`は長さの語である

| 形 | 行 | 見張り (外れれば遅い道へ) | 速い道 |
|---|---|---|---|
| `Length(Body::Text)` | `StrByteLength`、`BytesLength`、`ShowBytesLength` | なし | 長さの語 (`BODY_LENGTH_WORD`) の`load.i64` |
| `Length(Body::Array)` | `ArrayLength`、`MutArrayLength` | なし | 数の語 (`COUNT_WORD`) の`load.i64` |
| `Length(Body::Unboxed)` | `UnboxedArrayLength`、`MutUnboxedArrayLength` | なし | 数の語 (`UNBOXED_COUNT_WORD`) の`load.i64` |
| `Byte` | `StrByteAt`、`BytesGet`、`ShowBytesGet` | `i >=u len` | 中身 (`BODY_FIRST`の語から) の`i`番目のバイトの`uload8.i64` |
| `Char` | `StrCharAt` | `i >=u len`、次にそのバイト`b`について`b >=u 0x80` | `b`。ASCIIのバイトはそれだけで1つの文字で、文字の境目にある |
| `Index` | `CheckIndex` | `i <s 0`と`i >=s len`の`bor`を1つの見張りにする | `()`。物体を読まない |
| `Get(Elem::Int)`、`Get(Elem::Float)` | `UnboxedArrayGetInt`、`MutUnboxedArrayReadInt`、`UnboxedArrayGetFloat`、`MutUnboxedArrayReadFloat` | `i >=u len` | 要素 (`UNBOXED_FIRST`の語から) の`i`番目の語の`load.i64`か`load.f64` |
| `Get(Elem::Boxed)` | `ArrayGet`、`MutArrayRead` | `i >=u len` | 要素 (`EXTENDED_FIRST`の語から) の`i`番目の語の`load.i64`と、その語の`dup` (`Repr::TObj`) |
| `Set(Elem::Int)`、`Set(Elem::Float)` | `UnboxedArraySetInt`、`MutUnboxedArrayWriteInt`、`UnboxedArraySetFloat`、`MutUnboxedArrayWriteFloat` | `i >=u len`、次に配列の数`rc`について`rc != 1` | 要素 (`UNBOXED_FIRST`の語から) の`i`番目の語への`x`の`store`。結果は配列 |
| `Set(Elem::Boxed)` | `ArraySet`、`MutArrayWrite` | `i >=u len`、次に配列の数`rc`について`rc != 1` | 要素 (`EXTENDED_FIRST`の語から) の`i`番目の語`old`の`load.i64`、`x`の`store`、`old`の`decref` (`Repr::TObj`)。結果は配列 |

- `Length`の行はロード1つで、ブロックも位置の行も巻き戻しの地点も持たない
- ほかの形は、冷たいブロック`slow`と合流のブロック`join`を作る。`join`は結果の引数を1つ持ち、その型は結果が`float`なら`F64`、ほかは`I64`である。見張りはそれぞれ、外れれば`slow`へ、通れば次のブロックへ分岐する。最後のブロックが速い道の値を作り、それを持って`join`へ飛ぶ。`slow`はエントリを呼び、行が`faults`なら、呼ぶ行と同じく位置の行と巻き戻しの地点を作って`Faults`の確かめを置く。確かめの後の続きも冷たいブロックで、エントリの結果を持って`join`へ飛ぶ。文1つが持つ位置の行と巻き戻しの地点は、1つずつである
- `i >=u len`は符号なしの比較なので、負の`i`も範囲の外として遅い道へ進む。`CheckIndex`の`len`は引数で負でもありうるので、符号付きの比較を2つ使う
- `Char`の続きのバイトと、2バイト以上の文字の先頭のバイトは、どちらも`b >=u 0x80`で遅い道へ進む。文字の境目にない添字の失敗も、エントリが置く
- `Get`の行は配列を借り、読んだ要素の参照を1つ返す。だから`Get(Elem::Boxed)`の速い道は、エントリと同じく読んだ語を`dup`する。`dup`はインラインの`dup`と同じコードで (「RC」)、即値と不死の物体には何もしない。`Float`の要素はビットのまま読むので、NaNの中身も変わらない
- `Set`の行は配列と`x`の参照を受け取り、配列の参照を返す。速い道は、エントリが一意な配列に取る腕と同じである。その場で書き、`x`の参照を配列に移し、`Set(Elem::Boxed)`では上書きした要素の参照を手放す。手放すのはインラインの`decref`と同じコードである。数の見張りは、`mem::load_rc`がヘッダの数を32ビットで読み、`mem::is_one_ref`がそれを1と比べる。64ビットで比べると`meta`の語まで含んでしまう。不死の物体 (数0)、共有の物体 (負の数)、2以上の数は、どれも遅い道へ進む。エントリは写した配列に書くか、範囲の外の失敗を置く。不死の配列は空の`MutArray`だけで、要素の数が0なので、範囲の見張りで先に外れる。`Float`の要素はビットのまま書くので、NaNの中身も変わらない
- メモリの印は`trusted`で、`readonly`も`can_move`も付けない。この規則は`enable_licm` (「`eml_enter`」) の値によらず、`eml_native`のどのロードにも当てる。理由は2つある。1つ目に、`readonly`の付いたロードは、間にストアや呼び出しがあっても、同じ番地を読む前の`readonly`のロードの値に置き換わる。2つ目に、`readonly`と`can_move`がそろった`trusted`のロードは、純粋な計算として扱われ、結果を使う所まで遅れ、`enable_licm`を立てれば見張りより前へも動く。emlは物体を解放して同じ番地を使い直すので、そういうロードは、解放した物体や、前にその番地にあった物体の値を読みうる。ガードした行のロードとストアを出すのは`mem::length`、`mem::load_byte`、`mem::load_word`、`mem::load_rc`、`mem::store_word`だけで、ずれは`eml_heap::layout`の定数から取る ([オブジェクトモデル](object-model.md)の「語の位置」)
- 検査モードのコードは、ガードした行を呼ぶ行と同じくエントリの呼び出しに下ろす (「検査モード」)

## タスク

`std.Async`の関数の行のうち38の行は、ランタイムのエントリ`eml_x_<Variant>`を持つ (`eml_runtime`の`rows::task::async_`の表`ASYNC_ENTRIES`)。持たないのは、仕事のセルの番号をそのまま写す`AsyncJobCell`だけである。`AsyncJobCell`はタスクの行でなく、インラインの移しに下ろす。始める行は`AsyncStartRaw`、`AsyncStartInRaw`、`AsyncStartMainRaw`、`AsyncStartOffMainRaw`、`AsyncRootStart`、スコープの行は`AsyncOpenScope`、`AsyncCloseScope`、`AsyncLeaveScope`、`AsyncCancelScopeRaw`、`AsyncFailScopeIo`、`AsyncFailScopePanic`、`AsyncClaimScope`、`AsyncCancelMembers`、取り消しと予算の行は`AsyncCancelRaw`、`AsyncCancelPoint`、`AsyncSpendBudget`、`AsyncShieldEnter`、`AsyncShieldLeave`、終わり方を預ける行は`AsyncFinishOk`、`AsyncFinishIo`、`AsyncFinishPanic`、結果を受け取る行とハンドルの行は`AsyncRootResult`、`AsyncTakeResult`、`AsyncDetach`、`AsyncTaskCell`、待つ行は`AsyncPark`、`AsyncReady`、`AsyncParkTime`、`AsyncParkDrain`、`AsyncParkSend`、`AsyncParkRecv`、`AsyncParkIo`、`AsyncParkIoUntil`、`AsyncOpReady`、`AsyncParkSignal`、`compute`の仕事の行は`AsyncForkJob`、`AsyncTakeJob`、`AsyncDropJob`である。どの行も[タスク](tasks.md)の「命令」が述べるとおりに振る舞う。ただし、`AsyncRootStart`は`main`を待たせず、`AsyncSpendBudget`は項の予算が切れたときにも真を答え、`AsyncOpReady`は`FAST_YIELD`の後に集めず、`AsyncForkJob`は仕事を自分のworkerの開いた一覧に置く (下の規則)。`std.Chan`の行のうち、登録表に触れる6つの行もエントリを持つ (`rows::task::chan`の表`CHAN_ENTRIES`)。`ChanNewRaw`、`ChanReserveSend`、`ChanPushRaw`、`ChanReserveRecv`、`ChanPopRaw`、`ChanCloseRaw`である。`ChanToCell`はタスクの行でなく、インラインの移しに下ろす。6つの行も[タスク](tasks.md)の「channel」が述べるとおりに振る舞い、違うのは、予約の2つの行が項の予算が切れたときに3を答えることだけである (下の規則)。`std.Stream`の15の行、`std.Exec`の11の行、`std.Net`の19の行、`std.Tls`の3つの行、`std.Gui`の5つの行もエントリを持つ (`rows::task::stream`の表`STREAM_ENTRIES`、`rows::task::exec`の表`EXEC_ENTRIES`、`rows::task::net`の表`NET_ENTRIES`、`rows::task::tls`の表`TLS_ENTRIES`、`rows::task::gui`の表`GUI_ENTRIES`)。`std.Gui`の5つの行は「メインのworker」が述べる。`std.Tls`の3つの行は、プールの仕事を出す`TlsSubmitClient`と`TlsSubmitPush`と、その結果を受け取る`TlsTakeConn`である。ほかの`std.Tls`の行は、ふつうのexternの行である。どれも[タスク](tasks.md)の「操作の記録」と[スケジューラ](scheduler.md)の「プールの仕事」が述べるとおりに振る舞う。生成したコードは、これらの行をほかの呼ぶ行と同じく下ろす (「行の下ろし方」)。引数を行の引数のReprで作り、エントリを1回呼ぶ。預かる引数にも下ろしの規則はない。預かる印を読むのは型の検査だけで、消費する預かる引数の参照は、ほかの消費する引数と同じく行へ移る。タスクの項は、コンパイルした`std.Async.start_task`、`resume_task`、`resume_io`に、`Image`の`Door`を通して入る (「`Image`」)。だから始めた閉包は`start_task`の`Async`のhandlerの中で動き、起こしと操作の番号は、それを受ける仮引数のReprのまま届く。

行は、`rows::task`の下のmoduleごとの一覧に`rows!`で書く (「externの失敗」)。`std.Atomic`の4つの行 (`rows::task::atomic`) も同じ形で書く。展開は、行ごとに本体`body::<Variant>`とエントリを作る。印のない行と印`[spends]`の行の本体は`TaskCx`を受け取る`unsafe fn`で、`TaskCx`はworkerの核 (`WorkerCore<Standard>`) と`Ctx`と、動いている項の`Current`を借りる。エントリは`ctx.runtime`の後ろのworkerの構造体から`TaskCx`を作り、本体を呼ぶ。印`[plain]`の行 (`std.Atomic`の4つの行と、`StreamSource`、`ExecStdin`、`ExecStdout`、`ExecStderr`、`ExecStageCount`、`ExecReap`、`NetLocalPort`、`NetPeerAddr`) の本体は`Ctx`だけを受け取り、エントリは失敗の道でだけworkerの構造体を読む。`rows/sync.rs`の行も、どれも印`[plain]`を持つ。Miriで流す筋書き (`scripts::`) は、エントリを通らずに本体を呼ぶ。

本体が`Err`で返ると、エントリは次のように始末する。

- 行の`faults`が真なら、externのfaultは`ctx.set_fault`で置き、`AsyncTakeResult`と`AsyncRootResult`が起こし直すIOの失敗は`Fault::Raised`として置く。panicは、今のworkerに文言の新しい文字列を作って、`worker::park_panic`で置く。`AsyncTakeJob`が受けた仕事のpanic (`Aside::Carried`) は、その語を最初に上げた位置とともに`worker::park_carried`で置く。仕事のバックトレースは捨てる (「バックトレース」)。どれも仮の値を返し、生成したコードがそれを上げる (「externの失敗」)
- ほかの誤りは`worker::record`で記録し、致命的な誤りの道へ進む

行の規則は次のとおりである。

- 予算を使う行には、一覧で印`[spends]`を付ける。エントリは本体の前に`WorkerCore::spend`を1回呼び、その答えを`TaskCx::spent`に置く。答えを読むのは、stdがその答えを譲りに変える行だけで、ほかの行は読まない。印を持つのは、登録表のセルかchannelを読み書きする83の行である。`AsyncFinishOk`、`AsyncFinishIo`、`AsyncFinishPanic`は預けるだけで登録表に触れず、`AsyncTaskCell`はハンドルを読むだけなので、印を持たない。`StreamSource`と、`std.Exec`の`ExecStdin`、`ExecStdout`、`ExecStderr`、`ExecStageCount`、`ExecReap`も、ストリームか子の物体だけを読み書きするので、印を持たない。`NetLocalPort`と`NetPeerAddr`も、ソケットの物体だけを読むので、印を持たない。`GuiIsGuiTaskRaw`も、呼んだスレッドのスロット`GUI_SLOT`だけを読むので、印を持たない。`ExecSpawnRaw`も登録表にもchannelにも触れないので、印を持たない。この行は子のpipeを作るためにdriverを借りるが、予算は使わない。driverを借りて予算を使わない行は、これだけである。`std.Atomic`の行も予算を使わない ([スケジューラ](scheduler.md)の「操作の予算」)。一覧は、テストのビルドでだけ、行ごとに予算を使うかを並べた印の表も作る。テストがその表をこの規則と比べる
- 行は登録表のlockを、核のメソッドを呼ばない短い区間でだけ持つ。時計 (`WorkerCore::now_ceil`) とdriver (`WorkerCore::own_driver`) は区間の外で使い、印を持つ行は、予算を使った後でdriverを借りる。`Here`とdriverの借用は、`cells`の関数にだけ渡す ([スケジューラ](scheduler.md)の「信頼の一覧」のSM-7)
- `AsyncStartRaw`は、今のタスクのスコープに新しいタスクを置き、そのハンドルを返す。今のタスクが固定したタスクなら新しいタスクも固定する。持ち主は`WorkerCore::next_owner(pinned)`で決め、`pinned`はその固定の印である。`AsyncStartMainRaw`は新しいタスクをいつも固定し、`AsyncStartOffMainRaw`は固定しない。ほかはどちらも`AsyncStartRaw`と同じである (「メインのworker」)。登録表のlockを取る前に`Ctx::reclaim_if_due`を呼び、持ち主が自分なら、始める仕事を積む
- `AsyncStartInRaw`は、渡されたスコープに`AsyncStartRaw`と同じく新しいタスクを置く。固定も`AsyncStartRaw`と同じく、今のタスクから受け継ぐ。スコープが閉じているか、もう離れたものなら、閉包を呼ばずに手放し、panic `the scope is closed`を起こす。スコープを確かめることとタスクを置くことは、登録表の1つの区間で行うので、その間にほかのworkerがスコープを閉じても内部の誤りにはならない。`AsyncStartRaw`の今のスコープは閉じていないので、そこで閉じたスコープに出会えば内部の誤り`a task starts in a closed scope`である
- `AsyncRootStart`は`main`の項の中でだけ動く。根のスコープを開き、このworkerを持ち主とするタスクをそこに置いて、そのハンドルを返す。根は`WorkerCore::set_root`で核に置く。`main`はそのまま戻り、ループは`main`が戻ったときに根を読む。結果の項では、`AsyncRootResult`がハンドルを`Take::Run`で受け取る。ループは根のスコープが閉じてから結果の項を開くので、この行は待たない
- `AsyncFinishOk`、`AsyncFinishIo`、`AsyncFinishPanic`は、終わり方を`Current`に預ける。預けられるのは、まだ何も預けていないタスクの項の中だけで、ほかでは内部の誤り`a task finishes twice or outside a task`になる。`AsyncFinishOk`は、値にタスクのIDへ預けた印を付ける (`Depot::publish`)。ほかの2つは文言をRustの文字列に写す。`enter`は、項が戻った後でそれを`cells::finish`に渡す (「実行の始めと終わり」)
- スコープの行と取り消しの行は、[タスク](tasks.md)の「命令」が名指す`cells`の関数を呼ぶ。`AsyncCancelRaw`は取り消しの印を付けて`cells::detach`を呼び、`AsyncLeaveScope`はスコープが記録した最初の失敗を今のタスクで起こし直す。`AsyncCancelPoint`は、タスクの外では偽を答える。今のタスクを読まない`AsyncCancelRaw`、`AsyncCloseScope`、`AsyncCancelScopeRaw`、`AsyncFailScopeIo`、`AsyncFailScopePanic`、`AsyncCancelMembers`は、タスクの外でも動く。今のタスクを読むほかの行は、タスクの外では内部の誤り`an Async operation runs outside a task`になる
- `AsyncSpendBudget`は、タスクの予算を1つ使い、それが切れていれば真を答える。エントリが使った項の予算が切れていたときも真を答える。stdの`check_cancelled`は真の答えで譲るので、`Seeded`の方針の下では、項の予算が切れた位置でも譲る。`InOrder`の項の予算は切れないので、seedのないrunでは答えはタスクの予算だけで決まる ([スケジューラ](scheduler.md)の「操作の予算」)
- `AsyncTakeResult`はハンドルを消費して値を受け取り、タスクの失敗を今のタスクで起こし直す。`AsyncDetach`はハンドルを手放す。`AsyncTaskCell`は、借りたハンドルのセルの番号を返す
- `AsyncForkJob`は、閉包を`fork::fork_cell`に渡して`compute`の仕事を出し、仕事のセルの番号を返す。仕事はいつもこのworkerの開いた一覧に置き、ほかのworkerには送らない。このworkerのループが通りの終わりに取るか、ほかのworkerが取る ([スケジューラ](scheduler.md)の「仕事の一覧」)。仕事は`job`の`Door`から仕事の項として動き、項は結果を`WorkerCore::set_end`で置く。ループはその終わりに印を付けずに仕事のセルに置き、出したタスクを起こす (`Done::Cell`)。`AsyncTakeJob`と`AsyncDropJob`は、登録表の区間で`Registry::take_job`がセルを放した後、lockの外でタスクのIDのまま終わりを`Heap::transfer_back`で移し戻し、`Heap::retire_worker`で仕事のIDを退かせる。`AsyncTakeJob`は、値の終わりならその値を返す。panicの終わりなら、メッセージの語を最初に上げた位置とともに`worker::park_carried`で置き、仮の値を返す。生成したコードは、ほかの`faults`の行と同じく呼び出しの後でfaultの語を確かめて上げる。本体は`TaskCx`でworkerの構造体の欄を借りているので、語は本体が`Aside::Carried`で返し、借用が終わった後の`aside`が置く。`AsyncDropJob`は、どちらの終わりの語も手放す
- 待つ行は、継続を`cells`に渡し、`cells`が返した再開の仕事を`WorkerCore::schedule`で積んで戻る。待ちに入ったタスクの項は生成したコードが戻ることで終わり、預けた終わり方がないので、`enter`は項を終えない。タスクの外で呼んだ待つ行は、内部の誤り`an Async operation runs outside a task`になる
- `AsyncParkSignal`は、待ち手を登録する登録表の区間の中で`Registry::watch`を呼ぶ。見張りの語 (`WorkerCore::control`) は、lockを取る前に借りる。だから行が戻ったときには、見張りの語はもう待つシグナルの種類を持つ ([スケジューラ](scheduler.md)の「上限と割り込み」)
- `AsyncOpReady`は、操作の結果を先に当ててから、続けてよいかを答える。行は項の中で知らせを集めず、OSも見ないので、答えが`FAST_YIELD`ならそれをそのまま返し、stdの包みはそれを受けて譲る。`cells`は待ちを1つ数え、タスクの予算を戻す。そのため、その答えの後では、タスクが先に譲り、ループの`Look`が後で完了を当てるので、起こされたタスクは譲ったタスクの後に動く
- `std.Stream`、`std.Exec`、`std.Net`の受け付けの行は、[タスク](tasks.md)の「操作の記録」が名指す`cells`の受け付けの関数を呼ぶ。driverは`WorkerCore::own_driver`で借り、自分のhostであるworkerは、まだdriverを持たなければそこで作る。貸す記憶は`cells`が作り、記録は操作が終わるまでbufferとストリームの物体を生かす。行は記録の語に触れない ([オブジェクトモデル](object-model.md)の「`unsafe`の核」)。`StreamFinish`、`ExecFinish`、`NetFinish`は記録を消費して、記録が持っていたbufferと作ったハンドルを手放し、記録が誤りで終わっていればIOの失敗を起こす。取り消しを頼んだ記録の誤りは起こさない
- `ExecSpawnRaw`は、runのdriverがテストのdriverなら、driverに触れずに、種類`NotAvailable`の起動の誤りを起こす。runのdriverの出どころは、`eml_runtime::run`が渡されたdriverと設定の時計から`sequence::run`と同じ規則で決め、`Worker::new`の引数としてどのworkerの構造体にも渡す ([I/O](io.md)の「時計とdriver」)。pipeにする向きの端は、このworkerのdriverが作る
- `std.Tls`の受け付けの行は、入力を値に写した仕事を、`cells::submit_job`でこのworkerのdriverのプールに出す。仕事はヒープに触れず、panicを捕まえてその操作だけを失敗させる。`TlsSubmitClient`は、接続が信頼する根をrunのdriverの種類から選ぶ。テストのdriverのrunはテスト用の根を、ほかのrunはプラットフォームの根を使う ([内部の機能](internal.md)の「`std.Tls`の行」)。`TlsTakeConn`は記録を消費し、取り消されたタスクでは結果を落として取り消しの失敗を起こす
- `enter`は`Resume`の項を`resume`の`Door`に、`ResumeIo`の項を`resume_io`の`Door`に入れる (「`Image`」)
- `std.Chan`の行は、[タスク](tasks.md)の「channel」が名指す`cells`の関数を呼ぶ。待ちのほかは今のタスクのセルを使わないので、タスクの外でも動き、そのとき`cells`はタスクの予算を使わない。待つのは`AsyncParkSend`と`AsyncParkRecv`である
- 予約の行 (`ChanReserveSend`、`ChanReserveRecv`) は予約を`Current`の`hold`に置き、続く確定の行 (`ChanPushRaw`、`ChanPopRaw`) がそれを取り出す。予約から確定までのコードには、安全点も切り替えも捕まえる失敗もないので、予約は置いた項の中で確定する。項が予約を残して終わると、`enter`はそれを内部の誤りにする。また`enter`は項を開くたびに`Current`を書き直すので、前の項の予約が後の項に届くことはない
- `ChanPushRaw`は、登録表のlockの外で、品物にchannelの預かるIDへの印を付ける (`Depot::publish`)。`publish`は印を付ける前に`Ctx::reclaim_if_due`を呼ぶ。`ChanPopRaw`は、予約で列から取った品物を、今のIDの局所の値として受け取る (`Depot::receive`)。積んだworkerと受け取るworkerは違ってよい。channelを放したときは、lockを放してから預かるIDを退かせる
- `ChanReserveSend`と`ChanReserveRecv`は、エントリが使った項の予算が切れていて、引数`yields`が真なら、`cells`を呼ばずに3を答え、予約しない。`cells`も、タスクの予算が切れたときは予約の前に3を答える。stdの`send`と`recv`は3を受けて譲り、`yields`を真にしてやり直す。起こされた後のやり直しは`yields`に偽を渡すので、項の予算では3を答えない。`InOrder`の項の予算は切れないので、seedのないrunでは、項の予算で3を答えることはない

## メインのworker

分かれた席のrunのメインのworkerは呼ぶスレッドで動き、固定したタスクだけを動かす ([スケジューラ](scheduler.md)の「メインのworker」)。固定したタスクを始めるのは`AsyncStartMainRaw`と、固定したタスクの中の`AsyncStartRaw`と`AsyncStartInRaw`である (「タスク」)。固定して始める行は`WorkerCore::next_owner(true)`を求め、それは分かれた席ではメインのworkerを、合わせた席ではworker 0を名指す。

`eml run`では、OS、ビルド、`--gui`の値によらず、呼ぶスレッドはプロセスの最初のスレッドである。nativeのGUIのbackendはプロセスの最初のスレッドでなければ窓を開かないので、`std.Gui`を動かすメインのworkerはそこに置く。固定したタスクの深さは最初のスレッドのスタックで決まる。`eml`は、macOSでは最初のスレッドに64 MiBを持つようにリンクし (`-Wl,-stack_size,0x4000000`)、Windowsでは8 MiBを予約する (`/STACK:8388608`)。どちらも`crates/eml_cli/build.rs`が`crates/eml_cli/src/build/stack.rs`の定数で渡し、組んだアプリのリンクも同じ定数を使う ([ビルド](build.md)の「リンクの引数」)。Linuxの最初のスレッドの大きさは`RLIMIT_STACK` (既定は8 MiB) だが、runが使う範囲は多くても8 MiBである (「安全点」)。`real`より下に残す4 MiB (「安全点」) を引くと、固定したタスクが使える深さはLinuxとWindowsで約4 MiB、macOSで約60 MiBで、workerの1 GiBよりずっと浅い。深い再帰の要る固定したタスクは、`start_off_main`、`spawn_off_main`、`compute`で仕事をworkerに渡す ([標準ライブラリ](stdlib.md)の「メインのworker」、[コンパイラの構成](../implementation/architecture.md)の「CLIとlib API」)。

メインのworkerは、最初の項を開くときに1回だけ自分のスレッドのスタックを測る。`NativeExec::enter`は、workerの上限がまだ測られていなければ`stack::caller`で呼ぶスレッドを測り、組を`WorkerCore::set_stack`で書き、合わせた席のworker 0と同じく`hard = base + CALLER_HARD_MARGIN`とする (「安全点」)。runの始めに測らないのは、プロセスの最初のスレッドではglibcの`pthread_getattr_np`が`/proc/self/maps`を読み、固定したタスクを始めないrunはその値を使わないからである。スレッドが`base`と`top`の間に4 MiBより多くを持たないか、それを測れなければ、項を開かずに内部の誤り`the calling thread's stack is too small for main-thread tasks`を記録し、`<native code>`を名指してrunを終える。だから呼ぶスレッドの小さいrunも、固定したタスクを始めるまでは流れる。固定したタスクの深さの上限は呼ぶスレッドのスタックで決まるので、runが始めたスレッドの上のタスクより浅いことがある。

`std.Gui`の行のうち、ゲートとタスクに触れる5つの行はエントリを持つ (`rows::task::gui`の表`GUI_ENTRIES`)。`GuiWantRaw`、`GuiOpenUiRaw`、`GuiPokeRaw`、`GuiAbandonRaw`、`GuiIsGuiTaskRaw`である。どれも[内部の機能](internal.md)の「`std.Gui`の行」が述べるとおりに振る舞う。`GuiPokeRaw`のほかの4つの行の本体は、`eml_runtime::gui`の関数を`Gate`で呼ぶ。`Gate` (`crates/eml_runtime/src/gate.rs`) はworkerの核を借り、それらの関数が求めるスケジューラの操作を持つ。それらの関数は登録表を取る核のメソッドを呼ぶので、行は登録表のlockを持たずにそれを呼ぶ。`GuiPokeRaw`は、`Pending::poke`と同じく、待つタスクを起こすこととその行き先を決めることを登録表の1つの区間で行う。登録表に触れる4つの行は予算を使う印を持つ。`GuiIsGuiTaskRaw`は開いている`Ui`だけを読むので、印を持たない。

## GUIのPark

`std.Gui` ([標準ライブラリ](stdlib.md)の「`std.Gui`」) のネイティブのループは、メインのworkerの1回の`Park::wait`の中で動く。`eml_runtime`の`gui.rs`がGUIの`Park` (`GuiPark`) と`std.Gui`の腕を持ち、`eml_gui`は`Park`も`Pending`も知らない。腕は、`eml_runtime`の`Gate`の操作 (ゲートを開いて放す、メインのworkerのdriverを作る、runの外の待ちの印を上げ下げして読む、workerを起こす) を通してだけスケジューラに触れる。`eml_runtime::gui::park(backend, interrupt)`はその`ParkFactory`で、`eml run`がrunごとに置く。`eml_runtime`のfeature `gui`を外した処理系にはなく、`want_gui_raw`はいつも`NotAvailable`で失敗する。

- スロット`Slot`はメインのスレッドにあり、スレッドの局所の`GUI_SLOT`にも置く。backendの選び、作ったbackendのウィジェットとイベントの列、作るのに失敗した誤り (runの間は残り、作り直さない)、開きかけのゲート`opening`、`Toolkit`、回収した`Toolkit`が最後に作ったウィンドウの番号、開いている`Ui`の状態 (世代、ゲート、回収の旗、`open_ui_raw`を呼んだタスク)、`poll_raw`が取ったイベントを持つ。新しい`Toolkit`はその番号の次からウィンドウを数えるので、runの中でidを使い回さない。`is_gui_task_raw`は、呼んだタスクが開いている`Ui`を開いたタスクかを答え、スロットのないスレッドでは偽である。腕はスロットにだけ触れ、`RefCell`の借りは腕の中で終える。スロットのないスレッド (ほかのworker) の腕は`NotAvailable`で失敗する
- GUIを求めるまで、`GuiPark::wait`は`Pending::default_wait`を呼んで戻るだけで、`DefaultPark`と同じである。backendは作らない
- 開くのは2段である。`want_gui_raw`はゲートのセルを開いて`opening`に置く。本物の時計では、ループが源を受け取れるように、ここでメインのworkerのdriverを作る。タスクはゲートで待つ。次の`Park::wait`はbackendを1回だけ作り、ネイティブのループに入る (`EventLoop::run_loop`。源は`Pending::io()`)。ループは準備ができたらすぐ`step(Woken)`を呼び、その段がゲートに知らせ、タスクは`open_ui_raw`を呼んで`Toolkit`を作り、presenceを上げ、`Ui`を返す。WinUIのようにXAMLのものが`Application::Start`の中にしかないtoolkitでも、どのウィジェットの呼び出しもループの中で動く。backendを作れなければ、`Park`は誤りを残してゲートに知らせ、`run`を1回呼んで戻り、`open_ui_raw`がゲートを放してその誤りを起こす
- `run_loop`は`step`が`Stop`を返したときにだけ戻るので、runのループは1つである。段は、まず回収し、ループが取り出した制御のイベントを扱い (`QuitRequested`は`Ui`が開いていればウィンドウごとの閉じる要求に、開いていなければrunの割り込みにする。`Resized`、`Invalidate`、`Remeasure`は`Toolkit::settle`に渡す)、まだ知らせていない`opening`に1回知らせ、`Ui`が開いていてイベントがあればそのゲートに知らせ、`Pending::run`を呼ぶ。`Stopping`なら回収してから`Stop`を返す。回収するものか、まだ知らせていない`opening`が残れば繰り返す
- `Ui`の`Foreign`の中身は世代と回収の旗で、`Send`である。落とすと旗を立てるだけである。回収 (`Slot::reap`) は旗の立った`Ui`のウィンドウをすべて閉じ、presenceを下ろし、`Pending::release_gate`でゲートを放す。`close_ui`、panic、取り消しのどれもここを通る。runが`Ui`を開いたまま終われば (`exit`、割り込み)、`GuiPark`を落とすときにウィンドウを閉じる。そのrunは片付けないので、ゲートは登録表と一緒に、語に触れずに落ちる
- ループが実行系に入るのは、`Pending`の`run`、`poke`、`io`、回収の中の`release_gate`と`set_holds(false)`、waker、`Ui`が開いていないときの`QuitRequested`の割り込みだけである。時計、デッドロックの判定、`END`、登録表、どの`Ctx`にも直に触れない
- runの外の待ちの印 (`Run.holds`) は、メインのworkerが眠るどの地点 (`main_park`) でも、GUIを求めるか開いている間 (`opening`があるか`Ui`がある間) だけ真である。ゲートで待つタスクはデッドロックの判定のどの項にも数えないので、印が判定を止める。立てるのは`want_gui_raw`だけで、ゲートを開いた後である。`Pending::set_holds`の約束により、立てた真を読むのはメインのworkerの次の眠りより後の判定だけなので、ゲートで待つ前の`want_gui_raw`で立てる。`open_ui_raw`では遅い。下ろすのは、何も求めず何も開いていなくなったときで、`opening`がないときの回収 (`Pending::set_holds(false)`)、開きかけを下ろした`abandon_raw`、作るのに失敗した`open_ui_raw`の3か所である。回収は、次の`Gui.run`がもう開きかけなら下ろさない。下ろすと、回収とゲートへの知らせの間にworker 0がデッドロックと決めうる。下ろすとworker 0を起こし、立てても起こさないので、worker 0はGUIの期間ごとに1回起きる。続く2つの`Gui.run`で、2つ目の`want_gui_raw`が1つ目の`Ui`の回収より先なら、2つは1つの期間になる。開きかけか`Ui`を残したまま終わるrunは印を立てたまま終わる。`Finished.holds_raised`と`Finished.holds_lowered`は印の変わり目の数で、`RunStats`には入らない
- `QuitRequested`は、`Ui`が開いていれば開いたウィンドウごとの`CloseRequest`になり、開いていなければrunの割り込み (`eml run`ではCtrl-Cと同じ) になる。ループは自分では終わらない。presenceは`Ui`が開いている間だけ上げる

## `par`

- 生成したコードは`var = par pair(left, right)`を、次の順の呼び出しに下ろす。`eml_rt_fork(ctx, g, record)`、左の子の`eml$apply$1(ctx, f, ())`、`eml_rt_left(ctx, record)`、`eml_rt_left`が閉包を返したときだけ右の子の`eml$apply$1(ctx, g, ())`、最後に`eml_rt_join(ctx, l, r, tag, record)`である。3つのエントリは、`par.rs`の表`PAR`にある類`Task`の`shim`のエントリである。同じ表には、Cの関数を呼ぶ前に昇格する`eml_rt_flush`もある (「Cの関数の呼び出し」)。2つの閉包の参照は、それぞれを受け取る呼び出しへ移る。`tag`は組の構築子のタグである
- `record`は、フレームのスタックにある`eml_runtime::PAR_RECORD_BYTES`バイト (64バイト) の領域で、8バイトにそろえてある。読み書きするのは`par.rs`の関数だけで、生成したコードは記録を読まない。`evv`は、forkの前にフレームの記録に退避し、joinの後で戻す。その参照は記録が所有する。昇格前の間は、右の子の閉包`g`の参照も記録が持ち、昇格か`eml_rt_left`がそれを受け取る。左の子がpanicしたら、記録はそのメッセージの語の参照も持つ。致命的な誤りの道では、記録はフレームとともに切られ、どの参照も手放さない。フレームの記録は、走っている`evv`に届く場所の1つである ([オブジェクトモデル](object-model.md)の「evidenceの3つの物体」)
- `eml_rt_fork`は、どのビルドでも、中断やyieldの途中でないことを確かめる。次に、IDを変えずに`Ctx`の`evv`を`()`に切り替え、上限の類を`Stops`にする。workerの輪が満ちていれば、いちばん古いforkを昇格する。そのうえで状態`LATENT`の記録を書き、輪の最後に入れる。輪が空だったなら、時計を`BEAT`にする (「時計」)。`eml_rt_fork`は、印付けも、deckへの公開も、子のIDの取得もしない。記録が持つのは、親の`evv`、右の子の閉包、仕事の通し番号、子のID、親のID、forkの状態、親の上限の類と、左の子のpanicの3つの欄である。3つの欄は、メッセージの語`left`、最初に上げた関数のコードのアドレス`left_function`、その地点`left_site`である。`eml_rt_fork`は`left`に`()`を書き、`()`は左の子が値を返したことを表す。`left_function`の0は位置がないことを、`left_site`の`u32::MAX`は地点がないことを表す。コードのアドレスは0にならない。位置の2つの欄は、左の子がpanicしたときだけ書いて読む。子は空の`evv`と`Stops`で動く ([スケジューラ](scheduler.md)の「`par`のforkとjoin」)
- forkが昇格するのは次の3つの時点だけで、どれもいちばん古いものから昇格する。拍 (「時計」) では1つ、`blocking`でない利用者のCの関数を呼ぶ前 (`eml_rt_flush`。「Cの関数の呼び出し」) では輪のすべて、輪が満ちたforkではいちばん古い1つである。印付け、deckへの公開、子のIDは昇格のときにだけ起こる。だから短い`par`は関数の呼び出しに近い費用で済む。どの時点も文の境目か、関数の入口か、ループの頭で、作っている途中の物体はなく、yieldの途中でもない。forkから昇格までの間、右の子の閉包から届くグラフは変わらない。左の子がそのグラフの物体に届くのは閉包の外の数えた参照を通してだけなので、その物体のrcは2以上で、その場の書き換えも再利用もできない。昇格の時点の`evv`は左の子のもので、空とは限らない。それでも閉包と根から届くevidenceは退いたものだけなので、昇格の`share`は`Ctx::heap_mut`が`share`から外す物体に届かない ([オブジェクトモデル](object-model.md)の「evidenceの3つの物体」)
- 昇格前のまま左が戻ったforkの右の子 (`PARENT`) は、親のフレームの中で親のIDのまま動く。子のIDを取らないので、joinは`transfer_back`も`retire_worker`も呼ばない。そのため、その子が漏らした物体をjoinの`TransferLeak`は見つけず、runの終わりの検査が見つける。子が物体を漏らすのは手書きのLIRだけである。同じ理由で、検査モードが印の付け忘れを見つける`WrongOwner`も、joinの`TransferLeak`も、昇格したforkでだけ起こる。昇格前のforkの右の子の閉包は印を持たず、親のIDの下で読まれるからである。これは検出が減るだけで、健全さは変わらない
- 記録の状態`state`は4つである。`LATENT`は昇格前のforkで、記録は輪の中にある。`PROMOTED`は昇格したforkである。`CHILD`は昇格した後で`eml_rt_left`が取り戻したforkで、右の子は子のIDの下でその場で動く。`PARENT`は昇格前のまま左が戻ったforkで、右の子は親のIDの下でその場で動く
- 輪 (`Worker.latent`、`par::Latent`) は、workerごとの大きさ`LATENT_CAP` (4096) の輪で、`Worker`を作るときに1回だけ確保し、伸ばさない。輪は昇格前のforkの記録のアドレスをforkの順に持つ。それらはこのworkerのjoinしていないforkの後ろの並びで、生成したコードが走る間は、どれも親のIDが今のIDである。forkが最後に入れ、昇格前のforkの`eml_rt_left`が最後から取り、昇格が先頭から取る。記録のフレームがなくなるのは、`eml_rt_left`が記録を輪から取った後か、致命的な戻りの後だけである。yieldと`exit`は`par`の子の境目を越えないので (`boundary`)、輪から読むアドレスはいつも生きている記録を指す
- 項の始め (`NativeExec::enter`が`eml_enter`を呼ぶ前) は、輪を中身に触れずに空にし、時計を`IDLE`にする。項が致命的に戻ったときも、実行系は誤りを記録する前に、輪を中身に触れずに空にし、時計を`IDLE`にする。だから輪の記録は、どれも生きているフレームのものである。これは`run`の項が`eml_enter`を入れ子にしないことに頼る。入れ子の`eml_enter`の致命的な戻りは内側のフレームだけを切るので、外側の記録が輪に残る。そのため、輪を読むエントリ (`eml_rt_safepoint`の拍、`eml_rt_flush`、輪が満ちたときの`eml_rt_fork`) の`# Safety`は、輪の記録がどれも生きているフレームのものであることを呼ぶ側に負わせる。普通に戻った項の輪が空でなければ、どのビルドでも内部の誤り`an item returns with a fork it did not join`である
- 昇格 (`par::promote`) は、輪の先頭からいちばん古い記録を取り、どのビルドでも、その親のIDが今のIDであることを確かめる。違えば内部の誤り`a promoted fork has another parent`である。次に、印のない根に`worker::mark_roots`で印を付け ([オブジェクトモデル](object-model.md)の「セッションの根」)、右の子を`eml_sched::fork::fork`でforkする (siteは0)。`fork::fork`は閉包に印を付けて仕事をdeckに置き、子のIDを振る。昇格は子のIDと仕事の通し番号を記録に書き、状態を`PROMOTED`にする。検査モードでは`RunStats.promotions`を1つ増やす。`fork::fork`を呼ぶのは昇格だけである。昇格は文の境目か、関数の入口か、ループの頭で、yieldの途中でないときにだけ起こる
- 子の境目の確かめは、`par.rs`の`boundary`1つである。`eml_rt_left`、`eml_rt_join`と、仕事の項の`returned`がこれを使う。yieldの途中でなければ、どのビルドでも`evv`が`()`であることを確かめる。捕まえない`Panic`の底までの中断 (`Bottom::Panic`) で戻ったなら、`yield_finish`で中断を終え、`evv`を`()`に戻し、理由を取る。メッセージを持たない失敗 (算術の失敗など) では、`try_panic`の節が受けるのと同じ文言の文字列を、子が動いたIDの下で作る。そのうえで、メッセージの語と最初に上げた位置を返し、記録したバックトレースを`Worker.aborted`に置く (「バックトレース」)。どちらの場合も、後の`switch_task`の前提が成り立つ。ほかの戻りは下の内部の誤りである
- `eml_rt_left`は、まず`boundary`を通る。左の子がpanicしていたら、メッセージと位置を記録の3つの欄に書く。右の子はどちらの場合も動く。その後は記録の状態で分かれる。`LATENT`なら、輪の最後から記録を取り、どのビルドでもそれがこの記録であることを確かめる (違えば`a par left is not the newest latent fork`)。状態を`PARENT`にし、輪が空になれば時計を`IDLE`にして、閉包を返す。IDは切り替えない。`PROMOTED`なら、`fork::take_own`で自分の仕事を取り戻す。仕事がまだ自分のdeckにあれば、子のIDに切り替え、状態を`CHILD`にして閉包を返す。右の子は、親のフレームの中で子のIDの下で動く。ほかのworkerが仕事を取っていれば`()`を返し、状態は`PROMOTED`のままである。ほかの状態は内部の誤りである。閉包はいつも箱なので、`()`と取り違えることはない
- `eml_rt_join`は次の順に進む。どの手放しも、何かを置く前に行う。panicを置いた後は、失敗しうることを何もしない
  1. `boundary`を通り、右の子の終わりを作る。終わりは`par.rs`の中の`Right`で、`eml_sched::job::End`と同じ形だが、`Drop`を持たないようにトレースを持たない。トレースは`Worker.aborted`に置く。その場で動いた子なら、`Right::Value(r)`か、`boundary`が返したメッセージと位置の`Right::Panic`である。取られた子なら、どのビルドでも輪が空であることを確かめてから (違えば`a join waits with a latent fork`)、`fork::wait_join`で待った`End`である。冷たい関数`wait_right`がそれを`Right`に変え、トレースを`Worker.aborted`へ移す。`End`を変えるのはこの道だけである。待つ間の止まりは`RunFault::Stopped`として記録し、致命的な誤りの道でrunを終える。終わりの形は子がどこで動いたかによらないので、下の移し戻しと手放しは同じ物体に触れる
  2. 親のID、`evv`、上限の類を戻す
  3. 昇格したforkなら、終わりの語を`fork::join`で親へ移し戻し、子のIDを退かせる。値でもメッセージでも同じ呼び出しである。`PARENT`のforkの右の子は親のIDの下で動いたので、その終わりの語はすでに親の局所の値で、`fork::join`は呼ばない
  4. 左の子がpanicしていれば、右の終わりの語を手放し、左の子のメッセージを、最初に上げた位置と`Worker.traces`から取ったバックトレースとともに`worker::park_carried`で置いて、仮の値`()`を返す。右の子のトレースは捨てる。panicした子の結果は後始末の仮の値`()`なので、`l`は手放さない。左の子がpanicせず右の子がpanicしていれば、`l`を手放し、右の子のメッセージを`Worker.aborted`のトレースとともに同じく置く。どちらもpanicしていなければ組を作る。手放しがヒープの誤りなら、まだ何も置いていないので、その誤りを致命的な道へ渡す
- 生成したコードは`eml_rt_join`の後でfaultの語を確かめ、置いたpanicを親の`par`の文で上げる。`eml_rt_failed`は置いた位置を使うので、panicは最初に上げた位置を保つ (「externの失敗」)。トレースも位置と一緒に運ばれる (「バックトレース」)。親の`try_panic`がそれを捕まえるか、親の項の底が報告する。だから子の捕まえない`Panic`はその子だけを終え、両方の子が最後まで動き、左の子のpanicが勝つ
- その場で動いたか取られたかと、どのIDで動いたかは、IDでなく記録の状態で見分ける。速いモードではどのIDも0だからである
- `par`の文は、着地の印を持たない巻き戻しの地点である (`eml_lir::unwind::point`)。確かめは、`eml_rt_join`の後の`Faults`の1つだけである (「巻き戻しの地点」)。位置の行は`par`の文の出どころを持つ。子の適用と`eml_rt_left`の後には、`abort`のバイトもfaultの語も確かめない。子の中断は親に届かないからである (下の確かめ)。子の`Panic`でない誤りは、致命的な誤りの道でフレームを切る。子の中の捕まえない`Panic`は、ほかの所と同じく子の底まで巻き戻り、子の底がそれを終える (「externの失敗」)
- 確かめに通らない子は、手書きのLIRでだけ起きる (LIRはエフェクトに型を付けない)。その戻りは、子がその場で動いたか取られたかによらず、`<native code>`を名指す内部の誤りでrunを終える。`Bottom::Panic`でない中断の途中かyieldの途中なら、`an abort reached the boundary of a par child`である。右の子が取られた`par`の`eml_rt_join`に`Bottom::Panic`の中断の途中で着いたときも、同じ内部の誤りである。取られた子はこのworkerで動かないので、そこにはどの子の底もない。手書きのLIRだけがそこへ着き、`boundary`が作ったメッセージは、致命的な誤りの道でフレームとともに捨てる。`exit`の中断も、runを終える`exit`にはならない。空でない`evv`で戻った子は`a par child returns with a non-empty evidence vector`である。取られた子は、`NativeExec::enter`が項の戻りを始末するとき (`returned`) に、ループが項を閉じる前に同じ確かめを通る
- 取られた右の子は、ほかのworkerで仕事の項として`job`の`Door`から動く (「`Image`」)。項は`WorkerCore::set_end`で、値かpanicの終わりを置く (「実行の始めと終わり」)。ループがその終わりを親のworkerへ送り返す (`Done::Join`)

## エフェクト

基本操作 (`eml_lir::Prim`) のうち、生成したコードがインラインで読む`yielding`と`yield_status`、エントリを持たない`empty_mut_array`を除く19個は、エントリ`eml_rt_<Prim::name()>`を持つ (`eml_runtime/src/effects.rs`の表`EFFECTS`)。節の呼び出しと`evidence`が走らせる`Ctx`の4つの操作 (`eml_lir::Step`) も、同じ表に同じ形のエントリ`eml_rt_<Step::name()>`を持つ。`eml_rt_ev_lookup`はエフェクトの番号を、`eml_rt_ev_clause`はevidenceと操作の添字を受け (「関数の値」)、`eml_rt_ev_new`はエフェクトの番号と操作の数を、`eml_rt_ev_set_clause`はevidence、操作の添字、エントリを受ける。記号は基本操作とstepの名前から導き、生成する側はエントリの名前の表を持たない。どれも`shim`で、本体は同じ名前の`Ctx`のメソッドの呼び出し1つである (`dummy`は`Heap::dummy`)。`Err`は致命的な誤りでrunを終える。ヒープのエントリと同じく、どのエントリも包むメソッドの前提をそのまま持ち、生成したコードがそれを守る。

- `ctx`の後の引数は、`Ctx`のメソッドの引数を順に並べたものである。基本操作の即値のうち、メソッドの引数にあたるものがその位置に入る。即値は、`root_get`と`root_set`の根の番号である。`evv_mask`のマスク (行の`items`の番地) は即値でなく、基本操作の引数である。stepの`ev_new`にはエフェクトと操作の数が、`ev_set_clause`には操作の添字が入る (エフェクトはメソッドの引数でないので渡さない)
- 語は`obj`か`tobj`で、エフェクトの番号、操作の添字、個数、根の番号は`i64`、マスクは`mask`である。結果が`unit`の基本操作のエントリは結果を持たず、生成したコードは文の変数に定数`UNIT`を束ねる
- メソッドがより狭い型で受ける引数は、エントリが変換する。変換に失敗すれば致命的で、正しく作ったコードはこれを起こさない。エフェクトの番号は`u16::try_from`で変換し、65535も断る。速いモードの`Ctx::ev_new`は65535より小さい番号を前提とし、65535では`+ 1`が0の印に回り込むためである (`BadEvidence`)。負の操作の添字と個数は`BadEvidence`で、負か32ビットを超える根の番号は`RootMisuse`である。空の根や表の外の根への`root_get`と、置いてある根への`root_set`も`RootMisuse`になる
- `eml_rt_root_set`は、根を置いた後で、workerの構造体の`marked` (印を付け終えた先頭の根の数) を置いた番号まで下げる ([オブジェクトモデル](object-model.md)の「セッションの根」)。この表で、workerの構造体を使うエントリはこれだけである
- `evv_mask`は、マスクの行の`items` (`Slice<MaskRow>`) の番地を受け、項目を写さずその場で読む。個数は`items`が持つので、引数にない。呼ぶ側は、番地が`DATUM_MASK`の行の`items`を指し、その行と項目が生きていることを守る (「データ」)。項目の順には要件がない

生成したコードは、`empty_mut_array` (「値と定数」) を除く基本操作と`evidence`を次のとおり下ろす (`lower/effects.rs`)。

- `yielding`と`yield_status`はインラインで読む。`yielding`は`target`をロードして`UNIT`と比べる。`yield_status(ev)`は`target`と`abort`のバイトをロードし、分岐でなく`select`で、`Ctx::yield_status`と同じく、`target`が`UNIT`なら0、`ev`でなければ3、`abort`のバイトが立っていれば2、ほかは1を選ぶ。生成したコードで`target`を読むのは、これらと、`Quiet`の地点の確かめと、着地の印を持つ地点の冷たいブロック (「巻き戻しの地点」) と、`eml$apply$m`の`n < m`の腕と区切った`apply`の、最後でない区切りの後の確かめ (「関数の値」) だけである
- `evidence`は、エントリのクロージャ (`closure`と同じく下ろす。捕獲のないエントリは関数の静的なクロージャである)、`eml_rt_ev_new`の呼び出し1つ、操作の順にエントリごとの`eml_rt_ev_set_clause`の呼び出し1つに下ろす
- ほかの基本操作は、エントリ`eml_rt_<Prim::name()>`の呼び出し1つである。エントリの名前を綴るのは下ろしの1つの関数`lower::effects::entry`だけである。`yield_abort`はフレームに戻らないので、その後のコードは巻き戻しの地点の後始末へ進む (「巻き戻しの地点」の`Never`)
- エフェクトの番号は、データの物`e:<エフェクト>`からロード1つでだけエントリに届く。名前はエフェクトの名前 (`eml_lir::syntax::effect_text`) である。マスクの行の番地は、データの物`m:<項目>`からロード1つでエントリに届く。`<項目>`は、項目を (エフェクトの名前、`keep`、`skip`) の順に並べ、1つを`<名前のバイト数>:<名前>@<keep>*<skip>`と書いて`,`で区切ったものである。`keep`と`skip`はいつも書く。バイト数が名前の終わりを決めるので、名前がどの字を含んでも、違うマスクは違う名前になる。2つのマスクが1つのslotを使うと、違うhandlerを飛ばすためである。生成したコードはエフェクトの番号を即値として持たないので、関数のコードはプログラムのエフェクトの番号の振り方によらない。同じく検査モードのコードは、`sig_word`が書けない署名の語を即値として持たず、その署名のデータの物`w:`からロード1つで読む。ホストは読み込みのときにそのslotを埋めるので、関数のコードは呼び出しに使う署名だけで決まる (「`Image`」)。`ev_new`の操作の数、操作の添字、根の番号は即値である。エフェクトの宣言と関数のLIRがそれらを決めるためである
- エフェクトの番号はマシンのものである。`NativeMachine`は`load`で、`program.effects`の順に名前で番号を振る。番号は`Image`(`DATUM_EFFECT`の行の`bits`と`MaskRow.effect`)を通してだけ実行系に届く。番号は65535より小さい。セッションのエフェクトが65535個を超えるプログラムは、下ろしの確かめが何も書く前に断る(`LoadError::Effects`、[LIR](lir.md)の「追記」)
- 項目のない`evv_mask`はない。LIRのverifierが、どのビルドでも、`mask`の表の空の項目を断る ([LIR](lir.md)の「verifier」)

## Cの関数の呼び出し

生成したコードは、`blocking`でない利用者のCの関数`f`の文`let x = extern f(args)` (`ExternRef::C`) を、`f`のCの記号 (`CFunction.symbol`) のimportの直接の呼び出しに下ろす。引数と結果は下の手順で変換する。呼び出しの前後で走るのは、時計の確かめと`eml_rt_flush`、範囲の確かめ、貸すエントリと、「externの失敗」の補助だけである。

- Cの関数は、宣言に書いたCの記号そのもののimportである。記号には何も足さず、エスケープもしない。下ろしはCの記号をmoduleに1度だけ宣言し (`abi::declare_import`)、同じ記号を持つ関数とdtorはその宣言を共有する。呼び出しはそれぞれ、呼ぶ宣言のシグネチャでimportを関数に取り込む。シグネチャは、`eml_native::bridge::c_signature`が`CFunction::c_signature()`から対象のCの既定の呼び出し規約で作るもので、橋渡しが使うシグネチャと同じである。拡張の印は持たない。だから1つの記号を2つのシグネチャで宣言したプログラムも、それぞれの宣言のシグネチャで呼ぶ
- 下ろしは、何かを宣言する前に、プログラムのCの関数の記号とハンドルの型のdtorの記号をすべて`eml_extern::c_symbol`の規則 ([unsafeの機能](unsafe.md)の「Cの名前の規則」) で確かめる。`eml_hir`はソースの宣言を同じ規則で断るが、下ろしはlib APIで作った`Trusted`も受けるためである。`NativeMachine`の読み込みと追記も、何かを書く前に同じ規則で確かめる。規則に反する記号があれば、`LoadError::CSymbol`で断る。実行時の内部の誤りは、その記号を持つCの関数かハンドルの型の名前を名指す (``internal error: the C symbol of a declaration is reserved or malformed in `<名前>` ``)。`LoadError`の文は記号も書く。マシンは元のままである。moduleが定義する関数の記号は`eml$`で、エントリの記号は`eml_`で始まり、Cの記号はどちらでも始まらない。3つの記号が重ならないのは、この規則があるためである
- dtorを持つハンドルの型のdtorは、シグネチャ`(i64)`で宣言したそのCの記号のimportである。生成したコードはdtorを呼ばず、そのアドレスを命令で取ることもしない。dtorの記号ごとに読み取り専用の8バイトのデータの物`d:<dtorの記号>`を1つ持ち、moduleはその中身を、importのアドレス1つ (`write_function_addr`) で定義する。ハンドルを作るコードは、アドレスをこの物から1回のロードで読む。生成したコードは、どのimportにも`func_addr`も`symbol_value`も使わない。importが共有ライブラリにあっても、データに置いたアドレスはどのリンカも結べるためである
- `NativeMachine::load`は、すでにある名前のCの関数とハンドルの型を2つに分けて前のものと比べる。まず下ろしの確かめ (`lower::check`) が、`lower::State`の覚えた宣言 (ハンドルの型は名前で書く) と比べる。次に`load`が、`Linked::fits`で`Linked`の宣言をプログラムの表と比べ、同じ記号がどの宣言でも1つのアドレスに解決していることを確かめる。どちらかが成り立たなければ、何も作らずに`LoadError::LinkMismatch` (`the linked C functions are not the program's`) を返す。続いて、マシンの覚えた呼ぶ先とdtorのアドレスと比べ、前の読み込みがマシンの記号の表に足した記号も、前に解決したアドレスと比べる。橋渡しは署名ごとにプロセスに1つなので、比べない。どちらの比べもハンドルの型を先に比べる。どれかが違えば、どのビルドでも、何も書く前にその名前の`LoadError::CMismatch`を返し、マシンは元のままである。橋渡しを取ってmoduleを作るのは、これらの確かめがすべて通った後である。下ろしが記号を確かめた後で、`Linked::callees()`の各呼ぶ先と`Linked::dtors()`の各dtorを、そのCの記号でマシンの記号の表に足す。moduleは、ビルダーに渡した1つの関数で外の記号をこの表から引く (`JITBuilder::symbol`は使わない)。ビルダーの表はmoduleを作った後に足せないが、後の追記も新しい記号を足すためである。この関数はエントリの表より先に引かれるが、Cの記号は`eml_`で始まらないので、エントリを隠さない。Craneliftのlibcallの名前 (`memcpy`、`floor`など) も、Cの記号と同じこの関数と同じ表で引く。下ろしは今libcallを出さないが、出すなら、名前が重ならないという上の理由はlibcallの名前も含めなければならない。Cの記号はlibcallの名前でもよいので (`memcpy`を呼ぶ宣言など)、規則でlibcallの名前を断ることはしない。生成したコードは、Cの関数とdtorをこの記号でだけ名指す。プロセスのアドレスを即値として持たず、マシンの表を指すポインタも持たない。記号は最初の追記のアドレスに解決したままなので、比べずに別のアドレスか別の宣言を受け付ければ、後の追記のコードが前のアドレスを別の宣言で呼ぶことになる

文は次の順に下ろす。

1. 時計を読み (`mem::clock_due`)、`BEAT`以下なら、冷たい道で`eml_rt_flush(ctx)`を呼んで元の道へ戻る。`eml_rt_flush`は、輪が空なら時計を`IDLE`にし、yieldの途中なら何もしない。そうでなければ輪のすべてを古い順に昇格し、時計を`IDLE`にする (「`par`」、「時計」)。Cの関数は時計を数えないので、呼ぶ前に昇格しておけば、Cの関数が長く走る間もほかのworkerが右の子を取れる。この確かめは範囲の確かめと貸し出しより前にあるので、昇格は文の境目で起こり、貸した物体はまだない
2. 引数を、行のReprの語として作る
3. 狭める幅の`Int`の引数を、引数の順に確かめる。`int32_t`は`sextend(ireduce.i32(v)) == v`で、`size_t`は`v >= 0`で確かめる。値が収まらなければ、冷たい道が`eml_x_c_narrow(ctx, name, k, code, v)`を呼び、行の純粋さで`eml$raise`により上げ、巻き戻しの地点の後始末へ進む。`name`は読み込み時の値の文字列`s:<名前>`、`k`は引数のない関数のUnitの引数も含めてすべての引数を1から数えた位置、`code`は幅の`CInt::code`である
4. ポインタとハンドルの引数を、引数の順に貸す。`String`と`Bytes`は`eml_rt_text_payload`で、`UnboxedArray`は`eml_rt_unboxed_ptr`で、`MutUnboxedArray`は`eml_rt_unboxed_ptr_mut`で、ハンドルは`eml_x_c_handle_ptr`で貸す。Unitの引数は何も渡さない
5. Cの記号のimportをふつうの`call`で呼ぶ。`int32_t`の引数は`ireduce.i32(v)`として渡す。その上の32ビットは、対応する対象ではCのABIが決めない ([ネイティブの実行系](native.md)の「橋渡しの関数」)。`int64_t`と`size_t`は語のまま、`double`は`f64`で渡す
6. 結果は、voidならUnitの語、`int32_t`なら明示の`sextend`で広げた語、`int64_t`と`size_t`なら生の語、`double`なら`f64`である。ハンドルの結果は、`dtor`として、データの物`d:<dtorの記号>`から読んだアドレスか0を添えて`eml_x_c_handle_new(ctx, name, dtor, ptr)`に渡し、その呼び出しのすぐ後でfaultの語を確かめる (「巻き戻しの地点」の`Faults`)

- 4と5は、下ろしの1つの関数`lend_and_call`が出す。失敗を上げうる文は位置の行を1つと後始末を1つ持ち、どの冷たい道 (範囲の確かめのそれぞれと、nullのハンドル) もその後始末へ進む。範囲を確かめる引数もハンドルの結果も持たないCの行は、巻き戻しの地点を持たず、呼び出しの後に何も出さない
- 貸す窓は、最初の貸すエントリからCの関数が戻るまでである。範囲の確かめはどれもその前にある。窓の中で走るのは4つの貸すエントリだけで、どれも借りた物体をヒープから1度読むだけで、確保も解放もせず、参照の数も変えない。`eml_x_c_handle_ptr`は中身が`CHandle`であることも確かめ、そうでなければ内部の誤りを記録し、Cが走る前に致命的な誤りの道からrunを終える。文の中に安全点も巻き戻しの地点もない。文は物体の引数をどれも借りるので、呼び手の参照が呼び出しの間それを生かす。`MutUnboxedArray`は一意で、このworkerのものである。ハンドルの物体はセルを生かすので、Cがポインタを使う間dtorは走らない ([オブジェクトモデル](object-model.md)の「`unsafe` の核」のT16)。`eml_x_c_handle_new`は、Cが戻った後でだけ確保する
- `eml_x_c_handle_new`は`unsafe`のエントリで、その約束は次のとおりである。`ptr`と`dtor`は`eml_runtime::rows::handle::handle_new`の約束を満たす。生成したコードは、`ptr`に、宣言した結果がそのハンドルの型であるCの関数の呼び出しの結果を、`dtor`に、0か、`d:<そのハンドルの型のdtorの記号>`から読んだアドレスを渡して、これを満たす。`load`はその記号を、`Linked::fits`が成り立った後でだけ`Linked::dtors()`の要素に結ぶ
- Cの関数は、呼んだworkerのスタックの上で走る。`hard`より下には2 MiBほどがある (「安全点」)。それより深いスタックを要するCの関数は、スタックのガードページに触れてプロセスを止める
- Cが走る間、ネイティブのコードは止める要求も割り込みも読まない。止める要求は、Cが戻った後の次の安全点で見る
- 範囲の外の引数と、ハンドルを返す関数のnullの結果は、Cの関数を呼ばずに、または何も確保せずに`Panic`を上げる。文言は[unsafeの機能](unsafe.md)の「範囲とnull」が定め、どちらも`Raise::text`が作る。位置は呼び出しの位置で、範囲の確かめはどのポインタを貸すよりも先に、すべての引数について済ませる
- Cの行は引数を借り、消費しない。`MutUnboxedArray`とハンドルの引数は呼び手に残り、translateがそれを結果と組にして返す ([Core IR](core-ir.md)の「組を返すextern」)
- `CHandle`は`lin`の印の`Foreign`の物体の中身で、Cのポインタとその型のdtorを持つ`HandleCell`への共有の参照 (`Arc`) を持つ。ポインタは参照外ししないので、`eml_runtime::rows::handle::handle_new`が来歴を持たせずに作る (`without_provenance_mut`)。ハンドルを引数に取る`blocking`の呼び出しは、それぞれCが戻るまでセルへの参照を持つ。dtorは最後の参照が消えたときに1回だけ呼ぶ。ふつうは物体を解放したworkerのスレッドで呼び、`blocking`の呼び出しが物体より長く生きるときは、Cが戻った直後のプールのスレッドで呼ぶ。dtorのない型では何も呼ばない。[unsafeの機能](unsafe.md)の「宣言する側の約束」は、1つのハンドルを実行が重なる2つの呼び出しに渡すことはないと、宣言する側に約束する。これが成り立つのは、ハンドルが`Lin`の値で、同時に走るどの2つの計算も1つの`Lin`の値を借りられないためである。それを許す機能は、別の手段でこの約束を守る
- Cの関数は、呼び出しをまたいで巻き戻ってはならない (C++の例外、SEH)。生成したコードは、そのための巻き戻しの情報を登録しないためである。また、戻った後に貸したポインタを持ち続けてはならない ([unsafeの機能](unsafe.md)の「宣言する側の約束」)

`blocking`のCの関数は、受け付けと取り出しの2つの文に下ろす ([ネイティブの実行系](native.md)の「`blocking`の呼び出し」)。受け付けの文`let t = extern f(args)` (`ExternRef::CSubmit`) の後に`std.Async.io_wait`の待ちがあり、取り出しの文 (`ExternRef::CTake`) が続く。

- 受け付けは、上の3と同じく狭める幅の`Int`の引数を生成したコードで確かめ、引数を行のReprの語の列にして`eml_x_c_submit(ctx, cfn, argv)`に渡し、返ったtokenを結果にする。`Float`の引数はビット列の語で渡す。`cfn`は読み込み時の値`c:<名前>`で、`Image.c`の中のその関数の`CRow`の番地である。範囲の確かめは記録を作る前に済む。エントリは同期の呼び出しと同じく生成したコードを信じ、範囲を見ない
- エントリは、大きい物体のページにある配列、文字列、バイト列を`PagePin`で留めて、その場の位置を貸す。ほかの物体は写し、写しは仕事が持つ。ハンドルの引数は、そのセル (`Arc<HandleCell>`) を仕事が持つので、Cが戻るまでdtorは走らない。留めは受け付けるworkerが`pool::submit`の前に取り、仕事がCの戻った後、答えを作る前に落とす。仕事はプールのスレッドで`CRow.call`の橋渡しを呼ぶ
- 取り出しは、待ちの起こしとtokenを`eml_x_c_take(ctx, cfn, token, wake, argv, out)`に渡す。`argv`は関数の物体の引数の語を、引数の順に持つ。エントリは`pool::take`で記録を取る。起こしが`Woke`なら、小さい`MutUnboxedArray`の写しを配列に書き戻し、結果の語を`out`に書く。ハンドルの結果はハンドルの物体にし、nullなら`Raise::NullHandle`の`Panic`を上げる。仕事が失敗していれば`` cannot call `<名前>`: <誤り> ``のIOの失敗を、取り消しなら取り消しのIOの失敗を上げる。生成したコードは、呼び出しのすぐ後でfaultの語を確かめる
- 取り消しの起こしでは、答えはその写しと一緒に落ちる。配列は一意で、巻き戻しがそれを手放すので、写しを読む者はいない。誰も受け取らないハンドルの結果は、答えの中の守りがその型のdtorで壊す ([unsafeの機能](unsafe.md)の「ハンドルの型」)
- どの物体の引数も、受け付けから取り出しが戻るまで、待つタスクの継続が持つ ([オブジェクトモデル](object-model.md)の「`unsafe` の核」のT16)
- 受け付けと取り出しのエントリは、driverを借りる前に項の予算を1つ使う ([スケジューラ](scheduler.md)の「操作の予算」)。予算が切れても譲らない

### 橋渡しの関数

- 橋渡しの関数の型は`eml_cabi::Bridge`、つまり`unsafe extern "C" fn(callee: *const (), args: *const u64) -> u64`である。`CCall { bridge, callee }`は、橋渡しと、それで呼ぶCの関数のアドレスの組である
- 橋渡しはCの型の並び`CSignature` (要素は`I32`、`I64`、`F64`) ごとに1つ作り、同じ署名の関数で共有する。名前は`eml$bridge$<引数>$<結果>`で、引数ごとに1文字、結果に1文字を置く。`I32`は`w`、`I64`は`i`、`F64`は`f`、結果のない関数は`v`である (`names::bridge`)。引数の文字に`$`はないので、異なる署名は異なる名前になる。コードは`eml_native::bridge::define`が、呼び手が`bridge::signature`で宣言した関数に作る。呼ぶ関数は最初の引数で受ける。引数は`u64`のslotの列で、slot kを`args`のoffset `8*k`から読む。橋渡しが読むのは`args`だけで、`Ctx`、`Word`、ヒープの配置、スレッドローカル、記号の名前のどれにも触れない
- `I64`のslotは語をそのまま渡し、`F64`のslotは語のbitの並びを`double`として渡す。`I32` (`int32_t`) のslotは語の下の32 bitを拡張せずに渡し、上の32 bitは読まない。呼ぶ関数の署名は`eml_native::bridge::c_signature`が作り、引数にも結果にも拡張の印を付けない。対応する対象 (x86_64のSysV、Win64、Appleのものを含むAAPCS64) では、上の32 bitの中身をCのABIが決めないためである。32 bitの整数に符号の拡張を求めるriscv64とs390xは、対応する対象ではない
- 結果は1語で返す。`I32`は下の32 bitを明示の`sextend`で広げ、`I64`はそのまま、`F64`はbitの並びをそのまま語にする。voidの関数では0を返す
- 呼び出し規約は、動いているOSの既定のもの (Rustの`extern "C"`) である。コードはemlのコードと同じ`abi::isa`のフラグでコンパイルする
- 橋渡しは状態を持たないので、どのスレッドから同時に呼んでもよい
- 巻き戻しの情報を登録しないので、Cの関数は橋渡しを通して巻き戻ってはならない (C++の例外、SEH)
- runがjoinしないスレッドが実行しうるコードや、そこへ戻りうるコードは、マシンの領域に置かない。そのようなコードは橋渡しだけである。poolの仕事は`blocking`の呼び出しと標準ライブラリのRustの閉包だけで、runが見捨てた`blocking`の呼び出しは、runの後、マシンを落とした後にも、poolのスレッドでCから橋渡しへ戻るためである (「実行の始めと終わり」)
- だからJITのホストは、橋渡しをプロセスに1つの表に署名ごとに持つ (`eml_jit`の`bridges.rs`)。表のmoduleは表のもので、どのマシンにも属さず、解放しない。読み込み (`NativeMachine::load`と`NativeSession::extend`が通る`append`) は、何かを書く前に、プログラムの`blocking`の関数の`c_signature()`ごとの橋渡しを表から取る。作れなければ`LoadError::Module`で断り、マシンは元のままである。マシンのmoduleは、橋渡しを`eml$bridge$..`の名前のimportとして宣言し (`abi::declare_import`の`Import::Bridge`)、定義しない。`CRow.call.bridge`はそのimportへの再配置である。JITのホストは、moduleの外の記号を引く表にその名前と表の橋渡しの番地を足してから、finalizeする。cranelift-jitは解決できないimportでpanicするためである。表のコードはcranelift-jitがRWで確保して書き、命令のcacheを消してからRXに変える。後の要求が足す橋渡しは新しいページに置き、finalizeしたページは書き直さないので、ほかのスレッドが前の橋渡しを呼んでいてもよい。`MAP_JIT`を使わないので、macOSのhardened runtimeの下では、entitlement `com.apple.security.cs.allow-unsigned-executable-memory`が要る。リリースの`eml`はこれを付けて署名する ([配布とGUIの前提](../implementation/distribution.md)の「macOSの署名と公証」)。定義かfinalizeが途中で失敗したmoduleは表に残して解放せず、次の要求で新しいmoduleを作る。表の鍵はこの読み込みだけがrunの外で取り、持つ間にほかの鍵を取らない
- 組んだアプリのobject (`Imports::Linked`) では、下ろしが橋渡しをmoduleに`Local`の関数として定義する。`blocking`の行の`CSignature`ごとに1つで、`Symbols::declare`で宣言し、本体を`bridge::build`で書いて、ほかの関数と同じ手順で定義する。imageはプロセスが終わるまで解放しないので、runがjoinしないスレッドが戻ってきてもよい。`CRow.call.bridge`はその関数への再配置である
- 橋渡しのコードはプロセスが終わるまで解放しない。だから`CCall`は、それを作ったマシンが消えた後も呼べる
- `Linked`の欄は非公開で、作れるのは`unsafe fn Linked::new(calls, dtors)`と、空の`Linked::default()`だけである。`calls`は`(CFunction, *const ())`の組の列で、宣言とその呼ぶ先である。`dtors`は`(CHandleType, Option<Dtor>)`の組の列である。`Linked`はつないだときの宣言の写しを持ち、橋渡しは持たない。生成したコードと橋渡しは`Linked`のポインタを確かめずに呼ぶので、ポインタの正しさは`new`の呼び手が約束する。約束は次の3つで、`eml_clink::Linker::link`とテストの道具が守る。読む側は`callees()`、`dtors()`、`fits`を使う
  - 各呼ぶ先は、組にした宣言の記号をプログラムの`link`の並び (「ライブラリと記号」) から解決したCの関数で、その宣言の`c_signature()`の署名を持つ。同じ記号は、どの宣言でも同じアドレスである
  - 各dtorは、宣言がdtorを持つときに限りあり、そのdtorの記号を同じ並びから解決した`void f(void*)`として呼べる関数である
  - どのポインタも、プロセスが終わるまで有効なコードを指す
- 呼ぶ先と組にする橋渡しが宣言の署名のものであることは、ホストが約束する。JITのホストは、宣言の`c_signature()`で表から引いた橋渡しを使う
- `fits`は、持っている宣言とプログラムのCの関数の表、ハンドルの型の表を`==`で比べる。ハンドルの型の番号は表の位置なので、`load`が番号を付け直す前の表と比べる。読み込む側はこれで、ポインタを保証した宣言が読み込むプログラムの宣言と同じことを確かめる (「Cの関数の呼び出し」)
- ハンドルの物体を作るのは`eml_runtime::rows::handle::handle_new`だけで、`eml_x_c_handle_new` (「externの失敗」) と`blocking`の取り出しがこれを呼ぶ。これは`unsafe fn`で、呼び手は`Ctx::heap_mut`の約束に加えて、nullでないポインタに対してdtorをいつでも、どのスレッドでも1回呼んでよいことを約束する。呼び手はこれを`extern "C"`の宣言の約束 (dtorは、そのハンドルの型の関数が返した値に対して、どのスレッドでも1回走らせてよい。[unsafeの機能](unsafe.md)の「宣言する側の約束」) で満たす。渡すのは、`fits`が成り立った後の`Linked::dtors()`のdtorと、宣言した結果がそのハンドルの型である関数の結果である

### ライブラリと記号

- プログラムのCの表は、呼び出しが残るCの関数と、そのCの関数が受けるか返すハンドルの型だけを持つ。LIRのパイプラインの最後の正規形が、パスが呼び出しを消した宣言を落とすためである([LIR](lir.md)の「正規形」)。開くライブラリも、表に残った宣言の`link`のitemのものだけである
- Cの関数の記号は`CFunction`の`symbol`、dtorの記号は`CHandleType`の`dtor`である。Cの記号の名前空間はプログラムに1つで、どの記号も、プログラムのすべての`link`のitemを合わせた並びから、次の順で解決する。並びは`eml_clink::library_order`が作る。Cの関数の表の順、次にハンドルの型の表の順に、それぞれの`links`を見て、動いているOSのitemを初めて現れた順に並べ、2度目からは落とす。システムのリンカは1つの記号を2つのライブラリに結べないので、`eml run`もリンクと同じ1つの名前空間で探す。だから同じ記号は、どの宣言から引いても同じアドレスになる
  1. 登録した記号 (`Linker::with_symbols`)。テストがRustの関数を渡すのに使う。登録したアドレスは宣言が保証しないので、`with_symbols`は`unsafe`で、呼び手が、その記号に解決するすべての宣言の署名を持つ関数であること (dtorなら`void f(void*)`) と、プロセスが終わるまで有効であることを約束する
  2. 並びのライブラリを、その順に。1で見つからなかった記号では、並びのライブラリを、記号がどこにあってもすべて開けなければならない。1つでも開けなければ`LinkError::Library`である。1で見つかった記号では、ライブラリを開かない
  3. プロセスの範囲。unixでは`dlopen(NULL)`の範囲 (`libloading::os::unix::Library::this()`)、Windowsでは実行ファイル、その次に`ucrtbase.dll`である
  4. どこにもなければ`LinkError::Symbol`である
- ローダーに渡す名前は次のように飾る (`eml_clink::candidates`)
  - `/`、`\`、`.` を含む文字列は、そのまま渡す
  - ほかの名前は、Linux では `lib<name>.so`、macOS では `lib<name>.dylib`、Windows では `<name>.dll` にする
  - `framework "N"` は `/System/Library/Frameworks/N.framework/N` を、次に `/Library/Frameworks/N.framework/N` を試す。macOS の dlopen は framework の相対の道を開けないためである
- `--link KEY=VALUE`の上書きは、`link`のitemに書いた文字列 (`CLibrary::written`) をKEYとOSによらず比べる。合うitemのうち動いているOSのものは、書いた名前の代わりにVALUEを開く。VALUEも上と同じ規則で飾る。上書きはモジュールによらず、プログラム全体に効く。上書きは並べる前に当て、上書きした後に同じライブラリになったitemは、並びに1度だけ置く。上書きと並べ方の規則は`library_order`の1つの関数だけが持ち、`--link`の対から上書きの表を作る規則 (同じKEYは後に書いたものが効く) は`eml_clink::link_overrides`の1つの関数だけが持つ
- REPLでは、Cの記号の名前空間はセッションに1つである。`Repl`は、セッションでつないだ記号のアドレス (`eml_clink::SessionSymbols`) を持つ。`Linker::link_in`は、どの記号も、登録した記号の次にこの記録から引き、なければ上の2から先の順で解決する。つなげた入力のときだけ、その入力が解決した記号を記録に足す。だから前の入力がつないだ記号は、ライブラリから引いたものでもプロセスの範囲から引いたものでも、後の入力がその記号を持つライブラリを書いても同じアドレスのままになる。入力のプログラムのCの表はその入力が使う関数だけを持つので、新しい記号を探す並びは、その入力の`library_order`である。`compare_c`が記号のアドレスを前と比べて断るのは、その後の守りである (「Cの関数の呼び出し」)
- 関数もハンドルの型もないプログラムは、何も開かず、JIT も作らない。C の関数かハンドルの型があって、動いている OS が Linux、macOS、Windows のどれでもなければ `LinkError::Unsupported` である
- 開いたライブラリは、プロセスが終わるまで閉じない (`ManuallyDrop` で持つ)。閉じると、そこから引いた `CCall` と dtor のポインタが、解放したコードを指すことになるためである
- `LinkError` の文言は次のとおりで、OS の文言を含まない
  - `library "{name}" was not found`。`name` は開こうとした名前で、上書きしたときは VALUE である
  - `symbol "{symbol}" was not found`。2のライブラリがあれば、後ろに` in {library}`を付ける。`library`は2のライブラリの名前 (上書きした後のもの) を並びの順に引用して`", "`でつないだものである
  - `--link names no library "{key}" linked by a C declaration the compiled program keeps`
  - `C functions cannot be called on this machine: {reason}`。`reason` は処理系が決めた固定の文で、Cranelift の誤りの文を含めない

### `blocking` の呼び出し

`blocking`のCの関数は、呼んだタスクを止め、Cの関数をdriverのプールのスレッドで呼ぶ。同じworkerのほかのタスクは、その間も動く ([unsafeの機能](unsafe.md)の「`blocking`の宣言」)。記録、受け付けの取り消しの地点、完了の道はstdのプールの仕事と共有する ([スケジューラ](scheduler.md)の「プールの仕事」)。違うのは、stdの受け付けの行を通さずに受け付けのエントリ`eml_x_c_submit`が仕事を作ることと (「Cの関数の呼び出し」)、仕事が大きい物体のページにある引数をページを留めて借り、ほかの物体の引数の写しを持ち、取り出しが写した`MutUnboxedArray`の引数に写しを書き戻すことである。

- translate は、`blocking` の行の飽和した呼び出し `f a1 … an` を次の4つの文に下ろす ([Core IR](core-ir.md) の「組を返す extern」)

  ```
  let op      = extern submit Mod.f(a1, …, an)
  let r       = call std.Async.io_wait(op)
  unpack r (,) #0(w, op)
  let t       = extern take Mod.f(op, w, o1, …, om)
  ```

  `o1 … om`は、Cの引数のうち物体のもの (`String`、`Bytes`、`UnboxedArray`、`MutUnboxedArray`、ハンドル) を順に並べたものである。行が`lin`の引数を持てば、`take`の結果と組にして返す。部分適用と値としての使い道は、ほかのexternと同じく包む関数を通る。`blocking`の行を包む関数はyieldする。`submit`と`io_wait`の間には何も置かない。終わっていない記録を持つタスクが、いつもその待ちの中にいるためである
- 受け付け (`ExternRef::CSubmit`) と取り出し (`ExternRef::CTake`) は、C の関数の表の同じ添字を指す行の見え方で、`CFunction` が `blocking` のときだけ持つ。どちらも `Effectful` である
  - 受け付けは C の行と同じ引数をすべて借り、記録の番号 (`std.Async.OpId`) を返す。中断しうるのは狭める引数があるときだけである。範囲の確かめは記録を作る前に走るので、失敗しても放すものがない
  - 取り出しは`[Int, Enum]`に続けて物体の引数を借り、Cの行の結果と印を返す。`with_args`は、Cの行の`lin`の引数の、取り出しの引数の中の位置である。nullのハンドル、IOの失敗、取り消しをどれも取り出しで起こすので、いつも中断しうる ([LIR](lir.md)の「巻き戻しの地点」)。取り出しが読むのは写した`MutUnboxedArray`の引数だけで、写しを書き戻すためである。物体の最後の使い道を取り出しの後に置くので、その配列はそれまで生きている
- `std.Async.io_wait` は `RuntimeEntry::IoWait` で、ほかのエントリと同じく `retain_reachable` の根になる。translate は名前で引く。`blocking` の行は `Async` を書くので、`std.Async` は必ず読み込まれている
- 受け付けは、同期の呼び出しと同じく範囲を確かめ、それから引数ごとに貸すか写す。範囲の外の引数は、記録も仕事も留めも写しも作らずに`Panic`を上げる。通れば、`CCall`と引数を捕まえる仕事`Op::Job`を作る。引数は、`Int`と`Float`の生の語、配列、`String`、`Bytes`と、ハンドルごとの`HandleCell`への共有の参照である。配列、`String`、`Bytes`の物体は、まず同期の呼び出しが貸すのと同じ関数で位置を取り、`Heap::pin`を呼ぶ。物体が大きい物体のページにあれば留め (`PagePin`) が返り、仕事はその位置と留めを持つ (物体を貸す)。そうでなければ仕事は写しを持つ。配列では要素の写し (長さは`Heap::unboxed_len`)、`String`と`Bytes`では中身のバイトちょうどの写し (長さは`Heap::string`か`Heap::bytes`から得て、終わりのNULは置かない) である。留めと写しは、持ち主のworkerが仕事をdriverに渡す前に作る。仕事は、貸した位置か、配列の写しの要素0の位置か、中身の写しの先頭のバイトの位置をslotに入れ、橋渡しでCの関数を呼ぶ。Cが戻った後、答えを返す前に、留めも含めて引数をすべて落とし、結果の語と、`MutUnboxedArray`の引数ごとに引数の順で、写しか貸した配列の`None`を返す。空の写しは揃った位置を渡し、Cはそこから何も読まない。仕事は`Ctx`にもRCにも触れず、ヒープで何も確保しない。ヒープの記憶に届くのは、Cの呼び出しの中の貸した範囲だけである。写しは`RunStats`に数えない。大きい物体だけを貸すのは、留めが残すのをその物体のメモリだけにするためと、小さいブロックはページを留めても空けた後の使い回しを防げないためである ([オブジェクトモデル](object-model.md)の「ページの留め」)。写す物体は128語までなので、引数ごとの写しの手間は限られる
- 仕事の記録 (`OpKind::Job`) はヒープの語を持たず、仕事が持つヒープの位置は貸した位置だけである。引数の物体は、受け付けから取り出しまで生きた変数のままで、`await_io`が記録に置く待つタスクの継続が数えた参照を持つ。記録のhostは呼んだworkerのI/Oのhostで、仕事はほかの操作と同じ受け付けと完了の道でhostのdriverに届く
- 貸す窓は受け付けから、プールのスレッドでCが戻るまでで、Cが戻るのはrunが終わった後のこともある。窓の間、貸した範囲を読み書きするのはそのCの呼び出しだけである。これは次の2つの規則で成り立つ ([オブジェクトモデル](object-model.md)の「`unsafe`の核」のT16)
  - 物体の引数はどれも、受け付けから取り出しが戻るまで、待つタスクのフレームか継続だけが放せる数えた参照を通して、1以上の数を持つ。`MutUnboxedArray`の引数では、その参照がただ1つの参照である。物体の引数はyieldの地点`io_wait`の後の取り出しの被演算子で、継続はyieldの地点をまたいで生きる値を自分の数えた参照で持つためである ([LIR](lir.md)の「借用の推論」)。そのため、ほかの持ち手から物体は一意に見えず、貸した読むだけの物体をその場で書き換える者はいない (`String`、`Bytes`、`UnboxedArray`のその場の書き換えは`Heap::is_unique`を要する)。貸した`MutUnboxedArray`の要素をほかに読み書きする者もいない (ヒープの走査は走査する語だけを読む)
  - 仕事を出して取り出していない継続を、実行系が`decref`で放すのは、完了が届いた後の取り出しだけである。静止が仕事を見捨てるのは、止まったか失敗したrunと`exit`のrunである。そのrunは、ヒープに触れずに継続を落とし、そのヒープを回復するか、まるごと落とす。成功したrunは待つタスクを残さないので、仕事を見捨てない。最後の根の項の終わりの`Registry::left_at_end`が、終わっていないタスクを誤りにするためである (「実行の始めと終わり」)。だから物体が生きている必要はない。空けること、ヒープを落とすこと、回復が書くのは、ブロックのヘッダと前置きとページの頭だけで、中身には書かない。留めたページは取り置かれ、どのヒープも使わず、Cが戻って仕事が留めを落としたときに返る
- 受け付けは取り消しの地点である。記録を表に入れる登録表のlockの区間で、呼んだタスクが取り消しの地点で投げるか(`Registry::point`)を確かめる。投げるなら仕事を出さず、記録を取り消しで終わった記録(`Done(Err(cancelled), true)`、取り消しを頼んだ印つき)にする。待ちの数、予算、`RunStats`には触れない。後の`io_wait`が、終わった記録を取り消しの地点で待つときと同じに`Cancelled`で再開する。仕事を出した後に取り消されたタスクは、仕事が終わってから`Cancelled`で再開する。仕事は止められない。スコープの失敗による取り消しも同じで、失敗を起こし直す`scope`と`root`はその仕事が終わるまで戻らない。runの仕事の予算は静止にだけ効く([I/O](io.md)の「時計とdriver」)
- 完了は`Done::Job`で、記録は箱をそのまま持つ。取り出しが仕事の答えに戻し、違う型は内部の誤り`an op completes with another kind of result`である ([スケジューラ](scheduler.md)の「プールの仕事」)
- 取り出しは記録を放す。答えがあれば、`Wake`によらず、`MutUnboxedArray`の写しを引数の順に持ち主のworkerで引数に書き戻す。Cの副作用は残るためである。貸した配列にはCがその場で書いたので、何もしない。誤り (仕事がpanicしたか、走れなかった) のときは何も書き戻さない。それから`Wake`と答えで分ける

  | `Wake` | 答え | 動き |
  |---|---|---|
  | `Woke` | 答え | 結果の語を同期の呼び出しと同じく値に戻す。nullのハンドルは何も確保せずに`Panic`を上げる |
  | `Woke` | 誤り | IOの失敗を起こす。文言は`` cannot call `{name}`: {誤り} ``で、種類はdriverの誤りから決める |
  | `Cancelled` | どれも | 答えがnullでないハンドルなら、その型のdtorを持ち主のスレッドでその場で呼ぶ。Cの副作用は残る。それから種類`Cancelled`、文言`task was cancelled`のIOの失敗を起こす |

  IOの失敗は`IO`のhandlerへの中断になる (「externの失敗」)。`Woke`で返ったハンドルは普通の`lin`の物体なので、その後の取り消しは次の取り消しの地点で届き、巻き戻しがdtorごと落とす
- 仮想の時計では、仕事はテストのdriverが受け付けで積み、次の`wait`の決着のときにworker 0の上で受け付けの順に動かす。完了の順はseedで混ぜ、結果はseedによらない。本物の時計では、hostのdriverのプールのスレッドが走らせる ([I/O](io.md)の「時計と driver」)。仮想の時計でも、留めは本物の時計と同じく取る。受け付ける呼び出しの数に上限はなく、戻らない`blocking`の呼び出しは`exit`でもCtrl-Cでも止まらないので、runは終わらない

### `--link`

- `eml run`は、コンパイルが通った後、プログラムを読み込む前につなぐ。始めに`--link`のKEYを、プログラムが残した`cfn`と`chandle`の`link`のitemに書いた文字列(`CLibrary::written`)と、OSによらず比べる(`eml_clink::check_override_keys`)。どれにも合わないKEYがあれば`LinkError::UnknownOverride`にする。書き誤ったKEYが、黙って効かないままにならないようにするためである。呼び出しが1つも残らないCの宣言は正規形が落とすので、その`link`のitemのKEYも誤りになる。`eml build`も同じ関数で確かめる
- 次に、上書きを持たせた`Linker::new`で、プログラムのCの関数の表とハンドルの型の表をつなぎ、`Linked`を`execute`に渡す。`Linker`はつないだ後で捨てる。開いたライブラリはプロセスが終わるまで残るので (「ライブラリと記号」)、`Linked`のポインタはそのまま使える
- つなげなければ、標準エラーに`link error: {e}`を書き、実行せずに終了コード2で終わる。道具の失敗なので、診断や実行時エラーの1とは分ける。診断にも実行時エラーにもしない。ライブラリや記号があるかは動かす機械の事実で、ソースの誤りではないためである。文言はOSによらないので、テストは標準エラーをバイトまで比べられる
- REPLの`eml_cli::Repl`は、セッションに`Linker`を1つと、セッションでつないだ記号の記録を1つ持つ。入力ごとに、セッションのマシンに追記する前に、その入力のプログラムのCの関数の表とハンドルの型の表を、この`Linker`の`link_in`で記録とともにつなぐ (「ライブラリと記号」)。つなげなければ、マシンに何も書かない。`--link`の上書きはセッションの間ずっと効く。KEYを`link`のitemと比べないのは、そのKEYを書いた`link`のitemを後の入力が足せるためである ([REPLの端末](repl.md)の「C の関数」)
- `eml check` はつながず、ライブラリを開かない

### `--load-only`

- `eml run --load-only`は`RunConfig::load_only`を立てる。検査、コンパイル、C関数のつなぎ、読み込みはフラグがないときと同じに進み、診断はそのまま終了コード1で、`link error`は終了コード2で終わる
- `eml_jit::execute`は、読み込んだ後でエントリを実行せずに`Finished::not_run()`を返す。`main`のコードは1つも動かず、終了コードは0である。`Finished::not_run()`の数はすべて0で、`exit`はない
- `--stats`とは同時に使えない (使い方の誤り、終了コード2)。起きなかったrunの数を出すことになるためである

## RC

生成したコードは、`dup x`と`decref x`をインラインに下ろす。`let u = drop x`は、`x`が数えるRepr (`obj`か`tobj`) を持つなら`decref x`と同じに下ろす。ほかの値の`drop`は何もせず、`u`はUnitの語である。数の規則は`eml_heap`のもの ([オブジェクトモデル](object-model.md)の「遷移の関数」「局所の速い道」) で、コードは数の定数を自分で持たない。速い道の境目は`eml_heap::rc`の`DUP_FAST_BIAS`、`DUP_FAST_SPAN`、`DECREF_FAST_BIAS`、`DECREF_FAST_SPAN`から、数の位置は`layout::RC_BYTE`から、どちらも`mem.rs`を通して取る。

- `tobj`の語が即値 (最も低いビットが立つ語) なら、数を持たないので、コードはそのまま進む。`obj`の語はいつもポインタなので、この確かめはない ([オブジェクトモデル](object-model.md)の「局所の速い道」)
- 物体の語なら、32ビットの数を1回ロードする。数が速い道の局所の数 (`dup`では1以上`LOCAL_MAX`未満、`decref`では2以上`LOCAL_MAX`未満) なら、数に1を足すか1を引いて書き、進む。この範囲は符号なしの比較1回で決める
- 数が0なら不死の物体 (文字列の定数など) で、コードは何も呼ばずに進む。この確かめは0との比べなので、コードに数の定数は現れない
- ほかの数では、冷たいブロックで遅い道のエントリを呼ぶ。`dup`は`eml_rt_dup_slow` (共有の数と張り付いた数)、`decref`は`eml_rt_decref_slow` (物体を解放して子を手放す1の数、共有の数、張り付いた数) である
- 速い道の費用は、(`tobj`だけ) 低いビットの確かめと分岐1つ、ロード1つ、加算と比較と分岐1つずつ、加算とストア1つずつである
- 巻き戻しの地点と入口の安全点の後始末は、インラインの速い道を使わずに`eml_rt_decref`を呼ぶ。冷たいコードだからである

## 値と定数

箱と読み込み時の値は`eml_heap`の規則に従う ([オブジェクトモデル](object-model.md)の「語の位置」「凍結した領域」)。コードは語の位置を`mem.rs`から取る。

- `int`の`box`は、値が63ビットに収まるとき、つまり1ビット左にずらして算術シフトで戻すと元の値になるとき、その即値の語である。収まらなければ、コードは`eml_rt_alloc_int`を呼び、`BigInt`の物体を作る。これは`Heap::alloc_int`の規則である。`enum`の`box`はいつも即値の語で、`float`の`box`は`eml_rt_alloc_float`を呼ぶ
- `int`か`enum`への`unbox`は、即値の語なら算術シフトで値を取り、物体なら箱の値の語 (`layout::BOX_VALUE_WORD`) をロードする。`float`への`unbox`はいつも値の語をロードする。ダミーは値0の`BigInt`なので、0か0.0と読める ([オブジェクトモデル](object-model.md)の「ダミーの値」)
- 収まる`int`の定数とタグは、コンパイルの時点で作る即値の語である。文字列の定数 (`const`)、収まらない`int`の定数、`box`する`float`の定数、`prim empty_mut_array`の空の`MutArray`、エフェクトの番号、マスクの行の番地、検査モードのコードが読む`sig_word`が書けない署名の語は、読み込み時の値である
- 読み込み時の値は、それぞれmoduleのデータの物を1つ持つ。物は記号を持たない書ける物で、8バイトにそろえ、0で埋める (「記号の名前」)。大きさはどれも8バイトである。名前は中身だけで決まり、文字列は`s:<文字列>`、大きい`int`は`i:<10進数>`、`float`は`x:<ビット列の16桁の16進数>`、関数の静的なクロージャは`v:<関数の名前>`、空の`MutArray`は`a:mut`、エフェクトの番号は`e:<エフェクトの名前>`、マスクは`m:<エフェクトの名前で並べた項目>` (形は「エフェクト」)、`sig_word`が書けないエントリの署名の語は`w:<引数>$<結果>` (種類はthunkの名前と同じく`i`か`f`)、`blocking`のCの関数の行の番地は`c:<関数の正規の名前>`である (「関数の値」「エフェクト」「`Image`」)。中身の等しい値は物1つを共有する。マスクの項目は名前を付ける前にエフェクトの名前で並べるので、エフェクトを別の順に宣言したプログラムでも、同じ項目は同じ物になる。下ろしは、moduleの中で値を初めて使うときに物を1回宣言し、関数ごとに1回取り込む
- 生成したコードは、値を物のPC相対のアドレスとロード1つで読む。だから関数のコードは自分の使う値だけを名指し、プログラムのほかの部分で変わる番号を持たない
- 下ろしは、その読み込みが新しく定義した物ごとに`DatumRow`を1つその読み込みの`Image.data`に書き、物の番地を再配置でその`slot`に書く (「`Image`」)。1回だけ読み込むマシンでは、実行系はrunごとに、最初のエントリの前に、物体を凍結した領域の不死の物体として作り、その語をslotに書く。セッションは、読み込みごとに1回だけ作って書く (「セッション」)。エフェクトの番号と署名の語は物体にせず、そのままslotに書く。マスクの項目はslotに写さず、slotには行の`items`の番地を書く。項目は、行の中で、マシンのエフェクトの番号の昇順に並ぶ。すでにある名前の値は前の読み込みが書いたslotを使い、その読み込みは書き直さない。空の`MutArray`は`eml_runtime::constants::empty_mut_array`で作る。slotはマシンの領域とともに生きる
- 物体は不死なので、インラインの`dup`と`decref`は0の数の枝を通り、何も呼ばない (「RC」)
- `release`の`keep`のバイト (「データ」) は、moduleがバイトで中身を定義し、ローダーがロードのときに書かないデータの物である。そのような物は、ほかにはdtorのアドレスの語`d:` (「Cの関数の呼び出し」) だけである。名前は`k:`の後ろに、走査する語ごとに、残す語なら`1`、ほかは`0`の数字を並べたものである。moduleはこれを書けない物として宣言し、バイトの並びに0を足して8バイトの倍数かつ8バイト以上にしたもので定義する。だから、生の欄だけの構築子のtokenを作る`release`が渡す空の並びの`k:`も、有効なアドレスを持つ。JITは書けない物を、finalizeのときに読み取り専用にするページに置く。ローダーはこれに書かず、`Image.data`にも行を置かない。名前は並びだけで決まり、同じ並びの`release`は物1つを共有する。後の追記も、すでにある`k:`の物を定義し直さない
- マシンがテストのために残すCLIFの文 (`NativeMachine::clif`) は、moduleが定義する関数もデータの物も名前で書き、importは記号で書く。だから関数の文は、moduleの中の宣言の順によらない
- CLIFの文は、128バイトを超えるデータの物の名前を`#<16進32桁>:<頭>`と書く。16進は名前全体のFNV-1a-128で、頭は名前の先頭の64バイトを文字の境目まで切り詰めたものである。文字列やマスクの名前は中身とともに伸び、そのまま書くと関数の文も一緒に伸びるためである。この形は表示だけのもので、どの物もこの形では引かず、`Symbols`、`data_symbols`、AOTのobjectの一覧は名前全体を持つ。データの物の名前はどれも英字で始まるので、この形はそのまま書く名前とは重ならない。読み込みをまたいで比べるハッシュ (「出どころの表」) はこの文から求めるので、そこで2つの名前が区別できないのは、頭が同じ名前のハッシュが等しい場合だけである

## データ

- `con`は、`eml_rt_alloc_data(ctx, tag, scanned, raw, lin)`を呼び、どの欄もストア1つで書く。`lin`は、束縛する変数の印が`lin`かどうかである。欄の位置は`LayoutCtor::shape()`から取り、各引数は、配置がその欄に宣言したReprで作る。走査する語が`INLINE_SCAN_LIMIT`個以上の形はペイロードの先頭に数の語を持つので、欄は1語ずれる (`layout::data_first`)
- `unpack`とcaseの欄は、どの欄も決まったずれでのロード1つで読む。場所を書く`unpack`は、その場所の欄だけを読む。欄は値から借りるので、数は変わらない。caseの欄は行き先のブロックの先頭で読む。`switch`の行き先に入る辺は、その`switch`の1本だけである([LIR](lir.md)の「構造の規則」のR3)。欄のずれを引くコンストラクタの形は、下ろすプログラムごとに配置の表から1回だけ作る。REPLの入力をまたいでは持たない
- タグの`switch`では、`enum`のタグは値そのもの、`obj`のタグはヘッダの`meta`の語の16ビットのタグで、ロード1つとマスクで読む。`tobj`のタグは、即値の語ならその値、そうでなければヘッダのタグである。コードはタグを32ビットの値として比べる。パターンが1つのcaseがちょうど2つで鍵が隣り合うときは、鍵の順に`I32`の定数との等値の比較と分岐を2回出し、それ以外の形は`cranelift_frontend::Switch`が出すとおりである。だから`Switch`が64ビットの値に足す、32ビットに収まるかの比較と分岐はない。範囲の外の値は、`default`か、`default`がなければ止める辺へ進む(「関数の形」)。パターンが2つ以上のcaseでは、どのパターンも同じブロックへ進む
- 文字列の`switch`では、コードはscrutineeを、caseの順に各caseのパターンの文字列の定数と、`eml_x_StrEq`を呼んで比べる。このエントリは両方の文字列を借りる。最初に等しかったパターンのcaseへ進む。どれも等しくなければ`default`へ、`default`がなければ止める辺へ進む(「関数の形」)
- `reuse`のある`con`は、まずtokenが空かを確かめる。空のtokenは0の語なので、分岐1つである。`in place`で空でないtokenなら、tokenの語をそのまま箱にする。速いモードのtokenは箱の語で、`Heap::reuse_in_place`は速いモードでは何も書かない ([オブジェクトモデル](object-model.md)の「検査モードの token」) ので、これはレジスタの移しで、呼び出しはない。`in place`でなければ`eml_rt_con_at(ctx, token, tag, scanned, raw, lin)`を呼び、ヘッダを書き直す。そのうえで、`reuse`が書かない印を付けていない欄だけを書く。箱は中身を消さないので、飛ばした欄には元の語が残っている。空のtokenなら`con`と同じに確保し、書かない印の欄も含めてどの欄も書く
- `release x`は、即値を確かめずに`x`の数を読む。欄のある構築子の値はいつも箱だからである。生成したコードは一意な道だけを持つ。数が1なら、`release`が残さない走査する欄の子をインラインの`decref`で手放し、`eml_rt_free_block`で箱を空ける。ほかの数では、冷たいブロックで`eml_rt_release(ctx, x, keep, n)`を1回呼ぶ。`keep`はその`release`の残す並びの`k:`の物のアドレスで、`n`はその並びの長さ、つまり走査する語の数である (「ヒープのエントリ」「値と定数」)。生の欄だけの構築子では並びは空で、`n`は0である。`release`は、tokenを作る形なら欄を何も残さなくてよい ([LIR](lir.md)の「verifier」)。`release`の下ろしは`eml_rt_is_last`を呼ばず、インラインの`dup`を展開しない。残す欄は、`unpack`、caseの欄、構造体の`unbox`がもう束縛した変数である ([LIR](lir.md)の「構造の規則」のR5)。debugのビルドでは、下ろしは`release`が書く欄の数が構築子の欄の数と等しいことを確かめる
- tokenを作る`release`は、数が1のときだけ一意な道を通る。残さない子を手放し、箱の語をそのままtokenにする。`Heap::into_token`も速いモードでは何も書かないので、これもレジスタの移しで、呼び出しはない。ほかの数では上と同じ冷たいブロックで`eml_rt_release`を呼び、tokenは空の語である
- `drop_token`は`eml_rt_drop_token`を呼ぶ。空のtokenでは何もしない
- 構造体の`unbox`と`release unboxed`は、まず箱が`BigInt`かを、ロード1つと比較で確かめる。ダミーは`BigInt`で、構造体の箱はいつも`Data`である ([オブジェクトモデル](object-model.md)の「ダミーの値」)。ダミーなら、`unbox`は、数える葉に箱の語を、ほかの葉に、配置が宣言したReprの値 (`0`、`0.0`、`#0`、`()`) を束縛する ([LIR](lir.md)の「ダミーの値」)。この値は`unwind::placeholder`が作る。`release unboxed`は何もせずに空のtokenを定義する。そうでなければ、`unbox`は葉ごとにロード1つで、`release unboxed`はふつうの`release`である
- 速い道の費用: 欄の読み書きは、決まったずれでのロードかストア1つである。割り当ては呼び出し1つと、欄ごとのストア1つである。`int`の`box`はシフト、シフト、比較、分岐、`or`で、`unbox`は確かめ、分岐、シフトである。タグの`switch`は、`enum`なら値そのもの、`obj`ならロード1つとマスクで、`tobj`ではその前に即値の確かめがあり、その後が比較と分岐か`Switch`である。定数は、そのデータの物からのロード1つである。`release`はロード1つと比較で、一意な道では捨てる子ごとにインラインの`decref`、その後に呼び出し1つ (`eml_rt_free_block`) か、呼び出しなし (箱がtokenになる) である。一意でない道は、冷たいブロックの呼び出し1つ (`eml_rt_release`) である。reuseの`con`は、tokenの確かめと、書かない印のない欄のストアで、その場のreuseなら呼び出しはなく、別の構築子なら呼び出し1つ (`eml_rt_con_at`) である
- マスクの行は、そのslotを読むコードと同じmoduleにある。slotは`DatumRow.items`の番地を持つ。行も`items`の指す項目も、slotを読むコードか、読んだ語を使うコードが動きうる間、動かず変わらない。生成したコードも`evv_mask`のエントリも、番地を確かめずに使うためである
  - 読んだ語は、slotを読んだ実行より長く残る。`mask$`のクロージャが捕獲するので、継続、止まっているタスク、REPLのセッションが後の入力まで残す値が持ちうる
  - それでも行が先に消えることはない。読み込みの表はマシンと同じだけ生きる。クロージャは同じマシンのコードを指す語も持つので、マスクの語が要る寿命はコードの語が要る寿命と同じである。セッションのヒープはマシンより先に落ち、runのタスクはrunが戻る前に終わる。AOTのアプリでは、表はプロセスと同じだけ生きる
- マスクのslotは、その読み込みのコードが動く前に書き、コードが動く間は書かない

## 関数の値

ネイティブのコードの関数の値は、いつも物体である。そのヘッダが記述子なので、適用に関数の表は要らない。

- 物体は`Data`の物体である。タグは、まだ待っている引数の葉の数`n` (1から65535) で、節の関数の値では0である (下の節の関数の値)。0番の走査する語は、エントリのコードのアドレスを即値の語 (`(address << 1) | 1`) にしたもので、コードは右への算術シフト1つでアドレスに戻す。その後に捕まえた値が続く。だからどの走査する語も正しい語で、ヒープの操作 (`dup`、`decref`、解放、`freeze`) は関数の値をふつうの`Data`の物体として扱う。`eml_runtime`はコードの語を`Word::int`で作り、アドレスが63ビットに収まることを確かめる (`assert`)
- 静的なクロージャは、捕まえた値のない関数の値`{ tag = n, [code] }`である。種類`DATUM_FN` (3) の読み込み時の値で、`bits`は`n` (節の関数では0)、`code`はエントリのコードである。実行系は最初のエントリの前に、ほかの読み込み時の値と一緒に、それを凍結した領域の不死の物体として作り (`alloc_immortal`)、その語をslotに書く (「`Image`」)。`lin`ビットは立てない。`FnRow.value`は、その関数の静的なクロージャを持つ`DATUM_FN`の行のslotで、なければnullである
- 捕まえた値を`k`個持つ関数`f`の値のエントリは、moduleの関数`c<k>:<f>`である。そのシグネチャは`tail (ctx, clo, fのk個より後ろの引数..) -> fの結果..`(`abi::closure_entry_signature`)で、どの関数にも同じ規則である。値として使う関数は、捕まえた値より後ろの引数と結果がいつも一様なので([LIR](lir.md)の「関数の ABI」)、そのシグネチャは`tail (ctx, clo, a_1..a_n) -> I64`で、どの関数の値も`ctx`、自分自身、待っている`n`個の引数を`I64`の語で受け、`I64`の語を1つ返す。下ろしはこれをassertするので、違反はシグネチャの食い違いでなく、コンパイルのときのpanicになる。待つ引数の数は関数の引数の数以下で、verifierが8,000(`MAX_PARAMS`)以下に抑えるので([LIR](lir.md)の「verifier」)、タグに収まる。静的なクロージャは捕まえた値を持たず不死なので、そのエントリ`c0:<f>`は引数で`f:<f>`を末尾で呼ぶだけで、数に触らない。値として使う関数(`Atom::Fn`で名指す関数)は、それぞれ`c0`のエントリを1つ持つ
- `let c = closure f(x_1..x_k)`は、`con`と同じく`eml_rt_alloc_data(ctx, n, scanned, raw, lin)`を呼び、どの欄もストア1つで書く(「データ」)。欄は`LayoutCtor { fields: [tobj] ++ fの最初のk個の引数のRepr }`のものである。0番の走査する語は`c<k>:<f>`のコードの語で、エントリのアドレスを`func_addr`で取り、即値の語にしたものである。その後に、数える捕まえた値が走査する語として引数の順に続き、ほかの捕まえた値(`int`、`float`、`enum`、`unit`)はその後に生の語として引数の順に並ぶ。タグ`n`は捕まえた値より後ろの引数の数で、`lin`はいつも0である([オブジェクトモデル](object-model.md)の「`lin`ビット」)。捕まえた値の参照は物体へ移る
- `k >= 1`のエントリ`c<k>:<f>`は、捕まえた値を上の位置からReprごとにロードし、`clo`の数を読む。数が1なら、または`eml_rt_is_last`が最後の参照 (共有の数-1) だと答えたら、`eml_rt_free_block`で箱を空け、捕まえた値の参照は`f`へ移る。そうでなければ、数える捕まえた値をそれぞれインラインで`dup`し、その後に`clo`をインラインの`decref`で手放す。手放す前に`dup`するので、ほかの持ち主が同時に最後の参照を手放しても、捕まえた値は生きている。その後、`f:<f>(ctx, 捕まえた値.., a_1..a_n)`を末尾で呼ぶ。速い道は、ロード`k`個と数のロードと比較で、その後に、ただ1つの参照なら呼び出し1つ (`eml_rt_free_block`)、共有のクロージャならインラインの`dup`と`decref`が続く
- PAP (部分適用)は、少なすぎる引数に適用した関数の値で、残りの引数を待つ。PAPは引数を1つだけ持つ。タグがまだ待つ引数の数`r`で、3つの走査する語が`[rのアダプタのコードの語, callee, a]`である`Data`の物体である。`lin`ビットは立てない([オブジェクトモデル](object-model.md)の「`lin`ビット」)。サービス`eml_rt_pap(ctx, callee, argv, m) -> 語`がそれを作る。`n`を`callee`のタグとして、引数1つごとにPAPを1つ、`m`個作る。`i`番目のPAPはタグが`n - i`で、1つ前のPAP (最初のものでは`callee`)を自分の`callee`として名指す。サービスは最後のPAPを返す。`argv`は`m`個の引数の語を指す。サービスは`callee`と各引数の参照を受け取る。それらはPAPの欄へ移り、呼ぶ側は呼び出しの後でそれらを手放さない。走査する語が3つなら数の語は要らないので、欄は`layout::data_first(3, false)`から始まる
- アダプタは`Image.paps`にある。`PapRow { rest, code }`は、さらに`rest`個の引数を待つPAPのアダプタのコードである。実行系は鎖の残りの数をそれぞれ、マシンのすべての読み込みの`paps`から作った、`rest`で引く1つの表 (`Loads::pap`) で探し、何かを割り当てる前に鎖のすべての数を確かめる。`callee`が即値か`Data`の物体でないとき、`n`が`m`以下のとき、鎖の残りの数のどれかの行がないときは、サービスは内部の誤り`applying a value that is not a function`を関数`<native code>`で位置なしに記録し、致命的な誤りの道 (`FATAL_RECORDED`) でrunを終える。実行の前提を満たすプログラムは、そこへ着かない
- `r`個の引数を待つPAPのアダプタは、moduleの関数`eml$pap$<r>`で、シグネチャは`tail (ctx, pap, b_1..b_r) -> I64`である。自分の欄から`callee`と`a`をロードし、`c<k>`と同じく箱を手放す。最後の参照なら`eml_rt_free_block`で箱を空けて欄の参照を受け継ぎ、そうでなければ両方をインラインで`dup`してから`pap`をインラインの`decref`で手放す。その後`callee`の`meta`の語をロードし、`mem::closure_code`で読んだそのコードを`(ctx, callee, a, b_1..b_r)`で末尾で呼ぶ。マシンは`eml$pap$<r>`を1から`A - 1`までのどの`r`についても定義する。`A`は、マシンが定義した関数の値のエントリが待つ引数の数の最大である。PAPはその`callee`より少ない引数を待つので、それより大きい`r`を要するPAPはない。追記は、前の追記までに定義した数より大きい`r`だけを足す ([LIR](lir.md)の「追記」)。`m`個の引数から作ったPAPを呼ぶと`m`個のアダプタを通り、どれもロード3つとコードの語、数の操作、間接の飛び越し1つである
- `eml_rt_pap`は、`eml_runtime/src/closures.rs`の表`CLOSURES`にある。サービスと同じくworkerの構造体を使うので、`run`が入ったコードからだけ呼ぶ (「実行の始めと終わり」)
- 適用する所`apply callee(a_1..a_m)`は、`callee`の`meta`の語をロードし、そのタグ`n`を`m`と比べる。等しければ、`callee`のエントリを`(ctx, callee, a_1..a_m)`で間接に呼ぶ。そうでなければ、`m`が16以下なら補助の関数`eml$apply$m`を同じ引数で呼ぶ。2つの道は結果を持って合流し、その後に「巻き戻しの地点」の`Call`か`Quiet`の確かめが続く。末尾の位置では、どちらの道も末尾呼び出し (`return_call_indirect`と`return_call`) で、その後に何も確かめない。`callee`と引数の参照は、呼ぶ先へ移る
  - `m`が16 (`apply::MAX_APPLY`) より大きい所は、補助の関数を呼ばずに、所の中でタグ`n`によって分ける。`n > m`なら、`a_1..a_m`を自分のフレームに並べて`eml_rt_pap(ctx, callee, argv, m)`を1回呼ぶ。サービスが`callee`と引数を受け取るので、何も手放さない。末尾でない所は結果を持って合流へ進み、末尾の所は結果を返す。`n < m`なら、引数を16個ずつの区切りに分ける。`a_1..a_16`で`eml$apply$16`を呼び、その結果と`a_17..a_32`で`eml$apply$16`を呼ぶ、と続ける。最後の区切りは1から16個の引数を取り、末尾の所では末尾呼び出しである
  - 最後でない区切りの後には、`eml$apply$m`の`n < m`の腕と同じく、`Quiet`と同じ確かめ (`unwind::if_busy`) が続く。yieldの宛先が`()`でなければ、冷たい手放しの鎖へ進む。鎖は後の区切りごとに冷たいブロックを1つ持ち、その区切りの引数をそれぞれ1回`eml_rt_decref`で手放して、次のブロックへ進む。鎖の終わりは、末尾でない所では`abort`のバイトを確かめる。中断なら、所の結果の仮の値を持って合流へ飛び、そうでなければ、置き違えたyieldとしてrunを終える (「巻き戻しの地点」)。その後の`Call`、`Quiet`、`Land`のどれかの確かめが中断を見て、地点の後始末へ進む。末尾の所では関数の終わりへ飛び、そこで同じことを確かめ、中断なら`unwound_frames`を1つ数えて、関数の結果の仮の値を返す(「巻き戻しの地点」)
  - `m`が8,000(`MAX_PARAMS`)より大きい所は、タグを読まずに、初めから引数を16個ずつの区切りに分ける。どの関数の値も待つ引数は`MAX_PARAMS`個までなので、`n`はいつも`m`より小さく、数がちょうどの道にもPAPの道にも着かない。ちょうどの道を作らないのは、その署名`tail (ctx, callee, a_1..a_m)`が`m + 2`語の引数を持つからである。x64の`tail`は引数を8,196語までしか置けないので([LIR](lir.md)の「verifier」)、`m`が8,195以上の署名はCraneliftが断る。`m`が`MAX_PARAMS`以下なら署名は8,002語までで、上限に収まる。呼ぶ値のコードの語の検査モードでの確かめ、区切りの後の確かめ、手放しの鎖は、16より多い所と同じである
  - 所のコードは`m`に比例し、補助の関数は16個までである。16より多く`m`より少ない引数を待つ関数の値は、最初の区切りでPAPになる。`k`番目の区切りはPAPの鎖の`16k`個の引数を写すので、写しは合わせて`O(n²/16)`である。これに当たるのは、16より多い引数を待つ関数の値を、それより多くの引数に当てる所だけである
- 節の関数 (`clause`の印を持つ関数) の値のタグは0で、`apply`で呼ばれることはない。`apply::arity`は、一様の確かめをせずに0を返す。そのエントリは操作のシグネチャ`tail (ctx, clo, ev, 操作の引数..) -> 操作の結果`を持つ (`abi::clause_signature`。`never`の操作のエントリは、ダミーの`I64`の語を1つ返す)。節の呼び出しはシグネチャを操作の表から、エントリは関数から取るので、クロージャのエントリを定義する`lower::program`の繰り返しは、どのビルドでも、エントリを定義する前に、節の関数のエントリのシグネチャが操作から作ったシグネチャと等しいことをassertする
- 節の呼び出し`clause E.op(a_1..a_n)`は、`e:<エフェクト>`の物から読んだエフェクトの番号でエントリ`eml_rt_ev_lookup`を呼んでevidence `ev`を得て、`ev`と操作の添字で`eml_rt_ev_clause`を呼んでエントリのクロージャ`c`を得る。その後`c`の`meta`の語をロードし、`c`のコードを`(ctx, c, ev, a_1..a_n)`と操作のシグネチャで間接に呼ぶ。タグも関数も確かめない。これを正しくするのはverifierの3つの規則で、`Trusted::new`がどのビルドでも確かめる。エントリに入れる値、節のクロージャの捕獲の数、どのエントリも入れてあることである。`Trusted::new`は、これを破るプログラムを断る ([LIR](lir.md)の「verifier」)。LIRのとおり、2つのエントリが`dup`して返す`ev`と`c`の参照とどの引数も呼ぶ先へ移り、エントリは`clo`を消費する。関数の値のコードの間接の呼び出しは、どれも1つの補助`apply::call_closure_code`を通る
  - 戻る操作: 呼び出しの後に「巻き戻しの地点」の`Call`か`Quiet`の確かめが続く。末尾の位置では末尾呼び出し (`return_call_indirect`) で、下ろしはどのビルドでも、節のシグネチャの結果が呼ぶ側の結果と等しいことをassertする
  - `never`の操作: 節は束縛のReprの値を返さない。末尾の位置のものは、束縛のReprが関数の結果と互換なら縮約が`tail`にし、互換でなければ`let`のまま残る ([LIR](lir.md)の「`never` の操作」)。そのため、どちらの位置でも`call_indirect`で呼び、結果を捨て、`unwind::if_aborting`で`abort`のバイトを確かめる。冷たい側は地点の後始末である。末尾の位置ではフレームは何も持たないので、呼ぶ側の結果の仮の値を返す。熱い側はtrapする (`user1`)。節が中断を始めずに戻ったからである。ブロックの残りは前のブロックのない新しいブロックで続け、文の変数をそれぞれのReprの仮の値に束縛する
- 0番の走査する語の位置は、走査する語が数の語を要するとき (走査する語が255以上のとき) 1語ずれる (「データ」)。そうなるのは、数える捕まえた値を254以上持つクロージャだけで、PAPはならない。値の形を知るコードは、その走査する語の数の`layout::data_first`を使う。ほかの読み手 (適用する所、節の呼び出し、`eml$apply$m`、`callee`を読むPAPのアダプタ) は、値が捕まえた値をいくつ持つかを知らないので、ただ1つの読み手`mem::closure_code`を通る。これはロードした`meta`の語を受け取り、その`scan`のバイトから分岐せずにずれを選ぶ。だからコードの語のロードは`meta`の語のロードに依存する。数がちょうどの適用の速い道の費用は、ロード2つ (`meta`の語、その後にコードの語)、マスクと比較、コードの語の位置を選ぶ算術の命令いくつか、シフト、間接の呼び出しである
- マシンは`eml$apply$m`を、1から、読み込んだプログラムの`apply`の引数の数の最大と16の小さい方までのどの`m`についても定義し、`eml$apply$1`はいつも定義する。追記は、前の追記までに定義した数より大きい`m`だけを足す。補助の関数はemlの関数でなく、安全点を持たない。ただし`n < m`の腕は、入れ子にする前にスタックの上限を確かめる。熱い確かめは`stack_limit`だけを読むが、その冷たい側は入口の安全点と同じサービスなので、止める語も読む。だから待っている割り込みや止める要求は、そこで`<native code>`を名指す誤りとして報告されうる (「安全点」)。冷たい側は失敗を起こさない`eml_rt_safepoint(ctx, self)`を呼ぶので、腕はその確かめの後始末の道を持たない。`callee`と引数の参照は、trapする腕のほかのどの腕でも、それを受け取る呼び出しへ移るか、中断のときに手放される。`n`を`callee`のタグとして:
  - `n == m`: `callee`のエントリを、すべての引数で末尾で呼ぶ
  - `n > m`: `a_1..a_m`を自分のフレームに並べて`eml_rt_pap(ctx, callee, argv, m)`を呼び、PAPを返す。サービスが`callee`と引数を受け取る。部分適用の速い道は、`eml$apply$m`への直接の呼び出し1つと、`m`個を割り当てる`eml_rt_pap`の呼び出し1つである。引数1つから作ったPAPを呼ぶ費用は、数がちょうどの呼び出しよりアダプタ1段の分だけ多い。その段はロード3つとコードの語、PAPの数の操作、間接の飛び越し1つである
  - `n < m` (`m >= 2`のときだけ): スタックの上限を確かめてから (「安全点」)、最初の`m - 1`個の引数で`eml$apply$(m-1)`を呼び、「巻き戻しの地点」の`Quiet`と同じ出し手`unwind::if_busy`でyieldの宛先を確かめる。`()`でなければ、`a_m`を1回`eml_rt_decref`で手放してから、`abort`のバイトを確かめる。中断なら仮の値を返す。入れ子のどの段も自分の最後の引数を1回ずつ手放すので、中断は残りの引数をすべて手放す。中断でなければ、エントリ`eml_rt_misplaced_yield`で内部の誤りを記録してrunを終える。1つの`apply`のうちyieldしうるのは最後の矢印だけなので ([Core IR](core-ir.md)の「`apply`の印と分け方」)、最後でない部分から戻るyieldはこの規則を破る。この確かめは、そのダミーを関数の値として先へ渡さずに、そこで止める。宛先が`()`なら、結果と`a_m`で`eml$apply$1`を末尾で呼ぶ。最後の矢印がどの部分に来るかは実行時にしか分からないので、どの段の後も確かめる。補助の関数は`n`ごとの腕を持たないので、そのコードは`m`に比例する。結果が残りの引数を2つ以上取るときは、一時のPAPができる。補助の関数のフレームは`m - n`段入れ子になる。`m`は16以下なので、入れ子は多くても15段である。どの段も入れ子にする前にスタックの上限を確かめる (スタックポインタの読み1つ、ロード1つ、比較1つ)。引数が1つ余る適用は、直接の呼び出し、上限の確かめ、数がちょうどの腕、中断とyieldの確かめ、`eml$apply$1`への末尾呼び出しである
  - `eml$apply$1`は`n < 1`でtrapする。`apply`で呼ぶ関数の値のタグは1以上で、タグが0の節の関数の値を`apply`で呼ぶことはないので、実行の前提を満たすプログラムは、そこへ着かない
- 関数の値のタグとコードの語を読むのは、生成したコード、実行系の読み込み時の値を作る関数、`eml_rt_pap`だけである。`eml_heap`と`eml_sched`は関数の値を読み解かず、ヒープの操作はクロージャのタグを読まない

## コンパイルモード

コンパイルモードはdebugとreleaseの2つの値を持ち、`RunConfig.mode`が選ぶ。既定はreleaseである。`eml run`と`eml repl`は`--debug`でdebugモードを選ぶ。`--stats`もdebugモードで走る。`eml build`のアプリはreleaseモードでだけ動く。

debugモードのマシンは検査モードのコード (1つの印が選ぶ下ろし方、エントリの表、`Ctx<Checked>`) を走らせ、releaseモードのマシンは速いモードのコードを走らせる。モードはマシン全体のもので、1つの関数のコードをプログラムのほかの部分に依らせない。マシンは生きている間モードを保ち、REPLのセッションも同じである。セッションのヒープとマシンは1つの設定から作る。debugモードのマシンは、`RunConfig.origins`によらず、どの読み込みでも出どころの表を作る (「出どころの表」)。debugモードの捕まえない失敗はバックトレースを持ち、releaseモードは何も記録しない (「バックトレース」)。

## 検査モード

debugモードのマシンは、検査モードのコードを走らせる (「コンパイルモード」)。`load`はプログラムを下の監査とともに下ろして、エントリを`Ctx<Checked>`の表で引き、`run`と`call`は`Ctx<Checked>`の上で動く。マシンの1つの印がこの3つをすべて選ぶので、一方のモードで下ろしたコードが、もう一方のモードのエントリや`Ctx`で動くことはない。物体の配置は、ヘッダの前の前置きのほかは両方のモードで同じなので ([オブジェクトモデル](object-model.md)の「前置き」)、検査モードのコードも同じずれを使う。

検査モードの下ろし方は、ガードした行とセルの行のほかは、速いモードの下ろし方と同じインラインの命令を出す。ガードした行とセルの行は、呼ぶ行と同じくエントリの呼び出しに下ろす (下の規則)。ヒープの物体へのインラインの読み書きのそれぞれの前に、その読み書きの監査のエントリの呼び出しを1つ出す。続く読み書きは、監査が確かめた記憶だけを読み書きする。監査が失敗すれば、runは失敗の手順で終わる (「失敗の手順」)。その誤りは[オブジェクトモデル](object-model.md)の「報告する誤り」のどれかで、位置のないfaultが名指す関数は[スケジューラ](scheduler.md)の「誤り、止めること、終わり」のとおりである。下の表では、監査のエントリを頭の`eml_rt_audit_`を除いて書く。`i`は欄の物理の添字`mem::field_index(scanned, position)`である。

| LIRの文か補助 | 監査 | 続くもの |
|---|---|---|
| 数えるReprの`dup`、`decref`、`drop` (`rc::counted`) | `dup(x)`か`decref(x)` | インラインのロード、範囲の確かめ、ストア。数が0なら何もせず、ほかの数では冷たい呼び出し`eml_rt_dup_slow`か`eml_rt_decref_slow` (本体) |
| reuseのない`con` (`alloc_con`、`closure_value`) | 欄ごとに`store(w, i, v)`か`store_raw(w, i, bits)` | `eml_rt_alloc_data`の呼び出しの後の、インラインのストア |
| `con ... reuse t` | reuseした腕で`count(REUSES)`、書かない印のない欄ごとにストアの監査 | `eml_rt_reuse_in_place` (検査モードだけの呼び出し) か`eml_rt_con_at`の後の、インラインのストア |
| tokenのない`release x C(..)` | `data(x, tag, scanned)`、`unique(x)`、一意な腕で残さない子ごとに`field(x, i)` | インラインの`load_rc`と`is_one_ref`、子のロードとインラインの`decref`、`eml_rt_free_block`。ほかの腕は`eml_rt_release` |
| tokenを作る`release` | 上と同じ | 一意な腕は、箱の語の代わりに`eml_rt_into_token`を呼ぶ (検査モードだけの呼び出し) |
| 構造体の箱の`release`と構造体の`unbox` | `header(x)`、物体の腕で`data`、葉ごとに`field`か`raw` | インラインの`is_big_int`、葉のロード |
| `unpack`とcaseの欄 (`bind_fields`) | `data`、欄ごとに`field`か`raw` | インラインのロード |
| タグの`switch` | `header(x)` | インラインの`load_tag` |
| `box` | 文の頭で`count(BOXES)` | 速いコードと同じ |
| `int`、`enum`、`float`への`unbox` | 文の頭で`count(UNBOXES)`。`float`では`box(x, 1)`、`int`と`enum`では物体の腕で`box(x, 0)` | インラインの`load_box` |
| `apply`、末尾の`apply`、`eml$apply$<m>`、節の呼び出し、`eml$raise` | `code(clo, expect)` | インラインの`load_meta`、タグの比べ、`closure_code`、間接の呼び出し |
| クロージャのエントリと`release_box` | 捕獲ごとに`field`か`raw`、`unique(clo)`、共有の腕で数の操作ごとに`dup`か`decref` | インラインのロード、`eml_rt_free_block`か`eml_rt_is_last`、インラインの`dup`と`decref` |
| PAPのアダプタ`eml$pap$<rest>` | 呼ぶ値と引数の`field`、`release_box`の監査、`code(callee, rest + 1)` | インラインのロードと間接の末尾呼び出し |
| 巻き戻しの地点の後始末と、`eml$apply$<m>`の内の適用が中断したときの後始末と、区切った末尾の`apply`の手放しの鎖の終わり | `count(UNWOUND_FRAMES)` | `eml_rt_decref`と`eml_rt_drop_token`の呼び出し (完全な検査付きの操作) |

- 数の操作の監査は、`dup`か`decref`の確かめを行い、`rc_increments`か`rc_decrements`を数え、不死の物体の操作を終える。続くインラインの数の操作とその冷たい呼び出し (`eml_rt_dup_slow`、`eml_rt_decref_slow`) は本体で、確かめも数えもしない。ほかの監査は、どれも検査付きの読みか書きそのものである。何も数えず、ストアの監査は、続くインラインのストアがもう一度書く語を書く。監査が前にないヒープのエントリの呼び出しは、完全な検査付きの操作である。どの数も2回は数えない
- `tobj`と`evv`の語では、監査は即値の確かめの後の、物体の道に置く
- 検査モードのtokenは別の表現なので、速いコードが箱の語を使う所で、検査モードのコードは`eml_rt_into_token`と`eml_rt_reuse_in_place`を呼ぶ
- 検査モードのコードは、文に属する`RunStats`の4つの数を数える。`boxes`はどの`box`の頭でも、`unboxes`はどの`unbox`の頭でも、`reuses`は空でないtokenを受けた`con`の腕で、`unwound_frames`は中断の間にフレームから戻るどの後始末の頭でも数える。その後始末は、巻き戻しの地点の後始末と`eml$apply$<m>`の後始末と、区切った末尾の`apply`の手放しの鎖の終わりである。入口の安全点の後始末も数えるが、サービスがその後始末へ進む行動を返すことはない。着地の腕、thunk、`never`の節の末尾の位置の呼び出しの後の後始末は数えない。そこではフレームを外さないためである
- 関数の値を通した間接の呼び出しも監査する。`code`の監査が通るのは、値が`Data`の物体で、その最初の走査する語が、読み込んだimageのエントリ (`Image.entries`のクロージャのエントリかPAPのアダプタ) のうち、呼び出しが使う署名をちょうど持つもののコードであるときだけである。だから検査モードのコードは、imageがそのようなエントリとして定義していない語へ飛ばない
- 次のことはプログラムの約束のままである。数えるReprの語は即値か、runのヒープの中を指す (監査は、物体が要る所の即値と、runが持たないページを断る)。生の欄は読む前に書いてある
- 生成したコードがヒープの物体へ書く所は5つである。インラインの`dup`と`decref`の数のストア、割り当てた直後の`con`とクロージャの欄のストア、reuseした`con`の欄のストア、速いコードのガードした`Set`の行の要素のストア (`mem::store_word`)、速いコードのセルの行の`set`と`swap`のslotのストア (`mem::slot_store`) である。初めの3つは上の表の監査を持つ。残りの2つは監査を持たず、検査モードのコードはその行をエントリの呼び出しに下ろす (下の規則)。安全点の時計のストアは`ctx`の欄に書き、ヒープの物体には書かない (「時計」)
- 規則: 生成したコードのヒープの物体へのインラインの読み書きは、どれも検査モードの下ろし方で`lower/audit.rs`を通して出す監査を持ち、テストが検査モードのCLIFを速いCLIFの隣に固定する。そうでなければ、その操作は、検査モードの下ろし方では、インラインの読み書きを持たない完全な検査付きの操作の呼び出しである。ガードした行とセルの行はこちらの腕を取る。`lower/guarded.rs`は監査を持たず、検査モードでは見張りと速い道を出さずに呼ぶ行の下ろし方へ進む。`lower/rows.rs`のセルの行も同じで、検査モードではslotの読み書きを出さない。そのテストは、速いCLIFと、ほかにインラインの読み書きを持たない関数の検査モードのCLIFを固定する ([テスト戦略](../implementation/testing.md)の「ネイティブのコードの検証」)。`Ctx`の頭の欄、データの物、フレームの読み書きは、このような読み書きではない
- テストは、verifierが拒むLIRを`Trusted::unverified`で包んで流し、監査に届かせる ([LIR](lir.md)の「エンジンの約束」のP6)。verifierが拒む関数は、中断がそのフレームを通っても何も手放さない
- 検査モードはサンドボックスではない。[オブジェクトモデル](object-model.md)の「報告する誤り」が挙げる誤った使い方を報告し、ほかのことはプログラムを信頼する ([LIR](lir.md)の「エンジンの約束」)
