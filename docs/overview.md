# eml の概要

位置づけ: 説明。

eml の目的、言語の性格、確定した設計判断の一覧、文書全体で使う用語をまとめる。個々の規則は、各行のリンク先の文書で定める。

## 目的

- 主目的は言語デザインの実験である。「線形型 × 代数的エフェクト」の組み合わせで新しい書き心地を探り、他の人にも使ってもらえる形にする。
- 副目的は、作者自身の日常スクリプト用途で実際に使うことである。テキスト・ファイル処理、シェル自動化、データ変換、ネットワーク・並行の処理を、短く安全に書けるようにする。

言語名の eml は、effect と作者の GitHub ID `ecofighter` を掛けた名前である。ソースファイルの拡張子は `.em` とする。

## 言語の性格

- 関数型、式指向で、イミュータブルがデフォルトである。
- 副作用は `IO` エフェクトとして管理する。
- 線形型と代数的エフェクトを持つ。
- 構文は Haskell 流を基本にし、F# からいくつかの書き方を借りる。構文で迷ったときは Haskell の慣習に寄せる。
- ネイティブコンパイルする。CraneliftのJITのコード生成器が、タスク、`par`、`blocking`のCの関数を含めてどのプログラムも`eml run`で動かす。実行系はこの1つで、検査モードもネイティブのコードで動く。将来はAOTのコードも出す。`eml repl`もこのコード生成器で動く ([ネイティブの実行系](spec/native.md)、[ネイティブ化の設計](future/native.md)、[ロードマップ](future/roadmap.md))。
- rowan (Red-Green Tree) の上に、リッチな診断と LSP を整える。

## 確定した設計判断

### 型システム

