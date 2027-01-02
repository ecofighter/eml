# 宣言

位置づけ: 規範。言語の群に属する。

トップレベルに書く宣言 (シグネチャと等式、`data`と`type`、`effect`、fixity、クラスとinstance、`pub`) の構文と、HIRで行う検査と脱糖を定める。文法は[文法](grammar.md)にある。標準ライブラリのモジュールだけが書く`extern`は[内部の機能](internal.md)の「`extern`」に、`unsafe`の許しを持つパッケージが書く`extern "C"`と`link`は[unsafeの機能](unsafe.md)にある。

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
- 等式は、引数の後、`=`の前に`when c`でガードを1つ書ける (`f p1 … pn when c = e`)。引数のパターンが当たり、上のどの等式も選ばれなかったときだけ`c`を評価し、`False`なら次の等式へ進む。ガードの規則は`match`の腕のガードと同じで ([式](expressions.md)の「ガード」)、等式は腕になるので、ガードのある等式も値を覆わない。ガードのある等式が1つしかなくても、HIRは`match`に脱糖する。ガードは演算子の等式 (`a <+> b when a > b = a`) と、引数のない等式 (`x when c = e`) にも書ける。ローカル関数、ラムダ、`let`、`use`、handlerの節にはガードを書けない。どれも節が1つしかなく、ガードのある節は値を覆わないので、ガードを付けると必ず網羅にならないためである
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

data Color = Red | Green | Blue

-- `core.Prelude`の宣言。コンストラクタ`::`は`core.Prelude`だけが宣言できる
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

- `data`は名前的な直和型である。選択肢は`|`で始め、字下げしたブロックにも、同じ行にも並べられる。最初の選択肢の前の`|`だけは省ける
- 標準の書き方では、1行に収まる`data`は最初の`|`を省き、選択肢を複数の行に並べる`data`は最初の選択肢にも`|`を置く
- `data Id = Int`は、コンストラクタ`Int`を1つ持つ新しい型`Id`を宣言する。型`Int`の別名にはならないので、`Id`の値を`Int`として使うとE2001になる。食い違う2つの型が`Id`と`Int`そのものなら、別名でないことをnoteで知らせる。`List Id`と`List Int`のように型の中だけが食い違うとき、もう片方がタプルか`Unit`のとき (`data P = Unit`)、`data Row = Row Int`のようにコンストラクタが`data`と同じ名前のときは、noteを付けない
- 中置のコンストラクタは、`:` で始まる演算子で宣言できる。両側には型の適用を書ける (`| List a :+ L a`)
- コンストラクタ`::`は、`core.Prelude`の`List`だけの名前である (Haskellの`:`と同じ)。`core.Prelude`以外のモジュールでコンストラクタ`::`を宣言すると、宣言ごとにE1044にする。そのコンストラクタは宣言したものとして置き、そのモジュールの`::`の使用には誤りを重ねない。予約により、誤りのないプログラムでは、`x :: xs`は式でもパターンでも、どのモジュールでも`core.Prelude`の`::`を指す。`::`を宣言するモジュールが`core.Prelude`だけになるためである。名前の引き方は変えない
  - 予約する理由は2つある。1つ目に、自分の`::`を定義したモジュールでは、Preludeのリストを頭と残りに分解する書き方がなくなる。修飾した演算子の構文 (`Prelude.::`) はないためである。2つ目に、2つのモジュールが`::`を定義すると、表示の表が両方を`core.Prelude.::`と`Main.::`に修飾し、診断と網羅性の例に書けない形が出る
  - `Nil` は予約しない。自分の `Nil` は Prelude の `Nil` を隠す。Prelude の空のリストは `[]` か `Prelude.Nil` で書ける
