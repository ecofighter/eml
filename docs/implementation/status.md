# 実装の現在地

位置づけ: 手引き。

この文書は、`.em`を書く人から見た今の言語の範囲 (実装したもの、まだないもの) と、既知の制限をまとめる。規則は`spec/`が定め、ここでは1行で挙げてリンクする。制限は、まだ作っていないことと遅いことを書き、直し方の見当があれば添える。いつ直すかは書かず、予定がある項目は[ロードマップ](../future/roadmap.md)を引く。`eml check`は検査だけを行い、`eml run`はネイティブのコードで実行し ([ネイティブの実行系](../spec/native.md))、`eml repl`はREPLを開く ([REPLの端末](../spec/repl.md))。`tests/ui/run/scripts/`の5本のスクリプト (`wc`、`grep`、`logstat`、`csv2jsonl`、`deploy`) は、今の言語で書いた実用のプログラムの例である。

## 今の言語の範囲

### 実装したもの

- 基本型: `Int`、`Float`、`Char`、`Byte`、`Bool`、`String`、`Unit`と、バイト列の型`Bytes` ([標準ライブラリ](../spec/stdlib.md)の「`std.Byte`」、[標準ライブラリ](../spec/stdlib.md)の「`std.Char`」、[標準ライブラリ](../spec/stdlib.md)の「`Bytes`」、[標準ライブラリ](../spec/stdlib.md)の「`Bytes` との変換」)。`Bool`はPreludeの`data Bool = False | True`で、キーワード`true` / `false`はない。単項の`!`はなく、関数`not`を使う
- ビット演算: Preludeのクラス`Bits` (`&&&`、`|||`、`^^^`、`complement`、`<<<`、`>>>`) と、`Int`と`Byte`のinstance ([宣言](../spec/declarations.md)の「Prelude のクラス」)
- タプルと射影`t.0`、型引数を持つ代数的データ型 (`data`)、`match`と入れ子のパターン、`Int`、`Byte`、`Char`、`String`のリテラルのパターン、orパターンと`as`パターン ([式](../spec/expressions.md)の「orパターンと`as`パターン」)、`match`の腕のガード ([式](../spec/expressions.md)の「ガード」)
- 名前付きのレコード ([直積型とレコード](../spec/records.md))。呼び出しの引数のラムダは、ほかの引数の後に型を検査する ([型とKind](../spec/types.md)の「引数のラムダを後で検査する」)
- Preludeの`List`、`Option`、`Result`、`Either`と、その`Eq`、`Ord`、`Show`のinstance、リストのリテラルとパターン、リストの関数の`std.List` ([宣言](../spec/declarations.md)の「Prelude のクラス」、[式](../spec/expressions.md)の「リスト」、[標準ライブラリ](../spec/stdlib.md)の「`List`」)
- 文字列: エスケープ、補間`\{式}`、複数行の文字列`"""`、raw文字列`r"…"` / `r#"…"#`と、文字列の関数の`String` ([字句](../spec/lexical.md)の「文字列」、[式](../spec/expressions.md)の「補間」、[標準ライブラリ](../spec/stdlib.md))
- コマンドリテラル: 空白で区切った引数、引用`'…'`、穴`\{e}` (`e : String`)、spreadの穴`\{..xs}`。値はPreludeの`Cmd`で、HIRがPreludeの関数の呼び出しに脱糖する ([式](../spec/expressions.md)の「コマンドリテラル」)
- トップレベルの関数 (シグネチャが必須)、複数の等式による定義、等式のガード ([宣言](../spec/declarations.md)の「シグネチャと等式」)、ローカルの`let`と`let ... in`、ローカルの再帰関数、`if`、再帰、ラムダとクロージャ、部分適用、型の明示`(e : T)` ([式](../spec/expressions.md)の「ローカル関数」)
- シグネチャの型変数と row 変数による多相
- 1回だけ呼べる関数の型`once a -> b`、`data`のrowの型引数、`data`のKindの宣言`data T : Lin` ([型とKind](../spec/types.md)、[宣言](../spec/declarations.md))
- fixity の宣言とユーザー定義の演算子、演算子のセクション、`use`
- `drop` キーワード
- エフェクトの宣言 (`never` / `once` / `multi`、型引数)、`handle` (deep)、`k`の呼び出しによる再開、`drop k`、パラメータ付きhandler (`handle ... from ... with`)、`ctl`の節と`fn`の節 ([式](../spec/expressions.md)の「handler」)
- 位置つきの`mask`: `Yield Int`を受けて`Yield String`を出すような、型を変換するhandlerを書ける ([エフェクトとhandler](../spec/effects.md)の「handler の意味」、[型とKind](../spec/types.md)の「推論」)
- `extern`の宣言と`eml_extern`の表。ユーザーは`IO`をhandleできず (`std.Prelude`の`try_io`だけがhandleする)、ABIのない`extern`を書けない (E1033) ([エフェクトとhandler](../spec/effects.md)の「組み込みの `IO`」、[エフェクトとhandler](../spec/effects.md)の「組み込みの `Panic`」)
- Cの関数の呼び出し: ユーザーのモジュールに`extern "C"`でCの関数と不透明なハンドルの型 (`extern "C" data T drop "f"`) を宣言して呼ぶ。ネイティブのコードは、`blocking`でない関数を直接呼び、`blocking`の関数をプールの仕事として呼ぶ ([unsafeの機能](../spec/unsafe.md)の「`extern "C"`」、[ネイティブの実行系](../spec/native.md)の「Cの関数の呼び出し」、[ネイティブの実行系](../spec/native.md)の「`blocking`の呼び出し」、[ネイティブの実行系](../spec/native.md)の「Cの関数の呼び出し」、[オブジェクトモデル](../spec/object-model.md)の「ページの留め」)
- IOの失敗と終了: `std.Prelude`の`try_io`、`fail_io`、`exit` ([標準ライブラリ](../spec/stdlib.md)の「`try_io`」、[標準ライブラリ](../spec/stdlib.md)の「`fail_io`」、[標準ライブラリ](../spec/stdlib.md)の「`exit`」)
- 標準ライブラリのツリー: 組み込みのパッケージ`core`と`std`として、リポジトリの`core/`と`std/`をバイナリに埋め込む。2つのPreludeはいつも読み込み、ほかのモジュールは`import std.Fs`のようにimportしたものだけを読み込む ([モジュールと名前解決](../spec/modules.md)の「標準ライブラリ」)
- stdのエフェクトと`Iter`: エフェクトのモジュール`Yield`、`Fail`、`State`と、`once`の継続で作る引いて使うジェネレータ`Iter` ([標準ライブラリ](../spec/stdlib.md)の「エフェクトのモジュール」、[標準ライブラリ](../spec/stdlib.md)の「`FileIn`」)
- 標準入出力とファイルのハンドル: 線形な型`Stdin`、`Stdout`、`Stderr`、`FileIn.FileIn`、`FileOut.FileOut` ([標準ライブラリ](../spec/stdlib.md)の「ハンドル」)
- 子のプロセス: `std.Proc`が、`Cmd`をシェルを介さずに起動する。演算子`.|`は`Cmd`をつないだパイプラインを作る ([標準ライブラリ](../spec/stdlib.md)の「`Proc`」)
- 非同期のファイルと子のプロセス: `std.Stream`が通常のファイルをdriverの上で読み書きし、`std.Exec`が子のプロセスを起動して待つ ([標準ライブラリ](../spec/stdlib.md)の「`std.Stream`」、[標準ライブラリ](../spec/stdlib.md)の「`std.Exec`」)
- `Float` (IEEE 754の倍精度) のリテラル、算術、比較と、Pythonの`repr`の形の表示。変換と数学の関数は`std.Float`にある ([宣言](../spec/declarations.md)の「Prelude のクラス」、[標準ライブラリ](../spec/stdlib.md)の「`std.Float`」)
- 配列: 変えられない`Array a`と線形な`MutArray a`、要素を箱に入れない`UnboxedArray a`と線形な`MutUnboxedArray a` ([標準ライブラリ](../spec/stdlib.md)の「`std.Array`」、[標準ライブラリ](../spec/stdlib.md)の「`std.MutArray`」、[標準ライブラリ](../spec/stdlib.md)の「`std.UnboxedArray`」、[標準ライブラリ](../spec/stdlib.md)の「`std.MutUnboxedArray`」)。要素を箱に入れない配列の要素の型は`Float`と`Int`だけで、添字の式`e[i]`と`var`の配列の変数は使えない
- 連想配列と集合: キーの順の`Map k v` (`std.Map`) と`Set a` (`std.Set`) ([標準ライブラリ](../spec/stdlib.md)の「`std.Map`」、[標準ライブラリ](../spec/stdlib.md)の「`std.Set`」)
- 2つの計算の組: `std.Par`の`par`は2つの子を動かして両方を待ち、子の`Panic`を親で起こし直す。`eml run`の`--workers`でworkerのスレッドの数を選ぶ ([標準ライブラリ](../spec/stdlib.md)の「`std.Par`」、[標準ライブラリ](../spec/stdlib.md)の「起動」、[スケジューラ](../spec/scheduler.md)の「runの手順」)
- データ並列の関数: `std.Par`は`for_range`、`reduce_range`とその`_grain`の形、`tabulate`、`tabulate_unboxed`、`map`、`mapi`、`reduce`、`try_map`、`for_mut`、`for_mut_unboxed`を持ち、どれも`par`の上にemlで書いている ([標準ライブラリ](../spec/stdlib.md)の「`std.Par`」)
- 非同期のタスク: rowに`Async`を持つ`main`と、REPLの入力がrunの根のタスクで、`start`と`spawn`が今のスコープにタスクを足し、`await`がタスクの値を受け取るか失敗を起こし直す ([標準ライブラリ](../spec/stdlib.md)の「`std.Async`」、[タスク](../spec/tasks.md)の「`Async`のタスク」)
- メインのworker: `eml run`では、プロセスのメインのスレッドがメインのworkerになり、`Async.start_on_main`と`Async.run_on_main`で始めた固定したタスクを動かす ([標準ライブラリ](../spec/stdlib.md)の「メインのworker」、[スケジューラ](../spec/scheduler.md)の「メインのworker」)
- タスクごとの上限: `Async`のタスクの中で呼び出しの深さが上限を超えると、runは止まらず、そのタスクに種類`ResourceLimit`のIOの失敗が起きる ([標準ライブラリ](../spec/stdlib.md)の「タスクの上限」、[スケジューラ](../spec/scheduler.md)の「上限と割り込み」、[ネイティブの実行系](../spec/native.md)の「タスクの上限」、[オブジェクトモデル](../spec/object-model.md)の「バイト列の操作」)
- タスクの間のchannelと共有の数: `std.Chan`のchannel (`send`、`recv`、`try_send`、`try_recv`、`close`、`merge`) と、`std.Atomic`の`Counter`がある。どちらもworkerをまたいで使える ([標準ライブラリ](../spec/stdlib.md)の「`std.Chan`」、[標準ライブラリ](../spec/stdlib.md)の「`std.Atomic`」、[タスク](../spec/tasks.md)の「channel」)
- TCP: `std.Net`の`listen`、`accept`、`connect`、読み書き、`read_line` ([標準ライブラリ](../spec/stdlib.md)の「`std.Net`」、[標準ライブラリ](../spec/stdlib.md)の「`std.Async`」、[タスク](../spec/tasks.md)の「操作の記録」)
- TLS: `std.Tls`のクライアントが、`std.Net`のストリームの上でhandshakeし、暗号にして読み書きする ([標準ライブラリ](../spec/stdlib.md)の「`std.Tls`」)
- HTTP: `std.Http`のHTTP/1.1のクライアントが、`std.Net`と`std.Tls`の上で`http`と`https`のURLに要求を出す ([標準ライブラリ](../spec/stdlib.md)の「`std.Http`」)
- GUI: `std.Gui`のウィンドウとウィジェット。ネイティブのbackendはfeature `gui-native`で組み、既定のビルドは画面を開かないstubのbackendだけを持つ ([標準ライブラリ](../spec/stdlib.md)の「`std.Gui`」、[ネイティブの実行系](../spec/native.md)の「GUIのPark」、[配布とGUIの前提](distribution.md))
- ネイティブのコード: `eml run`は、プログラムをCraneliftのJITでネイティブのコードにして走らせる。`std.Async`のタスク、`par`、`compute`、`blocking`のCの関数、GUIを含めてどのプログラムも、`--workers`で選んだどのworkerの数でも走らせる ([ネイティブの実行系](../spec/native.md)の「タスク」、[ネイティブの実行系](../spec/native.md)の「`par`」、[ネイティブの実行系](../spec/native.md)の「メインのworker」、[ネイティブの実行系](../spec/native.md)の「関数の値」、[ネイティブの実行系](../spec/native.md)の「Cの関数の呼び出し」、[ネイティブの実行系](../spec/native.md)の「エフェクト」)
- AOTのコンパイル: `eml build`は、プログラムを1つのobjectにし、システムのリンカで実行系のライブラリ1つとリンクして、ネイティブの実行ファイルを作る。組んだアプリは、`eml run`と同じスレッドの構成、スタック、終了コードで動く ([ビルド](../spec/build.md)、[ネイティブの実行系](../spec/native.md)の「AOTのobject」、[ネイティブの実行系](../spec/native.md)の「アプリの始まり」)
- LIRのテキストの継ぎ目: `eml lir`は、標準入力で受けた要求に答え、パスを通した後のLIRのテキストか診断を返すフロントエンドである。`eml check`、`eml run`、`eml build`は、`--front PROGRAM`を付けると自分でコンパイルせず、`PROGRAM`を子のフロントエンドとして起こす。足りない鍵を問われるたびにモジュールの本文を答えて要求を送り直し、最後にLIRのテキストを受け取る([継ぎ目](../spec/seam.md))。LIRのテキストを読み戻すと、出どころとリンクの表を含めて元のプログラムに戻る([LIR](../spec/lir.md)の「テキストの形」)
- 比べるためのdump: `eml debug cst`、`debug types`、`debug core --after translate|optimize|ep`、`debug lir --after <パス>`は、形と番号と順を仕様が決めたテキストを書く。同じ入力なら、どの実行でもworkerの数によらず同じバイトになる([テスト戦略](testing.md)の「dumpの形」)
- 出どころ: Core IRとLIRのどの文と終端も、ソースの位置と、通ってきた展開のスコープを持つ。実行時エラーの位置は、失敗した文の出どころの位置である。ネイティブのコードは、debugモードならどの読み込みでも、releaseモードなら`RunConfig.origins`が求めたときだけ、読み込みごとに出どころの表を作る。CLIが表を作らせるのは`--debug`と`--prof`である ([LIR](../spec/lir.md)の「出どころ」、[Core IR](../spec/core-ir.md)の「位置」、[ネイティブの実行系](../spec/native.md)の「出どころの表」)
- コンパイルモードとバックトレース: `eml run`と`eml repl`は既定でreleaseモードで走り、`--debug`でdebugモードになる。debugモードは、releaseと同じ最適化をしたコードの上で検査モードのヒープの検査を走らせ、捕まえない失敗の実行時エラーにバックトレースを付ける。バックトレースは、呼び出しの連なりを内側から`at f (file:l:c)`の行で挙げ、インライン展開したフレームも1行ずつ書き、誤りに最も近い利用者のフレームに印を付ける。`par`の子の`Panic`のバックトレースは、子のフレームと親のフレームの両方を持つ ([ネイティブの実行系](../spec/native.md)の「コンパイルモード」、[ネイティブの実行系](../spec/native.md)の「バックトレース」)
- 時間のプロファイラ: プロファイル用のビルドの`eml run --prof FILE`は、LinuxとmacOSで、ネイティブのrunのworkerを一定の間隔で採取してファイルに記録する。`eml prof report`、`eml prof folded`、`eml prof export`はどのビルドの`eml`にもあり、記録を、関数、行、展開したフレーム、役割、workerごとの表と、畳んだスタックと、Firefox ProfilerのJSONにする。既定のビルドはsamplerを持たず、`--prof`を使い方の誤りとして断る ([プロファイラ](../spec/profile.md)、[プロファイラの使い方](profiling.md))
- REPLの`eml repl`: ネイティブのコードで動き、次を備える。入力をまたいで定義と`let`の束縛を残すセッション、定義し直し、実行時エラーと割り込みの後の回復、`:load` / `:reload` / `:type`、型に従う結果の表示器 (予算と深さと長さの上限、幅に合わせた整形) ([REPLの端末](../spec/repl.md)、[ネイティブの実行系](../spec/native.md)の「セッション」)
- ネイティブのコードが動くスケジューラ: `eml_sched`にあり、エンジンなしでもテストする。ネイティブのコードはこのスケジューラの上で動く ([スケジューラ](../spec/scheduler.md))
- シグナル: `std.Signal`の`wait`で、タスクがCtrl-CとSIGTERMを待てる。待つタスクがなければ、`eml run`はCtrl-Cで終了コード130、SIGTERMで143で終わる ([標準ライブラリ](../spec/stdlib.md)の「`std.Signal`」)
- テストのライブラリ: `std.Test`は、`extern`を使わずemlで書いたテストの核である。`test`でテストを作り、`check`、`check_eq`、`check_text`で確かめ、`run`が列を走らせて失敗の記録と要約の行を書く ([標準ライブラリ](../spec/stdlib.md)の「`std.Test`」)
- ブロックの中の`var`と代入`x <- e`、添字の読み`x[i]`と書き込み`x[i] <- e`、Preludeの`for`と`while` ([式](../spec/expressions.md)の「`var`」、[標準ライブラリ](../spec/stdlib.md)の「`for` と `while`」)
- 可変参照: `std.Arena`の`Arena.new`が領域の持ち主を作り、`within`と`finish`が領域のセルに触る計算を走らせる。`ref`は領域にセル`Ref h a`を作り、`get`、`set`、`swap`はセルを読み書きする。領域の値は、領域を開いたパターンの外へ出せない (E2024) ([標準ライブラリ](../spec/stdlib.md)の「`std.Arena`」)
- 隠した領域: `data D = forall h. C …`は領域を隠し、`C`のパターンが開く ([型とKind](../spec/types.md)の「隠した領域」)
- 線形性、持ち越し規則、網羅性の検査。`fail`や`exit`のような戻らない呼び出しで終わる経路では、消費しない`Lin`の値を手放さなくてよい ([線形性](../spec/linearity.md)の「暗黙の後始末」)
- 型クラス: `class`、`instance`、シグネチャの制約`Eq a =>`、`deriving (Eq, Ord, Show)`、Preludeのクラス`Eq`、`Ord`、`Show`。証拠は単相化で決め、実行時の辞書は持たない ([宣言](../spec/declarations.md)の「クラスと instance」、[型とKind](../spec/types.md)の「制約」)
- モジュール: パッケージ (エントリのファイルから上へ探すか`--manifest`で受けるmanifest (`eml.toml`)、DAGをなすパスの依存、テストだけの依存、ライブラリの`src/`と`tests/`の下のエントリ、依存のキーを前に置いたimport、`extern "C"`と`link`を書くための`unsafe`の許し)、エントリのディレクトリを根にした1つのファイルのプログラム、ライブラリ全体の検査`eml check --manifest`、`pub`、修飾した名前、別名、importの並び、`T(..)`と`E(..)`、修飾子の合流、モジュールとしてのPreludeと`Prelude.`の修飾、組み込みのパッケージの名前を前に置いたimport (知らないパッケージはE1064)、1つのディレクトリの中のimportの循環 (ディレクトリをまたぐ循環はE1027、自分へのimportはE1063)、公開の範囲の検査 (E1032) ([モジュールと名前解決](../spec/modules.md))
- 抽象型と抽象エフェクト (`pub abstract`): `pub abstract data`は型の名前だけを公開し、コンストラクタと名前付きのフィールドを宣言したモジュールの中に隠す。`pub abstract effect`はエフェクトの名前だけを公開し、操作を隠す ([宣言](../spec/declarations.md)の「`pub`」、[モジュールと名前解決](../spec/modules.md)の「公開の範囲」、[エフェクトとhandler](../spec/effects.md)の「抽象エフェクト」)
- 同じ名前の別の型、エフェクト、コンストラクタは、名前を定義するモジュールが2つ以上あるとき、`core.Prelude.Bool`と`Main.Bool`のようにモジュール名で修飾して表示する。ほかのパッケージのモジュールは、名前が現れる場所で書ける形で表示する (依存する側では`a.Base.Vec.Vec`、`a`の中では`Base.Vec.Vec`)