| 領域 | 決定 | 詳細 |
|---|---|---|
| 線形性 | Kind で区別する。`Type<m>`、`m ∈ {Unr ≤ Lin}`。Affine は持たず、値を捨てるときは組み込みキーワード `drop` を明示する | [型と Kind](spec/types.md)、[線形性](spec/linearity.md) |
| Kindの将来 | 内部では最初からKind変数と部分Kind関係を扱う。表面の構文で書けるKindは、`once`の矢印、`data`のrowの型引数と`Lin`の宣言に限り、それ以外は書かせない。将来ユーザーがKindを一般に書けるようにする | [型と Kind](spec/types.md) |
| エフェクト | Row多相 (Koka方式、scoped labels)。row変数にもKind `Row<s>`、`s ∈ {Never ≤ Once ≤ Multi}`を持たせる。`Never`は`never`の操作だけのrowのKindである | [型と Kind](spec/types.md)、[エフェクトと handler](spec/effects.md) |
| 継続の多重度 | 操作ごとに `never` / `once` / `multi` を宣言する。デフォルトは `once` | [エフェクトと handler](spec/effects.md) |
| 継続 | 継続 `k` は普通の関数で、`k v` で再開する。状態のある handler では `k v st` と書く。`once` の `k` は `Lin` の矢印を持ち、`ctl` の節は、戻らない呼び出し (`fail`、`exit` など) で終わる経路を除き、`k` を呼ぶか `drop k` を必ず書く。`fn` の節は `k` を書かず、本体の値で再開する。`multi` の `k` は `Unr` の矢印を持つ | [エフェクトと handler](spec/effects.md) |
| handler の意味 | deep handler。再開した継続の中でも同じ handler が有効なまま | [エフェクトと handler](spec/effects.md) |
| `IO` | `std.Prelude`が宣言する組み込みのexternのエフェクトで、操作は`never`の`io_failed`だけである。`io_failed`は`std.Prelude`の外から見えず、`std.Prelude`の`try_io`だけが`IO`をhandleする。利用者は`IO`をhandleできない。`println`などは`<IO>`を持つ`extern`の関数である | [エフェクトとhandler](spec/effects.md)の「組み込みの `IO`」、[標準ライブラリ](spec/stdlib.md)の「`try_io`」 |
| `Panic` | `core.Prelude`が宣言する組み込みのexternのエフェクトで、値と入力で決まる誤りを表す。整数の桁あふれとゼロ除算、文字列の範囲外の位置、範囲外のスクリプトの引数などを起こしうる関数は、最後の矢印のrowに`Panic`を持つ。操作は`never`の`panicked`だけで、`core.Prelude`の外から見えない。`core.Prelude`の`panic`で起こし、`try_panic`だけがhandleする | [エフェクトとhandler](spec/effects.md)の「組み込みの `Panic`」、[標準ライブラリ](spec/stdlib.md)の「`try_panic`」 |
| `var` | 局所の可変の変数で、ブロックの文 `var x = e` で宣言し、`x <- e` で書き換え、配列の変数は `x[i]` で読み書きする。`var` の地点ごとに合成のエフェクトを1つ作り、変数を使う所はその row を求める | [式](spec/expressions.md) の「`var`」、[エフェクトと handler](spec/effects.md) の「`var` のエフェクト」 |
| 可変参照 | `std.Heap`のセル`Ref h a`は、1つのslotの番地を持つ数えない`Unr`の語である。`Heap h`は抽象エフェクトで、扱うhandlerは`run_heap`だけである。`run_heap`は適用の頭でだけ使え、適用ごとに範囲を持つ新しい定数`h`を作り、`h`が範囲の外へ出るプログラムを断る。各`run_heap`は1つの領域を持ち、領域が終わるまでどのセルも解放しない。領域が終わると、どのセルの値も1度だけ手放す。`get`は所有した値を返し、`set`は古い値を手放し、`swap`は数を変えずに入れ替える。読み書きの記憶の安全は型の規則による。領域の配列の入れ物、数えるセル、世代で確かめる番地は採らない | [標準ライブラリ](spec/stdlib.md)の「`std.Heap`」、[型とKind](spec/types.md)の「`run_heap`の適用」、[オブジェクトモデル](spec/object-model.md)の「領域とchunk」 |
| 暗黙の後始末 | 通常の制御フローでは行わない。例外は2つで、中断では外れるフレームの値を巻き戻しが解放し、戻らない呼び出し (`fail`、`exit` など) で終わる経路では、消費しない `Lin` の値を呼び出しの前で手放す。破棄処理は物体の解放だけで、エフェクトを起こさず、失敗もしない | [線形性](spec/linearity.md) の「暗黙の後始末」、[エフェクトと handler](spec/effects.md) |
| 型付け | Bidirectional Typing + 単一化。トップレベルの関数は引数と戻り値の型注釈が必須。トップレベルの関数の row はシグネチャで決まり、省略した row は `<>` (純粋) である。Kind は推論する | [型と Kind](spec/types.md) |
| 直積型 | レコードは名前的で、`data` のコンストラクタにフィールドの名前を付けて宣言する (`data Person = \| Person { name : String, age : Int }`)。どのコンストラクタにもフィールドの名前を付けられ、射影 `p.name` と更新 `{ p \| age = 31 }` はコンストラクタが1つの型でだけ使える。タプルは構造的なままで、`t.0` で射影する。Unit は 0 要素のタプル `()` である。Kind はフィールドの Kind の join で推論する | [直積型とレコード](spec/records.md) |
| 単相化 | 関数のコードは (関数, 型引数) の instance ごとに単相化し、データの配置は一様のままにする。多相再帰で大きくなる型変数の位置と handler の節の型変数は、一様な位置 (`tobj`) として扱う | [Core IR](spec/core-ir.md) の「変換の規則」 |
| 等価、比較、表示 | 型クラス `Eq`、`Ord`、`Show` を Prelude に置く。`class` と `instance` の宣言、シグネチャの制約 `Eq a =>`、`deriving` を持つ。証拠は Core IR への変換の単相化で決め、実行時の辞書は持たない | [宣言](spec/declarations.md) の「クラスと instance」、[型と Kind](spec/types.md) の「制約」 |
| 数 | `Int` は 64 ビットの符号付き整数、`Float` は IEEE 754 の倍精度の浮動小数である。リテラルは単相で、型はそれぞれ `Int` と `Float` になる。算術は Prelude のクラス `Num` (`+ - *`、`negate`) と `Div` (`/ %`) のメソッドで、`Int`、`Float`、`Byte` がそれぞれ instance を持つ | [型と Kind](spec/types.md) の「数の型」 |
| 文字 | `Char` は Unicode のスカラー値を表し、`Int` とは別の型である。リテラルは `'a'` で、`Num` の instance を持たない。比較と表示は `Eq`、`Ord`、`Show` で、変換と ASCII の判定は `std.Char` にある | [型と Kind](spec/types.md) の「数の型」、[標準ライブラリ](spec/stdlib.md) の「`std.Char`」 |
| 文字列 | `String`は常に妥当なUTF-8である。位置はUTF-8のバイトの位置の`Int`で、位置専用の型は持たない。文字の境界でない位置は、`char_at`、`slice`、`truncate`が`Panic`で断る。externは小さい核 (検証付きのデコード、エンコード、バイト長、位置から文字を読む操作、境界を検査する切り出し、境界を検査する切り詰め) にとどめ、ほかの関数はemlで書く | [標準ライブラリ](spec/stdlib.md)の「`String`」、[内部の機能](spec/internal.md)の「externの境界」 |
| バイト | `Byte` は 0 から 255 の整数を表し、`Int` とは別の型である。リテラルは `65u8` と `'a'u8` で、`Eq`、`Ord`、`Show` を持つ。算術の `Num` と `Div` は、結果が 0 から 255 の外なら `Panic` を起こす。ビット演算は Prelude のクラス `Bits` で、`Int` と `Byte` が instance を持つ | [型と Kind](spec/types.md) の「数の型」、[字句](spec/lexical.md) の「数値と文字」、[宣言](spec/declarations.md) の「Prelude のクラス」 |
| バイト列 | `Bytes` は `Unr` で意味の上で書き換わらないバイトの列である。`String` と同じ物体の形を持つ別の種類で、変換は中身を写すか、一意なら種類だけを書き換える。更新は、RC が 1 ならその場で書き換え、そうでなければ写す | [標準ライブラリ](spec/stdlib.md) の「`Bytes`」、[オブジェクトモデル](spec/object-model.md) の「バイト列と文字列」 |
| ハンドル | 標準入出力のハンドル `Stdin`、`Stdout`、`Stderr` とファイルのハンドル `FileIn.FileIn`、`FileOut.FileOut` は `Lin` の型で、型ごとに1つのモジュールを持つ。文字列を読み書きする関数が短い名前を持ち、バイト列向けの関数は `_bytes` を足す。読む関数はハンドルを借りて結果を先に返し、書く関数はデータを借りてハンドルを返す。標準のストリームごとに、生きているハンドルは高々1つである。標準出力の書き込みの buffer は Host が持ち、`println` と共有する。`FileOut` は自分の buffer を持ち、閉じずに手放しても書き出す | [標準ライブラリ](spec/stdlib.md) の「ハンドル」 |
| 配列 | `Array a` と `MutArray a` は Prelude の extern の型である。`Array` は意味の上で書き換わらず、Kind は要素に従う。`MutArray` は Kind が常に `Lin` で、線形に受け渡して使う。`UnboxedArray a` と `MutUnboxedArray a` も同じ形の型で、要素の型は `Float` と `Int` だけである。要素は箱に入らず、生の 8 バイトの語で並ぶ | [標準ライブラリ](spec/stdlib.md) の「`std.Array`」「`std.MutArray`」「`std.UnboxedArray`」「`std.MutUnboxedArray`」 |
| 取り消しと時間 | `shield`に入ってからタスクが最初に開くスコープは境目で、外からの取り消しは境目で止まる。境目とその内側のスコープ自身の旗 (期限、子の失敗、`cancel_scope`) は`shield`の中でも届く。時間は今からの長さを`Int`のミリ秒で表す。時計は`eml run`ではいつも本物である。時計に既定はなく、仮想の時計とテストのdriverはテストのハーネスが選ぶ。仮想の時計はすべてのタスクが待つときだけ進む | [標準ライブラリ](spec/stdlib.md)の「取り消し」「時間」、[I/O](spec/io.md)の「時計とdriver」 |
| CPUの仕事 | `Async.compute f`は`f ()`を、子が1つの`par`と同じ仕事として動かし、呼んだタスクだけを継続として待たせる。待つ間、workerはほかのタスクを動かす。`f`のrowは`<Panic>`なので、`IO`と`Async`は起こせない。仕事の`Panic`は、呼んだタスクで起こし直す。取り消しは仕事が終わってから届く。`Panic`でない実行時エラーはrunを止める | [標準ライブラリ](spec/stdlib.md) の「`compute`」、[スケジューラ](spec/scheduler.md) の「`compute`の仕事」 |
| タスクごとの上限 | `Async`のタスクの中で深さの上限を超えると、runを止めずに、そのタスクにIOの失敗`ResourceLimit`を起こす。`try_io`と`try_all`で捕まえられる。失敗は関数のエントリで起こし、継続の再開とhandlerの出入りのためにEPが作る補助の関数のエントリでは、次の関数まで延ばす。タスクの外の深さの上限と、メモリの上限はrunを止める | [標準ライブラリ](spec/stdlib.md)の「タスクの上限」、[ネイティブの実行系](spec/native.md)の「タスクの上限」 |
| channel と共有の数 | `std.Chan` の `Chan a` は登録表の添字を持つ `Unr` の即値で、Kind は `a` によらず `Unr` である。channel は `close` で放す資源で、閉じて空になった時点でその場で放し、閉じないままの channel は run の終わりに放す。受け手の決まらない値 (channel の品物とタスクの結果) は、値を預かる構造の論理的な worker ID を途中の持ち主にして移す。共有して書き換える数は `std.Atomic.Counter` だけである | [標準ライブラリ](spec/stdlib.md) の「`std.Chan`」「`std.Atomic`」、[タスク](spec/tasks.md) の「channel」、[オブジェクトモデル](spec/object-model.md) の「論理的な worker ID」 |
| ネットワークとシグナル | `std.Net` の `TcpListener` と `TcpStream` は `Lin` の `Foreign` で、落とすとソケットを閉じる。待つ関数はどれも取り消しの地点で、`_within` の版は結果を `Option` に包み、`None` は期限が過ぎたことだけを表す。拒まれた接続 (`ConnectionRefused`)、reset、使用中の番地、時間切れは IO の失敗の種類で分ける。driver が受け付けで終えた操作は、待たずに続ける。読みは buffer の空きにそのまま読み、`write_bytes` は書いた `Bytes` を写さずに返す。`std.Signal.wait` はシグナルを貯めず、同じシグナルを待つタスクをすべて起こす。待つタスクがなければ、Ctrl-C は run を止めて 130 で、SIGTERM と Windows のコンソールを閉じること・シャットダウンは、同じ止め方で 143 で終わる | [標準ライブラリ](spec/stdlib.md) の「`std.Net`」「`std.Signal`」、[タスク](spec/tasks.md) の「操作の記録」[スケジューラ](spec/scheduler.md)の「上限と割り込み」 |
| ファイルと子の pipe | `std.Stream` の `Reader` と `Writer` は `Lin` の `Foreign` で、通常のファイルと子の pipe の端に共通である。開くのは通常のファイルだけで、ファイルの読み書きはプールのスレッドが行い、走り出した仕事は取り消せない。`std.Exec` は子を driver の上で起動して待ち、標準入力、標準出力、標準エラーの pipe を `Stream` の端として取り出す。`Cmd` は `.|` でパイプラインを組み、標準入出力をファイルや前の段へ向けられる。仮想の時計の run では `Exec` の起動が失敗する | [標準ライブラリ](spec/stdlib.md) の「`std.Stream`」「`std.Exec`」「`Proc`」、[I/O](spec/io.md) の「時計と driver」 |
| TLS | `std.Tls`はクライアントだけを持つ。TLSの状態`Tls.Conn`はI/Oを持たない`Lin`の`Foreign`で、ソケットの読み書き、待ち、取り消し、期限は`std.Net`のものを使い、`std/Tls.em`が両者の間でバイトを汲む。close_notifyのないEOFはIOの失敗にする。サーバーの証明書はOSの検証器で確かめ、OSの根に加えて渡したPEMのCAを信頼する。接続の設定とhandshakeはブロックする呼び出しのプールで動く | [標準ライブラリ](spec/stdlib.md) の「`std.Tls`」 |
| HTTP | `std.Http` は `Net` と `Tls` の上に eml で書いた HTTP/1.1 のクライアントで、extern を持たない。要求ごとに `Connection: close` で接続を開いて閉じる。本文は `Transfer-Encoding`、`Content-Length`、EOF の順に区切り、1つの `Bytes` に読む。リダイレクトは回数の上限まで追い、https から http へは追わない | [標準ライブラリ](spec/stdlib.md) の「`std.Http`」 |
| テスト | `std.Test`は、`extern`を持たずemlで書いたテストのライブラリである。確かめの失敗は再開するエフェクト`Check`の操作で、`run`が記録をすぐ書いてテストを続ける。テストはエントリのファイルの`main`が明示の列に並べ、`run`はテストごとに`Panic`を捕まえ、最後の行に要約を書き、失敗があれば終了コード1で終わる。走らせ手が頼るのは要約の行と終了コードだけである ([標準ライブラリ](spec/stdlib.md)の「`std.Test`」) |
| GUI | `std.Gui`は、OSのtoolkit (Qt 6、Windows App SDK 2のWinUI 3、AppKit) を1つの汎用の層で包み、3つに共通のウィジェットだけを持つ。配置は自動で置くTaffyのgridである。プログラムはhandler `Gui.run`の下で直接の形でUIを1回だけ組み、ハンドルを通してウィジェットを変え、`Gui.wait`でメッセージを取り出す。ネイティブのループはメインのworkerの1回の`Park::wait`の中で回る。toolkitはcfgのfeatureで切り替え、`Plugin`のtraitは持たない。Qtは動的にだけリンクする | [標準ライブラリ](spec/stdlib.md)の「`std.Gui`」、[ネイティブの実行系](spec/native.md)の「GUIのPark」、[配布とGUIの前提](implementation/distribution.md) |
| Cの関数 | 利用者のモジュールに`extern "C"`でCの関数と不透明なハンドルの型を宣言する。型の対応は決まった表だけで、Cの整数の幅は`Int as int`と書く。配列、`String`、`Bytes`は本体のポインタだけを渡し、`Lin`の引数は借りて結果の組で返す。`blocking`を付けた関数は、呼んだタスクだけを止めてdriverのプールのスレッドで呼ぶ。ライブラリは`link on <os>`と`--link`で指定する。ネイティブのコードはCの関数を直に呼ぶ | [unsafeの機能](spec/unsafe.md)の「`extern "C"`」、[ネイティブの実行系](spec/native.md)の「Cの関数の呼び出し」 |

