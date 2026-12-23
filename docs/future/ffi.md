# FFI と拡張の設計

位置づけ: 将来の設計。

利用者のモジュールからCのライブラリを呼ぶ仕組み (FFI) と、CのAPIを持たないライブラリをRustのプラグインで組み込む仕組み (拡張) をまとめる。FFIのうち、workerのスレッドの上でその場で動く呼び出しと、プールで動く`blocking`の呼び出しは実装してあり、規則は[unsafeの機能](../spec/unsafe.md)の「`extern "C"`」と[ネイティブの実行系](../spec/native.md)の「Cの関数の呼び出し」にある。この文書は、その設計の判断と、`blocking`の呼び出しの設計、拡張、GUIを扱う。ネイティブのコードがCの関数を呼ぶ所は[ネイティブの実行系](../spec/native.md)の「Cの関数の呼び出し」に、プラグインの行を呼ぶ所は[ネイティブ化の設計](native.md)の「externのエントリ」にある。workerとスレッドの仕組みは[マルチコア対応の設計](multicore.md)の「スレッドとworker」にある。

## 目的と範囲

- 目的: 行列の計算のために、BLAS (CBLAS) と、ILP64 の Fortran の形の LAPACK (Accelerate の `dgesv$NEWLAPACK$ILP64` など) を利用者のモジュールから呼べるようにする。配列は写さずにポインタで渡し、C に結果をその場で書かせる
- GUIはFFIでなく、Rustのtoolkitのcrateで組み込む。Qt、WinUI、AppKitのAPIはC++、WinRT、Objective-Cで、このFFIが扱わないもの (コールバック、イベントループの持ち主、スレッドに縛られた物) が要るためである
- 範囲: `extern "C"`の宣言、型の対応、効果と中断の分類、長く走る呼び出し、データの配置、Cのハンドル、拡張、GUI
- 範囲の外: 生の要素の配列の物体の形と、ネイティブのコードでの展開 ([ネイティブ化の設計](native.md) の「生の要素の配列」)
- 安全: `extern "C"`の宣言はstdの行と同じく信頼する。宣言が境目で、処理系はCの側を確かめない。次元を誤った宣言や呼び出しはメモリを壊す。宣言する側が守る約束は[unsafeの機能](../spec/unsafe.md)の「宣言する側の約束」にある

## 確定した設計判断

| # | 領域 | 決定 |
|---|---|---|
| 1 | 宣言の場所 | `unsafe`の許しを持つパッケージ (根のパッケージ、根が`unsafe = true`で許した依存、`std`、TLSをemlで書いた後は組み込みのパッケージ`tls`) のモジュールに`extern "C"`を書ける。利用者のモジュールのexternを拒むE1033は、ABIも属性もない素の`extern`だけに狭める |
| 2 | 属性 | ABI の文字列と名前の間に `pure`、`blocking`、`symbol "<C の名前>"` を書ける。どれも文脈で決まる語で、識別子を奪わない |
| 3 | 整数の幅 | C の整数の幅は `Int as int` のように型の後に書く。C の型の名前は `int`、`int32_t`、`int64_t`、`size_t` の4つで、`long` は入れない。ただの `Int` は `int64_t` である |
| 4 | ライブラリ | `link on linux "openblas"`、`link on macos framework "Accelerate"`のようにOSごとに書く。Cの記号の名前空間はプログラムに1つで、記号はプログラムのすべての`link`を初めて現れた順に並べたものから探す。CLIの`--link KEY=VALUE`は、`link`に書いた文字列がKEYのitemを、プログラム全体でVALUEに替える。`link toolchain`のitemはこの並びに入らず、`--link`も効かない (「ツールチェーンのCのライブラリ」) |
| 5 | 配列と文字列 | 配列、`String`、`Bytes` は本体の先頭のポインタだけを渡し、長さは利用者が明示した `Int` の引数で、幅を選んで渡す |
| 6 | `Lin` の引数 | `MutUnboxedArray` とハンドルは借りて渡し、結果の組 `(R, Lin の引数を順に)` で返す。C の行は引数を消費しない |
| 7 | ハンドル | C のハンドルは `extern "C" data … drop "<C の関数>"` で宣言する。NULL を返した C の関数は、呼んだ後に `Panic` を上げ、物体を作らない |
| 8 | 扱わないもの | コールバック、Cの構造体、可変長の引数、スカラーを指すポインタの専用の構文、32ビットの要素の配列、`Bool`とenum (`Int`で渡す)、emlの物体の配列、NULで終わる文字列は扱わない。これを超えるものは、今と同じくRustで書いたstdのexternの行にする。コールバック、Cの構造体、NULで終わる文字列を後で足す形は、下の「低い層の機能」にある |
| 9 | 効果 | C の呼び出しは `pure` でなければ `<IO>` を持つ。範囲を確かめる引数かハンドルの結果を持つ行は `<Panic>` を持ち、中断を始めうる行 (`faults`) になる。`MutUnboxedArray` を貸す行は書き込む行 (`writes`) で、使われなくても消さない |
| 10 | 長く走る呼び出し | `blocking` は型に `<IO, Async>` を要し、ブロックする呼び出しのプールへの受け付けと待ちと取り出しに下ろす |
| 11 | Cの関数の呼び出し | ネイティブのコードは`eml_native::bridge::c_signature`の署名でCの関数を直に呼ぶ。`blocking`の仕事は、`eml_native`がCの型の並びごとに作る橋渡しの関数をプールのスレッドから呼ぶ。実行系は読み込みの前につないだ`Linked`の値を受け取る。libffiは使わない ([ネイティブの実行系](../spec/native.md)の「Cの関数の呼び出し」) |
| 12 | 拡張 | GUIは、Qt 6 (Linux)、Windows App SDK 2のWinUI 3 (Windows 11)、AppKit (macOS) を包むRustのtoolkitのcrate `eml_gui`である。ウィジェットはtoolkitのもので、`Send`でなく、メインのworkerの上でだけ触れる。toolkitの行は普通のexternの表の行で、腕は`eml_runtime`の`gui.rs`にあり、cfgのfeatureで切り替える。`std.Tls`の腕も、TLSをemlで書くまでは同じ形である |
| 13 | GUIのスレッド | toolkitのイベントループは、runの間ずっと、メインのworkerの1回の`Park::wait`の中で回る ([マルチコア対応の設計](multicore.md)の「スレッドとworker」)。開くのはゲートのセルを通した2段で、toolkitの呼び出しはどれもネイティブのループの中で動く。ループは`Pending::io()` (epollかkqueueのfd) を通してメインのworkerのI/Oのdriverでも待つ。源がない所 (Windows) では、操作が保留の間は1回の待ちを10 msまでにする。ループは時計もデッドロックの判定も受け持たない。GUIを求めるか開いている間は判定を控え、worker 0はイベントごとでなくGUIの期間ごとに1回起きる。`eml_io`はどのtoolkitも参照しない。GUIのタスクとその子はそのスレッドから動かず、エフェクトを持つ仕事は`Async.start_off_main`でその外へ出す |