### まだないもの

- まだ実装していない構文: 型の別名 `type` ([ロードマップ](../future/roadmap.md) の「言語機能と構文」)。字句と文法の置き場所を用意してあり、使うと E0004 (未対応) を出して回復する。どの段階が E0004 を出すかは [診断](../spec/diagnostics.md) の「未対応の構文と E0004」にある
- row の型引数を持つ型の instance と `deriving`。書くと E0004 を出す
- Unicode の表が要る文字の操作 (ASCII でない大文字と小文字の変換、文字の分類)、置換付きの UTF-8 のデコード、`Lin` の要素の配列の API ([ロードマップ](../future/roadmap.md) の「言語機能と構文」)
- コマンドの組み合わせ: `Proc` で標準エラーを別の文字列に取ること、環境変数の削除 ([ロードマップ](../future/roadmap.md) の「言語機能と構文」)
- 再エクスポート (`pub import`)、パッケージのエクスポートの一覧、パッケージごとのorphanの規則、パッケージの版とロックのファイル、`eml pkg`、修飾した演算子の構文、`data`のフィールドの矢印の線形性の多相、`: Unr`の宣言、rowの型引数の省略、`Lin`の型を受けるクラス、関数をまたぐreuse、LSP、フォーマッタ ([ロードマップ](../future/roadmap.md)の「段の列」と「その後の項目」)
- GUIのウィジェットの追加、ダイアログ、メニュー、gridの明示の置き方、宣言的な層 ([ロードマップ](../future/roadmap.md)の「GUI」)

## 既知の制限

### 診断の表示と言い方