### 構文

構文は、次の3つを目標に設計した。

- 「線形型 × 代数的エフェクト」のプログラムが自然に読み書きできること
- 日常のスクリプト (テキスト・ファイル処理、シェル自動化、データ変換、ネットワーク・並行) が短く安全に書けること
- 文法に曖昧さがなく、rowan とイベント方式のパーサで素直に実装できること

| 領域 | 決定 | 詳細 |
|---|---|---|
| 全体の方針 | Haskell 流を土台にする。F# から、逐次実行 (`do` なしで行を並べる)、`\|>` のパイプライン、`match` / `handle` の `with` と `\|` の枝、`List.map` 形式のモジュール修飾を借りる | [文法](spec/grammar.md) |
| レイアウト | オフサイドルール。開始トークン (`=` `->` `with` `then` `else` `where`) で行が終わり、次の行が深いときだけブロックを開く | [レイアウト規則](spec/layout.md) |
| トップレベルのシグネチャ | Haskell / Idris と同じく、別の行に書く。必須であることは HIR で検査する。複数の等式で定義できる | [宣言](spec/declarations.md) |
| ラムダ | `fn x y -> e` | [式](spec/expressions.md) |
| `if` | then 節が `Unit` なら `else` を省略できる | [式](spec/expressions.md) |
| `match` / handler の枝 | `\|` を必須にし、字下げする。1行でも書ける。直和型の宣言も同じ形 | [式](spec/expressions.md)、[宣言](spec/declarations.md) |
| 型の宣言 | `data` は直和型、`type` は型の別名 | [宣言](spec/declarations.md) |
| エフェクトの宣言 | `effect Name a where` の後に操作を並べる。操作のカリー化を許す | [宣言](spec/declarations.md) |
| `use` | ブロックの残りを、最後の引数のラムダとして渡す糖衣構文 | [式](spec/expressions.md) |
| handler の節 | 操作の節は `\| ctl op x k -> …` (継続を操作する) か `\| fn op x -> …` (本体の値ですぐに再開する) で、`return` の節にはどちらも書かない。名前は Koka に合わせた | [式](spec/expressions.md) |
| ローカル関数 | `let f x = …` で定義し、`and g y = …` で続けた組は互いに呼び合える (OCaml の `let rec … and …` と同じ) | [式](spec/expressions.md) |
| パラメータ付き handler | `handle e from init with`。状態を handler が持ち、節の最後の引数で受ける。状態のある handler では `k v st` で次の状態を渡す。状態があるかどうかは `from` の有無で決まる | [式](spec/expressions.md) |
| 線形値の受け渡し | 糖衣構文はない。`FileIn` を持つ生産者は `Iter` で書ける (`tests/ui/run/std/iter_file/`)。糖衣は [ロードマップ](future/roadmap.md) の「言語機能と構文」の項目にある。再束縛、`use`、パラメータ付き handler で吸収する | [式](spec/expressions.md) |
| 文字列 | 補間は `"\{x}"`。複数行の `"""`、raw の `r"..."` | [字句](spec/lexical.md) |
| コマンドリテラル | バッククォート。シェルを介さず、引数のリストを組む (Julia 方式)。空白で引数を分け、`'…'` で空白をまとめ、穴 `\{e}` は `String` だけを受ける。値は`std.Prelude`の`Cmd`で、`std.Proc` が起動する | [字句](spec/lexical.md)、[式](spec/expressions.md) |
| fixity | ユーザーが宣言する。優先順位は整数 0〜9。CST では演算子の列を平たいまま持ち、HIR で組み直す | [宣言](spec/declarations.md)、[式](spec/expressions.md) |
| モジュール | 1ファイル = 1モジュール。`pub`で公開する。`pub abstract`の型とエフェクトは名前だけを公開し、コンストラクタと操作をモジュールの中に隠す。importは既定で修飾付き。標準ライブラリは組み込みのパッケージ`core`と`std`である。そのモジュールはパッケージの名前を前に置いてimportし (`import std.Fs`)、修飾付きで使う。2つのPreludeはimportなしで見える。パッケージは`eml.toml`を持つディレクトリで、1つのライブラリ (`src/`) とエントリを持ち、依存をパスで指す。依存のモジュールはキーを前に置いてimportし (`import compiler.Base.Vec`)、パッケージ自身のモジュールは前置きなしでimportする ([モジュールと名前解決](spec/modules.md)の「パッケージ」)。importの循環は、1つのパッケージの1つのディレクトリのモジュールの間でだけ許す | [モジュールと名前解決](spec/modules.md) |
| 組み込みの宣言 | 修飾子`extern`で組み込みの関数、型、エフェクトを宣言する (`pub extern println : String -> <IO> Unit`)。ABIの文字列を付けた`extern "C"`はCの関数の宣言で、`unsafe`の許しを持つパッケージに書ける ([unsafeの機能](spec/unsafe.md)の「`unsafe`の許し」)。標準ライブラリはバイナリに埋め込んだ`core/`と`std/`のツリーから読み、Preludeは`core/Prelude.em`と`std/Prelude.em`の2つである。パッケージ`core`は、プロセスの外に届くエフェクトを持たない。ファイルを読む操作は標準ライブラリのモジュール`FileIn` (`FileIn.open`など) に、パスで済む操作は`Fs` (`Fs.read_text`など) にある | [宣言](spec/declarations.md)、[モジュールと名前解決](spec/modules.md)、[内部の機能](spec/internal.md)、[unsafeの機能](spec/unsafe.md) |
| 並行処理 | 新しい構文は追加しない。エフェクトにより直接の形で書ける | [式](spec/expressions.md) |
| コメント | `--` と、入れ子にできる `{- -}` | [字句](spec/lexical.md) |