## `extern "C"` の宣言

```haskell
link on linux "openblas"
link on macos framework "Accelerate"
link on windows "mkl_rt"

pub extern "C" pure symbol "cblas_dgemm" dgemm
  : Int as int -> Int as int -> Int as int -> Int as int -> Int as int -> Int as int
    -> Float -> UnboxedArray Float -> Int as int -> UnboxedArray Float -> Int as int
    -> Float -> MutUnboxedArray Float -> Int as int -> <Panic> (Unit, MutUnboxedArray Float)

pub extern "C" data Solver drop "solver_free"

matmul : Int -> UnboxedArray Float -> UnboxedArray Float -> <Panic> UnboxedArray Float
matmul n a b =
  let ((), c) = dgemm 101 111 111 n n n 1.0 a n b n 0.0 (MutUnboxedArray.make (n * n) 0.0) n
  MutUnboxedArray.freeze c
```

- 構文と検査は[unsafeの機能](../spec/unsafe.md)の「`extern "C"`」と[文法](../spec/grammar.md)の「文法上の補足」にある
- 属性の語、`link`、`on`、`framework` はキーワードにせず、その位置でだけ字面で見分ける。`as` は今あるキーワードで、`extern "C"` の署名の中でだけ前の原子の型に結びつく。`->`、`,`、row より強く結びつくので、`-> <IO, Panic> Int as int` と `-> <IO> (Int as int, MutUnboxedArray Float)` は曖昧でない
- `int` は、処理系が対応する OS のどれでも 32 ビットなので `int32_t` と同じに扱う。`long` は Win64 では 32 ビットで、ほかの OS では 64 ビットなので入れない
- 利用者の `extern "C"` は処理系の表の行を持たないので、引数に「預かる」印を書けない。型変数も書けない (E2022)。C の側の型は eml の型から1つに決まらなければならず、`UnboxedArray a` の `a` が決まらなければ `const double*` か `const int64_t*` かが決まらないためである
- translateは、各Cの関数とハンドルの型に、宣言したモジュールの`link`の並びを写す。そのため`eml_extern`はモジュールを知らずに済む。記号は、プログラムのすべての写しを初めて現れた順に合わせた並びから探す。システムのリンカは1つの記号を2つのライブラリに結べないので、`eml run`もリンカと同じ1つの名前空間で探す。探す順と名前の飾りは[ネイティブの実行系](../spec/native.md)の「ライブラリと記号」にある
- `--link KEY=VALUE`は`run`と`repl`で使え、同じプログラムを別のBLASで動かすためにある。KEYは`link`のitemに書いた文字列で、プログラム全体で効く。モジュールごとに替える形は、CLIからモジュールを指す手がないので採らない。規則は[ネイティブの実行系](../spec/native.md)の「`--link`」にある
- ライブラリか記号が見つからないことは機械の事実で、ソースの診断ではない。`eml run` と REPL は固定の文言の `link error:` を出し、診断の番号も `CompileError` も使わない。`eml check` はつながない。使われない C の宣言もつながない
- `eml build`は、`link`のitemを`-l`と`-framework`などのリンカの引数にして渡す ([ビルド](../spec/build.md)の「利用者のライブラリ」)

## 型の対応

- 表は[unsafeの機能](../spec/unsafe.md)の「型の対応」にある。Cの型はemlの型と`as`の幅だけから決まるので、信頼の境目を利用者が読む宣言に書ける
- `Int as int`、`int32_t`、`size_t` の引数は、呼ぶ前に範囲を確かめ、外れれば `Panic` を上げる。黙って切り詰める形は、寸法の誤りを C の側のメモリの誤りにするので採らない。結果の範囲は確かめない
- 変えない配列、`String`、`Bytes` は、借りた本体の先頭のポインタだけを渡す。`(ptr, len)` の対で渡す形は、長さが `int64_t` に固定され、多くの C の API に合わないので採らない。ポインタを運ぶ型はどれも「ポインタだけ、長さは明示」にそろえる。`strlen` のような API も、利用者が終端を明示すれば呼べる
- `MutUnboxedArray`とハンドルの引数は借りて、結果の組で返す。Cが書いた配列は呼び手の配列そのものである。stdの書く行のように配列を消費して返す形は、1つの結果の語で複数の配列を返せないので採らない。複数の結果を持つexternは、2つのIR、Perceus、コード生成にまたがる変更になる
- スカラーを指すポインタ (LAPACK の `int* info` など) の専用の構文は作らない。ILP64 の Fortran の LAPACK は、入力のスカラーを長さ1の `UnboxedArray Int` で、`info` と `ipiv` を `MutUnboxedArray Int` で渡して呼ぶ。スカラーごとに小さな確保が1回要るが、O(n^3) の LAPACK の仕事に比べて小さい
- ハンドルを返す C の関数が NULL を返すと `Panic` を上げ、物体を作らない。null のハンドルを値にする形と `Option` のハンドルを返す形は、危ないか重いので採らない
- Cは`Bytes`を返したり埋めたりしない。Cが作ったバイト列は、Cを呼んで結果から`alloc_bytes`するRustのexternの行で入れる。Cに一意な`Bytes`の空きを埋めさせる形は、`read_into`と同じ下地で後に足す ([ロードマップ](roadmap.md)の「実行系」)
- `String` と `Bytes` は NUL を置かないので、利用者の `extern "C"` は NUL で終わる文字列を渡さない。NUL で終わる `const char*` が要る C の API は、Rust で書いた std の extern の行の中で `CString` のように写して渡す

## 効果と中断の分類

