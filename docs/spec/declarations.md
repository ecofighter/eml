# 宣言

位置づけ: 規範。

トップレベルに書く宣言 (シグネチャと等式、`data` と `type`、`effect`、`extern`、fixity、クラスと instance、`pub`) の構文と、HIR で行う検査と脱糖を定める。文法は [文法](grammar.md) にある。

## シグネチャと等式

```haskell
len : List a -> <Panic> Int
len [] = 0
len (_ :: rest) = 1 + len rest
```

シグネチャは Haskell / Idris と同じく、等式とは別の行に書く。1つの関数を複数の等式で定義できる。

- トップレベルの関数と値は、シグネチャが必須である ([型と Kind](types.md) の「推論」)。構文上はシグネチャと等式が別の item なので、HIR で次を検査する
  - シグネチャのない等式 (E1004)
  - 等式のないシグネチャ (E1005)。`extern` のシグネチャは除く
  - 同じ名前の等式が連続していない (間に別の item がある) (E1018)。`extern` のシグネチャの等式は除く
  - シグネチャと等式が隣り合っていない (E1019)。`extern` のシグネチャの等式は除く
  - 等式ごとに引数の個数が違う (E1020)
- 診断には、シグネチャの追加を提案する help を付ける
- 複数の等式は、HIR で「引数のタプルに対する `match`」1つに脱糖する。網羅性と線形性の検査は、その `match` に対して行う
- ローカルの `let` は、注釈なしで推論する
- 引数のない値 (`pi : Int`、`pi = 3`) も書ける。「引数のない関数は `()` を取る」という規約は、エフェクトを持つ計算に使う
- 値の本体は空の row `<>` で検査する。値は参照するたびに計算する純粋な式で、型に row を書く場所がないためである。そのため、値の本体で `Panic` を起こしうる計算 (`80 * 2` など) をすると E2002 になる。E2002 の help は、`()` を取る関数にするよう促す ([エフェクトと handler](effects.md) の「組み込みの `Panic`」)

シグネチャを複数の行に分けるときは、`->` を行の先頭に置く。

```haskell
fold_lines : String
  -> (a -> String -> a)
  -> a
  -> <IO> a
```

`->` は [レイアウト規則](layout.md) のブロックの開始トークンなので、`->` で行を終えて次の行を同じ列に揃えると、字下げしたブロックが必要というエラー (E0009) になる。行末の `->` の E0009 には、次の行をより深く字下げするか、型なら `->` を次の行の先頭に置くよう促す help を付ける (行末の `->` はラムダや `match` の枝にもあるので、どちらにも当てはまる言い方にする)。次の行が閉じる側のトークン (閉じ括弧や `,`) で始まるときは、深く字下げしても直らないので help を付けない ([レイアウト規則](layout.md) の規則 3)。揃えた行がさらに `->` で終わっても、E0009 は最初の1件だけ出す ([コンパイラの構成](../implementation/architecture.md) の「構文解析の回復」)。

## `data` と `type`

```haskell
data Option a =
  | None
  | Some a

data Color = | Red | Green | Blue

-- Prelude の宣言。コンストラクタ `::` は Prelude だけが宣言できる
pub infixr 5 ::

pub data List a =
  | Nil
  | a :: List a
  deriving (Eq, Ord)

data Shape =
  | Circle { radius : Int }
  | Rect { width : Int, height : Int }
  | Empty
```

- `data` は名前的な直和型である。各選択肢は `|` で始める。選択肢は字下げしたブロックにも、同じ行にも並べられる
- 中置のコンストラクタは、`:` で始まる演算子で宣言できる。両側には型の適用を書ける (`| List a :+ L a`)
- コンストラクタ `::` は、Prelude の `List` だけの名前である (Haskell の `:` と同じ)。Prelude 以外のモジュールでコンストラクタ `::` を宣言すると、宣言ごとに E1044 にする。そのコンストラクタは宣言したものとして置き、そのモジュールの `::` の使用には誤りを重ねない。予約により、誤りのないプログラムでは、`x :: xs` は式でもパターンでも、どのモジュールでも Prelude の `::` を指す。`::` を宣言するモジュールが Prelude だけになるためである。名前の引き方は変えない
  - 予約する理由は2つある。1つ目に、自分の `::` を定義したモジュールでは、Prelude のリストを頭と残りに分解する書き方がなくなる。修飾した演算子の構文 (`Prelude.::`) はないためである。2つ目に、2つのモジュールが `::` を定義すると、表示の表が両方を `Prelude.::` と `Main.::` に修飾し、診断と網羅性の例に書けない形が出る
  - `Nil` は予約しない。自分の `Nil` は Prelude の `Nil` を隠す。Prelude の空のリストは `[]` か `Prelude.Nil` で書ける
- 型とコンストラクタは別の名前空間にあるので、同じ名前を付けられる ([モジュールと名前解決](modules.md))
- 選択肢のコンストラクタには、名前付きのフィールドを `{ name : T, … }` の形で書ける。フィールドの後に型の atom は続けない。どの選択肢にも書け、位置のコンストラクタや中置のコンストラクタと同じ `data` に混ぜてよい。`{}` (フィールドが0個) も書ける。同じコンストラクタの中で同じフィールドの名前を2回書くと E1045 にする。作る式、射影、更新、パターンは [直積型とレコード](records.md) にある
- `data` の型引数は、型の型引数 (`a`) と row の型引数 (`<e>`) を宣言の順に混ぜて書ける。row の型引数を持つ型は、使うときも row の位置に `<…>` を書く。省略はできない ([型と Kind](types.md) の「row の型引数」)
- 型引数の後、`=` の前に `: Lin` と書くと、その型の Kind を `Lin` に宣言する。`: Unr` は E0004、ほかの名前は E1049 である ([型と Kind](types.md) の「`Lin` の宣言」)
- `extern data` に書けるのは型変数の型引数だけで、row の型引数も Kind の宣言も書けない。extern の型の Kind は処理系の表が決める
- `type` は型の別名の構文として予約する。型の別名は実装しておらず、`type` の宣言は HIR が E0004 にする ([ロードマップ](../future/roadmap.md) の「言語機能と構文」)
- `extern` でない `data` に `=` がないものは、値を作れない型になるので E1025 とする。どのモジュールでも同じである
- `Int`、`String`、`Unit` は `Prelude` の、`FileIn` は標準ライブラリのモジュール `FileIn` の `extern data` で、`Bool` は `Prelude` の `data Bool = | False | True` である (下の「`extern`」)。`List`、`Option`、`Result`、`Either` も `Prelude` の `data` である (下の「Prelude のクラス」)。コマンドリテラルの値の `Cmd` と、その欄の型 `StderrMode` も `Prelude` の `data` である ([式](expressions.md) の「コマンドリテラル」)

## `effect`

```haskell
effect State s where
  get : Unit -> s
  put : s -> Unit

effect Log where
  log : Level -> String -> Unit

effect Fail where
  never fail : String -> a
```

- 多重度は `never` / `once` / `multi` を操作の前に付ける。省略したら `once` とする。多重度の意味は [エフェクトと handler](effects.md) で定める
- エフェクトは型引数を持てる (`effect State s`)。型引数は型だけで、row を引数に取るエフェクトは書けない。型引数の名前が重複したら E1003 にする
- 操作のシグネチャで、エフェクトの型引数と同じ名前の型変数はその型引数を指す。ほかの型変数は、操作ごとに暗黙に量化する
- row の中のエフェクトには、宣言と同じ個数の型引数を付ける (`<State Int>`)。個数が違えば E1015 にする
- **操作のカリー化を許す。** 操作の引数の個数は、シグネチャの一番外側の `->` の数とする
- 操作のシグネチャの一番外側の `->` には row を書けない (書いたら E1007)。シグネチャが関数型でない場合も E1007 である。カリー化した操作では、この規則を外側のすべての `->` に適用する
- `never` の操作の結果の型は、宣言で自由な型変数として書く (`never fail : String -> a`)。結果の型は操作自身の型変数で、引数に現れてはならない。エフェクトの型引数は、呼び出した側が自由に選べないので、結果の型に使えない (E1008)
- エフェクトの操作は、値の名前空間に置くトップレベルの値である。名前の重複の扱いは [モジュールと名前解決](modules.md) の「名前空間」にある

## `extern`