### コンパイラと実行系

処理系はバッチ型のパイプラインで、各段階を純粋な関数にし、後でクエリ化 (salsaなど) できるようにしてある。実行系は、型付きCore IR (前向きの辺だけを持つ基本ブロックの列で、エフェクトを明示する) をEPの後にLIR (RCとboxを明示し、エフェクトの命令を持たない) に写し、LIRをCraneliftで機械語にして実行する。メモリはPerceus方式の参照カウントで管理し、`Lin`の値を2回消費することはない。実行系はworkerごとにOSのスレッドとヒープを持ち、`par`の右の子を、昇格したときに自分のworkerのdeckに載せ、空いているworkerがそれを取る ([スケジューラ](spec/scheduler.md)の「`par`のforkとjoin」)。`Async`のタスクは`start`のときにworker 1..N-1を順に回して置き、終わるまでそこで動く ([タスク](spec/tasks.md)の「`Async`のタスク」)。runを呼んだスレッドの上のメインのworkerは、`Async.start_on_main`で始めたタスクを動かす ([スケジューラ](spec/scheduler.md)の「メインのworker」)。複数のworkerがOSのスレッドの上でタスクを動かす。詳細は[コンパイラの構成](implementation/architecture.md)、[Core IR](spec/core-ir.md)、[LIR](spec/lir.md)、[ネイティブの実行系](spec/native.md)、[オブジェクトモデル](spec/object-model.md)、[マルチコア対応の設計](future/multicore.md)にある。