- extern の行は3つの独立した事実を持つ ([LIR](../spec/lir.md) の「extern の行」)。`purity` は呼び出しが何を上げうるか、`faults` は失敗して中断を始めうるか、`writes` は借りた引数の中身を書き換えるかである
- C の行の `purity` は、`pure` で `faults` でなければ `Pure`、`pure` で `faults` なら `Panics`、`pure` でなければ `Effectful` である。`faults` は、範囲を確かめる引数かハンドルの結果を持つときに立つ。`writes` は `MutUnboxedArray` の引数を持つときに立つ。std の行の `faults` は `purity` が `Pure` でないことと同じで、`writes` はいつも立たない
- 巻き戻しの地点と evidence passing の under の形は、どちらも「中断を始めうるか」で決まるので、同じ `faults` で決める。そのため、`IO` を持つが範囲を確かめない C の呼び出しは巻き戻しの地点にならない
- 使われない呼び出しを消してよいのは、`Pure` で `writes` でなく、`Lin` の引数をすべて借りる行である。`writes` がないと、結果の `Unit` を捨てた `pure` の `dgemm` が書き込みごと消える。C の結果を束ねた変数が、組を開いた後で使われなくなるためである。書く行を `Effectful` にする形は、「メモリを書く」と「IO を上げうる」を混ぜ、fault の振り分けや後のコード生成が読み違えるので採らない
- IR は C の書き込みを行にだけ持ち、データの依存として持たない。extern の文を消す、まとめる、複製する、並べ替えるパスは、`writes` の行を、借りた `MutUnboxedArray` の引数それぞれへの書き込みとして扱う ([LIR](../spec/lir.md) の「縮約」)。処理系は C の呼び出しを複製も並べ替えもしない
- 新しいエフェクトは作らない。`pure` と `IO` の区別より多くを表さないためである

## 長く走る呼び出し

- 属性のない `extern "C"` の呼び出しは、タスクの worker のスレッドの上でその場で動き、終わるまで worker を持ち続ける。BLAS のように CPU で計算する呼び出しは、`blocking` にしない
- `blocking` の行は型に `<IO, Async>` を要する。行が違えば E2023 になる。この行の呼び出しは、translate が4つの文に下ろす。`submit` が C の関数を包んだ仕事をプールに載せて記録の番号を返し、`std.Async.io_wait` が完了まで待ち、`unpack` が待ちの結果を開き、`take` が結果を取り出す。待つ間、ほかのタスクが同じ worker で動く。下ろし方と命令は [ネイティブの実行系](../spec/native.md) の「`blocking` の呼び出し」にある
- プールのスレッドは、emlの`Ctx`にもRCにも触れず、ヒープで確保もしない。仕事のclosureが持つのは、`CCall`と`u64`のslotと、小さい引数の写しと、大きい引数のページの留めで、橋渡しの関数を呼び、答えを入れるRustの箱を返す。橋渡しの関数は`Ctx`もヒープの配置も参照しない ([ネイティブの実行系](../spec/native.md)の「橋渡しの関数」)
  - 仕事の記録は、ヒープの語を持たない。引数の物体は、受け付けから取り出しまで生きた変数のままで、待つタスクの継続が数えた参照を持つ。エンジンがその継続を`decref`で放すのは、完了の後の取り出しだけである。静止は仕事を見捨てうる。見捨てるのは止まったrunと`exit`のrunで、継続をヒープに触れずに落とし、そのヒープを回復するか、まるごと落とす。うまく終わったrunは待つタスクを残さないので、仕事を見捨てない。空けることとヒープを落とすことはペイロードに書かない。貸した大きい引数のページは留めてあるので、Cが戻るまで返らない ([ネイティブの実行系](../spec/native.md)の「`blocking`の呼び出し」)
  - 受け付けの行はCの引数をすべて借り、記録の番号を返す。取り出しの行が、`Lin`の引数を結果の組で返す。その場で動く呼び出しと同じ、`Lin`の引数を借りて組で返す規則である
  - 受け付けの行の`faults`は範囲を確かめる引数があるときに立ち、取り出しの行の`faults`はいつも立つ
  - 完了は`Done::Job`で、仕事の答えは箱に入れたRustの値として届く。emlの物体は、取り出しが持ち主のworkerの上で作る ([スケジューラ](../spec/scheduler.md)の「プールの仕事」)
  - 完了は仕事を受け付けたdriverの完了の列を通して届く。プールの列のmutex、受け箱のmutex、登録表のlockが、プールの書き込みと持ち主の読みの順を決める ([非同期の設計](async.md)の「ブロックする呼び出しのプール」)
  - `blocking`の呼び出しは、大きい物体のページ (128語を超える物体) にある配列と文字列の引数を、ページを留めて受け取る。小さい引数は写しを受け取り、取り出しが書き換えうる配列の写しを書き戻す。写すのは引数ごとに128語までである。プールのスレッドが届くヒープの記憶は、Cの呼び出しの中の貸した範囲だけである ([オブジェクトモデル](../spec/object-model.md)の「`unsafe`の核」のT16と「ページの留め」)
- プールは driver ごとに 32 本で、`blocking` の呼び出しが同時に使えるのは 24 本までである。残りはファイルの仕事のために空けておく。超えた呼び出しは driver の中の列で順に待つ
- runを止める終わり (`exit`、Ctrl-C、致命的な誤りなど) は、driverを静止させる。静止は`blocking`の仕事をrunごとに1つの1秒の予算まで待ち、残りを見捨てる。見捨ててもヒープには触れず、貸した大きい引数のページは留めてあるので、ヒープを放してもCが戻るまで返らない。runはいつもどおり回復して`exit`の終了コードを返す。スコープの失敗による取り消しはrunを止めず、予算は効かない。取り消した呼び出しの完了を待つ ([I/O](../spec/io.md)の「時計とdriver」)
- std の今の同期の行 (`FileIn`、`Stdin`、`Proc` など) には `blocking` を付けない。非同期のファイルとパイプは I/O の driver の上の `std.Stream` と `std.Exec` で書く ([標準ライブラリ](../spec/stdlib.md) の「`std.Stream`」と「`std.Exec`」)
- BLAS のスレッドのプールには仕組みを足さず、助言だけを書く。eml は環境変数を設定しない。環境変数はライブラリを読み込む前に要り、`eml run` はプロセスの環境を持たないためである。複数の eml の worker を使うプログラムは、始めに同じ FFI で `openblas_set_num_threads(1)` か `mkl_set_num_threads(1)` を呼ぶ。Accelerate は GCD を使い、設定のインターフェースがないので触らない

## データの配置