```haskell
pub extern data Int
pub extern effect IO where
  never io_failed : IOErrorKind -> String -> a
pub extern println : String -> <IO> Unit
```

`extern` は、処理系が実装を持つ組み込みを宣言する修飾子である。`pub` の後に書き、宣言は次の3つの形だけである。

- 等式のないシグネチャ (`pub extern println : String -> <IO> Unit`)。実装は処理系が持ち、eml のコードで本体は書かない
- `=` のない `data` (`pub extern data Int`、`pub extern data Array a`)。型引数は型変数だけで、値の表し方と Kind は処理系が決める
- 型引数のない `effect`。`where` と操作の並びを書ける (`pub extern effect IO where …`)。型引数と `=` は書けない (E0011、``` `extern effect` cannot have parameters or `=` ```)

extern のエフェクトに型引数を持たせないのは、row の中で重なったラベルを1つにまとめる規則が、型引数のないエフェクトでだけ正しいためである。これ以外の位置の `extern` は構文エラー (E0011) になる ([文法](grammar.md))。extern の型は型引数を書ける。`Array a` のような要素の型を持つ型があるためで、型引数は共変である。ただし、型引数が Kind に効かないハンドルの型 (`Std.Chan.Chan a`) の型引数は両方である ([型と Kind](types.md) の「Kind」)。

- ABI も属性もない `extern` は、標準ライブラリ ([モジュールと名前解決](modules.md) の「標準ライブラリ」) のモジュールにだけ書ける。`extern "C"` はどのモジュールにも書ける (下の「`extern "C"`」)。ユーザーのモジュールに ABI のない `extern` を書くと、宣言ごとに E1033 にする。help で `extern` を外すよう示すが、外すと E1005 や E1025 になるので自動の修正にはしない。宣言は extern として読み、E1005、E1025、`where` がないことの誤りは重ねて出さない。extern のシグネチャに続く等式は、離れていても読み捨て、E1018 と E1019 も出さない。E1033 は宣言ごとに1つで、その宣言を使った位置には重ねない。handler の節の先頭にユーザーの extern の関数を書いても、E1009 を重ねずに節を捨てる
- extern の宣言は、処理系が持つ表の行を、モジュールの正式な名前で修飾した名前 (`Prelude.println`、`Std.FileIn.open`) で指す。表にない名前や、表の行と食い違う宣言は処理系の誤りで、診断ではなくテストで防ぐ
- extern でない宣言の規則は変わらない。等式のないシグネチャは E1005、`=` のない `data` は E1025 で、`Prelude` を含むすべてのモジュールで同じである。extern でない `effect` には、`where` と操作が要る
- externの関数の型は、ほかの関数と同じくシグネチャから決まる。引数のそろった呼び出しは、emlのコードを呼び返さずにその場で実行される。ただし、`try_io`が捕まえる種類の誤りで失敗すると実行系が`io_failed`の節のエントリを呼び、`exit`は中断を始める ([ネイティブの実行系](native.md)の「externの失敗」)。`Std.Par.par`と、`Async`の命令で実行する95個のexternの行 (`Std.Async`の37行、`Std.Chan`の6行、`Std.Atomic`の4行、`Std.Net`の19行、`Std.Stream`の15行、`Std.Exec`の11行、`Std.Tls`の3行) は、その場で実行しない。`Std.Par.par`の引数のそろった呼び出しは`par`の命令になり、受け取った2つの閉包を子として呼ぶ ([Core IR](core-ir.md)の「`par`の呼び出し」)。95行の呼び出しは実行系のタスクのエントリを呼び ([ネイティブの実行系](native.md)の「タスク」)、タスクを作るか起こしてほかのタスクに切り替える ([タスク](tasks.md)の「`Async`のタスク」)。`Std.Chan.chan_cell`と`Std.Async.job_cell`は即値を写すだけの普通のexternである
- extern の関数の引数の数は、シグネチャの一番外側の `->` の数である。処理系の表の行は同じ数の引数を持ち、食い違いはテストで防ぐ。結果の型を関数型にはしない (矢印がそのまま引数に数えられる)
- externの関数の引数の型に現れる型変数は、Kindのスキームで`Unr`に固定する。本体がないので、externが引数をどう使うかをKindに推論できないためである (操作の引数と同じ考えである)。そのため、`Lin`の要素の`Array`にはどの関数も使えない。結果だけに現れる型変数 (`exit`と`panic`の結果、`MutArray.empty`の要素) は固定しない。関数型の引数の矢印のKindも型変数でないので固定せず、`Std.Par.par`の子の閉包は`Lin`の値を捕まえてよい。
  - 関数型の引数 (コールバック) の最後の結果にだけ現れる型変数も固定しない。コールバックの結果は、externがemlのコードから受け取る値で、externは受け取った結果をそれぞれ高々1回だけ使う義務を負うためである。落とす場合も、`Lin`の値を持つフレームの巻き戻しと同じ後始末になる ([線形性](linearity.md) の「暗黙の後始末」)。例えば`Std.Par.par`は、各子の結果を組にちょうど1回入れるか、子が`Panic`を起こしたときに1回手放すので、子は`Lin`の値を返してよい
  - コールバックの引数の型変数と、矢印の row の型引数は固定したままである。どちらも、extern がコールバックに渡す値や起こす操作に現れるためである
  - 処理系の表で「預かる」印を付けた引数の型変数も固定しない。預かる引数の型引数の値を、処理系は写さず、中身も見ない。引数を消費する行は、その値を持ち、後でほかの行の結果として高々1回 eml のコードへ返すか、使わずに落とす。引数を借りる行は読むだけで、持たない。返した値は新しい束縛になり、その型の規則で1回使われる。落とすときは、コールバックの結果と同じ後始末になる。`Std.Async.finish_ok : a -> <IO> Unit` はタスクの結果の値を預かって持ち、`take_result : Task a -> <IO, Panic> a` はハンドルを預かって消費し、同じセルに持っていた値を返す。`task_cell : Task a -> (Cell, Task a)` はハンドルを預かって借りる。預かった値を返す行の結果の型が、預けた値の型と合うことは、処理系は確かめない。預ける行と返す行を `pub` にせず、包む関数のシグネチャで型変数を結ぶ標準ライブラリが保つ。どの行がどの引数を預かるかは [標準ライブラリ](stdlib.md) の「extern の境界」にある
  - 型引数が値の Kind に効かないハンドルの型 (`Std.Chan.Chan a`、`Std.Async.Job a`) の型引数の中の型変数も固定しない。処理系はハンドルの即値だけを読み、中身の値には触れないためである。`Chan a` 自身の Kind は `a` によらず `Unr`、`Job a` 自身の Kind は `a` によらず `Lin` である ([型と Kind](types.md) の「Kind」)。処理系は、型引数が Kind に効かないこと (`kind_follows_params` が偽) を、その型引数を両方の変位にする印にも使う。中身の値の Kind に効く型引数を持ち、共有する表を指すハンドルの型を足すときは、変位を別の印で決めるように直す
  - 預かる引数の型の中の矢印には、閉じたrowを書いてよい。処理系は預かった閉包や継続を呼ばず、名前で呼ぶ標準ライブラリの関数が後で呼ぶので、rowはその関数の型が決める。預からない引数の矢印のrowは空である。ただし、`Std.Par.par`の子と`Std.Async.fork_job`の仕事の矢印だけは、`Panic`だけのrowを書いてよい。この2行だけが、子と仕事の底に、捕まえない`Panic`を運ぶ地点を持つためである ([ネイティブの実行系](native.md)の「`par`」、[スケジューラ](scheduler.md)の「`compute` の仕事」)。ほかの行がコールバックに`Panic`を書くには、同じ底を足し、この文とテストの対象を同じ変更で直す。どちらもテストで防ぐ

instance の `where` のブロックには、メソッドを処理系の表の行に結ぶ `extern` の行も書ける (`extern (==)`。下の「`instance`」)。

```haskell
instance Eq Int where
  extern (==)
  extern (!=)
```

- 行の名前は `<モジュールの正式な名前>.<クラス> <型>.<メソッド>` (`Prelude.Eq Int.==`) である。クラスと型は、その instance のモジュールで書いた名前である
- 行の型は、クラスのメソッドのシグネチャのクラスの型変数を、instance の頭の型に置き換えたものである
- instance の中の `extern` も、標準ライブラリのモジュールにだけ書ける。ユーザーのモジュールに書くと、行ごとに E1033 にする。その行のメソッドは定義したものに数え、E1036 を重ねない