| 領域 | 決定 | 詳細 |
|---|---|---|
| 対応するOS | Windows 10 1809以降、Linux 6.12以降、macOS 26以降。後の段はこれらの版の機能に頼ってよい。ネイティブのGUIはWindows 11を要る | [テスト戦略](implementation/testing.md)の「OSごとのテスト」 |
| AOTと配布 | `eml build`は、`cranelift-object`で書いたobjectを、配布物に同梱した実行系の静的ライブラリの変種 (`base`、`tls`、`gui`、`tls+gui`) の1つとシステムのリンカでつなぐ。組むのはコンパイラ自身の対象のアプリだけである。ABIが合うことはリンクの時に記号で確かめる。配布物はリリースのアーカイブと`nix build`のパッケージで、どちらも実行系のライブラリと通知のファイルを持つ | [ビルド](spec/build.md)、[ネイティブの実行系](spec/native.md)の「ABIの識別子」、[配布とGUIの前提](implementation/distribution.md) |
| プロファイラ | 時間のプロファイラは生成コードを変えない。samplerのスレッドがworkerにSIGPROFを送り、ハンドラは自分のスレッドのフレームポインタの鎖をたどる。samplerはプロファイル用のビルド (`.cargo/prof.toml`が立てる`cfg(eml_prof)`) にだけあり、既定のビルドはsamplerを持たず、そのための費用も払わない。記録を読む道具はどのビルドにもある | [プロファイラ](spec/profile.md)、[コンパイラの構成](implementation/architecture.md)の「リポジトリ」 |
| フロントエンドの継ぎ目 | `check`、`run`、`build`の`--front PROGRAM`は、別のプロセスのフロントエンドを起こしてLIRのテキストを受け取る。フロントエンドは足りないモジュールの鍵を返し、バックエンドは答えを足した要求を送り直す。フロントエンドは信頼する側にあり、バックエンドのverifierは頑健さのためにあって、安全の境界ではない | [継ぎ目](spec/seam.md)、[LIR](spec/lir.md)の「エンジンの約束」 |
| セルフホスト | コンパイラと実行系をemlで書き、そのコンパイラで自分自身を組む。コード生成はCraneliftを使い続け、Rustは薄いshimだけになる。道の間に守る規則と基準は条件ごとに書く | [セルフホストの設計](future/selfhost.md)、[ロードマップ](future/roadmap.md)の「段の列」 |