- データの配置は eml 独自のものを保ち、C との間は境目で変換する。`repr(C)` の data、1語より小さいフィールド、宣言の順のフィールド、C の形の構造体の型は作らない
- C との受け渡しは Repr で型を決めた 64 ビットの語のスカラー、文字列、バイト列、生の要素の配列、`Foreign` で行う。長さの語の後に連続した中身を置く物体 (`String`、`Bytes`、生の要素の配列) は、中身の先頭をそのまま渡せる
- `eml_heap`は本体へのポインタを、検証したaccessor (`Heap::unboxed_ptr`、`Heap::unboxed_ptr_mut`、`Heap::text_payload`) でだけ出す。Cにポインタを貸している間の約束は信頼の行T16である。ヒープのポインタを貸すのは、同期の呼び出しと、大きい物体のページにある引数を留めて貸す`blocking`の呼び出しである ([オブジェクトモデル](../spec/object-model.md)の「`unsafe` の核」)
- Cranelift にとって今の配置は障害にならない。オフセットは配置ごとに決まった定数で、生の葉はそのまま `i64` か `f64` になる。C と食い違うヘッダ、参照を前に寄せるフィールドの順、1語のフィールド、一様な位置のタグ付きの `Int` と箱の `Float`、構造体にメモリの形がないことは、どれも配置を型の具体化から独立させるためのものである
- `Array a` の物体の形は要素の型によらない。要素の型で形を変える `Array a` は、一様なコードのすべての読み書きに種類の確かめが要るので採らない。要素を生で並べる配列は、別の型 `UnboxedArray a` と別の種類 `Raw` にしてある ([標準ライブラリ](../spec/stdlib.md) の「`std.UnboxedArray`」、[オブジェクトモデル](../spec/object-model.md) の「配列」)。一様な位置の箱がネイティブでホットパスに目立つときに見直す

## C のハンドル

- `extern "C" data`の型の値は、`eml_runtime::rows::handle`の`Foreign`の包み`CHandle`で、`Lin`である。`CHandle`は、Cのポインタと型のdtor (`drop`に書いたCの関数) を持つ`HandleCell`への共有の参照 (`Arc`) を持ち、dtorは最後の参照が消えたときに1回走る ([ネイティブの実行系](../spec/native.md)の「C の関数の呼び出し」)。`CHandle`を`eml_heap`に置かないのは、検証の核にCの後始末を持たせないためである。ほかの`Foreign`と同じく回収できない
- 中身のポインタは null にならない。NULL を返した C の関数は、物体を作らずに `Panic` を上げるためである
- ヒープの外の物体や、動かない物体の型 (OCaml の Bigarray) は作らない。借りたポインタは呼び出しの間だけ有効で、それで足りるためである。呼び出しより長く生きるポインタが要るとき (mmap、C が持つ buffer、共有メモリ) か、2^32 語を超える大きさが要るときに見直す。そのときは新しい中身の種類でなく、`CHandle` のような `Foreign` の包みにする。物体を動かす仕組みを入れるときは、FFI の呼び出しの間の固定が要る

## 拡張

- CのAPIを持たないライブラリ (今は`std.Gui`) は、`eml_runtime`がcfgのfeatureを通して組み込むRustのcrateである。`std.Tls`も、TLSをemlで書くまでは同じ形である (「TLSとGUIをemlで書く形」)。`eml_runtime`の`gui.rs`が、toolkitの行の腕、GUIの`Park`、回収を持ち、ゲートのセルには`eml_runtime`の`Gate`の操作を通して触れる。featureを外した処理系もそのモジュールを持ち、`Ui`の型は値を持たず、`Gui.run`は種類`NotAvailable`のIOの失敗になる ([標準ライブラリ](../spec/stdlib.md)の「`std.Gui`」)
- 行は普通の`eml_extern`の表の行で、Repr、Kind、純粋さ、借用、`Extern`の場合をそれぞれ持つ。そのため、型検査、LIR、コード生成のABI、表とstdを結ぶテストは変わらない
- `eml_runtime`のfeature `gui`は、stubのbackendだけを持つ`eml_gui`を足し、`gui-native`はネイティブのbackendを足す。`eml_cli`は`gui`を既定のfeatureに入れ、`gui-native`は入れないので、既定のビルドはどのtoolkitの開発用のファイルも要らない ([コンパイラの構成](../implementation/architecture.md)の「外部 crate」)
- `eml_heap`に`Plugin`のtraitは置かない。実行系をemlに移した後は、CのAPIを持つライブラリは、パッケージ`std`の外のemlのパッケージとして、上の「低い層の機能」で包む。ツールチェーン自身が配るCのコードは、下の「ツールチェーンのCのライブラリ」に入れる
- AOTがリンクする実行系の静的ライブラリは、選び方の規則が決める1つの変種だけである。`gui`の軸はビルドのプロファイルが決める。`tls`の軸は、プログラムが名前が`std.Tls.`で始まるexternの行を(直接か`std.Http`を通して)呼ぶかが決め、TLSをemlで書いた後は`tls`の軸はない。プラグインは自分のコードを`gui`のプロファイルの変種に足すか、新しいプロファイルになり、後から足すライブラリにはならない([ネイティブ化の設計](native.md)の「AOT と配布」)。ツールチェーンのCのライブラリはプラグインではない。実行系のコードを持たず、`Ctx`にもヒープにも触れず、実行系のライブラリの隣にリンクする (「ツールチェーンのCのライブラリ」)

## GUI

```haskell
import std.Async (Async)
import std.Async
import std.Gui (Gui(..), Track(..), Align(..), Cell(..))
import std.Gui

data Msg =
  | Inc
  | Dec
  | Quit

counter : Unit -> <Gui Msg, IO, Panic, Async> Unit
counter () =
  use _ <- Gui.window "Counter" Quit
  use Gui.grid [Fr 1, Fr 1] []
  let shown = Gui.cell { Gui.default_cell | col_span = 2 } (fn () -> Gui.label "0")
  let _ = Gui.button "-" Dec
  let _ = Gui.button "+" Inc
  let loop n =
    match Gui.wait () with
      | Inc ->
        Gui.text shown (show (n + 1))
        loop (n + 1)
      | Dec ->
        Gui.text shown (show (n - 1))
        loop (n - 1)
      | Quit -> println "final \{show n}"
  loop 0

main : Unit -> <IO, Panic, Async> Unit
main () = Gui.run counter
```