### `extern "C"`

```haskell
link on linux "libm.so.6"

extern "C" pure cos : Float -> Float
extern "C" symbol "getpid" process_id : Unit -> <IO> Int as int

extern "C" data File drop "fclose"
```

`extern` の後に ABI の文字列 `"C"` を書くと、ユーザーが用意した C の関数か、C の側の不透明なハンドルの型を宣言する。ABI の後に書けるのは、等式のないシグネチャと、型引数も `=` もない `data` だけである ([文法](grammar.md) の「文法上の補足」)。

- `extern "C"` は、ユーザーのモジュールにも標準ライブラリにも書ける。E1033 にはならない。`pub` は `extern` と同じに付ける
- ABI の文字列は `"C"` だけである。ほかの文字列 (`"Rust"`) は E1059 にし、宣言は C の宣言として読んで検査を続ける
- ABI を書かずに属性か `drop` を書いた `extern` はパーサが E0018 にする。この宣言も C の宣言として読み、E1033 を重ねない
- C の関数は本体を持たない。シグネチャに続く等式は、最初の等式に E1059 を1つ出して読み捨てる。文脈 (`Eq a =>`) は書けない (E1040)

関数のシグネチャの前には、次の属性を書ける。どれも1回までで、`pure` と `blocking` は一緒に書けない (E0018)。

- `pure`: 呼び出しが、結果を返すことのほかに観測できる効果を持たないことを、宣言する側が約束する
- `blocking`: 呼び出しが長く止まりうる関数であることを表す
- `symbol "name"`: C の側の記号の名前。書かなければ、宣言した eml の名前が記号になる。文字列はそのまま使う。空の文字列 (`symbol ""`) は E1059 にし、`symbol` を書かなかったものとして読む

`Int` の引数と結果には、`as` の後に C の整数の型の名前を書いて、C の側の幅を表せる (`Int as int32_t`)。幅を書いても、型は普通の `Int` のままである。書ける名前は次の4つだけで、ほかの名前は E1059 にする。

| 名前 | C の型 |
|---|---|
| `int64_t` | `int64_t`。`as` を書かない `Int` と同じである |
| `int`、`int32_t` | `int32_t` |
| `size_t` | `size_t` |

`int` は、処理系が対応する OS のどれでも 32 bit なので `int32_t` と同じに扱う。`long` は入れない。Win64 では 32 bit で、ほかの OS では 64 bit なので、1つの幅に決まらないためである。

`link on <os> "<library>"` の item は、そのモジュールの C の関数とハンドルの dtor の記号をどのライブラリから探すかを書く。`link on macos framework "<name>"` は macOS の framework を指す。`link` の item はファイルのどこにいくつ書いてもよく、書いた順に並ぶ。

- `<os>` は `linux`、`macos`、`windows` のどれかである。ほかの名前は E1060 にする
- `framework` は `macos` にだけ書ける。ほかの OS に書くと E1060 にする
- ライブラリの名前と framework の名前は空にできない。`link on linux ""` は E1060 にする
- E1060 にした item は捨て、記号を探す先に入れない
- 記号は、宣言したモジュールの `link` の item から探す。探す順は [ネイティブの実行系](native.md) の「ライブラリと記号」にある

`extern "C" data T drop "f"` は、C の側の物体を指す不透明なハンドルの型 `T` を宣言する。

- `T` は型引数を持たない `Lin` の型である。値はヒープの物体で、C の側のポインタを1つ持つ
- `drop "f"` は、その物体を解放するときに呼ぶ C の関数 (dtor) の記号である。書かなくてよい。dtor の C の署名は `void f(void*)` である。`fclose` のように値を返す関数を書いてもよく、その戻り値は捨てる
- dtorは、ハンドルのセルへの最後の参照が消えたときに1回走る。ふつうは物体を解放するworkerのスレッドで、`blocking`の呼び出しが物体より長く生きるときは、Cが戻った直後のプールのスレッドで走る。どのスレッドで走るかは固定しない
- `blocking`の呼び出しが返したハンドルを誰も受け取らないときも、その型のdtorで壊す。呼び出しが取り消されたときはタスクのworkerのスレッドで、タスクが結果を受け取る前にrunが終わったときは、Cが戻った後のプールのスレッドか、runを終えるスレッドで走る
- `drop ""` は E1059 にし、`drop` を書かなかったものとして読む

#### 型の対応

C の関数の型は、eml の型だけから次の表で決まる。表にない型は E2022 にする。

| eml の引数 | C の型 | 渡し方 |
|---|---|---|
| `Int`、`Int as int64_t` | `int64_t` | 値 |
| `Int as int`、`Int as int32_t` | `int32_t` | 値。範囲を確かめる |
| `Int as size_t` | `size_t` | 値。範囲を確かめる (`>= 0`) |
| `Float` | `double` | 値 |
| `UnboxedArray Float`、`UnboxedArray Int` | `const double*`、`const int64_t*` | 借りた配列の要素 0 へのポインタ |
| `MutUnboxedArray Float`、`MutUnboxedArray Int` | `double*`、`int64_t*` | 借りた配列の要素 0 へのポインタ。結果の組で返す |
| `String`、`Bytes` | `const char*`、`const uint8_t*` | 借りた本体へのポインタだけ。長さは別の `Int` の引数で渡す |
| ハンドル (`extern "C" data`) | `void*` | 借りる。結果の組で返す |
| ただ1つの引数の `Unit` | 引数なし | なし |

| eml の結果 `R` | C の型 |
|---|---|
| `Unit` | `void` |
| `Int`、`Int as …` | 引数の `Int` と同じ |
| `Float` | `double` |
| ハンドル | `void*` |

- `MutUnboxedArray` とハンドルの引数は `Lin` の値で、C の関数はそれを消費せずに借りる。この引数があるときは、結果をちょうど組 `(R, Lin の引数の型を引数の順に)` と書く。`R` が `Unit` でも組の先頭に置く。組はユーザーが書き、処理系は推論しない。返ってくる配列は、C が書き込んだその配列である
- `R` の位置のハンドルは、C の関数が作った新しい物体である。組の中で `R` の後ろに置けるのは、借りた引数の型だけである
- `as` を書けるのは、引数の `Int` と、`R` の `Int` だけである。配列の要素や組の後ろの位置の `as` は E2022 にする
- `Bool` と enum は対応させない。`Int` で渡す。型変数、関数の型、`Array`、ハンドルでない `data` とレコード、`R` の位置の `String`、`Bytes`、配列も E2022 にする。ほかの引数と一緒に書いた `Unit` も E2022 である
- E2022 は、宣言の位置ごとに1つずつ、すべて出す

最後の矢印の行は、ちょうど次のエフェクトを持つ。違えば E2023 にする。内側の矢印は行を持たない。

- `Panic`: 狭める引数 (`Int as int`、`int32_t`、`size_t`) か、ハンドルの結果があるとき
- `IO`: `pure` でないとき
- `Async` (`Std.Async.Async`): `blocking` のとき

`pure` と `blocking` は一緒に書けないので、`blocking` の行はいつも `IO` と `Async` を持つ。

`blocking` の C の関数の呼び出しは、呼んだタスクを完了まで止め、C の関数をプールのスレッドで呼ぶ。同じ worker のほかのタスクは、その間も動く。下ろし方と命令は [ネイティブの実行系](native.md) の「`blocking` の呼び出し」にある。