## 用語

| 用語 | 意味 |
|---|---|
| `Unr` / `Lin` | 型の線形性を表す Kind の要素。`Unr ≤ Lin`。`Lin` の値はちょうど1回使わなければならない |
| row | 関数が起こし得るエフェクトの並び。`<IO>` は閉じた row、`<IO \| e>` は row 変数 `e` で開いた row |
| `Row<s>` | row の Kind。`s ∈ {Never ≤ Once ≤ Multi}` は、その row に含まれてよい操作の上限を表す |
| 多重度 | 操作ごとに宣言する `never` / `once` / `multi`。handler 側の継続 `k` の有無と線形性 (`once` なら `Lin`、`multi` なら `Unr`、`never` には `k` がない) を決める |
| 持ち越し規則 | 操作の呼び出しをまたいで生きていてよい値の規則。`multi` の操作をまたげるのは `Unr` の値だけである |
| 中断 | 継続が再開されずに捨てられること。`never` の操作、`try_io` が捕まえる IO の失敗、`exit` は、継続を組み立てずに、タスクのスタックを行き先のフレームまで巻き戻す。`drop k` は継続を捨てる。どちらも、捨てたフレームや継続が持っていた値を解放する |
| 戻らない呼び出し | 型スキームを持つ宣言を引数をそろえて呼ぶ呼び出しで、結果の型が、宣言の型のほかの所に現れない制約のない型変数であるもの (`fail`、`exit`)。その型の値を作れないので、普通には戻らない。この呼び出しで終わる経路では、消費しない `Lin` の値を手放さなくてよい |
| 破棄処理 | `Lin` 型に宣言された捨て方。標準ライブラリのリソース `FileIn.FileIn` では `FileIn.close` |
| deep handler | 再開した継続の中でも同じ handler が有効なままの handler |
| パラメータ付き handler | `handle e from init with` の形で、状態を節の最後の引数として受け渡す handler。状態は handler の実行ごとの evidence に置き、脱糖しない |
| レイアウト段 | lexer と parser の間で、仮想トークン `OPEN` / `SEP` / `CLOSE` (コードでは `LAYOUT_OPEN` / `LAYOUT_SEP` / `LAYOUT_CLOSE`) を挿入する段 |
| Perceus | 参照カウントの`dup` / `decref` / `release`を静的に挿入する方式。reuse analysisも持つ ([LIR](spec/lir.md)の「reuse」)。読むだけの関数は引数を借りて受け取る ([LIR](spec/lir.md)の「借用の推論」) |
| Core IR | 型付き HIR から変換する、前向きの辺だけを持つ基本ブロックの列の IR。すべての中間値に名前を付け、エフェクトの命令を明示する。RC と box は持たない |
| LIR | EPの後のCore IRから写す、基本ブロックの列のIR。エフェクトの命令を持たず、box、RCの命令、末尾呼び出しを明示する。ネイティブのコード生成器の入力である |
| worker | タスクを動かすOSのスレッド1つ。自分の`Ctx`とヒープを持ち、スケジューラの下で仕事を取る。分かれたrunでは、runを呼んだスレッドの上のメインのworkerが、固定したタスクだけを動かすworkerとして1つ加わる。[マルチコア対応の設計](future/multicore.md)の「スレッドとworker」にある |