- toolkitはRustのcrate `crates/eml_gui`である。ウィジェットはOSのtoolkitのもので、LinuxではQt 6、Windows 11ではWindows App SDK 2のWinUI 3、macOS 26ではAppKitを使う。汎用の層 (`Toolkit`、Taffyの配置、`EventQueue`) が、backendごとに実装する2つのtrait `Widgets`と`EventLoop`の上にある。呼び分けは動的で、stubとネイティブのbackendが1つのバイナリに同居する ([コンパイラの構成](../implementation/architecture.md)の「`eml_gui`の内部」)
- ウィジェットは、3つのtoolkitに共通のものだけにする。新しいウィジェットは、3つのtoolkitのどれにも同じ性質とイベントを持つネイティブのクラスがあり、振る舞いを真似なくてよいものに限る。足すときは、`Kind`、stub、3つのbackend、`std/Gui.em`、UIテストを一度に変える。そうでないものは、emlで組み合わせて書くか、待つ
- 配置は、TaffyがRustの中で置くgridで、置き方は自動だけである。葉の大きさはtoolkitが測る。数値はすべて論理pxで、座標、大きさ、DPIの値はemlに渡らない ([標準ライブラリ](../spec/stdlib.md)の「`std.Gui`」)
- APIはエフェクトを使う。プログラムはhandler `Gui.run`の下で直接の形でUIを1回だけ組み、ハンドルを通してウィジェットを変え、`Gui.wait`でメッセージを取り出す。メッセージはウィジェットを作るときに結び付けるので、プログラムはハンドルを比べない。handlerの節はどれも`k`をちょうど1回再開するので、1回だけ再開するdeep handlerに合う。差分は取らない。宣言的な層は、この原始的な操作の上に載せられる ([ロードマップ](roadmap.md)の「GUI」)
- externの行は原始的な操作ごとに1つで、命令の列 (command buffer) は置かない。ウィジェットの木、配置、イベントの列はRustにあり、emlはidと、idからhandlerへの表を持つ。性質の書き換えはその場で効き、`wait`が自然なflushの地点になる。1つのイベントで境目を越えるのは`Int`と多くても1つの`String`だけで、送ったメッセージは`std.Chan`を通る
- GUIはプロセスのメインスレッド、つまりメインのworker ([マルチコア対応の設計](multicore.md)の「スレッドとworker」) で動く。`Gui.run`は`Async.run_on_main`でアプリケーションを固定したタスクにする。固定したタスクが始めるタスクも固定するので、エフェクトを持つ裏の仕事は`Async.start_off_main`か`Async.spawn_off_main`で、純粋な仕事は`compute`でメインのworkerの外へ出す。結果は`Gui.post`でGUIのタスクへ送る
- プロセスに置くイベントループは1つで、runの間ずっと、メインのworkerの1回の`Park::wait`の中で回る ([ネイティブの実行系](../spec/native.md)の「GUIのPark」)。WinUIは自分でポンプ (`Application::Start`) を持ち、XAMLのものをその中でしか作らない。そのため、ループはイベントごとに戻れず、ループが始まる前にはtoolkitに触れられない。そこで開くのを2段にする。タスクはゲートで待ち、`Park`がbackendを作ってループに入り、ループの最初の段がゲートに知らせ、タスクはループの中からウィンドウを組む。どのbackendも同じ形を使う
- toolkitのコールバックは列に積むだけである。ループは`Pending::run`を呼び、それは動ける固定したタスクがなくなるまで動かす。モーダルなループの規則は次のとおりである。`Park`の中で入ったモーダルなループの間は、ループの源が`step`を呼び続けるのでemlが動き続ける。externから入ったモーダルなループは、externが戻るまでemlを止める。割り込みは、書く側がすべてのworkerの止める語にビットを立て、監視のスレッドがすべてのworkerを起こすので、wakerを通してイベントループで待つメインのworkerにも届く
- `Ui`が開いていれば、OSの終了の操作はウィンドウごとの閉じる要求になり、開いていなければrunの割り込みになる。ループは自分では終わらない
- CIは、すべてのテストを、画面を開かないstubのbackendに筋書きのイベントを与えて流す。`gui-native`のジョブはネイティブのbackendを組んでつなぐが、CIは画面を持たないので動かさない。画面はOSごとに手で確かめる ([テスト戦略](../implementation/testing.md)の「GUIの手での確認」)
- REPLのGUIは`python -m asyncio`の形にする。メインスレッドが`Seat::Separate`のマシンとtoolkitの`Park`を持ち、行の編集器は別のスレッドで動いて入力を1つずつ渡し、出力はrustylineの`ExternalPrinter`を通す。先に要るものは2つある。固定したタスクの閉包から届く根の物体と、runとrunの間に動くマシンの`Park`である ([ロードマップ](roadmap.md)の「REPL」)

## 低い層の機能

TLS、GUI、実行系の核をemlで書くための機能である。層と`Unsafe`の規則と基準は[セルフホストの設計](selfhost.md)の「層とFFIの規則」に、入れる順は[ロードマップ](roadmap.md)の「段の列」にある。

