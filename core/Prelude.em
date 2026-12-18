-- 組み込みの型と、プロセスの外に届かない関数と演算子のシグネチャ。型はdocs/spec/declarations.mdの標準の演算子の表に従い、
-- 宣言はdocs/spec/stdlib.mdの「`core`の境界」を守る。`pub`がユーザーからの見え方を決める。`extern`の宣言は、
-- `core.Prelude.<名前>`の正式な名前でcrates/eml_externの表の行を指し、実装は処理系が持つ。instanceの`extern`は
-- `core.Prelude.<クラス> <型>.<メソッド>`の名前で行を指す。
-- 標準の演算子のfixity (docs/spec/declarations.mdの表)。
pub infixr 0 <|
pub infixl 1 |>
pub infixr 2 ||
pub infixr 3 &&
pub infix 4 ==, !=, <, <=, >, >=
pub infixr 5 ++
pub infixl 6 +, -
pub infixl 7 *, /, %
pub infixr 9 >>, <<

-- 組み込みの型。値の表し方とKindはexternの表の行が決める
pub extern data Int
pub extern data Float
pub extern data String
pub extern data Unit

pub data Bool =
  | False
  | True
  deriving (Ord, Show)

-- 比較の結果。`compare`のexternの行は、この宣言の順のタグ (`LT`が0) を返す (eml_core_irのテストが確かめる)
pub data Ordering =
  | LT
  | EQ
  | GT
  deriving (Eq, Ord, Show)

-- 組み込みの`Panic`。値と入力で決まる実行時エラー (整数の桁あふれとゼロ除算、文字列の範囲外の添字) と`panic`が
-- 起こす。操作の`panicked`は`core.Prelude`の外から見えず、`try_panic`だけがhandleする
-- (docs/spec/effects.mdの「組み込みの`Panic`」)
pub extern effect Panic where
  never panicked : String -> a
-- 文言を持って`Panic`を起こす。戻らない
pub extern panic : String -> <Panic> a

pub not : Bool -> Bool
not True = False
not False = True

-- 算術のクラス。メソッドの型はクラスで1つなので、`Panic`を起こさないinstanceも`<Panic>`を持つ。前置の`-`は
-- `negate`を呼ぶ (docs/spec/declarations.mdの「Preludeのクラス」)
pub class Num a where
  (+) : a -> a -> <Panic> a
  (-) : a -> a -> <Panic> a
  (*) : a -> a -> <Panic> a
  negate : a -> <Panic> a

pub class Div a where
  (/) : a -> a -> <Panic> a
  (%) : a -> a -> <Panic> a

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
  (<=) : a -> a -> Bool
  x <= y = match compare x y with
    | GT -> False
    | _ -> True
  (>) : a -> a -> Bool
  x > y = match compare x y with
    | GT -> True
    | _ -> False
  (>=) : a -> a -> Bool
  x >= y = match compare x y with
    | LT -> False
    | _ -> True

-- `show`を必須にするのは、`show_prec`と互いの既定にすると、どちらも書かないinstanceが止まらなくなるため。
-- `display`は補間の穴が呼ぶ (docs/spec/declarations.mdの「Preludeのクラス」)
pub class Show a where
  show : a -> String
  show_prec : Int -> a -> String
  show_prec _ x = show x
  display : a -> String
  display x = show x

instance Num Int where
  extern (+)
  extern (-)
  extern (*)
  extern negate

instance Div Int where
  extern (/)
  extern (%)

instance Eq Int where
  extern (==)
  extern (!=)

instance Ord Int where
  extern compare
  extern (<)
  extern (<=)
  extern (>)
  extern (>=)

-- `Float`の算術はIEEE 754のとおりで、`Panic`を起こさない。`%`の結果は割られる数の符号を持つ (Cの`fmod`)
instance Num Float where
  extern (+)
  extern (-)
  extern (*)
  extern negate

instance Div Float where
  extern (/)
  extern (%)

instance Eq Float where
  extern (==)
  extern (!=)