- 型とコンストラクタは別の名前空間にあるので、同じ名前を付けられる ([モジュールと名前解決](modules.md))
- 選択肢のコンストラクタには、名前付きのフィールドを `{ name : T, … }` の形で書ける。フィールドの後に型の atom は続けない。どの選択肢にも書け、位置のコンストラクタや中置のコンストラクタと同じ `data` に混ぜてよい。`{}` (フィールドが0個) も書ける。同じコンストラクタの中で同じフィールドの名前を2回書くと E1045 にする。作る式、射影、更新、パターンは [直積型とレコード](records.md) にある
- `data` の型引数は、型の型引数 (`a`) と row の型引数 (`<e>`) を宣言の順に混ぜて書ける。row の型引数を持つ型は、使うときも row の位置に `<…>` を書く。省略はできない ([型と Kind](types.md) の「row の型引数」)
- コンストラクタの前に`forall h.`と書くと、`h`はそのコンストラクタが隠す領域になる (`data NewArena = forall h. New (Arena h)`)。隠せるのは領域だけで、名前付きのフィールドを持つコンストラクタには書けない ([型とKind](types.md)の「隠した領域」)
- 型引数の後、`=` の前に `: Lin` と書くと、その型の Kind を `Lin` に宣言する。`: Unr` は E0004、ほかの名前は E1049 である ([型と Kind](types.md) の「`Lin` の宣言」)
- `extern data` に書けるのは型変数の型引数だけで、row の型引数も Kind の宣言も書けない。extern の型の Kind は処理系の表が決める
- `type` は型の別名の構文として予約する。型の別名は実装しておらず、`type` の宣言は HIR が E0004 にする ([ロードマップ](../future/roadmap.md) の「言語機能と構文」)
- `extern` でない `data` に `=` がないものは、値を作れない型になるので E1025 とする。どのモジュールでも同じである
- `Int`、`String`、`Unit`は`core.Prelude`の、`FileIn`は標準ライブラリのモジュール`FileIn`の`extern data`で、`Bool`は`core.Prelude`の`data Bool = False | True`である ([内部の機能](internal.md)の「`extern`」)。`List`、`Option`、`Result`、`Either`も`core.Prelude`の`data`である (下の「Prelude のクラス」)。コマンドリテラルの値の`Cmd`と、その欄の型`StderrMode`は`std.Prelude`の`data`である ([式](expressions.md)の「コマンドリテラル」)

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
- パイプラインの `.|` の fixity (`infixl 2`) は、Prelude でなく `std.Proc` が宣言する ([標準ライブラリ](stdlib.md) の「パイプライン」)。`|>` より強く結ぶので、`` `sort` .| `uniq` |> Proc.capture `` は `.|` を先に組む。右結合の `||` と同じ段で結合が違うので、括弧なしで混ぜると E1006 になる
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

`&&`、`||`、`|>`、`<|`、`>>`、`<<` と関数 `not` は、Prelude に eml で本体を書いた関数である。ただし `&&` と `||` は、上の表のとおり HIR が短絡評価の `if` に脱糖する。演算子の参照もラムダにしたうえで同じく脱糖するので、この2つの本体は呼ばれない。`::` は Prelude の `List` のコンストラクタである。比較と算術の演算子は、クラスのメソッドとして instance の定義を呼ぶ。`Int`、`Float`、`String`、`Bool` の instance は、メソッドを instance の中の `extern` で表の行に結ぶ ([内部の機能](internal.md)の「`extern`」)。残りの演算子 `++` は、Prelude の `extern` の関数で、処理系が実装を持つ。

## クラスと instance