- 呼び出しは取り消しの地点である。呼ぶ前に取り消されていたタスクは C の関数を呼ばず、`Cancelled` の IO の失敗を受ける。呼んだ後に取り消されたタスクは、C の関数が戻るのを待ってから同じ失敗を受ける。走っている C の呼び出しは止めない。取り消された呼び出しの副作用は残り、返ったハンドルはその型の dtor で壊す
- C の関数はプールのスレッドで走る。unix では、そのスレッドは SIGINT と SIGTERM を止めている
- Cの関数は戻らなければならず、emlの関数を呼んではならない。同期の呼び出しに渡したポインタは、Cの関数が戻るまで有効である。`blocking`の呼び出しに渡したポインタは、引数そのものか写しを指し、宣言する側からはどちらか分からない。これもCの関数が戻るまで有効で、Cが戻るのはrunが終わった後のこともある
- `MutUnboxedArray`を渡すと、呼んだ側が組で受け取る配列は、Cが書いた配列である。`blocking`の呼び出しでも、Cの書きは呼んだ側が受け取る配列に入る。配列を貸したときはその場に書き、写したときは呼び出しが終わると写しを配列に書き戻す
- `blocking` の呼び出しは、タスクを置いた worker の driver のプールで走る。1つの driver で同時に走る `blocking` の呼び出しは 24 までで、それを超えた呼び出しは順に待つ。ファイルの読み書きのために、別に 8 本を残す。worker を N 個使う run では上限は driver ごとにあり、タスクをどの worker に置くかはランタイムが決める。仮想の時計 (テスト) では、仕事は worker 0 の上でその場で動き、上限はない。`blocking` の呼び出しの中で、同じ run のほかの `blocking` の呼び出しの結果を待つ C の関数は、上限に達するとデッドロックする
- 戻らない呼び出しは、runを止める終わり(`exit`、Ctrl-CとSIGTERM、確保量の上限、致命的な誤り、デッドロック、`main`の外へ出た実行時エラー)を予算(run全体で1秒)だけ遅らせる。その後のrunはほかと同じく終わり、ヒープは放す。呼び出しは戻るまで、引数の写し、大きい引数のページ、ハンドルのCの物体を持ち続ける。`exit`で終わるrunは、その終了コードを保つ。ほかのタスクの失敗で`scope`や`root`が子を取り消すだけのときはrunは止まらず、上の取り消しの箇条のとおり`scope`と`root`はCの関数が戻るまで戻らない。待ちきれないときはCtrl-Cで止める
- 仮想の時計の run (テスト) では、戻らない `blocking` の呼び出しは `exit` でも Ctrl-C でも止まらず、run は終わらない

範囲と null の扱いは次のとおりである。

- 範囲の外の `Int as int`、`int32_t`、`size_t` の引数は、呼ぶ前に `Panic` を上げる。位置は呼び出しの位置である。文言は `` argument {i} of `{name}` does not fit in C `{ctype}`: {value} `` で、`int` も `int32_t` と書く
- 結果の範囲は確かめない。`int32_t` の結果は符号拡張し、`size_t` の結果は `Int` として読み替える
- ハンドルを返す C の関数が NULL を返すと、呼んだ後で `` `{name}` returned a null handle `` の `Panic` を上げ、物体を作らない。そのため、ハンドルの物体の中のポインタは null にならない

`pure` は次の約束である。結果と、`MutUnboxedArray` の引数に書き込む中身は、引数の値と渡した物体の中身だけで決まり、呼び出しはほかに観測できる効果を持たない。処理系は、使われない `pure` の呼び出しを消してよい。ただし、`MutUnboxedArray` の引数を持つ行は消さない。C の呼び出しを複製も並べ替えもしない。

#### 宣言する側の約束

処理系は次の約束を確かめず、宣言を信頼の境目とする。

- `UnboxedArray`、`String`、`Bytes` で宣言した引数のポインタを通して書かない。物体は共有されているかもしれず、凍った定数かもしれない
- ハンドルの状態を変える関数は `pure` にしない
- ポインタは呼び出しの間だけ有効である
- C の関数は、橋渡しの関数を通して巻き戻らない (C++ の例外、SEH)
- `link`のitemか`--link`の値が名指すライブラリも信頼する。開くと初期化のコードが走り、処理系はその中身をそのまま使う ([ネイティブの実行系](native.md)の「ライブラリと記号」)

## fixity

```haskell
pub infixr 5 </>
pub (</>) : Path -> String -> Path
dir </> name = join_path dir name
```

- トップレベルに `infixl` / `infixr` / `infix` + 優先順位 (0〜9) + 演算子 (カンマ区切りで複数) を書く
- fixity は、演算子の名前が解決した先の定義 (関数、コンストラクタ、操作、クラスのメソッド) に付く。Prelude の演算子は Prelude の宣言を使い、ユーザーが定義した演算子 (関数、中置のコンストラクタ、メソッド) はユーザーの宣言を使う。Prelude の `pub infix 4 ==, !=, <, <=, >, >=` は、`Eq` と `Ord` のメソッドに付く
- 別のモジュールの定義に解決した演算子では、その fixity の宣言が `pub` のときだけ宣言が効く。`pub` でなければ `infixl 9` である
- REPL のセッションの入力は、互いに同じモジュールとみなす。前の入力の演算子の fixity は、`pub` でなくても後の入力に効く。fixity の宣言は、その演算子を定義した入力の中に書く (E1022) ([モジュールと名前解決](modules.md) の「REPL のセッション」)
- fixity の宣言がない演算子は `infixl 9` とする (Haskell と同じ)。ユーザーが `+` を定義して Prelude の `+` を隠したときも、宣言がなければ `infixl 9` である
- 宣言の位置は問わない。後ろに書いた宣言も、モジュール全体の演算子の列の組み直しに効く
- 標準ライブラリの演算子の fixity は変えられない。このモジュールで定義していない演算子への宣言は E1022 になる。このモジュールのクラスのメソッドは、このモジュールで定義した演算子に数える
- `&&` と `||` も、ユーザーの定義が Prelude のものを隠せる。その場合は短絡しない普通の関数になり、`if` への脱糖は行わない。`|>` と `<|` は脱糖しない普通の関数なので、ほかの演算子と同じように隠せる
- `pub` を付けた fixity は、演算子と一緒に公開される。fixity は演算子の定義に付属し、import した先でも同じ fixity を使う
- 同じ演算子に2回宣言すること、定義されていない演算子に宣言することは、エラーとする (それぞれ E1021、E1022)
- CST では演算子の列を平たいまま持ち、HIR で解決した先の定義の fixity を引いて木に組み直す ([式](expressions.md) の「演算子の列と単項マイナス」)

標準の演算子の fixity は、Prelude が宣言する。優先順位と結合は次の表のとおり。

| 優先順位 | 演算子 | 結合 |
|---|---|---|
| 0 | `<\|` | 右 |
| 1 | `\|>` | 左 |
| 2 | `\|\|` | 右 |
| 3 | `&&` | 右 |
| 4 | `==` `!=` `<` `<=` `>` `>=` | 結合しない |
| 5 | `++` `::` | 右 |
| 5 | `\|\|\|` | 左 |
| 6 | `+` `-` | 左 |
| 6 | `^^^` | 左 |
| 7 | `*` `/` `%` | 左 |
| 7 | `&&&` | 左 |
| 8 | `<<<` `>>>` | 左 |
| 9 | `>>` `<<` (関数合成) | 右 |
| (10) | 関数適用、射影 | 左 |

- `::` の fixity (`infixr 5`) は、Prelude が `List` と一緒に宣言する
- ビット演算の `&&&`、`|||`、`^^^`、`<<<`、`>>>` の fixity は、Prelude が `Bits` と一緒に宣言する。段は Haskell の `Data.Bits` の `.&.` (7)、`.|.` (5)、`xor` (6)、`shiftL`/`shiftR` (8) と同じである。`x &&& m == 0` は `(x &&& m) == 0` と読む。`|||` と右結合の `++` や `::` は同じ段で結合が違うので、括弧なしで混ぜると E1006 になる。前置の `-` は優先順位 6 なので、`-8 >>> 1` は `-(8 >>> 1)` と読む。負の被演算子は `(-8) >>> 1` と括弧に入れる。右の被演算子の前置の `-` も、括弧がなければ E1006 になるので、負のシフトの量は `1 <<< (-1)` と書く
- パイプラインの `.|` の fixity (`infixl 2`) は、Prelude でなく `Std.Proc` が宣言する ([標準ライブラリ](stdlib.md) の「パイプライン」)。`|>` より強く結ぶので、`` `sort` .| `uniq` |> Proc.capture `` は `.|` を先に組む。右結合の `||` と同じ段で結合が違うので、括弧なしで混ぜると E1006 になる
- 合成演算子 `.` は採用しない (`.` は射影とモジュール修飾に使うため)
- 単項の `!` はない。否定は関数 `not` で書く