- `data T <e> e = T e`のようにrowの型引数と型引数が同じ名前を持つと、E1003を出した後に、続けてE1002も出る。2つ目は1つ目の連鎖である
- HIR が呼び出しを1つにまとめるので、`(1 + 1) 2` は「`+` は2引数なのに3引数が渡された」と報告される。呼び出しをまとめるのは、`(f a) b` と `x |> f a` を引数の揃った1つの呼び出しとして扱うためである。まとめた呼び出しで引数が余ったときは、元の呼び出しの区切りで報告する方がよい
- E3003 の `drop x` の fix は、ファイルの改行が CRLF でも改行に `\n` を入れる。字下げは元のテキストから写すが、改行の種類は写さない。直すときは、挿入する行の改行を、その行の周りの改行に合わせる
- 網羅性の漏れの例のコンストラクタと E1013 の help の節の先頭は、表示名の表と既存の節の修飾子に従って書く。診断を出したモジュールで書ける形 (別名の修飾子を含む) にはしない
- 字下げの足りない行 (E0009) で本体を失ったラムダが文の位置にあると、`Unit` との型の誤り (E2001) が連鎖する (`fn x ->` の次の行を字下げしない場合)
- E2002のfixは、表示名が宣言の名前と同じエフェクトをそのまま挿し、その名前が場所で引けるかを確かめない。`import a.Log as L`のように別名の修飾子でだけimportしたエフェクトでは、挿した`Log`が解決しない ([診断の出し方](diagnostics.md)の「番号ごとの出し方」)

### コンパイルの時間と深さ

コンパイルの規模を見張る行とその門は、[計測の基準](benchmarks.md)の「コンパイルの規模の測り方」にある。