```haskell
pub class Describe a where
  describe : a -> String
  loud : a -> String
  loud x = describe x ++ "!"

data Box a = Box a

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
- `where` のブロックには、メソッドの等式と `extern` の行 ([内部の機能](internal.md)の「`extern`」) を書く。等式には、E1018 と E1020 をメソッドごとに当てはめる。同じメソッドを `extern` の行と等式の両方で、または `extern` の行2つで定義したら、2つ目を E1003 にする。instance が定義しないメソッドは、クラスの既定のメソッドを使う
- instance のメソッドの本体は、クラスのメソッドのシグネチャのクラスの型変数を、頭の型に置き換えた型で検査する。メソッド自身の型変数の名前が頭の型変数の名前と重なるときは、メソッド自身の型変数の名前の後に番号を付けて区別する。型の表と単相化の代入が、型変数を名前で引くためである
- instance のメソッドの本体の型の明示に書ける型変数は、頭の型変数だけである。メソッド自身の型変数の名前は、別のモジュールにあるかもしれないクラスのシグネチャが決めるので、名前で書けない
- 等式の引数は、メソッドのシグネチャの矢印より少なくてもよい (`same = same_box`)。トップレベルの関数と同じく、本体は残りの型に対して検査する。メソッドの呼び出しの評価の順は、どの instance を選んでも同じになるよう、メソッドのシグネチャの矢印の数で決める ([式](expressions.md) の「関数適用」)

### `deriving`

- `data`の宣言に`deriving`を付けると、書いたクラスのinstanceを処理系が作る。書けるのは`core.Prelude`の`Eq`、`Ord`、`Show`だけである (E1038)。書いた名前がクラスに解決しなければE1002にする。名前でなく解決したクラスで判定するので、ユーザーが`Eq`という名前のクラスを定義しても導出できない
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
- 同じ (クラス, 型) の2つ目の instance (E1035)。プログラムのモジュールの順 (`core.Prelude`、`std.Prelude`、エントリ (REPLではセッションのモジュールを入力の順に)、標準ライブラリ、importしたモジュール) とモジュールの中の位置で、後にあるものを報告する。1つのモジュールの中では、手で書いたinstanceをすべて置いてから`deriving`のinstanceを置くので、手で書いたinstanceと`deriving`が重なると、`deriving`の側を報告する。同じ`deriving`にクラスを2回書いた場合も含む
- instance の等式の名前が、クラスのメソッドでない (E1037)
- 既定のないメソッドを、instance が定義していない (E1036)。`extern` で結んだメソッドは、E1033 にしたものも含めて、定義したものに数える
- `deriving`に、`core.Prelude`の`Eq`、`Ord`、`Show`以外のクラスを書いた。または、領域を隠すコンストラクタを持つ`data`に`deriving`を書いた (E1038)

### Prelude のクラス

`Ordering`と6つのクラス`Num`、`Div`、`Eq`、`Ord`、`Show`、`Bits`は、`core.Prelude`が宣言する。`std.Prelude`の型の上のinstance (`Show IOError`、`Show Cmd`と導出したinstance) は、型と同じ`std.Prelude`に置く。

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

- `Num`と`Div`は、互いを上位クラスに持たない。`core.Prelude`は`Int`、`Float`、`Byte`のinstanceを置き、メソッドをinstanceの中の`extern`で表の行 (`core.Prelude.Num Int.+`、`core.Prelude.Num Float.+`、`core.Prelude.Num Byte.+`など) に結ぶ。単相化でinstanceが決まるので、`Int`と`Float`の算術と`Byte`の`/`と`%`は生成したコードのインラインの命令になる。`Num Byte`の`+ - *`と`negate`は、数学的な結果が0..=255の外なら`Panic` ``integer overflow``を起こす。`Int`のように回らず、回すときは`Byte.wrap`で明示する。`Byte`の`/`と`%`は`Int`と同じ向きに丸め、0で割るときだけ``division by zero``を起こす ([ネイティブの実行系](native.md)の「行の下ろし方」)
- `Bits` は `Int` と `Byte` の instance を置き、メソッドを instance の中の `extern` で表の行 (`core.Prelude.Bits Int.&&&`、`core.Prelude.Bits Byte.<<<` など、全部で12行) に結ぶ。`Char` と `Float` には instance を置かない。メソッドの型は row を持たず、どのメソッドも `Panic` を起こさない。綴りは F# のものである (`|` は予約語で、`>>` と `<<` は関数合成なので使えない)。`pop_count` や `test_bit` はない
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
- `Show Float` の `show` は、Python の `repr` と同じ形である。往復できる最短の10進の桁を使う。桁の候補が2つあれば値に近い方を、ちょうど中間なら偶数の側を選ぶ。10進の指数 `e` (先頭の桁の位) が `-4 <= e < 16` なら固定小数点で書き、整数の値にも `.0` を付ける (`3.0`、`0.1`、`123456.0`、`1000000000000000.0`)。それ以外は `d[.ddd]e±XX` の形で、指数には符号と2桁以上の数字を付ける (`1e-05`、`1e+16`、`1.5e+16`、`5e-324`)。特別な値は `inf`、`-inf`、`nan`、`-0.0` で、`-nan` とは書かない。読み戻しは `std.Float.parse` でできる ([標準ライブラリ](stdlib.md) の「`std.Float`」)。計測の出力を Python の実装と照らし合わせるため、Python に合わせる
- `Show` の `show` は既定を持たない。`show` と `show_prec` を互いの既定にすると、どちらも書かない instance が止まらなくなるためである
- `show_prec d x` の `d` は、`x` を置く位置の優先度である。関数適用の引数の位置は 11 である。導出した `Show` は、これで入れ子の値と中置のコンストラクタに括弧を付ける (上の「`deriving`」)
- `show` は読み戻せる形、`display` は人が読む形を返す。補間の穴は `display` を呼ぶ ([式](expressions.md) の「補間」)。`display` の既定は `show` である。Prelude の instance では `String` だけが上書きし、文字列をそのまま返す。Haskell の `Show` が `String` の表示のために `showList` を持つのと同じく、クラスのメソッドで `String` だけを特別に扱う
- `Eq`、`Ord`、`Show` のメソッドの型は row を持たない。そのため、instance の本体で `Panic` を起こしうる計算をすると E2002 になる。要るときは、本体の中で `try_panic` を使う。導出した instance は `Panic` を起こさない。利用者が宣言するクラスのメソッドの row は、宣言に書いたとおりである
- `display` はクラスの普通のメソッドなので、ユーザーが呼ぶことも、instance で上書きすることもできる。導出した instance、タプルと `Unit` の instance、`List` の手書きの instance は既定の `display` を使う。そのため `display (Some "x")` は `Some "x"` で、引用符が付かないのは値そのものが `String` のときだけである

`core.Prelude`は、標準のデータ型`List`、`Option`、`Result`、`Either`も宣言する。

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

Preludeのinstanceは次のとおりである。`IOErrorKind`と`IOError`の行は`std.Prelude`に、ほかの行は`core.Prelude`にある。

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
| `Show Bytes` | Prelude に eml で書いた instance。`core.Prelude.bytes_length` と `core.Prelude.bytes_get` で読み、`Bytes [1, 2, 3]` の形に表示する。要素は `Byte` の `display` の数である |
| `Eq String` | `extern (==)`、`extern (!=)` |
| `Ord String` | `extern compare`。順はバイト順で、妥当な UTF-8 ではコードポイントの順と一致する。`<` などは既定のメソッドを通る |
| `Show String` | `extern show`。下のエスケープで表示する。`display s = s` で、文字列をそのまま返す。恒等関数で足りるので、extern にしない |
| `Eq Bool` | `extern (==)`、`extern (!=)` |
| `Ord Bool`、`Show Bool` | `data Bool = False \| True deriving (Ord, Show)` |
| `Eq Ordering`、`Ord Ordering`、`Show Ordering` | `deriving (Eq, Ord, Show)` |
| `Eq (List a)`、`Ord (List a)` | `deriving (Eq, Ord)` |
| `Show (List a)` | Prelude に eml で書いた instance (上の `List` の `Show`) |
| `Eq (Option a)`、`Ord (Option a)`、`Show (Option a)` | `deriving (Eq, Ord, Show)` |
| `Eq (Result e a)`、`Ord (Result e a)`、`Show (Result e a)` | `deriving (Eq, Ord, Show)` |
| `Eq (Either a b)`、`Ord (Either a b)`、`Show (Either a b)` | `deriving (Eq, Ord, Show)` |
| `Eq IOErrorKind`、`Show IOErrorKind`、`Show IOError` | `IOErrorKind`は`deriving (Eq, Show)`。`Show IOError`は`std.Prelude`に書いたinstance |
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