標準の演算子の型と意味は次のとおり。`==`、`!=`、`<`、`<=`、`>`、`>=` は Prelude のクラス `Eq` と `Ord` のメソッドで、型ごとの instance が比べ方を決める (下の「Prelude のクラス」)。算術の演算子 `+`、`-`、`*` と、前置の `-` が呼ぶ `negate` は Prelude のクラス `Num` の、`/` と `%` はクラス `Div` のメソッドである。`++` は `Prelude` の `extern` の関数で、型を1つに固定する。

| 演算子 | 型と意味 |
|---|---|
| `+` `-` `*` | `Num a => a -> a -> <Panic> a`。クラス `Num` のメソッドである。`Int` は 64 ビットの符号付き整数で、`Int` の instance ではオーバーフローが `Panic` を起こす。`try_panic` が捕まえなければ実行時エラーになる。`Float` は IEEE 754 の倍精度の浮動小数で、`Float` の instance は IEEE 754 のとおりに計算し、`Panic` を起こさない |
| `/` `%` | `Div a => a -> a -> <Panic> a`。クラス `Div` のメソッドである。`Int` の instance では、オーバーフローとゼロ除算が `Panic` を起こす。Rust と同じく、商を 0 の方向に切り捨てる (`%` の結果は被除数と同じ符号になる)。`Byte` の instance では、0 で割るときだけ `Panic` を起こす (商は 0..=255 に収まるので桁あふれはない)。`Float` の instance では、0 で割ると `inf`、`-inf`、`nan` になる (`nan` は正の quiet NaN。下の「Prelude のクラス」)。`%` は Rust の `f64` の `%` (C の `fmod`) で、結果は被除数と同じ符号になる (Python の `%` とは違う) |
| 単項の `-` (`negate`) | `Num a => a -> <Panic> a`。`Num` のメソッド `negate` を呼ぶ。`Int` の instance では、オーバーフローが `Panic` を起こす。`Byte` の instance では、`negate 0u8` 以外は結果が負になるので `Panic` を起こす。`Float` の instance は符号を反転する (`negate 0.0` は `-0.0`) |
| `==` `!=` | `Eq a => a -> a -> Bool`。クラス `Eq` のメソッドである。`Eq` の instance のない型 (関数型、instance のない `data` の型、制約のないシグネチャの型変数) の値を比べると E2006 にする。`Float` は IEEE 754 のとおりに比べる (下の「Prelude のクラス」) |
| `<` `<=` `>` `>=` | `Ord a => a -> a -> Bool`。クラス `Ord` のメソッドで、`compare` からの既定を持つ。`Float` の instance は IEEE 754 のとおりに比べ、`compare` とは食い違うことがある (下の「Prelude のクラス」) |
| `&&&` `\|\|\|` `^^^` | `Bits a => a -> a -> a`。クラス `Bits` のメソッドで、2の補数の語のビットごとの論理積、論理和、排他的論理和である。`Panic` を起こさない |
| `<<<` `>>>` | `Bits a => a -> Int -> a`。クラス `Bits` のメソッドで、左と右へのシフトである。量が負なら逆向きにずらす (下の「Prelude のクラス」のシフトの表)。`Panic` を起こさない |
| `++` | `String -> String -> String` |
| `&&` `\|\|` | `Bool -> Bool -> Bool`。短絡評価する。HIR で `a && b` を `if a then b else False` に、`a \|\| b` を `if a then True else b` に脱糖する |
| `\|>` `<\|` | `x \|> f` は Prelude の関数 `x \|> f = f x` の呼び出しである。引数を左から評価するので、`x` を先に評価する。評価の順は [式](expressions.md) の「関数適用」に従う。`f <\| x` は Prelude の関数 `f <\| x = f x` の呼び出しである |
| `>>` `<<` | 関数合成 |
| `::` | `a -> List a -> List a`。Prelude の `List` のコンストラクタ |

`&&`、`||`、`|>`、`<|`、`>>`、`<<` と関数 `not` は、Prelude に eml で本体を書いた関数である。ただし `&&` と `||` は、上の表のとおり HIR が短絡評価の `if` に脱糖する。演算子の参照もラムダにしたうえで同じく脱糖するので、この2つの本体は呼ばれない。`::` は Prelude の `List` のコンストラクタである。比較と算術の演算子は、クラスのメソッドとして instance の定義を呼ぶ。`Int`、`Float`、`String`、`Bool` の instance は、メソッドを instance の中の `extern` で表の行に結ぶ (上の「`extern`」)。残りの演算子 `++` は、Prelude の `extern` の関数で、処理系が実装を持つ。

## クラスと instance

```haskell
pub class Describe a where
  describe : a -> String
  loud : a -> String
  loud x = describe x ++ "!"

data Box a = | Box a

instance Describe a => Describe (Box a) where
  describe (Box x) = "box of " ++ describe x

data Color =
  | Red
  | Green
  deriving (Eq, Ord, Show)
```

型クラスは、Haskell 98 の形の単一引数のクラスである。等価、比較、表示は、Prelude のクラス `Eq`、`Ord`、`Show` で作る (下の「Prelude のクラス」)。高カインドのクラス、多引数のクラス、関連型、`Add<Rhs, Output>` 形の演算子のトレイトはない。制約の意味、解き方、Kind の規則は [型と Kind](types.md) の「制約」に、名前空間、import、instance の見え方は [モジュールと名前解決](modules.md) にある。証拠 (どの instance を使うか) は Core IR への変換の単相化で決め、実行時の辞書は持たない ([Core IR](core-ir.md) の「メソッドの解決」)。

### `class`

- `class C a` は、型変数を1つ持つクラスを宣言する。`where` のブロックに、メソッドのシグネチャと既定のメソッドの等式を並べる。メソッドのないクラスは `where` を省ける
- `class Eq a => Ord a` の文脈は上位クラスである。上位クラスの文脈には、クラスの型変数への制約だけを書ける。上位クラスの関係は循環してはならない。`Ord T` の instance には、同じ型の `Eq T` の instance が要る ([型と Kind](types.md) の「instance と既定のメソッドの検査」)。制約 `Ord a` を与えられた本体は、上位クラスの `Eq a` も使える
- メソッドのシグネチャは、クラスの型変数を含まなければならない。メソッドは、クラスの型変数のほかに自分の型変数を持てる (`tagged : Describe b => f -> b -> String`)。メソッドのシグネチャの文脈には、メソッド自身の型変数への制約だけを書ける。クラスの型変数への制約は、クラスがすでに求めているので書けない
- メソッドの型は、クラスの型変数を先頭に、メソッド自身の型変数を後ろに並べた型で、制約の先頭にクラスの制約 `C a` を持つ (`(==) : Eq a => a -> a -> Bool`)
- 既定のメソッドの等式は、そのメソッドのシグネチャの直後に置く。等式の規則と診断は、トップレベルの関数のシグネチャと等式と同じである (E1004、E1018、E1019、E1020)。ただし、等式のないメソッドのシグネチャは E1005 にしない。既定のないメソッドである。同じメソッドのシグネチャが2つあれば E1003 にする
- 既定のメソッドの本体は、クラスの制約 `C a` とメソッド自身の制約を、与えられた制約として持つ。本体の型の明示に書ける型変数は、クラスの型変数とそのメソッドのシグネチャの型変数である。既定のメソッドはクラスの中で1回だけ検査する

### `instance`