-- 比較の演算子はIEEE 754のとおりで、NaNが絡むと偽になる。`compare`だけは全順序 (`-0.0`は`0.0`より小さく、
-- NaNは最も大きい) で、並べ替えがNaNを含んでも順序として成り立つ。演算が作るNaNはいつも正のquiet NaNなので、
-- どのプラットフォームでもNaNは`inf`より大きい (docs/spec/declarations.mdの「Preludeのクラス」)
instance Ord Float where
  extern compare
  extern (<)
  extern (<=)
  extern (>)
  extern (>=)

-- 負の数は、関数適用の引数の位置 (優先度7より強い) で括弧に入れる (Haskellの`showsPrec`と同じ)
instance Show Int where
  extern show
  show_prec d n = if d > 6 && n < 0 then "(" ++ show n ++ ")" else show n

-- Pythonの`repr`と同じ形で書く。`-`で始まる表示 (`-0.0`と`-inf`も) は、`Int`と同じく引数の位置で括弧に入れる
-- (docs/spec/declarations.mdの「Preludeのクラス」)
instance Show Float where
  extern show
  show_prec d x = if d > 6 && shows_minus x then "(" ++ show x ++ ")" else show x

-- `show x`が`-`で始まるか。`x < 0.0`は`-0.0`で偽になるので、符号を読む`Pure`のexternで見分ける
extern shows_minus : Float -> Bool

instance Eq String where
  extern (==)
  extern (!=)

instance Ord String where
  extern compare

instance Show String where
  extern show
  display s = s

instance Eq Bool where
  extern (==)
  extern (!=)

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

-- `Panic`を`Err`にする。捕まえるのは実行の時点で最も近い`try_panic`で、`Err`は誤りの文言を持つ
-- (docs/spec/stdlib.mdの「`try_panic`」)
pub try_panic : (Unit -> <Panic | e> a) -> <e> Result String a
try_panic action =
  handle action () with
    | ctl panicked message -> Err message
    | return x -> Ok x

instance Show a => Show (List a) where
  show Nil = "[]"
  show (x :: rest) = show_rest ("[" ++ show x) rest

-- 左辺を一意な文字列として伸ばすので、長さに比例する時間で済む (docs/spec/object-model.mdの「文字列の操作」)
show_rest : Show a => String -> List a -> String
show_rest acc Nil = acc ++ "]"
show_rest acc (x :: rest) = show_rest (acc ++ ", " ++ show x) rest

pub extern (++) : String -> String -> String
pub (>>) : (a -> <e> b) -> (b -> <e> c) -> a -> <e> c
f >> g = fn x -> g (f x)
pub (<<) : (b -> <e> c) -> (a -> <e> b) -> a -> <e> c
f << g = fn x -> f (g x)
-- HIRが`if`に脱糖するので、二項演算では本体を呼ばない。短絡して評価するためである
pub (&&) : Bool -> Bool -> Bool
a && b = if a then b else False
pub (||) : Bool -> Bool -> Bool
a || b = if a then True else b
-- 左辺を最初の引数に取る関数である。引数を左から評価するので、`x |> f a`は`x`、`f`、`a`の順に評価する
-- (docs/spec/expressions.mdの「関数適用」)
pub (|>) : a -> (a -> <e> b) -> <e> b
x |> f = f x
pub (<|) : (a -> <e> b) -> a -> <e> b
f <| x = f x

-- `lo`以上`hi`未満の添字で、順に`body`を呼ぶ。`Panic`は添字の足し算から来る
-- (docs/spec/stdlib.mdの「`for`と`while`」)
pub for : Int -> Int -> (Int -> <e> Unit) -> <Panic | e> Unit
for lo hi body =
  if lo < hi then
    body lo
    for (lo + 1) hi body
  else ()

-- `cond ()`が`True`を返す間、`body ()`を呼ぶ
pub while : (Unit -> <e> Bool) -> (Unit -> <e> Unit) -> <e> Unit
while cond body =
  if cond () then
    body ()
    while cond body
  else ()