- 演算子の列は、演算子1つを入れ子の1段と数え、それまでの被演算子の高さの最大も足す([文法](../spec/grammar.md))。そのため、外側の入れ子がなければ、1つの列に書ける演算子は比較と`||`を合わせて約250個までである(`x == 0 || x == 1 || …`なら約125項)。括弧に入れた列を左に重ねると、各段の演算子の数の和が上限に数えられる。`use`の文と`var`の文も1つで1段と数えるので、1つのブロックに書ける`use`と`var`は合わせて約250個までである
- パターンのリストは、k 番目の要素を k - 1 段深く読む ([文法](../spec/grammar.md) の「文法上の補足」)。そのため、外側の入れ子がなく、要素が変数か `_` なら、1つのパターンのリストに書ける要素は256個までである (`f [x1, …, x256] = 0` は通り、257個で E0013)。式のリストは要素の数を数えない
- 1つの行のk個の列にa個ずつの選択肢を持つorパターンは、網羅性の検査と決定木の変換でa^k個の行に開く。選択肢の積に上限は設けていない。1つの列のorパターンなら、行の数は選択肢の数の和に比例する ([Core IR](../spec/core-ir.md)の「変換の規則」)
- 最初の構築子の行より下にあるガードを持つワイルドカードの行は、その`switch`のすべての場合の部分行列に写る。そのため、腕の数がn、場合の数がC、そうした行の数がwのとき、決定木の節点の数はO(n + C·w)になる。ガードを構築子かリテラルの行にだけ書けば、O(n)のままである ([Core IR](../spec/core-ir.md)の「変換の規則」)
- ガードを持つワイルドカードの行をn本並べ、各腕が別に持つ値を使う`match`は、出力の`decref`がn²/2個ほどになる。腕kは、後のすべての腕の値を手放すためである。`let (P s{i} _) = mk {i mod 3}`をn個並べ、続く`match t with`の腕kを`| _ when t == k -> keep (P s{k} N)`にした形では、振り分けのパスを通した後の`decref`は、n = 64 / 128 / 256 / 512で2,144 / 8,384 / 33,152 / 131,840個である(倍ごとに約4倍)。ガードは順に走り、エフェクトを持ちうるので、広い`switch`のように木に並べ替えられない([LIR](../spec/lir.md)の「`switch`の振り分け」)。後の腕の手放しを共有するには、入る辺ごとに違う値を所有する合流のブロック([LIR](../spec/lir.md)の「持ち主を手放す時点」が禁じる)か、腕の本体の後まで手放しを遅らせて、死んだ値を呼び出しの間持つことが要る。伸びるのはコードの大きさだけで、腕kの実行はk回の検査とn − k回の手放しで、合わせてn段である。1つのscrutineeのフィールドの上の鎖は線形のままである。借りたフィールドは手放さずに死に、各腕は持ち主を1回だけ解くためである
- レジスタ割り当て(regalloc2 0.15.4)は、長い関数の2つの形で線形より長くかかる。(1)regalloc2は値ごとに`inter_block_sources`の表を空にし、hashbrownの`clear`は表の容量をすべて書く(`src/ion/moves.rs:286`)。そのため、本体が多くのブロックを持ち、1つの値がそれらをまたいで生きる関数は、値の数とブロックの数の積に比例する時間がかかる。呼び出しの多いemlの関数はどれもこの形である。各呼び出しが、自分のブロックを持つ巻き戻しの地点だからである。たとえば`let_gen`の読み込みは、2,048 / 4,096 / 8,192で2.67 / 5.68 / 12.75 G命令かかる。この不具合を述べる上流のissue(bytecodealliance/regalloc2#275)は、直しのないまま閉じられた。(2)regalloc2の仕事は、各値が生きるブロックの数とともに増える。n個の値がn個のブロックにわたって生きると(たとえば`if`の引数をn個持つカリー化した適用`branch_args`や、LIRまで残る幅の広いタプル`tuple_wide`、入口でn個の捕獲を取り出すローカル関数`local_captures`)、n²に比例する時間がかかる。`local_captures`の読み込みは、1,024 / 2,048 / 4,096で0.69 / 1.70 / 4.78 G命令で、regalloc2を除くと0.39 / 0.75 / 1.47 G命令である。`let f{i} = f{i-1} ident`の列を2本作り、対応する値を順に呼び出しで合わせる形(深さのコーパスの`two_chains_call`)の伸びも、主に(2)である。読み込みは、512 / 1,024 / 2,048で1.47 / 3.86 / 11.47 G命令かかる。(1)を直すパッチ(regalloc2#275)を当てて測っても1.50 / 3.98 / 11.91 G命令で、伸びは変わらない。このパッチで減るのは表を空にする`memset`で、2,048では0.76 Gが0.13 Gになるが、代わりに作り直した表を広げる費用が1.07 G増える。これらの項を持つ`bench/compile.sh`の行は、門にかけずに記録する([計測の基準](benchmarks.md)の「コンパイルの規模の測り方」): `cat_tuple_wide`(2)、`cat_tuple_projections`(1)、`cat_branch_args`(1)(2)、`cat_lent_lets`(1)(2)、`cat_unpack_lets`(1)(2)、`cat_early_con`(1)(2)、`cat_released_arms`(1)(2)、`cat_owned_arms`(1)(2)、`cat_held_join`(1)(2)、`cat_borrowed_join`(1)(2)、`cat_two_chains_if`(1)(2)、`cat_nested_lets`(2)、`cat_local_captures`(2)
- リストを深く分解し、どの段の残りにも名前を付けて(`x0 :: (x1 :: (… as t2) as t1)`)、最も内側の腕で残りを外側から1つずつ使う形は、読み込みの時間が大きさより速く伸びる。段が512 / 1,024 / 2,048で1.9 / 6.0 / 21.1 G命令である(倍ごとに約3.5倍)。どの段にも合わなかったときの腕があり、その腕へ進む辺で、それまでに束縛した残りがすべて死ぬためである。2,048では72%がCraneliftとregalloc2で、辺ごとに死ぬ変数を1つずつたどるPerceusとその集合([LIR](../spec/lir.md)の「Perceus の時間」)が13%を占める
- 呼び出しを要素に持つリストのリテラルは、要素を蓄えて最後に裏返すので、コンパイルの時間が要素の数に比例する([Core IR](../spec/core-ir.md)の「変換の規則」)
- 単相化は instance の総数に上限を置かない ([Core IR](../spec/core-ir.md) の「変換の規則」)。多相再帰がなくても、関数の鎖の各段で次の関数を2通りの型で呼ぶと (`fi` の本体が `f(i+1) (x, 1)` と `f(i+1) (x, "s")` を呼ぶ形)、instance の数が段ごとに倍になり、鎖の長さの指数になる
- instanceの鍵は型そのものなので、`List Int`と`List String`のようにReprが同じ型引数でも別のinstanceになり、同じ形のコードが複数できる。まとめるのは処理系の最適化に回す ([ロードマップ](../future/roadmap.md)の「フロントエンドとパス」)
- 呼び出しをまたいでk個の値を持ち、m個の違うrow変数の呼び出しをする宣言は、Kindのスキームにk × m個の持ち越しの組を持つ(`carry_pairs_wide`)。時間と量は組の数で伸びる。規則の出力がその大きさである([型とKind](../spec/types.md)の「推論」)。k個の型変数のタプルを捕まえたラムダ`c`を、m = k個のラムダ`h{i}`がそれぞれ`g{i} : Unit -> <e{i}> Unit`を呼んでから返す形では、k = 1,000 / 2,000 / 4,000で組は1,000,000 / 4,000,000 / 16,000,000個である。`eml check`はreleaseで0.13 / 0.50 / 2.56 s、4,000では1.09 GBで、組あたり0.13〜0.16 µsである。`eml debug types`は組をすべて書くので、RSSは245 MB / 968 MB / 3.86 GBになる
- 型検査の表で、rowを写す操作と、片方に型引数のない2つのrowをつなぐ操作は、大きさによらない。2つのrowを比べる、型引数を置き換える、どちらにも型引数のある2つのrowをつなぐ、という操作の手間は、ラベルの数ではなく、ラベルの型引数の数に比例する。そのため、n個のラベルがどれも型引数を持つrowをn回使うと、時間は線形より速く増える。n個の`handle`は、nが512 / 1,024 / 2,048で814 / 2,959 / 11,407 M命令、n個の呼び出しは、nが256 / 512 / 1,024で319 / 1,133 / 4,346 M命令である
- 型の書き出しは、型の節点ごとに、rowの型引数を写してハッシュする。k個のラベルがどれも型引数を持つrowを引数に取る値に、矢印のフィールドがn個あると、その値を更新する本体の検査の時間はn×kに比例する。n = kが4,096 / 8,192 / 16,384のとき、`eml check`は3.0 / 10.9 / 39.1 G命令である。フィールドの型がすべて違うと、書き出した型がそれぞれk個の型引数を持ち、メモリもn×kに比例する。n = kが2,048 / 4,096 / 8,192のとき、RSSは49 / 121 / 364 MBである。フィールドのrowが自分にも型引数のあるラベルを持つとき(`Unit -> <Q Int | e> Unit`)も、つないだ並びをフィールドごとに作るので、メモリはn×kに比例する。n = kが4,096 / 8,192 / 16,384のとき、RSSは98 / 316 / 1,131 MBである。書き出しを直すには、`TypeStore`でrowをinternし、書き出しの側でも、並びごとに結果を覚える
- instanceの名前は、違うエフェクトの集合ごとに1回だけハッシュする。そのため、n個の使う箇所がそれぞれ別のn個のエフェクトの集合を持つプログラムでは、エフェクトの名前をn²個ハッシュし、変換の時間がnの2乗で伸びる。nが1,024のとき、変換は1.8 G命令、その前の検査は0.3 G命令である。n個の`mask`つきの呼び出しがそれぞれ別の`mask`を持つときも、`mask`の表の項目は合わせてn²個になる
- n個のhandlerが1つの長い経路を共有し、内側の節が1つ外側のエフェクトの操作を起こす形(深さのコーパスの`handler_layers`)は、`optimize`の時間とメモリがnの2乗に比例する。handlerごとに、経路の関数をすべて写すためである([Core IR](../spec/core-ir.md)の「入れ子の handler」)。releaseの`eml debug core --after optimize`は、handlerが50 / 100 / 200 / 400個で0.01 / 0.04 / 0.23 / 1.01 s、メモリは20 / 39 / 112 / 392 MBである。目立つのは約200個からである。どのhandlerも状態を持つと、経路の関数がそれまでの状態をすべて組で返すので、nの2乗より速く増える。50 / 100 / 150個で0.09 / 0.87 / 3.31 s、113 MB / 1.13 GB / 4.99 GBで、200個では8 GBに収まらない
- レコードのパターンは、書かないフィールドの数にも比例して時間とメモリを使う。n個のフィールドのレコードを、フィールドを1つだけ書くパターンでn回分解する本体は、nの2乗になる。nが500 / 1,000 / 2,000で、`eml check`のメモリは142 / 533 / 2,173 MBである。更新(`{ r | x = v }`)も、書かないフィールドの値をCore IRで作り直すので、n個のフィールドのレコードをn回更新する本体の読み込みはnの2乗になる。射影(`r.x`)にはこの費用がない([ロードマップ](../future/roadmap.md)の「フロントエンドとパス」)
- REPLは、入力のたびに、それまでの入力をすべて読み直して検査し直す。1回の入力の時間が入力の数に比例し、セッション全体では入力の数の2乗になる。`let`を1,000回入力すると合わせて約7秒かかり、2,000回ではその約4倍になる。直すには増分のloweringが要る ([ロードマップ](../future/roadmap.md)の「REPL」)

### 上限

処理系は、次の大きさを超えるプログラムを断る。前側の上限はコンパイルの前に、診断(コードと位置を持ち、終了コード1)かmanifestの誤り(終了コード2)になる。LIRの上限はパスの後に、コードのない1行になり、終了コード1である。型のテキストと名前の並びの上限だけは、プログラムを断らずにテキストを切る。

1. LIRの並びと分解: 1つのdata型のコンストラクタは65,536(`MAX_CONSTRUCTORS`)個まで、関数と操作の引数は8,000(`MAX_PARAMS`)個まで、関数の結果は6(`MAX_RESULTS`)個まで、ブロックの引数、コンストラクタのフィールド、`apply`の引数、`cfn`の引数は32,768(`MAX_LIST`)個までである。値を続けて分解した道は、1つのフィールドの上に16,384(`MAX_ORIGIN_DEPTH`)個までである。前の`let`が束縛した値を分解する`let`をこれより多く続けると、正しいプログラムでも断る([LIR](../spec/lir.md)の「verifier」)。数えるのは捕獲、開くパス、evidence passingの後のLIRで、確かめるのは`Trusted::new`である。ローカル関数の組は、捕まえる変数が160個を超えると1つの環境に入れて渡すので、`MAX_LIST`個まで捕まえられる([Core IR](../spec/core-ir.md)の「ローカル関数の持ち上げ」)。コンストラクタの数はこのLIRに残る配置について数えるので、最適化でどこからも参照されなくなり配置が落ちる型は、超えていても断らない。`run`と`build`は、`--front`の有無によらず、`error: the program exceeds a limit of the LIR: <文>`を書いて終了コード1で終わる。コードも位置もない。REPLは同じ行を書いて入力を断り、セッションは変わらない
2. エフェクト: 1つのセッションは`Panic`と`IO`を含めて65,535個までである。下ろしの前に確かめる。超えると、`run`は`runtime error: internal error: the program takes the session past 65535 effects …`を書いて終了コード1で終わり、`build`はobjectを書けない誤りになり、REPLは入力を断ってセッションを変えない
3. 構文解析の入れ子: 256でE0013になる([文法](../spec/grammar.md)の「文法上の補足」)。コードと位置を持つ診断で、終了コード1である
4. manifestの入れ子: 表の木の深さを上から抑える数えが128(`MANIFEST_DEPTH`)までである。数えは実際の深さより大きいことがあり、要素が32を超える鍵の列と、同時に124を超えて開く括弧は常に断る。数え方は[モジュールと名前解決](../spec/modules.md)の「manifest」にある。超えるとファイルを名指すmanifestの誤りになり、終了コード2で終わる。どのモジュールも読む前である。`toml`は別に、鍵の列とインラインの入れ子をそれぞれ80までに抑える
5. 型のテキスト: 1つの型のテキストは1,024文字(`TYPE_TEXT_LIMIT`)までである。長いテキストは、最初の1,023文字の後に`…`を付けたものになる([診断の出し方](diagnostics.md)の「表示」)。型の表(`TypeStore`)の型の表示にかかり、利用者は診断の文言、`eml debug types`、REPLの`:type`と結果の型で切ったテキストを見る。`extern "C"`の宣言に書いた型の表示は切らない
6. 名前の並び: 誤りごとに繰り返しうる名前の並びは、1つの並びに10個(`LISTED_NAMES`)までである。残りは数で書く([診断の出し方](diagnostics.md)の「表示」)

### 実行の費用

- 操作はevidence passingで実装し、evidenceを`evv`の先頭から探す ([LIR](../spec/lir.md)の「evidenceを探す」)。探す費用は今有効なhandlerの数に比例し、呼び出しの深さにはよらない。すぐに再開する操作 (状態の`get`と`put`など) は、その場で節を実行するので、yieldも継続の組み立てもない。ただし、再帰の各段で別のエフェクトのhandlerを設ける形では、`evv`の長さが深さに比例するので、1回の探す費用も深さに比例する。探す場所ごとのキャッシュか静的な添字で解く ([ロードマップ](../future/roadmap.md)の「フロントエンドとパス」)
- すぐに再開しない操作は handler まで yield し、戻る途中の各段が自分の続きを継続に足す。1回の yield の費用は、操作と handler の間のフレームの数に比例する。これは方式の性質である
- 中断 (`never`の操作、`try_io`が捕まえるIOの失敗、`exit`) は継続を組み立てず、タスクのスタックを巻き戻す ([ネイティブの実行系](../spec/native.md)の「巻き戻しの地点」)。費用は外すフレームの数と手放す値の数に比例する。`IO`と`never`の操作だけのエフェクトはyieldの地点に数えないので ([型と Kind](../spec/types.md)の「rowの具体化の記録」)、`<IO>`の中で呼んだ総称なhandlerは、`println`を呼ぶコールバックを渡してもyieldしない。外側にユーザーのエフェクト (`State`など) のhandlerがある所でも、純粋なコールバックを渡せばyieldしない。呼び出し先のrowが今のrowを受けず、どの引数からもエフェクトが入らなければ`<>`に閉じるためである ([型と Kind](../spec/types.md)の「呼び出しの包含を解く」)。ただし、`Yield a`を`Yield b`に変えるhandlerの`yield`の節は、節が外側の`yield`を起こすので、1要素ごとにyieldする ([計測の基準](benchmarks.md)の「`Yield`を変えるhandlerのyield」)
- すぐに再開する操作は、1回の操作で、evidence を探す基本操作とエントリを読む基本操作、エントリの関数の呼び出し、状態の出し入れの基本操作、yield の確認を実行する。節の本体が何かを呼ぶときは、エントリの under の基本操作 (`evv_get`、`ev_evv`、`evv_set` と、戻す `evv_set`) も加わる ([Core IR](../spec/core-ir.md) の「`perform` と節の3つの形」)。
- yieldしうる要素をn個並べたタプルでは、yieldの地点ごとの遅い道が生きている変数を捕獲するので、遅い道の捕獲の大きさがnの2乗になる ([Core IR](../spec/core-ir.md)の「継続の関数」)。リストのリテラルは後の要素をまたいで蓄えだけを持つので、捕獲の大きさは線形である
- `++` は一意な左辺をその場で伸ばすが、先頭に足す連結 (`"x" ++ acc`) と、共有された左辺への連結は、両辺を写した新しい文字列を作る。ループで先頭に足していくと、伸びていく右辺を毎回写すので、全体で2乗の時間がかかる ([オブジェクトモデル](../spec/object-model.md) の「文字列の操作」)
- レコードの更新は、上書きするフィールドのうち数えるReprを持つものをフィールドの式が読むとき、そうした最初の式の前で元のレコードを分ける ([Core IR](../spec/core-ir.md)の「変換の規則」)。元のレコードが一意なら、読んだフィールドは`dup`されずに移るので、`{ st | paths = Map.upsert k g st.paths }`の`Map.upsert`は一意な木を受け取り、その場で書き換える。分けた後のフィールドの式が分岐するか、yieldしうる呼び出しを持つと、reuseのtokenは失われ、古い箱は空き、`con`は新しく確保する ([LIR](../spec/lir.md)の「tokenの流れ」、[計測の基準](benchmarks.md)の「レコードの更新を分ける費用」)。分岐かそうした呼び出しを持つフィールドの式を、上書きするフィールドを読む最初の式より前に書けば、tokenは残る。フィールドをその場で取り出して箱を`con`まで残す形はない ([ロードマップ](../future/roadmap.md)の「フロントエンドとパス」)
- `String.truncate`は、一意な文字列なら長さだけを書き換えて写さない。`String.trim_line_end`と`String.lines`、`trim_line_end`を使う`Stdin.read_line`と`FileIn.read_line`は、行の終わりを除くために行を写し直さない ([標準ライブラリ](../spec/stdlib.md)の「`String`」)
- 末尾の位置の呼び出しは、結果の Repr が呼び出し元の結果と互換なときだけ末尾呼び出しになる。結果が型どおりの関数が結果が一様な関数を末尾で呼ぶ所ではフレームが1つ残るが、結果が一様なコードは変種への末尾呼び出しで型どおりのコードへ戻らないので、末尾の位置の呼び出しの鎖ごとに残るフレームは多くとも1つである ([LIR](../spec/lir.md) の「末尾の位置の呼び出し」)。`mask` 付きの呼び出しはフレームを残すが、その数は handler の数で抑えられる
- 呼び出しの値が、文を持つ合流のブロックを通って `return` に届く形 (`let r = if n == 0 then 0 else f (n - 1) in let s = "unused" in r`) は、末尾の位置の呼び出しでなく、末尾呼び出しにならない。translate の転送は文のない合流のブロックにしか効かないので、この形のループは反復の数に比例してフレームを積む。縮約が使われない `let` を消した後で、`return` だけになった合流のブロックへの転送をやり直せば、保証の範囲を広げられる
- ネイティブのコードは、`String`と`Bytes`のバイトの読みと、配列の長さと要素の読み書きを、見張りとインラインの速い道に展開する ([ネイティブの実行系](../spec/native.md)の「ガードした行」)。入力を1バイトずつ数える`wc`は、Pythonの実装より速く、同じ手順で書いたRustの実装の約2.8倍の実時間である ([計測の基準](benchmarks.md)の「1バイトずつ回すループ」と「Rustの実装との比の主な原因」)
- ガードした行は、長さの語と中身の先頭を文ごとに読み直し、自分への末尾呼び出しのループの外へ巻き上げない。範囲の確かめも消さず、どの文でも添字を長さと比べる ([ロードマップ](../future/roadmap.md)の「ネイティブ化」)
- 2バイト以上の文字を読む`String.char_at`は、遅い道で行のエントリを呼ぶ
- `MutArray`と`MutUnboxedArray`への書きは、配列の数が1のときだけその場で書く。ほかのworkerへ移った配列のように数が1でなければ、遅い道のエントリが配列を写してから書く
- 末尾でない再帰の呼び出しをまたいで token を持つと、フレームごとに token のスロットが1つ増えるので、深い末尾でない再帰ではスタックの上限に早く当たる ([計測の基準](benchmarks.md) の「reuse の token で増えるスタック」)
- 関数の ABI は型と `split` で決まる ([LIR](../spec/lir.md) の「関数の ABI」)。関数の値は捕獲より後ろの引数と結果がいつも一様なので、特殊化されなかったクロージャに `Float`、`Int`、構造体を渡すと、`apply` のたびに引数と結果を箱に入れる。値として使う型どおりの関数は、一様な変種 `<f>$uniform` を通る。`split` を持つ関数の一様な位置 (ラムダの引数と結果、handle の本体の結果、節の `k` と状態と結果、値の参照が残る継続の関数の再開の値と結果など) を直接呼ぶ所でも、値を箱に入れて受け渡す。`optimize` の後に値の参照の残らない持ち上げた関数と、handler の特殊化が `k` として渡す継続の関数は、型どおりの ABI のまま直接呼ぶ ([Core IR](../spec/core-ir.md) の「直接だけ呼ばれる持ち上げた関数」)
- 物体の引数を読むだけの関数は、引数を借りて受け取る。呼んだ側は呼び出しの間も参照を持ち続け、どちらの側もRCの命令を足さない ([LIR](../spec/lir.md)の「借用の推論」)。印は関数ごとに、その関数から直接の呼び出しで届くコードから推論する。消費する引数、閉包が捕まえる引数、コンストラクタに入れる引数、reuseの元になる引数は所有のままで、`apply`、節、ランタイムから入る関数の引数も所有である。借用の引数を持つ関数への値の参照は、すべての引数を所有にした完全な写し`<f>$owned`へ向くので、そうした関数はコードを2つ持つ ([LIR](../spec/lir.md)の「関数の ABI」)。呼び出し元が所有する値を貸す末尾呼び出しは、呼ばれる関数が`tail apply`と`tail clause`に届かなければ普通の呼び出しになり、フレームを1つ残す。1つの呼び出しの鎖でこれが足すフレームは、関数の数で抑えられる ([LIR](../spec/lir.md)の「末尾の位置の呼び出し」)。貸した値は呼び出しが戻った後で呼び出し元が手放すので、呼ばれる関数が消費していたときより少し長く生きることがある
- 小さな単一コンストラクタの型とタプル (葉が 6 語以下で、再帰しない型) は、ヒープの箱でなく葉の値の並びとして持つ ([Core IR](../spec/core-ir.md) の「構造体にする型」、[LIR](../spec/lir.md) の「構造体の形」と「開く」)。再帰する宣言の組に入る型 (`Iter` など)、葉が 6 語を超える型、葉に一様な位置の型変数 (`_`) を含む型は、ヒープの箱である。配置で構造体の型を宣言したフィールドと、配列の要素の構造体も箱に入れて置くので、配列に構造体を書くたびに箱を作る ([計測の基準](benchmarks.md) の「配列に書く構造体の箱」)
- 構造体の値を一様な位置へ渡すたびに、箱を作る。`(Int, Float)` のように型変数のフィールドを持つ配置の箱では、スカラーの葉も箱に入る。同じ関数の中で箱から取り出した葉をそのまま箱に戻す形は、葉の単位の覗き穴で箱を作り直さない ([LIR](../spec/lir.md) の「開く」)

### 最適化が扱わない形

- 末尾再帰の生産者を`Iter.generate`で引く形はyieldせず、`Iter.fold`で引く形と`Iter.map`を重ねた形は1要素ごとに何も確保しないループになる ([Core IR](../spec/core-ir.md)の「`con`の値の形についての特殊化」)。`Iter.filter`を重ねた形では、残した要素ごとに`Some`、組、`Iter`、閉包の4つの確保が残る。`filter`が要素を飛ばすループは自分を呼ぶ複製になり、展開しないので、作って返す`Some ((x, Iter k))`が相手の分からない呼ぶ側に届くためである。これをなくす特殊化は[ロードマップ](../future/roadmap.md)の「フロントエンドとパス」の「Core IRの上の最適化パス」にある
- 既知の閉包への特殊化 ([Core IR](../spec/core-ir.md) の「最適化」) は、同じ関数の中で `closure` か `&f` で束縛した閉包、複製が捕獲に開いた引数の組、同じ関数の中の既知の `con` のフィールドの閉包 (展開した関数が作った `con` を含む)、既知の閉包をフィールドに持つ `con` を受ける関数の複製だけを既知とする。ブロック引数を通って合流する閉包、データに入れてから取り出した閉包、展開されない関数が返したデータや相手の分からないデータの中の閉包は特殊化しない
- 呼び出し先がすでに特殊化した複製である呼び出しは、それ以上特殊化しない。鍵の入れ子の深さが上限 (`MAX_KEY_DEPTH`) を超える位置でも、閉包を作り直して渡す
- 一様な instance (`_:poly`) の中では、既知の閉包への `apply` でも、`unr` でない引数を箱を要する Repr (スカラーと構造体) の引数で受ける閉包の関数には、直接の呼び出しにしない。値が型変数の印 (`poly`) のままで、直接の呼び出しにすると Perceus が `poly` の値を `decref` で手放すことになるためである ([LIR](../spec/lir.md) の「Kind の印の検査」の V1)
- 展開するのは、直接の呼び出しの関係で再帰せず、書き換えた後の大きさ(文の数の4倍と、要素の数の大きい方)が上限以下で、`handle`、`clause`を持たない関数だけである([Core IR](../spec/core-ir.md)の「インライン化」)。末尾でない再帰に小さな関数を展開すると、1つのフレームのslotが増え、スタックの上限に早く当たる([計測の基準](benchmarks.md)の「インライン化で増えるスタック」)
- reuse ([LIR](../spec/lir.md)の「reuse」) は関数の中で閉じる。tokenを呼び出しの引数や戻り値で渡さないので、節を作るのが呼び出し先である形はreuseしない。Okasakiの書き方の赤黒木 (`balance c l k r`) がこれに当たる。`balance`が組み直す節を受ける形 (`bench/rbtree.em`) に書けばreuseする。tokenは合流するブロックにも渡さないので、`release`と`con`の間に合流があると組にならない。どちらも[ロードマップ](../future/roadmap.md)の「フロントエンドとパス」のPerceusの最適化にある
- 捕獲が160個を超える閉包、フィールドと閉包の捕獲の数の和が160を超える`con`、節と`return`の節の捕獲の数の和が160を超えるhandlerは特殊化しない。文と終端が40個を超える大きい節の`perform`が経路に2つ以上あれば、節を展開せず、1つの関数を呼ぶ([Core IR](../spec/core-ir.md)の「特殊化の上限」)。この節の関数は継続を`apply`で呼ぶので、`perform`の続きが外側のエフェクトを起こすときは、外側のhandleがEPの道に残る
- handler への特殊化 ([Core IR](../spec/core-ir.md) の「handler への特殊化」) は、handle の本体が既知の関数のときだけ動く。本体がブロック引数を通って合流する閉包か、データに入れてから取り出した閉包なら、handle は EP の道に残る
- 末尾でない再帰の生産者 (木の走査など) は特殊化しない。`perform`までの経路に末尾でない`yields`の呼び出しがあるためである。特殊化するには、フレームごとに継続を作って渡すCPSの拡張が要る ([ロードマップ](../future/roadmap.md)の「フロントエンドとパス」の「Core IRの上の最適化パス」)
- データを通って届く生産者も特殊化しない。handle の本体がデータから取り出した生産者を呼ぶ形は、相手の分からない `yields` の `apply` になり、経路は末尾の位置の既知の直接の呼び出しだけでたどるためである
- 経路に`mask`の付いた呼び出しか入れ子の`handle`があるとき、操作がすべて`never`のエフェクト(`std.Fail`、`IO`)のhandle、`never`の操作を持つエフェクトで、付け直す前の印が立った`yields`でない関数を経路から呼ぶときも、handleはEPの道に残る。本体に`handle`を持つ節は、節の関数そのものを呼ぶ形で特殊化する
- 融合 ([Core IR](../spec/core-ir.md) の「融合」) が扱わない形がある。2つの `con` を合流させるブロック引数を通って届く閉包と `con` は、捕獲が違えば既知にならず、`Iter.fold` は総称な複製に戻る。`Iter.take` の中の `Iter` は、`drop` する枝と `next` で引く枝の2か所で使うので開かず、`take` を重ねた形は一部しか融合しない。2つの関数が互いの閉包を返す `Iter` (2つ以上の複製の輪) を引く `Iter.fold` は、輪の複製を展開しないので融合しない ([Core IR](../spec/core-ir.md) の「融合が止まること」)。定数どうしの extern の比較 (`1 > 10`) は畳まないので、展開した後の `switch` も残る

### 型と row の推論

- ローカル関数は単相で、多相にできない。シグネチャと結果の型の明示もない (引数の後の `:` は誤りになる)。相互再帰は `let … and …` の組で書く ([ロードマップ](../future/roadmap.md) の「言語機能と構文」)
- `FileIn` を捕まえた再帰するローカル関数が、自分を呼ぶ前に `multi` の操作を起こすと、E3001 のほかに、その関数に冗長な E3006 も出る。`let … and …` の組でも同じで、組の関数が `multi` の操作を起こしてから組の別の関数を呼ぶと、呼ばれる関数に冗長な E3006 が出る (`and b n = if choose () then a n else a n` の `a`)。自分への参照がネストしたラムダの中にだけある場合、E3001 はそのラムダを指す
- 持ち越し規則は、`handle` の外側の row と `k` の呼び出しの row (handle の外側の row) を、handle の位置の今の row とみなす。そのため、今の row に `multi` があれば、本体が `multi` の操作を起こさなくても、handle をまたぐ `FileIn` が拒否される。健全な側に外れるだけである。本体の中の呼び出しの row から handle の本体が起こすエフェクトを集めれば、外れなくなる
- 同じローカル関数を、row が閉じた別々の関数型の位置に値として渡す形 (`Int -> <IO> Int` の引数と `Int -> Int` の引数の両方に渡す) は、E2001 か E2002 になる。値の参照が関数の row 変数を共有するためで、単相のローカル関数の制限である ([型と Kind](../spec/types.md) の「ローカル関数の推論」)
- ローカル関数の部分適用を値として渡すプログラムは、文の順か、組の関数を書く順によって、E2001になることがある。次の`b`と`a`を入れ替えれば通る。部分適用は、読む時点で閉じているrowだけを開き、まだ開いていれば元の関数のrowの変数を共有するためである ([型とKind](../spec/types.md)の「ローカル関数の推論」)。`Int -> Int`の引数に渡す所を先に書くか、部分適用をラムダにすれば (`fn n -> wrap i n`) 通る

  ```haskell
  -- wrap : (Int -> <e> Int) -> Int -> <e> Int
  -- pure1 : (Int -> Int) -> Int
  -- both : (Int -> <e> Int) -> (Int -> <e> Int) -> <Panic | e> Int
  let i n = n
  let sub n = n - 1
  let b = both sub (wrap i)
  let a = pure1 i
  ```

- 有限の解のない呼び出しの輪のE2005は、本体の大きさに比例する手間をかけてから見つかることがある。ラベルの数の上限を本体全体のrowのラベルで数えるので、輪は上限に達するまでラベルを足し続けるためである ([型とKind](../spec/types.md)の「呼び出しの包含を解く」)
- 射影と更新は、その時点で分かっている型からフィールドを引く。呼び出しの引数のラムダは後で検査するが、後に回したラムダどうしは左から検査するので、後のラムダが前のラムダの引数の型を決める形 (`compose (fn b -> b.name) (fn p -> p.boss) x`) は E2013 になる。`let` で束縛したラムダの中の射影 (`let f = fn p -> p.name`) も、`f` を呼ぶ前に検査するので E2013 になる。どちらも引数の型を明示して書く ([型と Kind](../spec/types.md) の「引数のラムダを後で検査する」)

### 型クラス

- メソッドの呼び出しの評価の順は、メソッドのシグネチャの矢印の数で決まり、instance の等式の引数の数によらない ([式](../spec/expressions.md) の「関数適用」)。どの instance を選んでも同じ順になるようにするためである。そのため、等式の引数が矢印より少ない instance のメソッドは、等式の引数で呼んだ結果に残りを `apply` する。等式の数の引数で1回に呼ぶ形より、呼び出しが1つ増える
- 一様な位置のグラフで、関数の参照の制約を解いた先は、instance のすべてのメソッドへ辺を引く。既定のメソッドに解決したメソッドの参照も、根の制約の instance の節点へ辺を引く ([Core IR](../spec/core-ir.md) の「一様な位置と制約付きの多相再帰」)。どちらも保守的なので、E2012 が偽の循環を報告しうる。クラスの制約を使わない既定のメソッド (`differ x y = True`) を、instance のメソッドが大きな型で呼ぶ形 (`same (Box x) (Box y) = differ (Box (Box x)) (Box (Box y))`) は、単相化が止まるのに E2012 になる。既定のメソッドの本体が使う証拠を辺に写せば、偽の循環を減らせる
- 演算子のメソッドの等式で、被演算子に括弧のないコンストラクタのパターンを書くと (`Box x == Box y = …`)、等式として読まれない。演算子の等式の先読み (`grammar/items.rs` の `at_operator_equation`) が、演算子の前に単純なパターン (`patterns::apat_len`) を1つしか認めないため。パーサは「expected a method equation」(E0011) を出す。そのメソッドに既定のメソッドがなければ、等式がないことの E1036 も続く。`(Box x) == (Box y) = …` と括弧に入れて書く。手で書く instance ではこの形がよく現れる
- 導出した instance のフィールドの E2006 は、instance ごとに最初のフィールドの1つだけを報告する。ほかのフィールドの誤りは、最初の誤りを直した後に出る
- instanceのメソッドが、定数の`Lin`の型の値 (ファイル、`MutArray`) を持ったまま、メソッドのシグネチャのrow `e`の呼び出しをまたぐと、いつもE2011になる。`carry(Lin, <e>)`が要るが、クラスのシグネチャには書けないためである ([型と Kind](../spec/types.md)の「instance と既定のメソッドの検査」)。関数を呼ぶ前にファイルを全部読むか、メソッドの代わりにトップレベルの関数にするか、`Iter`を返す形にする (書き方を足す案は[ロードマップ](../future/roadmap.md)の「型システム」)

### `par`

- forkは`par`の右の子を自分のworkerの輪に入れ、昇格したときに、lockを取らずに自分のworkerのdeckに載せる。空いたworkerがそれを取る。昇格は、左の子がそのworkerの入口を`BEAT`回数えたとき、Cの関数を呼ぶ前、輪が満ちたときに起こるので、短い`par`はほかのworkerに見えない。取られた子を待つjoinは、限った間回ってから自分のworkerを止めて待ち、その間ほかの仕事を動かさない ([スケジューラ](../spec/scheduler.md)の「`par`のforkとjoin」、[ネイティブの実行系](../spec/native.md)の「`par`」、[スケジューラ](../spec/scheduler.md)の「仕事の一覧」、[ロードマップ](../future/roadmap.md)の「マルチコア対応」)
- 左の子が関数の入口を通らずに長く動く間 (線形時間のextern、`decref`の連鎖、Hostの読み書き) は、時計がその間を数えないので、昇格前のforkは昇格せず、ほかのworkerは右の子を取れない ([ネイティブの実行系](../spec/native.md)の「時計」、[ロードマップ](../future/roadmap.md)の「マルチコア対応」)
- REPLのrunと、ライブラリの既定のrunはworker 1つで動くので、そこでは`par`で計算は速くならない ([スケジューラ](../spec/scheduler.md)の「runの手順」)
- `Async`のrowを持つ`main` (REPLでは入力) で捕まえられなかった失敗は、ソースの位置を持たず、エントリの名前 (`main`、`input$N`) を付けた実行時エラーになる。根のタスクの結果を取る所で起こし直すためである ([標準ライブラリ](../spec/stdlib.md)の「`std.Async`」)
- 捕まえられなかった子の`Panic`は、子の底が運んで親の`par`の文で起こし直すので、その実行時エラーは子の中で最初に起きた位置を持つ ([スケジューラ](../spec/scheduler.md) の「子の誤り」)
- `par`と`compute`の子の中の利用者のエフェクトの操作は、子の外へ出ない。子の`Panic`でない実行時エラーはrunを終わらせ、2つの子が失敗したときに報告するのは先に書かれた誤りである ([スケジューラ](../spec/scheduler.md) の「子の誤り」)

### `Async`

- driverの操作 (受け付け、待ち、取り出し) を使うのは`std.Net`、`std.Stream`、`std.Exec`と、`blocking`のCの関数の呼び出しだけである。`std.Stream`が開くのは通常のファイルだけで、子のプロセスのpipeは`std.Exec`が作る。stdの今の読み書きの行 (`FileIn`、`Stdin`、`Proc`など) はタスクの中でその場で動き、終わるまでworkerを持ち続ける。その間、同じworkerに置いたタスクは待つ。workerが2つ以上あれば`start`はworker 0にタスクを置かないので、`main`の同期の読み込みの間もタスクは動く。ただし、worker 0のdriverが受け持つI/O (`main`が作ったソケットと`std.Stream`のファイル、仮想の時計ではすべてのI/O) は、読み込みが戻るまで待つ。タスクの中では`std.Stream`、`std.Exec`、`compute`、`blocking`を使う。その場の読み込みが同じworkerのタスクを通してしか終わらないプログラムは止まったままになり、処理系はそれを見つけない ([標準ライブラリ](../spec/stdlib.md)の「`std.Net`」、「`std.Stream`」、「`std.Exec`」)
- `std.Net` に `resolve` と `write_within` はない。`listen` は名前を受けず、書きの期限は `Async.timeout` で付ける ([ロードマップ](../future/roadmap.md) の「非同期」)
- `std.Tls`に期限を持つ読み (`_within`) とserverのAPIはない。期限は`Async.timeout`で付け、期限が来ると`Stream`を失う。信頼する根はOSの根と、渡したPEMのCAである。Linuxの最小のコンテナのようにOSの根のファイルがない所では、プログラムがCAを渡す。WindowsのOSの検証器はEd25519を扱わないので、Ed25519の鍵を持つサーバーの証明書を拒む。macOSでも同じだという報告がある ([標準ライブラリ](../spec/stdlib.md) の「`std.Tls`」、[ロードマップ](../future/roadmap.md) の「非同期」)
- `std.Http` に keep-alive、HTTP/2、gzip などの coding、プロキシ、cookie、ストリーミングの本文、本文の大きさの上限、IPv6 のアドレスの URL はない。ヘッダーと trailer の行の数にも上限がなく、期限は `Async.timeout` で付ける。本文を書き終える前に閉じた相手の応答は読めない ([標準ライブラリ](../spec/stdlib.md) の「`std.Http`」、[ロードマップ](../future/roadmap.md) の「非同期」)
- 本物のdriverは、OSを呼ばない核と、自前のOSごとのbackend (Linuxはepoll、Appleはkqueue、WindowsはIOCP) からなる。WindowsのIOCPのbackendもソケットを扱い、本物のソケットのテストは3つのOSで流す。本物のdriverのテストはRustのテスト (`eml_io`と、`crates/eml_jit/tests/`の`api.rs`と`signal.rs`と、`std.Tls`の`crates/eml_cli/tests/tls.rs`) で書き、UIテストはいつもテストのdriverの上で流す ([I/O](../spec/io.md)の「時計と driver」)
- feature `gui-native`で組んだWindowsの`eml`は、WinUIのbackendがuser32.dllを`raw-dylib`でつなぐ ([配布とGUIの前提](distribution.md))。user32.dllを読み込んだプロセスには、Windows 10まではOSがログオフとシャットダウンの事象を送らないので、そのビルドで`Terminate`を起こすのはコンソールを閉じることだけである。既定のビルドがuser32.dllを読み込むかは確かめていない。本物の閉じる事象を送るテストはなく、handlerの判断の関数と返らないことを単体テストで確かめる ([スケジューラ](../spec/scheduler.md)の「上限と割り込み」)
- 本物の driver の epoll と kqueue の backend は、ソケットを1回だけ edge で登録して以後変えない。1回の待ちは、知らせのあった操作とスレッドの答えが当たった操作にだけ触れるので、その手間は保留の操作の数によらない ([I/O](../spec/io.md) の「時計と driver」、[計測の基準](benchmarks.md) の「driver の syscall の目標」)
- 本物のdriverはブロックする仕事のプールを持ち、driverごとに32本までのスレッドで、`std.Stream`のファイルの読み書きと、`Op::Job` (`blocking`のCの関数の呼び出しと、`std.Tls`の接続の設定とhandshakeの押し込み) を動かす。同時に走る`Op::Job`は24までで、すべてのスレッドが仕事中なら、仕事はdriverの中の列で待つ ([I/O](../spec/io.md) の「時計と driver」)
- 時間は`sleep_ms`、`timeout`、`race`、`drain_within`で扱う。`eml run`と`eml repl`はいつも本物の時計で動く。テストのハーネスは仮想の時計を選び、それはすべてのタスクが待つときだけ進む ([標準ライブラリ](../spec/stdlib.md)の「時間」、[I/O](../spec/io.md)の「時計とdriver」)
- 取り消しは協調的で、取り消しの地点 (`await`、`yield_now`、`sleep_ms`、`drain_within`、`check_cancelled` と、`std.Chan` の `send`、`recv` と、`std.Net` と `std.Stream` と `std.Exec` の待つ関数と、`blocking` の C の関数の呼び出しと、仕事が終わってから届く `compute`) でだけ届く。読み書きの extern と `par` の子は取り消しの地点でない ([標準ライブラリ](../spec/stdlib.md) の「取り消し」)
- `compute` の仕事は取り消せない。取り消しは仕事が終わってから届くので、`timeout` で囲んだ `compute` は期限が過ぎても仕事が終わるまで戻らず、仕事の後で `None` を返す。`race` で負けた腕の仕事も最後まで動く ([標準ライブラリ](../spec/stdlib.md) の「`compute`」)
- `compute` の仕事の中の、`Panic` でない実行時エラーは、呼んだタスクの `try_all` も捕まえず、その場で run を止める。捕まえない `Panic` は、呼んだタスクの `Panicked` になる ([標準ライブラリ](../spec/stdlib.md) の「`compute`」)
- タスクの中の `par` は、`compute` と違ってスタックを持ったまま子を待ち、その間は取り消しの地点でない ([タスク](../spec/tasks.md) の「待ちの2種類」)
- `shield` の中で自分の属するスコープを `drain_within` で待つなど、自分を待つ形は、ほかに進むものがなくなったときにだけ実行時エラー `deadlock` で止まる。ほかのタスクが動くか眠る間は、互いを待つタスクも待ち続ける ([I/O](../spec/io.md) の「時計と driver」)
- `race` の勝ちは、run に1つの登録表の lock の下で、1つの行が決める。同時に終わる2つの腕のどちらが勝つかは、スケジュールと腕を置いた worker で決まる ([標準ライブラリ](../spec/stdlib.md) の「時間」、[タスク](../spec/tasks.md) の「セルと登録表」)
- タスクは置いたworkerの上で終わるまで動く。置いた後にworkerの間で仕事を動かすものはない。タスクは`Async`の操作でだけ切り替わり、CPUを使うタスクやその場の読み込みは、待つか戻るまで同じworkerのほかのタスクを待たせる。`par`の右の子は空いたworkerがforkしたworkerのdeckから、`compute`の仕事は開いた一覧から取る。タスクを置くworkerは順に回すだけで、workerの混み具合を見ない ([ロードマップ](../future/roadmap.md)の「マルチコア対応」と、その「workerの間でのタスクの移動」)
- 仮想の時計では、同じ期限のタイマーの worker をまたいだ順は決まらない。区画ごとに持ち主の worker が自分の集める地点で外すためである ([I/O](../spec/io.md) の「時計と driver」、[ロードマップ](../future/roadmap.md) の「マルチコア対応」)
- worker をまたぐ容量 0 の channel の往復は、1つの worker の上の往復より費用が大きい。4つの worker で往復だけを繰り返すプログラムは、1つの worker より遅い ([計測の基準](benchmarks.md) の「worker の数と実時間」、[ロードマップ](../future/roadmap.md) の「マルチコア対応」)
- スコープの失敗は、終わった順で最初のものだけを`root`と`scope`が起こし直す。2つ目からは報告せず、`RunStats.dropped_failures`に数えるだけである
- 操作の予算を使うのは、`check_cancelled` と、`std.Chan` の速い道と、`std.Net` の待ちである。`std.Net` の待ちは操作が終わっていたかによらず1回ごとに使い、書きの待ちは長さに応じて多く使う。64 KiB の書きは1回で予算を使い切る。`try_send` と `try_recv` は使うだけで譲らない ([標準ライブラリ](../spec/stdlib.md) の「操作の予算」)
- 閉じない channel は run の終わりまで登録表に残り、残った品物もそのときまで落とさない (`RunStats.channels_swept`。[ロードマップ](../future/roadmap.md) の「非同期」)
- `Counter`の表はプロセスに1つで、どのrunよりも長く生き、`Counter`を放さない ([スケジューラ](../spec/scheduler.md)の「`std.Atomic`の数の表」、[ロードマップ](../future/roadmap.md)の「非同期」)
- `Async`のタスクの中でも、`par`の子 (左も右も)の深さの超過はrunを止める。子のrowは`IO`を含められず、`ResourceLimit`を起こす先がないためである ([ネイティブの実行系](../spec/native.md)の「タスクの上限」、[ロードマップ](../future/roadmap.md)の「非同期」と「マルチコア対応」)
- `IOErrorKind` の `Cancelled`、`TimedOut`、`ConnectionReset`、`AddrInUse`、`ResourceLimit`、`ConnectionRefused` を出すのは `fail_io` と、`Async` のタスクの上限の `ResourceLimit` だけで、extern の誤りはこれらの種類を出さない ([標準ライブラリ](../spec/stdlib.md) の「`try_io`」と「タスクの上限」)

### `std.Arena`

- 宣言のrowに、`Heap x`だけが名指す領域は書けない (E1070)。row変数を書くか、領域を名指す引数を足す ([型とKind](../spec/types.md)の「領域の型引数」)
- rowの型引数を持つ`data`には、instanceを書けない。instanceが要るなら、領域の型引数を持つ`data`にし、値に型を書く
- 関数だけを持つ`data`の値や`None`のように、型が領域を決めない引数を渡す所では、型の注釈が要ることがある (E2027)。開いた領域には書ける名前がないので、トップレベルの関数に分け、そのシグネチャで領域を名指す
- 1つの領域を、`par`の2つの子が同時に読むことはできない
- セルはどれも同じ形のslotなので、`Float`の値は`set`のたびに箱に入る ([標準ライブラリ](../spec/stdlib.md)の「`std.Arena`」)
- セルとその値は、使わなくなっても領域が終わるまで残る
- `swap r hole`と、それに続く`set`の間で`Panic`が起きると、セルには`hole`が残る
- 型を書き出すときに領域を`Unit`に置き換える。そのため、Core IRとLIRのダンプとinstanceの名前では、領域が`Unit`と出る (`std.Arena.finish@[Unit, Int]`)

### メインのworker

- `END`は動いている固定したタスクを止めない。runが終わるのは、タスクが安全点に着くか、そのexternかツールキットのコールバックが戻ったときである。モーダルなループに留まる`Park`や、releaseのビルドで`Progress::Stopping`を無視する`Park`は、runの最後の終わりだけを遅らせる ([スケジューラ](../spec/scheduler.md)の「メインのworkerの待ち」)
- 仮想の時計の時間は、メインのworkerを含むすべてのworkerが眠っている間だけ進む。動いている固定したタスクは、ほかの動いているタスクと同じく時計とデッドロックの判定を止める。本物の時計で待つのは判定だけである ([I/O](../spec/io.md)の「時計と driver」)
- メインのworkerの同期の読みには`EINTR`が届かない ([スケジューラ](../spec/scheduler.md)の「上限と割り込み」)
- メインのworkerは中継したシグナルを届けない。runの全体の務めで、mailから取り出すのはworker 0..N-1である。`--workers 1`では、待つタスクが固定したものかによらず、シグナルが届くのはworker 0が集める地点に着いたときだけである。`main`がその場の読みで止まっている間に来た2回目のシグナルでは、ハンドラがその規則でその場でプログラムを終わらせる (`_exit(130)`、`_exit(143)`。[スケジューラ](../spec/scheduler.md)の「メインのworker」、[標準ライブラリ](../spec/stdlib.md)の「`std.Signal`」)
- `eml run`はGUIの`Park`を置き、それはプログラムがGUIを求めるまで`DefaultPark`と同じに動く。ライブラリのAPIから渡す、替える`Park`の下で固定したタスクのI/Oが終わるのは、`Park`が`default_wait`で待つか、`Pending::io()`の源 (unix) か10 msの上限 (Windows) で待って自分で`run`を呼ぶときである ([スケジューラ](../spec/scheduler.md)の「メインのworkerの待ち」)

### GUI

- `eml repl`ではGUIを開けず、`Gui.run`は`NotAvailable`で失敗する ([標準ライブラリ](../spec/stdlib.md)の「`std.Gui`」)
- AppKitのbackendの画面は、まだ手で確かめていない。CIはネイティブのbackendを組んでつなぐが、テストはどれもstubで流す ([テスト戦略](testing.md)の「GUIの手での確認」)
- Qtのbackendを動かしたのは、WSL2のWSLg (X11とWayland) の上だけである。devShellで組んだ`eml`で、「GUIの手での確認」の1から5が通った。8は、WSLgのHiDPIの拡大を切った4Kの画面で、`QT_SCALE_FACTOR=2`を置いて確かめた。6は試していない。`nix build`のラッパーと、X11かWaylandのふつうのデスクトップでは確かめていない ([テスト戦略](testing.md)の「GUIの手での確認」)
- WinUIのbackendを動かしたのは、Windows App SDK 2.7.0.0のruntimeを入れたWindows 11だけである。そこでは、bootstrapがruntimeを見つけ、表示の拡大率100%と150%で「GUIの手での確認」の1から8が通った ([テスト戦略](testing.md)の「GUIの手での確認」)。9は、runtimeのないWindowsが要るので確かめていない。モニターは1つだけで、拡大率の違うモニターへウィンドウを動かすことは試していない。そのとき最小の大きさは前のモニターの物理的なpxのまま残る ([ロードマップ](../future/roadmap.md)の「その後の項目」)。CIのrunnerにはruntimeがないので、CIでは確かめない ([配布とGUIの前提](distribution.md)の「Windows App SDKのruntime」)
- WinUIの`Application`を作れなかったときに、`EnqueueEventLoopExit`で`Application::Start`を戻す道は試していない
- `eml run`の外のプロセスで、ネイティブのGUIをrunをまたいで開くこと (`NativeMachine`を使うhost) は試していない。WinUIのbackendは、プロセスの入口が`claim_first_thread`で記録したスレッドでだけ開く。AppKitとQtのbackendは、プロセスの最初のスレッドで開く ([コンパイラの構成](architecture.md)の「`eml_gui`の内部」)
- ウィンドウのネイティブの最小の大きさは、初めて表示するときと、backendが`Remeasure`を積んだとき (WinUIの`Loaded`) にだけ決め、後で中身が増えても変えない
- 拡張の継ぎ目はcfgのfeatureで、`Plugin`のtraitはない ([FFI と拡張の設計](../future/ffi.md)の「拡張」)
- GUIのタスクが待つタスク(`await`するタスクや、`app`の中の`Async.scope`の本体)から満ちたchannelへの`Gui.post`は、いつまでも待つ。GUIが開いている間はrunの外の待ちの印が立つので、デッドロックとしても報告しない([標準ライブラリ](../spec/stdlib.md)の「`std.Gui`」)

### 子のプロセス

- `Proc` の `Child` は、1度に1本の pipe しか読み書きしない。読みながら書く子に pipe の buffer より多く書いてから読むと、両方が止まる。処理系はこの状態を検出せず、Ctrl-C で終える。守る順は [標準ライブラリ](../spec/stdlib.md) の「`Child`」にある。標準入力と標準エラーの pipe を別のタスクで読み書きするには `std.Exec` を使う
- `std.Stream` は通常のファイルしか開かず、seek も、位置を指定する読み書きも、読み書き両用の開き方もない。ファイルの読み書きはプールのスレッドで動き、取り消しても終わるまで続く。`Writer` は buffer を持たず、`flush` もない ([標準ライブラリ](../spec/stdlib.md) の「`std.Stream`」)
- `std.Exec` は、仮想の時計 (UI テストの既定) では子を起動できず、本物の時計の run でだけ動く。pidfd のない Linux (5.3 より前のカーネル) では `wait` が `NotAvailable` で失敗する。パイプラインの途中の段の標準エラーは読めない ([標準ライブラリ](../spec/stdlib.md) の「`std.Exec`」)
- 手放した `Child` の破棄処理が kill するのは直接の子だけである。`sh -c` が起動した孫は残りうる
- `Cmd` のコンストラクタとフィールドは公開されている。`std.Proc` が別のモジュールから作って更新するので、抽象型にしていない。`Cmd { … }` の作る式とパターンを書かない決まりで守る ([標準ライブラリ](../spec/stdlib.md) の「`Cmd`」)

### C の関数の呼び出し

- `extern "C"`と`link`を書けるのは、根のパッケージ、組み込みのパッケージ`std`、根のパッケージのmanifestが`unsafe = true`を付けた依存だけである。ほかのパッケージではE1065になる ([unsafeの機能](../spec/unsafe.md)の「`unsafe`の許し」)
- 1つのdriverで同時に走る`blocking`の呼び出しは24までで、ファイルの読み書きのために8本を残す。戻らない呼び出しをrunの終わりに待つ予算は、run全体で1秒である。どちらも測らずに決めた値で、`eml`からは変えられない ([I/O](../spec/io.md)の「時計と driver」、[ロードマップ](../future/roadmap.md)の「非同期」)
- 走っている`blocking`の呼び出しは止められない。戻らない呼び出しを抱えたrunは、`exit`やCtrl-Cで止めると予算だけ終わりが遅れる。その後runはほかと同じく終わってヒープを放すが、呼び出しはdriverの`Op::Job`のスレッド1本と、引数の写しと、大きい引数のページを持ち続け、そのハンドルのdtorは呼び出しが戻ったときに走る ([I/O](../spec/io.md)の「時計とdriver」)
- 失敗したスコープの中の`blocking`の呼び出しは、取り消されてもCの関数が戻るまで待つ。戻らない呼び出しを抱えて失敗した`scope`と根のスコープは戻らず、Ctrl-Cでしか終わらない。Ctrl-Cの後は予算が効く([unsafeの機能](../spec/unsafe.md)の「`blocking`の宣言」)
- 仮想の時計のrun (テストのハーネスが選ぶ) では、`blocking`の仕事はworker 0の上でその場で動く。戻らない呼び出しは`exit`でもCtrl-Cでも止まらず、runは終わらない。ほかのタスクを待つCの関数も、worker 0を止めたまま戻らない ([ネイティブの実行系](../spec/native.md)の「`blocking`の呼び出し」、[テスト戦略](testing.md)の「UIテスト」)
- コールバック、C の構造体、可変長の引数は渡せない。型の対応は表にある形だけである ([FFI と拡張の設計](../future/ffi.md) の「未決の論点と将来の拡張」)
- C に貸せる配列は、要素が 64 bit の `UnboxedArray` と `MutUnboxedArray` (`Float` と `Int`) だけである。`float` や 32 bit の整数の buffer を求める API (LP64 の LAPACK など) は呼べない
- 橋渡しのコードは`MAP_JIT`を使わずに確保するので、macOSのhardened runtimeの下では、entitlement `com.apple.security.cs.allow-unsigned-executable-memory`が要る。リリースの`eml`はこれを付けて署名するが、Developer IDの署名の下ではまだ確かめていない ([配布とGUIの前提](distribution.md)の「macOSの署名と公証」)

### プロファイラ

- 採取できるのは、LinuxとmacOSのx86_64とaarch64だけである。Windowsでは、プロファイル用のビルドでも`--prof`は使い方の誤りになる。採取の質と費用を測ったのはx86_64のLinuxとaarch64のmacOSで、aarch64のLinuxでは測っていない。x86_64のmacOSは試していない ([計測の基準](benchmarks.md)の「`bench/prof.sh`: プロファイラの採取と費用」)
- 記録できるのは、releaseモードの`eml run`だけである。`--debug`と`--stats`のrun、`eml repl`のセッション、組んだアプリは記録できない。`blocking`のCの関数とプールの仕事は、採取しないスレッドで動く ([プロファイラ](../spec/profile.md)の「制限」)
- 測るのは、状態`run`にいるworkerの壁時計の時間だけである。呼び出しや確保の回数、タスクごとの表、ヒープの内訳はない ([ロードマップ](../future/roadmap.md)の「ネイティブ化」)
- Linuxでは、記録を始めた後に読み込まれたライブラリの中の採取は`[untrusted]`になる。Qtはプラットフォームのプラグインを後から読み込むので、GUIのプログラムのメインのworkerの採取は、ほとんどが`[untrusted]`になる ([プロファイラの使い方](profiling.md)の「限り」)
- `--prof`の下のGUIのプログラムは、WSLgの上で、`nix build .#eml-prof`で組んだ`eml`を使って手で確かめた。macOSでは確かめていない ([テスト戦略](testing.md)の「GUIの手での確認」)

### 実行系と検証

- 実行系はネイティブのコードだけである。検査モードと速いモードは同じ下ろし方とエントリを共有するので、両方に共通する下ろし方の誤りを、別の実装と比べて見つけることはできない。それを見つけるのは、UIテストのスナップショットとテストのリテラルの期待値、LIRとCraneliftのverifier、検査モードのヒープとcensusだけである。LIRの参照の評価器はない ([ロードマップ](../future/roadmap.md)の「フロントエンドとパス」)
- Miriは、ネイティブのコードが実行系を呼ぶ一連の呼び出しを見ない。ネイティブのコードはMiriで流せないので、Miriが流すのは、実行系のRustのコードをエントリの単位で直接呼ぶテストだけである ([テスト戦略](testing.md)の「`eml_runtime`の検証」)
- 呼び出しの深さの上限はworkerのスタックの大きさで、語の数で決まる決定的な深さではない。どの深さで上限に届くかは、対象とコードの形で変わる ([ネイティブの実行系](../spec/native.md)の「安全点」)
- ネイティブのコード生成器を持たない対象と、実行できる記憶を確保できない環境では、`eml run`は動かない。`eml check`は動く ([ネイティブの実行系](../spec/native.md)の「対象」)
- 検査モードは、verifierが拒むLIRのうち次の2つの形を監査しない。`release unboxed`が構造体の箱としてダミーでない`BigInt`を受ける形と、関数と組にして詰めた捕獲の数が合わない形である。どちらもエンジンの約束の外にある ([LIR](../spec/lir.md)の「エンジンの約束」)
- 組んだアプリはreleaseモードでだけ動き、debugモードのアプリはない。`Imports::Linked`の道 (`colocated`のimportの呼び出し、objectに定義する橋渡し、リンカが結ぶ再配置) だけで起きる誤りは、debugモードでは再現できない。同じプログラムを`eml run --debug`で動かすのが、その調べ方である ([ネイティブの実行系](../spec/native.md)の「AOTのobject」)
- バックトレースが示さないものがある。末尾呼び出しで消えたフレームは出ない。`Async`をrowに持つ`main`の捕まえない失敗と、深さの上限での停止はバックトレースを持たない。位置のない誤り (externの外で起きたヒープの誤りや内部の誤り) は、関数の名前だけを書く。`eml build`のアプリはreleaseモードでだけ動くので、バックトレースを書かない ([ネイティブの実行系](../spec/native.md)の「バックトレース」、[ロードマップ](../future/roadmap.md)の「その後の項目」)
- aarch64の`bl`は128 MiBまでしか届かない。それを超える大きさのコードを持つアプリでは、リンカが中継 (veneer) を置くはずだが、これを確かめるプログラムはまだ動かしていない。aarch64のアプリのコードが128 MiBを超えたときに正しく動くかは、確かめていない ([ネイティブの実行系](../spec/native.md)の「AOTのobject」)

### LIRのテキストの継ぎ目

- パスが作業に使う変数と関数の番号は、translateがたどった順とパスが作った順で決まる。テキストはこの番号を見せないが、Perceusが足すRCの命令の順のように、出力の中身の順がこの番号に依るパスがある。そのため、中身が同じプログラムでも作業の番号が違えば、パスの出力のテキストは違いうる([LIR](../spec/lir.md)の「正規形」、[ロードマップ](../future/roadmap.md)の「フロントエンドとパス」)
- `eml repl`は`--front`を持たず、REPLの入力はいつも自分のフロントエンドでコンパイルする
- `--front`の道には、直接の道にない上限がある。1回のコンパイルで答えるモジュールは65,536個まで、子のフロントエンドの標準出力と標準エラーはそれぞれ1 GiBまでである([継ぎ目](../spec/seam.md)の「回」)
- 足りない鍵の回は、回ごとにそれまでに知ったモジュールを構文解析し直す。回の数は利用者のimportの連なりの最長に1を足した数である([ロードマップ](../future/roadmap.md)の「セルフホスト」)
- Windowsでは、`--front`の素の名前をPATHと`.exe`で解くことと、子が走っている間のCtrl-Cで何も書かずに130で終わることを、テストは確かめない。手で確かめる

### 組んだアプリ

- `eml build`は、コンパイラ自身の対象のアプリだけを組む。対象は、x86_64とaarch64のLinux (glibc)、aarch64のmacOS、x86_64のWindowsの4つで、`--target`はない ([ビルド](../spec/build.md)の「リンクの引数」)。アプリのobjectは巻き戻しの表もデバッグの情報も持たず、アプリが読む設定は`EML_WORKERS`だけである ([ネイティブの実行系](../spec/native.md)の「AOTのobject」「アプリの始まり」)
- `eml build`で組んだアプリは、4つの対象のどれでも、CIのジョブ`aot`のテスト`aot::`で動かしている。テストが動かす`gui`の変種のアプリは、どれも窓を開かないので、toolkitのbackendは動かない ([テスト戦略](testing.md)の「組んだアプリのテスト」)
- `link`の項目のライブラリは、ローダーでなくリンカが探す。Windowsでは取り込みのライブラリ (`.lib`) が要り、macOSでは`lib*.dylib`の形でない`.`を含む名前はパスでなければならず、名指したが使わないライブラリもリンクの時に要る ([ビルド](../spec/build.md)の「利用者のライブラリ」)
- 宣言したプラットフォームの名前を実行系のライブラリが定義していれば、組んだアプリはその定義を呼び、`eml run`は利用者のライブラリを呼ぶ。結果が違いうるのは、Cが結果を処理系に任せるところだけである。`errno`を置かないこと、浮動小数点の例外のフラグ、正しく丸めると決まっていない関数 (`cbrt`、`lgamma_r`、`lgammaf_r`) の最後の桁、`fmax`と`fmin`の符号付きのゼロとsignalling NaNの扱いである。また、`eml run`が見つからないと報告する名前 (`f16`と`f128`の形、Windowsの`lgamma_r`、`tls`の変種のヘッダーの中のCRTの名前) が、組んだアプリでは見つかることがあり、見つかるかは変種によりうる ([unsafeの機能](../spec/unsafe.md)の「Cの名前の規則」)
- `link`の項目がほかのRustのstaticlibを名指すことには対応せず、`eml build`はそれを見つけない。リンクが失敗するか、2つのstdが黙って混ざりうる ([ネイティブの実行系](../spec/native.md)の「実行系のライブラリ」)
- 宣言する側の2つの約束 (プラットフォームの名前はプラットフォームの関数を意味すること、リンクの行のスタティックライブラリが予約した名前を定義も参照もしないこと) を、`eml build`は確かめない ([unsafeの機能](../spec/unsafe.md)の「Cの名前の規則」)

### Windows

- 待っている読み (標準入力、`FileIn`、`Child`) は Ctrl-C で止まらない。コンソールの標準入力の読みは Ctrl-C で戻るが、std がその場で読み直す。pipe とファイルの読みは Ctrl-C で戻らない。止める語を見るのは、データが来るか相手が閉じて読みが戻った後である。待っている読みからは `eml run` の2回目の Ctrl-C で抜けられる ([スケジューラ](../spec/scheduler.md) の「上限と割り込み」)。std を通さない読み手は入れていない ([ロードマップ](../future/roadmap.md) の「マルチコア対応」)