- `instance C T where …` は、クラス C の、型 T の instance を宣言する。instance は名前を持たない。`pub instance` は書けない ([文法](grammar.md) の「文法上の補足」)
- instance の頭 T は、`data` の型か extern の型のコンストラクタに、互いに異なる型変数を宣言の数だけ適用した形でなければならない (E1039)。タプル、`Unit`、関数型、型変数、型の別名は頭にできない。タプルと `Unit` は型の表で `data` でなくタプルなので、処理系の構造的な instance (`Eq`、`Ord`、`Show`) だけを持ち、ユーザーのクラスの instance は持てない。型引数の数の誤りは E1015 にする
- `instance Describe a => Describe (Box a)` の文脈には、頭の型変数への制約だけを書ける。instance のメソッドの本体は、この文脈とメソッド自身の制約を、与えられた制約として持つ
- `where` のブロックには、メソッドの等式と `extern` の行 (上の「`extern`」) を書く。等式には、E1018 と E1020 をメソッドごとに当てはめる。同じメソッドを `extern` の行と等式の両方で、または `extern` の行2つで定義したら、2つ目を E1003 にする。instance が定義しないメソッドは、クラスの既定のメソッドを使う
- instance のメソッドの本体は、クラスのメソッドのシグネチャのクラスの型変数を、頭の型に置き換えた型で検査する。メソッド自身の型変数の名前が頭の型変数の名前と重なるときは、メソッド自身の型変数の名前の後に番号を付けて区別する。型の表と単相化の代入が、型変数を名前で引くためである
- instance のメソッドの本体の型の明示に書ける型変数は、頭の型変数だけである。メソッド自身の型変数の名前は、別のモジュールにあるかもしれないクラスのシグネチャが決めるので、名前で書けない
- 等式の引数は、メソッドのシグネチャの矢印より少なくてもよい (`same = same_box`)。トップレベルの関数と同じく、本体は残りの型に対して検査する。メソッドの呼び出しの評価の順は、どの instance を選んでも同じになるよう、メソッドのシグネチャの矢印の数で決める ([式](expressions.md) の「関数適用」)

### `deriving`

- `data` の宣言に `deriving` を付けると、書いたクラスの instance を処理系が作る。書けるのは Prelude の `Eq`、`Ord`、`Show` だけである (E1038)。書いた名前がクラスに解決しなければ E1002 にする。名前でなく解決したクラスで判定するので、ユーザーが `Eq` という名前のクラスを定義しても導出できない
- 導出した instance の文脈は、フィールドの型に現れる `data` の型引数のそれぞれに、そのクラスを付けたものである。Haskell のような文脈の推論 (フィールドの制約を簡約して最小の文脈を求めること) はしない。各フィールドの型は、この文脈のもとで同じクラスの instance を持たなければならない ([型と Kind](types.md) の「導出した instance の検査」)
- `Ord` を導出するには、上位クラスの規則で `Eq` の instance が要る。手で書いたものでも、導出したものでもよい
- 導出したメソッドの意味は次のとおりである。`!=`、`<`、`<=`、`>`、`>=` は、クラスの既定のメソッドを通る
  - `==`: 両辺が同じコンストラクタで、フィールドを左から `==` で比べてすべて等しいときに `True` である。最初に等しくないフィールドで止める
  - `compare`: 違うコンストラクタなら、宣言の順で前のものが小さい。同じコンストラクタなら、フィールドを左から `compare` し、最初の `EQ` でない結果を返す。すべて `EQ` なら `EQ` である
  - 名前付きのフィールドのコンストラクタも、`==` と `compare` はフィールドを宣言の順に比べる (Haskell と同じ)。作る式やパターンに書いた順にはよらない
  - `show_prec d x`: フィールドのないコンストラクタは、その名前である。フィールドのあるコンストラクタは、名前の後に、各フィールドを `show_prec 11` で表示して空白で区切って並べ、`d > 10` なら括弧で囲む (`Some (Box 1)`)。中置のコンストラクタは、fixity の優先度 p (宣言がなければ 9) について、両辺を `show_prec (p + 1)` で表示して演算子の前後に空白を置き、`d > p` なら括弧で囲む (Haskell 98 の導出と同じ)。名前付きのフィールドのコンストラクタは、`Person { name = "a", age = 3 }` の形で、フィールドを宣言の順に `名前 = 値` と書いて `, ` で区切る。値は中括弧の中なので `show_prec 0` で表示する。`Con { … }` は atom なので、`d` によらず括弧で囲まない (`Some Person { name = "a", age = 3 }`)。フィールドが0個なら `A {}` と書く。どれも、そのまま読み戻せる形である。コンストラクタの名前は修飾しない。`show x` は `show_prec 0 x` である
- タプルと `Unit` は、`Eq`、`Ord`、`Show` の構造的な instance を処理系から得る。タプルは、コンストラクタが1つの型として上の規則に従い、要素ごとに同じクラスの instance を求める。タプルの `show` は `(1, "a")` の形で、要素を `show_prec 0` で表示して `, ` で区切る。`Unit` の `==` は `True`、`compare` は `EQ`、`show` は `"()"` である

### 宣言の検査

HIR への変換で、クラスと instance の宣言を次のように検査する。名前の引き方の誤り (E1041、E1043) は [モジュールと名前解決](modules.md) の「名前空間」にある。

- 上位クラスの文脈の型変数が、クラスの型変数でない (E1040)。上位クラスの関係が循環した (E1042)。循環を閉じる上位クラスの辺を持つクラスで報告し、そのクラスの上位クラスを空にして検査を続ける
- メソッドのシグネチャが、クラスの型変数を含まない (E1040)
- シグネチャの制約の型変数が、そのシグネチャの型に現れない (E1040)。現れない型変数への制約は、どの参照でも型が決まらないためである。メソッドのシグネチャの制約がクラスの型変数を指す場合も E1040 にする
- instance の文脈の型変数が、頭の型変数でない (E1040)
- 制約の形が、クラスの名前と1つの型変数でない (E1040)
- extern のシグネチャと操作のシグネチャに文脈を書いた (E1040)。操作に制約を書けると、handler の節が perform の位置で選んだ証拠を実行時に受け取る必要が生じ、実行時の辞書が要るためである。`data` のフィールドの型には文脈の構文がない
- instance の頭の形 (上の「`instance`」) の誤り (E1039)
- orphan 規則: instance は、クラスか頭の型を定義したモジュールにだけ書ける (E1034)。`deriving` は型を定義したモジュールにあるので、いつも満たす ([モジュールと名前解決](modules.md) の「instance の一貫性」)。REPL では、セッションのどの入力で定義したクラスと型も、同じモジュールのものに数える
- 同じ (クラス, 型) の2つ目の instance (E1035)。プログラムのモジュールの順 (Prelude、エントリ (REPL ではセッションのモジュールを入力の順に)、標準ライブラリ、import したモジュール) とモジュールの中の位置で、後にあるものを報告する。1つのモジュールの中では、手で書いた instance をすべて置いてから `deriving` の instance を置くので、手で書いた instance と `deriving` が重なると、`deriving` の側を報告する。同じ `deriving` にクラスを2回書いた場合も含む
- instance の等式の名前が、クラスのメソッドでない (E1037)
- 既定のないメソッドを、instance が定義していない (E1036)。`extern` で結んだメソッドは、E1033 にしたものも含めて、定義したものに数える
- `deriving` に、Prelude の `Eq`、`Ord`、`Show` 以外のクラスを書いた (E1038)

### Prelude のクラス

```haskell
pub data Ordering =
  | LT
  | EQ
  | GT
  deriving (Eq, Ord, Show)

pub class Num a where
  (+) : a -> a -> <Panic> a
  (-) : a -> a -> <Panic> a
  (*) : a -> a -> <Panic> a
  negate : a -> <Panic> a

pub class Div a where
  (/) : a -> a -> <Panic> a
  (%) : a -> a -> <Panic> a

pub class Bits a where
  (&&&) : a -> a -> a
  (|||) : a -> a -> a
  (^^^) : a -> a -> a
  complement : a -> a
  (<<<) : a -> Int -> a
  (>>>) : a -> Int -> a

pub class Eq a where
  (==) : a -> a -> Bool
  (!=) : a -> a -> Bool
  x != y = not (x == y)

pub class Eq a => Ord a where
  compare : a -> a -> Ordering
  (<) : a -> a -> Bool
  x < y = match compare x y with
    | LT -> True
    | _ -> False
  -- (<=)、(>)、(>=) も compare からの既定を持つ

pub class Show a where
  show : a -> String
  show_prec : Int -> a -> String
  show_prec _ x = show x
  display : a -> String
  display x = show x
```