- 信頼の形: `std.Unsafe`は、操作を持たない`extern`のエフェクト`Unsafe`と、`trust : (once Unit -> <Unsafe | e> a) -> <e> a`を宣言する。`Unsafe`は処理できないラベルで、`handle`で名指せず、rowが`Unsafe`を失うのは`trust`の結果の型だけである。`trust`は中身の動的な範囲の基本操作の約束を負うので、その約束は、rowが許すどの道 (戻らない、遅れて再開する、何度も再開する) でも成り立たなければならない。stdの`trust`の中身の行はyieldしない。translateは`trust f`を`f ()`に置き換える
- 値: `Ptr t`と`CFn sig`は`Int`のReprを持つ`Unr`のexternの型である。`null`、`offset`、`diff`、比べ、`to_int`、`of_int`、`cast`は安全で、`CFn`を呼ぶことと、スカラーの`peek`と`poke`は`Unsafe`である。`char`、`long`、`wchar_t`は受けない
- `ByteBuf`: `Bytes`の物体の形の上の、`Lin`の伸びるバイトの列である。`push`、`put_u8`から`put_u64_le`まで、範囲を確かめる`patch`、O(1)の`freeze`を持つ。`fill`は確保した空きをCに貸して、返した数だけを確定し、`Unsafe`である。返した数が貸した空きを超えれば、決まった文で止まる
- 幅と`errno`: 型の対応に`int8_t`から`uint64_t`までと`Float as float`を足す。8ビットと16ビットの引数は呼ぶ側が広げ、コールバックは受けた狭い引数を自分で広げる。属性`errno` (Windowsでは`lasterror`) は、呼び出しの直前に値を消し、呼び出しの直後の最初の操作で読み、結果の組に足す
- 配置、静的な変数、`CBox`、貸し: `extern "C" struct`でCの配置を宣言し、`CBox`がCのメモリの中の構造体を持つ。`extern "C" static`でデータの記号を読む。貸す閉包は`once`の矢印で、行は閉じていて{IO, Panic, Unsafe}に含まれる。`blocking`の行は`CBox`を受け、`Ptr`、`CFn`、`calls_back`を断る。`blocking`の行から呼んだCが届いてよいのは、引数と、ハンドルとして渡したCの物体と、Cが持つメモリだけである。止まったrunは呼び出しを見捨ててほかの`CBox`をすべて放すので、引数の`CBox`はほかの`CBox`の中を指してはならない。呼び出しに要るものは1つの確保にまとめる。`std.Ffi`の`with_cstring` (途中のNULは`Panic`)、`of_cstring`、`with_utf16`、`of_utf16`、`with_temp`、`with_array`はemlで書く
- 値渡しの構造体: 対象のABIごとに、署名の全体を受ける分け方の関数を1つ持つ。Win64は大きさが1、2、4、8ならスカラー、ほかは写しへのポインタである。AAPCS64はHFAとHVAを浮動小数のスカラーに、16バイト以下を整数のスカラーに分け、残りのレジスタに入らない構造体は全体をスタックに置く。SysV x86_64のMEMORYの種類と入らない構造体は、スタックに値で置き、それにはコード生成器の基本操作が要る。最初の使い手 (Appleのarm64のAppKit、Win64のWinUI) はそれを要らない
- コールバックと根: `extern "C" export`は、トップレベルの関数とCのABIのトランポリンを定義する。Cの行の属性`calls_back`は、呼び出しの間だけworkerの窓を開ける。トランポリンは、入れ子のエントリ (`Ctx`の欄を保存して戻し、窓を閉じ、forkを封じる) でemlに入り、窓が開いていない、輪が空でない、yieldの途中のときは、どのビルドでも決まった文で止まる。コールバックの中の`Panic`、IOの失敗、`exit`は窓の記録に入り、Cが戻った後に呼んだ所で起こし直す。`Root a`は、runごとの自分の表を持つ`Lin`のハンドルで、古い語、ほかのworkerの語、空の語を`Panic`にする。貸す窓の中で入れ子のemlが動いても、貸した物体はC呼び出しの下で止まったフレームが持つ参照で生き続ける ([オブジェクトモデル](../spec/object-model.md)の「`unsafe`の核」のT16は、コールバックを入れるときに書き直す)
- 裸の関数: `extern "C" bare`は`Ctx`を持たない関数で、スカラーのReprだけを扱い、確保、RC、安全点、raiseを持たず、行は{IO, Unsafe}に含まれ、桁あふれはtrapになる。`Ptr`の上の順序付きのatomic、`fence`、`spin_hint`、`trap`を持つ。`Notifier`は作るときに確保する固定の大きさのロックフリーの輪と`Doorbell`で、`post`はどのスレッドからも、シグナルのハンドラからも呼べ、輪が満ちていれば偽を返す
- ホストのループ: Parkがネイティブのループのエントリを入れ子のエントリで呼び、ネイティブのループは`calls_back`のCの呼び出しである。ホストの文脈ではforkを封じ、タスクの行がスケジューラに届く1つの通り道が断る。`Async.pump`は今の`step`で、`Async.idle`は既定の待ちである。コールバックが毒を持つと、実行系は自分で`stop`を呼んでループを終える。スケジューラの核に入るのは今の`Pending`のメソッドとwakerだけなので、`eml_steps`の証明は変わらない

## ツールチェーンのCのライブラリ

ツールチェーンが配るCのコード (libcryptoを含むTLSのshim、Qtのshim) は、ツールチェーンが前もって組む。パッケージはCのソースを持たず、ビルドのスクリプトも動かさない。

- 配置: 1つのスクリプトが、各ライブラリを対象ごとに、実行系のライブラリの隣の`lib/eml/clib/<name>/`へ組む ([配布とGUIの前提](../implementation/distribution.md)の「配布物の配置」)。ディレクトリには、manifest、スタティックの形、共有の形、通知のファイルがある。manifestには、対象、ライブラリの名前、exportする名前の接頭辞、ヘッダのダイジェスト、上流のソースの版とダイジェスト、2つのファイル、リンクするシステムのライブラリを書く。ディレクトリは実行系のディレクトリと同じ方法で探し、自分だけの上書きを持たない。manifestは実行系のmanifestの規則で読む ([ビルド](../spec/build.md)の「manifest」)
- 名指し: `link toolchain "<name>"`のitemがライブラリを名指す。これを書けるのは、組み込みのパッケージと、`toolchain`が挙げるパッケージだけである。`--link`はこれに効かない
- 使い方: `eml run`とREPLは、共有ライブラリを絶対パスで開く。`eml build`は、スタティックの形とmanifestのシステムのライブラリをリンクし、コピーする通知にライブラリの通知を足す。ライブラリを開くかリンクするのは、それを名指す宣言をプログラムが残すときだけで、ほかの`link`のitemと同じ規則である。そのため、プログラムを動かすのにCのコンパイラは要らない
- 名前: ライブラリは自分の関数だけを、自分の接頭辞でexportする。接頭辞の付いた名前を宣言できるのはライブラリを名指すパッケージだけで、その名前はそのライブラリだけから解く。スタティックの形はアーカイブでなく1つの再配置可能なobjectで、その中で大域なのは接頭辞の付いた名前だけであり、objectとしてリンクする。そのため、exportする名前をほかで定義するとリンクの誤りになり、ほかの名前を定義してもライブラリには届かない。exportする名前は実行ファイルの動的なexportに入らず、objectはリンカへの指示を持たない。共有の形では、どの参照もライブラリの中で結び付き、未定義の名前はmanifestが挙げるシステムのライブラリのものだけである。どのobjectの形でも、ライブラリの外の定義が中の定義を黙って置き換えることはない。COFFでの形は[ロードマップ](roadmap.md)の`toolchain-clib`の裁定が決める
- 版: ライブラリは`Ctx`にもヒープにも触れず、実行系のABIに入らない。ライブラリは、ヘッダのダイジェストを含む名前を1つ定義する。`eml build`はその名前を参照するので、合わないライブラリはリンクに失敗する。`eml run`とREPLは、ライブラリを開くときに、ほかのどの名前よりも先にその名前を探す。なければ固定の文言で失敗し、初期化のコードのほかは、ライブラリの中の何も呼ばない。ライブラリの初期化のコードは、版の確かめが守るものに依らない。ビルドのスクリプトは、上流のソースを版とダイジェストで固定する。ライブラリの安全のための修正はツールチェーンのリリースになり、その前に組んだアプリは、組み直すまで古いライブラリを持ち続ける。アプリの隣にコピーする通知は、ライブラリの版を書く