-- 文字。値はUnicodeのスカラー値で、順序はコードポイントの順 (`String`のUTF-8のバイトの順と一致する)
pub extern data Char

instance Eq Char where
  extern (==)
  extern (!=)

instance Ord Char where
  extern compare
  extern (<)
  extern (<=)
  extern (>)
  extern (>=)

instance Show Char where
  extern show
  extern display

-- バイト。値は0から255の整数で、順序は数の順 (docs/spec/lir.mdの「値の表現」)
pub extern data Byte

-- `+ - *`と`negate`は数学的な結果が0から255の外なら`Panic`を起こす。回すなら`Byte.wrap`で明示する
instance Num Byte where
  extern (+)
  extern (-)
  extern (*)
  extern negate

instance Div Byte where
  extern (/)
  extern (%)

instance Eq Byte where
  extern (==)
  extern (!=)

instance Ord Byte where
  extern compare
  extern (<)
  extern (<=)
  extern (>)
  extern (>=)

instance Show Byte where
  show b = display b ++ "u8"
  extern display

pub infixl 8 <<<, >>>
pub infixl 7 &&&
pub infixl 6 ^^^
pub infixl 5 |||

-- ビット演算のクラス。どのメソッドも`Panic`を起こさない。`<<<`と`>>>`の量は`Int`で、負なら逆向きにずらす
-- (docs/spec/declarations.mdの「Preludeのクラス」)
pub class Bits a where
  (&&&) : a -> a -> a
  (|||) : a -> a -> a
  (^^^) : a -> a -> a
  complement : a -> a
  (<<<) : a -> Int -> a
  (>>>) : a -> Int -> a

instance Bits Int where
  extern (&&&)
  extern (|||)
  extern (^^^)
  extern complement
  extern (<<<)
  extern (>>>)

-- 結果は0から255に収まる。はみ出たビットは切り捨てる
instance Bits Byte where
  extern (&&&)
  extern (|||)
  extern (^^^)
  extern complement
  extern (<<<)
  extern (>>>)

-- 要素を持つ組み込みの型。ArrayとUnboxedArrayのKindは要素に従い、MutArrayとMutUnboxedArrayは常にLin
-- (docs/spec/types.md)
pub extern data Array a
pub extern data MutArray a
pub extern data UnboxedArray a
pub extern data MutUnboxedArray a

-- `var`の配列の変数の添字`index`が長さ`len`の範囲の中か確かめ、外なら`MutArray.read`と同じ文言の`Panic`を
-- 起こす。translateだけが呼ぶ (docs/spec/core-ir.mdの「`var`の変換」)
extern check_index : Int -> Int -> <Panic> Unit

-- バイト列。順序はバイトの辞書式の順序で、`String`と同じである (docs/spec/stdlib.mdの「`Bytes`」)
pub extern data Bytes

instance Eq Bytes where
  extern (==)
  extern (!=)

instance Ord Bytes where
  extern compare

-- `Show Bytes`が読む行。`core`は`std`のモジュールをimportできないので、ここにも置く
extern bytes_length : Bytes -> Int
extern bytes_get : Int -> Bytes -> <Panic> Byte

-- 位置はどれも範囲の中なので`Panic`は起こらない。型から`Panic`を除くために`try_panic`で包み、届かない`Err`
-- には誤りの文言を返す。要素は`display`の数で、`u8`を付けない
instance Show Bytes where
  show b =
    match try_panic (fn () -> show_bytes_from b (bytes_length b) 0 "Bytes [") with
      | Ok text -> text
      | Err message -> message

-- 左辺を一意な文字列として伸ばすので、長さに比例する時間で済む
show_bytes_from : Bytes -> Int -> Int -> String -> <Panic> String
show_bytes_from b len i acc =
  if i >= len then
    acc ++ "]"
  else if i == 0 then
    show_bytes_from b len 1 (acc ++ display (bytes_get 0 b))
  else
    show_bytes_from b len (i + 1) (acc ++ ", " ++ display (bytes_get i b))