- `Num`と`Div`は、互いを上位クラスに持たない。Preludeは`Int`、`Float`、`Byte`のinstanceを置き、メソッドをinstanceの中の`extern`で表の行 (`Prelude.Num Int.+`、`Prelude.Num Float.+`、`Prelude.Num Byte.+`など) に結ぶ。単相化でinstanceが決まるので、`Int`と`Float`の算術と`Byte`の`/`と`%`は生成したコードのインラインの命令になる。`Num Byte`の`+ - *`と`negate`は、数学的な結果が0..=255の外なら`Panic` ``integer overflow``を起こす。`Int`のように回らず、回すときは`Byte.wrap`で明示する。`Byte`の`/`と`%`は`Int`と同じ向きに丸め、0で割るときだけ``division by zero``を起こす ([ネイティブの実行系](native.md)の「行の下ろし方」)
- `Bits` は `Int` と `Byte` の instance を置き、メソッドを instance の中の `extern` で表の行 (`Prelude.Bits Int.&&&`、`Prelude.Bits Byte.<<<` など、全部で12行) に結ぶ。`Char` と `Float` には instance を置かない。メソッドの型は row を持たず、どのメソッドも `Panic` を起こさない。綴りは F# のものである (`|` は予約語で、`>>` と `<<` は関数合成なので使えない)。`pop_count` や `test_bit` はない
- `&&&`、`|||`、`^^^` は2の補数の語のビットごとの演算で、`Byte` の結果は 0..=255 に収まる。`complement x` は `Int` で `!x`、`Byte` で `x ^ 255` である
- `<<<` と `>>>` の量は `Int` で、負の量は逆向きにずらす。次の表のとおり、量が語の幅 `w` (`Int` は 64、`Byte` は 8) 以上でも、`i64::MIN` でも符号を反転せずに定義する。`x` は被演算子で、`Byte` では 0..=255 である。`Int` の `>>` は算術シフトで、符号を保つ

  | | `n >= w` | `0 <= n < w` | `-w < n < 0` | `n <= -w` |
  |---|---|---|---|---|
  | `Int` `x <<< n` | `0` | `x` を `n` ビット左へ (はみ出たビットは失う) | `x >> (-n)` (算術) | `x < 0` なら `-1`、そうでなければ `0` |
  | `Int` `x >>> n` | `x < 0` なら `-1`、そうでなければ `0` | `x >> n` (算術) | `x` を `-n` ビット左へ (はみ出たビットは失う) | `0` |
  | `Byte` `x <<< n` | `0` | `(x << n) & 255` | `x >> (-n)` | `0` |
  | `Byte` `x >>> n` | `0` | `x >> n` | `(x << (-n)) & 255` | `0` |

- `Num` と `Div` のメソッドの型は `<Panic>` を持つ。メソッドの型はクラスで1つなので、`Panic` を起こさない instance のメソッド (`Float` の算術) も、型の上では `<Panic>` を持つ。`Float` の算術の表の行は `Pure` である
- 整数のリテラルは `Int`、浮動小数のリテラルは `Float` である。`fromInteger` に当たる脱糖も defaulting もないので、何も型を決めない算術 (使わないラムダ `fn x -> x + x` など) は E2009 になる。`Int` と `Float` を混ぜた演算 (`1 + 1.5`) は E2001 である
- `Eq Float` と `Ord Float` の比較の演算子 (`==`、`!=`、`<`、`<=`、`>`、`>=`) は IEEE 754 のとおりである。NaN はどの値とも等しくなく、NaN が絡むと `!=` のほかは偽になる。`0.0 == -0.0` は真である。`compare` だけは全順序 (Rust の `f64::total_cmp`) で、`-nan < -inf < … < -0.0 < 0.0 < … < inf < nan` と並べる。`Float` の演算が作る NaN は、どれもいつも正の quiet NaN (Rust の `f64::NAN`、ビット列 `0x7FF8000000000000`) にそろえる。そのため、どのプラットフォームでも `compare` は計算で得た NaN を `inf` より大きく並べる。並べ替えが NaN を含んでも順序として成り立つためである。そのため `Float` では、NaN と ±0 のときだけ、`==` と `compare … == EQ` の答えが食い違う (`0.0 == -0.0` は真だが、`compare (-0.0) 0.0` は `LT` である)。Prelude のほかの instance では、2つは食い違わない
- `Float` を含む複合の値の大小も、この例外に従う。導出した `Ord` とタプルの instance は `compare` だけを生成し、`<`、`<=`、`>`、`>=` はクラスの既定の実装が `compare` を通して決めるので、全順序に従う。`-0.0 < 0.0` は偽だが、`Some (-0.0) < Some 0.0` は真で、`(0.0, 1) < (-0.0, 2)` は偽である (最後の例は Python のタプルの比較と違う)。導出した `Eq` とタプルの `==` はフィールドごとの `==` なので IEEE 754 のままで、`Some nan == Some nan` は偽である
- 利用者は自分の型 (ベクトルなど) に `Num` と `Div` の instance を書ける。前置の `-` は、その型の instance の `negate` を呼ぶ
- `Show Float` の `show` は、Python の `repr` と同じ形である。往復できる最短の10進の桁を使う。桁の候補が2つあれば値に近い方を、ちょうど中間なら偶数の側を選ぶ。10進の指数 `e` (先頭の桁の位) が `-4 <= e < 16` なら固定小数点で書き、整数の値にも `.0` を付ける (`3.0`、`0.1`、`123456.0`、`1000000000000000.0`)。それ以外は `d[.ddd]e±XX` の形で、指数には符号と2桁以上の数字を付ける (`1e-05`、`1e+16`、`1.5e+16`、`5e-324`)。特別な値は `inf`、`-inf`、`nan`、`-0.0` で、`-nan` とは書かない。読み戻しは `Std.Float.parse` でできる ([標準ライブラリ](stdlib.md) の「`Std.Float`」)。計測の出力を Python の実装と照らし合わせるため、Python に合わせる
- `Show` の `show` は既定を持たない。`show` と `show_prec` を互いの既定にすると、どちらも書かない instance が止まらなくなるためである
- `show_prec d x` の `d` は、`x` を置く位置の優先度である。関数適用の引数の位置は 11 である。導出した `Show` は、これで入れ子の値と中置のコンストラクタに括弧を付ける (上の「`deriving`」)
- `show` は読み戻せる形、`display` は人が読む形を返す。補間の穴は `display` を呼ぶ ([式](expressions.md) の「補間」)。`display` の既定は `show` である。Prelude の instance では `String` だけが上書きし、文字列をそのまま返す。Haskell の `Show` が `String` の表示のために `showList` を持つのと同じく、クラスのメソッドで `String` だけを特別に扱う
- `Eq`、`Ord`、`Show` のメソッドの型は row を持たない。そのため、instance の本体で `Panic` を起こしうる計算をすると E2002 になる。要るときは、本体の中で `try_panic` を使う。導出した instance は `Panic` を起こさない。利用者が宣言するクラスのメソッドの row は、宣言に書いたとおりである
- `display` はクラスの普通のメソッドなので、ユーザーが呼ぶことも、instance で上書きすることもできる。導出した instance、タプルと `Unit` の instance、`List` の手書きの instance は既定の `display` を使う。そのため `display (Some "x")` は `Some "x"` で、引用符が付かないのは値そのものが `String` のときだけである

Prelude は、標準のデータ型 `List`、`Option`、`Result`、`Either` も宣言する。

```haskell
pub infixr 5 ::

pub data List a =
  | Nil
  | a :: List a
  deriving (Eq, Ord)

pub data Option a =
  | None
  | Some a
  deriving (Eq, Ord, Show)

pub data Result e a =
  | Err e
  | Ok a
  deriving (Eq, Ord, Show)

pub data Either a b =
  | Left a
  | Right b
  deriving (Eq, Ord, Show)
```

- `::` の fixity は、`++` と同じく `infixr 5` で、Haskell の `:` と同じである
- `Result` の型引数は `Result e a` の順で、Prelude の `Either e a` (下の項目) と同じである。`Err`、`Ok` の順に宣言するので、導出した `Ord` では `Err _ < Ok _` になる
- `Either a b` は Haskell の `Either` と同じ型で、`Left`、`Right` の順に宣言するので、導出した `Ord` では `Left _ < Right _` になる。`Result` と違って、どちらの側も失敗を表さない。2つの結果のどちらかを持つ値に使う
- `List` の導出した `Ord` は `Nil < _ :: _` と要素ごとの辞書順で、Haskell のリストの順と同じである
- `List` の `Show` は手で書いた instance で、`[1, 2]` の形で表示する。空のリストは `[]` である。要素は `show` で表示し、`, ` で区切る。`show_prec` は既定のままにする。角括弧で閉じているので、引数の位置でも括弧が要らないためである。表示は左辺の文字列を一意なまま伸ばして作るので、リストの長さに比例する時間で済む ([オブジェクトモデル](object-model.md) の「文字列の操作」)。`Option`、`Result`、`Either` の導出した `Show` は、`Some [1]`、`Some (-1)`、`Ok "a"`、`Left 1` のように表示する
- リストを扱う関数は Prelude になく、`List` のモジュールにある ([標準ライブラリ](stdlib.md) の「`List`」)