## TLSとGUIをemlで書く形

- TLS: TLSとHTTPのクライアントは、`std`の外の組み込みのパッケージ`tls`と`http`にあり、`std.Net`は`std`に残る。`std`は、実行系とdriverが実装しなければならないものと純粋な基本を持ち、`std`の上にemlで書くプロトコルはパッケージにする。`tls`は`unsafe`の許しを持ち、能力は持たない。`http`はどちらも持たない。プロトコルの状態機械、鍵の予定の組み立て、レコードの層、信頼できない入力 (DER、X.509、PEM) の解析は、安全なemlで書く。暗号の基本操作と秘密の比較は、aws-lcのlibcryptoから取る。libcryptoは、shimだけをexportするツールチェーンのCのライブラリに静的にリンクする (「ツールチェーンのCのライブラリ」)。emlはshimの関数だけを宣言するので、裏のライブラリはemlのコードを変えずに替えられる。Cのshimは信頼できない入力を解析せず、プロトコルの状態を持たない。受けるどのポインタにも長さが付いていて、shimは読み書きの前にそれを確かめる。バッファを埋める関数が返す数は、貸された空きを超えない。秘密 (トラフィックの秘密、HKDFの出力、ECDHEの結果) はCのメモリにだけ置き、emlは不透明なハンドル`Secret`だけを持つ。`Secret`のdtorが秘密を消す。dtorは、ハンドルを作った呼び出しが戻った後なら、どのスレッドでいつ走ってもよい。どのshimの関数も、秘密のバイトをemlに渡さない。Cが埋める公開のバイト列は`ByteBuf.fill`で受ける。macOSとWindowsでは、サーバーの証明書をOSの検証器 (SecTrust、crypt32の証明書のチェーンのエンジン) が確かめる。1つの同期の関数が、チェーン、サーバーの名前、ほかの入力を、Cが持つ仕事の物体に写す。2つ目の関数は`blocking`で呼ばれ、その仕事からOSの構造体をCの中で組み、コードを返す。shimの`blocking`の関数は、Cが持つ物体のハンドルだけを受け、そのどれも`Secret`でないので、その行は`Unsafe`を持たない。Linuxでは、根はOSの根のファイルで、今と同じく探す。`SSL_CERT_FILE`か`SSL_CERT_DIR`があればそれだけを、なければ決まったパスを読み、根を作るたびに読み直す。解析できない根は飛ばし、根が1つも残らなければ接続は`NoRoots`で失敗する。チェーンは、webpkiをemlに移したものが確かめる。これはwebpkiの信頼しない鍵の一覧を持ち、今と同じく失効を確かめない。同じものが、どのOSでもテストのdriverの検証器になる。テストのdriverの相手は、同じaws-lcのビルドのlibsslの上にCで書いた終端器である。これはスタティックの形を持たないツールチェーンのCのライブラリで、テストのdriverだけが名指すので、組んだアプリには入らない。今の`std.Tls`はrustls-platform-verifierを使うので、macOSの`eml`はSecurity.frameworkとCoreFoundationをリンクする。`std.Tls`を使わないプログラムでも、`eml run`は起動で約1180万命令多くかかり、peak RSSは3〜5 MB増える (Apple M5のmacOSで、`/usr/bin/time -l`の`instructions retired`と最大の常駐メモリを測った。コミットの記録はない)。フレームワークを読み込むことが原因かは確かめていない。emlで書くときに、この起動の費用も扱う
- GUI: ウィジェットの木、gridの配置、イベントの受け箱、ホストの文脈はどのbackendにも共通で、emlで書く。Qt 6は手で書いたCのshim (ツールチェーンのCのライブラリ) を通し、AppKitは値渡しの構造体 (`NSRect`など) とコールバック (IMP) を使い、WinUI 3は裸の関数 (vtableの呼び出し) と、`.winmd`から呼び出しを生成する道具を使う

## 却下した案