Prelude の instance は次のとおりである。

| instance | 定義 |
|---|---|
| `Eq Int` | `extern (==)`、`extern (!=)` |
| `Ord Int` | `extern compare`、`extern (<)`、`extern (<=)`、`extern (>)`、`extern (>=)` |
| `Show Int` | `extern show`。`show_prec` は Prelude に書き、`d > 6` で負の数なら括弧で囲む (`Some (-1)`) |
| `Show Float` | `extern show`。Python の `repr` と同じ形で表示する (上の「Prelude のクラス」)。`show_prec` は Prelude に書き、`d > 6` で表示が `-` で始まるなら括弧で囲む (`Some (-1.5)`、`Some (-0.0)`、`Some (-inf)`)。`-` で始まるかは、Prelude の中だけの `Pure` の extern `shows_minus : Float -> Bool` で見分ける。`x < 0.0` は `-0.0` で偽になるためである |
| `Num Int`、`Div Int`、`Num Byte`、`Div Byte`、`Num Float`、`Div Float` | メソッドを instance の中の `extern` で表の行に結ぶ (上の「Prelude のクラス」の `Num` と `Div` の項) |
| `Bits Int`、`Bits Byte` | メソッドを instance の中の `extern` で表の行に結ぶ (上の「Prelude のクラス」の `Bits` の項) |
| `Eq Float`、`Ord Float` | IEEE 754 のとおりの比較と全順序の `compare` (上の「Prelude のクラス」の `Eq Float` と `Ord Float` の項) |
| `Eq Char` | `extern (==)`、`extern (!=)` |
| `Ord Char` | `extern compare`、`extern (<)`、`extern (<=)`、`extern (>)`、`extern (>=)`。順はコードポイントの順で、`Ord String` の UTF-8 のバイト順と一致する |
| `Show Char` | `extern show`、`extern display`。`show` は下のエスケープで表示し、`display` はその1文字の文字列を返す。`"\{c}"` は `display` を通るので、文字をそのまま補間する |
| `Eq Byte` | `extern (==)`、`extern (!=)` |
| `Ord Byte` | `extern compare`、`extern (<)`、`extern (<=)`、`extern (>)`、`extern (>=)`。順は数の順である |
| `Show Byte` | `extern display`。`display` は10進の数だけを返し (`65`)、`show` は Prelude に書いて `display b ++ "u8"` とする (`65u8`)。`show` の結果は `Byte` のリテラルとして読み戻せる。`"\{b}"` は `display` を通る |
| `Eq Bytes` | `extern (==)`、`extern (!=)` |
| `Ord Bytes` | `extern compare`。順はバイトの辞書式の順序で、`Ord String` と同じである。`<` などは既定のメソッドを通る |
| `Show Bytes` | Prelude に eml で書いた instance。`Prelude.bytes_length` と `Prelude.bytes_get` で読み、`Bytes [1, 2, 3]` の形に表示する。要素は `Byte` の `display` の数である |
| `Eq String` | `extern (==)`、`extern (!=)` |
| `Ord String` | `extern compare`。順はバイト順で、妥当な UTF-8 ではコードポイントの順と一致する。`<` などは既定のメソッドを通る |
| `Show String` | `extern show`。下のエスケープで表示する。`display s = s` で、文字列をそのまま返す。恒等関数で足りるので、extern にしない |
| `Eq Bool` | `extern (==)`、`extern (!=)` |
| `Ord Bool`、`Show Bool` | `data Bool = \| False \| True deriving (Ord, Show)` |
| `Eq Ordering`、`Ord Ordering`、`Show Ordering` | `deriving (Eq, Ord, Show)` |
| `Eq (List a)`、`Ord (List a)` | `deriving (Eq, Ord)` |
| `Show (List a)` | Prelude に eml で書いた instance (上の `List` の `Show`) |
| `Eq (Option a)`、`Ord (Option a)`、`Show (Option a)` | `deriving (Eq, Ord, Show)` |
| `Eq (Result e a)`、`Ord (Result e a)`、`Show (Result e a)` | `deriving (Eq, Ord, Show)` |
| `Eq (Either a b)`、`Ord (Either a b)`、`Show (Either a b)` | `deriving (Eq, Ord, Show)` |
| `Eq IOErrorKind`、`Show IOErrorKind`、`Show IOError` | `IOErrorKind` は `deriving (Eq, Show)`。`Show IOError` は Prelude に書いた instance |
| タプルと `Unit` の `Eq`、`Ord`、`Show` | 処理系の構造的な instance (上の「`deriving`」) |

- `compare` の extern の行は、`Ordering` の宣言の順のタグ (`LT` が 0) を返す
- `String` の `show` は、文字列を `"` で囲み、`"` を `\"`、`\` を `\\`、改行を `\n`、タブを `\t`、復帰を `\r`、NUL を `\0` と書く。ほかの U+0001〜U+001F と U+007F は `\u{…}` (16進の小文字で、先頭の 0 を省く) と書く。それ以外の文字はそのまま書く。どれも [字句](lexical.md) の「文字列」のエスケープとして読み戻せる。`{` はそのまま書く。`\` は `\\` と書くので、`\` の後に `{` が来ても補間の開きにならず、読み戻せる。`{` を `\{` と書くと補間の開きになり、読み戻せない
- `Char` の `show` は、文字を `'` で囲み、`'` を `\'`、`\` を `\\`、改行を `\n`、タブを `\t`、復帰を `\r`、NUL を `\0` と書く。ほかの U+0001〜U+001F と U+007F は `\u{…}` と書く。`"` と、それ以外の文字はそのまま書く。`String` の `show` と違い、`"` にエスケープは要らず、`'` にエスケープが要る。どれも [字句](lexical.md) の文字のリテラルとして読み戻せる
- `max` と `min` はない

## `pub`

- シグネチャ、`data`、`type`、`effect`、fixity、`class` に `pub` を付けると公開される。付けないものはモジュールの中だけで見える。`pub class` は、クラスとそのメソッドをまとめて公開する。instance は名前を持たず、いつもプログラム全体で見えるので、`pub` を付けられない
- 等式と import には `pub` を付けられず、付けると構文エラー (E0011) になる。等式で定義する関数は、シグネチャに `pub` を付けて公開する
- `pub data` は、型とコンストラクタを公開する。`pub abstract data` は型の名前だけを公開し、コンストラクタと名前付きのフィールドを宣言したモジュールの中だけで見えるようにする (抽象型。[モジュールと名前解決](modules.md) の「公開の範囲」)。`pub abstract effect` は同じくエフェクトの名前だけを公開する ([エフェクトと handler](effects.md) の「抽象エフェクト」)
- 抽象型の Kind はフィールドから普通の規則で決まり ([型と Kind](types.md))、`deriving` も書ける。導出した `Eq`、`Ord`、`Show` は構造で比べて表示するので、抽象型の中身をそのまま見せる (`show` はコンストラクタの名前を書くが、その名前は外から書けない)。隠したい型には `deriving` を書かず、instance を自分で書く。`abstract` は REPL の表示器からは値を隠さない。`Show` のない抽象型の値も構造で表示する ([REPL の端末](repl.md) の「値の書き方」)
- `abstract` を付けられるのは `pub data` と `pub effect` だけで、`extern data` (コンストラクタがない)、`extern effect` (いつも隠す)、`type`、シグネチャ、fixity、`class` に付けると E0011 である。`=` のない `pub abstract data` は、ほかの `data` と同じく E1025 である
- `pub` を付けた item の型に、同じモジュールの `pub` でない型かエフェクトが現れたら E1032 にする。制約に書いた `pub` でないクラスも同じである ([モジュールと名前解決](modules.md) の「公開の範囲」)

標準ライブラリのモジュールは、ユーザーに見せる名前を `pub` で選ぶ。`pub` でない item (`Prelude` の中だけで使う `show_rest` など) は、ユーザーには見えない。モジュールの規則は [モジュールと名前解決](modules.md) にある。