- C の shim を作り、GUI を C の FFI のライブラリとして扱う案: この FFI が扱わないもの (構造体、イベントループのスレッドの上のコールバック、ループの所有、境目を越えるクロージャ) がすべて要る
- GUI を `eml_heap` の中に置く案: toolkit のコードが検証する crate に入る
- 既存のRustのGUIのframeworkのウィジェットと配置のcrateに依存する案: そのループは自分の非同期のruntimeで、プログラムの形はElmの形のコンポーネントで、backendをビルドごとに1つ選ぶ。どれも、実行系が持ち続けるウィジェットの木と、メインのworkerの`Park`であるループに合わない。stubとネイティブのbackendも1つのバイナリに同居させなければならない
- APIの土台を、作り直して差分を取る形 (Elm、Compose) にする案: キーで照らし合わせる仕組みが要る。原始的な操作の上の層としてなら作れる
- 操作されると戻るウィジェット (Concur) の案: 競わせるには何回も再開できる継続が要る
- パラメータのない`Gui`のエフェクトで、イベントがハンドルを運ぶ案: ハンドルは実行時の値でパターンにならないので、振り分けはハンドルを比べるガードか`if`の連なりになる。ガードのある腕は値を覆わないので、どの部品も扱ったことを網羅性の検査で確かめられず、メッセージの型も付かない
- Rustの受け箱を通してメッセージを送る案: メッセージの型が失われる
- emlとtoolkitの間に命令の列を置く案: 得るものなしに2つ目の表現ができる
- イベントごとに戻る`Park`に`Pending::has_work()`を足す案: 自分でポンプを持つWinUIではできず、イベントごとにworker 0を起こす
- runの始めからメインのworkerの全体を`Application::Start`の中で動かす案: GUIを使わないプログラムでもtoolkitを初期化する
- WinUIだけ命令の列で遅らせる案: 1つのbackendだけ、配置と測り方が違う
- `eml_heap`の`IoDriver`に`poll_fd`のメソッドを足す案: unixのための読み出しをVerusの検証の内側に置く。具体的なdriverは実行系が持つので、`eml_io`の`RealDriver::poll_fd`で足りる
- ヒープの外の配列 (OCaml の Bigarray の形): 物体の2つ目の世界ができる。見直す条件は上の「C のハンドル」にある
- 配列のview: 小さいviewが大きいbufferを生かし続け、物体の2つ目の形を作る ([ロードマップ](roadmap.md)の「実行系」の共有のO(1)の部分文字列の項目と同じ理由)
- Cの関数の呼び出しにlibffiを使う案: Cへの依存が増え、値をCの型に直す実装が2つになる
- `fn(ctx, argv: *const Word) -> Word` の形の橋渡し: `eml_clink` を `eml_heap` と `Ctx` に縛り、ヒープの配置を CLIF に写し、プールのスレッドに `Ctx` を求める
- linker の trait を `eml_extern` か新しい crate に置き、`RunConfig` に持たせる案: 葉の crate に lock と `unsafe` が入る。実装するのは `eml_clink` だけで、テストの linker もただの `Linked` の値で足りる
- つなぐ失敗に診断の番号を付ける案と、すべての宣言をつなぐ案: ライブラリがあるかは機械の事実で、ソースの診断ではない。すべてつなぐと、使わない記号が1つないだけでプログラムが動かなくなる
- `blocking`の呼び出しで、どの物体の引数もそのページを留めて貸す案: 見捨てた呼び出しの小さい引数ごとに64 KiBのページが残る。空けた小さいブロックは同じページの中で使い回されるので、安全が待つタスクの継続の参照だけに頼る
- 静止で`blocking`の仕事を見捨てない案 (マシンを使えなくするか、driverを落とすときに待つ): 戻らないCの呼び出しがあると、`exit`やCtrl-Cが止まるか、REPLのセッションが終わる
- `MutUnboxedArray` を貸す `pure` の行を `Effectful` にする案と、`Purity` に書き込みの変種を足す案: 前者は書き込みと `IO` を混ぜ、後者は2つの軸を1つの enum に混ぜる
- FFI のための新しいエフェクト: `pure` と `IO` の区別より多くを表さない
- egui、winit、wgpuの組: 部品がOSのものでなく、GPUに依存し、winitがループを持って外の源を受け付けない
- GUIのループを`IoDriver`の実装にする案: driverはどのworkerにもあって時計とI/Oの完了を受け持つが、GUIのループはメインのworkerだけのもので、時計とデッドロックの判定を受け持ってはならない
- 入力のフックでREPLのGUIを動かす案 (行の編集器が入力を待つ間にイベントループを回す): 上の「GUI」の`python -m asyncio`の形が代わりになる。フックでは、編集器が待つ間しかGUIが動かない
- Cの可変長の引数の関数を宣言する案: 対象ごとの渡し方が要り、型の対応で確かめられない。可変長の引数を受けるAPIは、固定の引数のCのshimか、固定の引数の別の関数で呼ぶ
- 利用者が書けるインラインのアセンブリと、言語の`thread_local`: アセンブリは対象ごとの確かめが要り、`thread_local`はどのobjectの形とJITにもTLSの再配置を要る。実行系のstubは閉じた一覧で、スレッドごとのスロットは1つで足りる
- 構文の`unsafe`のキーワードと、モジュールごとの許しだけで守る案 (Safe Haskellの形): 約束を負う場所が型に現れず、閉包とhandlerを通して約束が漏れる。`Unsafe`のエフェクトなら、rowが約束を運ぶ
- パッケージのビルドのスクリプトと、プログラムを動かすときにパッケージがコンパイルするCのソース: ビルドのときに任意のコードが動き、`eml run`にCのコンパイラが要る。宣言の形は後の項目である ([ロードマップ](roadmap.md)の「FFI と拡張」)
- 基本操作のライブラリにSymCryptを使う案: 上流はmacOS ARM64でテストを流さず、Ed25519を持たず、FIPSの検証は動的なモジュールだけを覆う。shimがあるので、選んだライブラリは後から替えられる
- Linuxで、根を実行系に同梱する案と、システムの`libcrypto.so`を検証器にする案: 同梱した根は、組んだどのアプリの中でも古いまま残る。システムのライブラリはglibcのほかの依存になり、信頼できないX.509をCで解析する

## 未決の論点と将来の拡張

- コールバック、Cの構造体、NULで終わる文字列、自分のスレッドを持つCのライブラリからの知らせ: 形は上の「低い層の機能」にある。可変長の引数は扱わない (下の「却下した案」)
- 32 ビットの要素とバイトの要素の生の配列: 既定は作らない。作るときは `Unboxed` と `MutUnboxed` の新しい instance にする。LP64 の LAPACK、LAPACKE の `ipiv`、`float` の buffer を渡す C の API が要るときに考える ([ロードマップ](roadmap.md) の「FFI と拡張」)
- macOSのhardened runtimeの下のJIT: 橋渡しのコードは`MAP_JIT`を使わずに置く。リリースの`eml`は、hardened runtimeと、2つのentitlement (署名のないコードを置くメモリを許す`allow-unsigned-executable-memory`と、ライブラリの検証を外す`disable-library-validation`) で署名する。Developer IDの署名の下でこれで足りるかは、まだ確かめていない ([配布とGUIの前提](../implementation/distribution.md)の「macOSの署名と公証」、[ロードマップ](roadmap.md)の「ネイティブ化」)
- `long`: 既定は入れない。OS で幅が違うためである。`long` で受ける API は、OS ごとに宣言を分けて `int` か `int64_t` で書く。OS によって幅を変える名前が要る用途が出たときに考える
- モーダルなループ: `Park`の中で入ったモーダルなループの間はemlが動き続け、externから入ったものはexternが戻るまでemlを止める。既定はこの止まりを受け入れる。externからしか入れないモーダルなループがtoolkitに要るときに考え直す
- イベントの中身: 1つのイベントが渡すのは`Int`と多くても1つの`String`である。どちらでもない中身が要るウィジェットが出たときに、emlとRustの境目を考え直す
- Windows でのビルドに `lld` を同梱するか: [ネイティブ化の設計](native.md) の「未決の論点と将来の拡張」にある
