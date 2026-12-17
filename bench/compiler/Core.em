-- 名前を解決した中間表現。`Resolve`が作り、推論と解く側が読む (docs/implementation/benchmarks.md の「小さなコンパイラ」)。
-- 名前はどれも型に置き換えてあるので、推論は大域の表を引かずに関数を1つずつ検査できる
import Syntax (Pos)

-- `TVar k`は推論の変数で、関数の局所`k`の型でもある。矢印は2引数の`TCon "->"`である。小文字の名前の`TCon`は型変数で、
-- 大文字の型の名前とはぶつからない。関数のシグネチャの中ではrigidで、大域の関数とコンストラクタの型の中では使うたびに具体化する
pub data Ty =
  | TVar Int
  | TCon String (List Ty)

-- 期待した型と見つけた型が等しいという制約。作った順に解き、最初の失敗をその位置で報告する
pub data Constraint =
  | Eq Ty Ty Pos

-- `RPCon`はコンストラクタの型と欄ごとの型を持つ。`RPIs`は値全体の型で、変数と`_`は局所の`TVar`、`Int`のリテラルは`Int`である
pub data RPat =
  | RPCon Ty (List Ty) Pos
  | RPIs Ty Pos

-- `RVal`は型だけで値を表す。使うたびに、型の中の小文字の名前の`TCon`を新しい変数で具体化する。局所 (`TVar`) とリテラルは
-- 具体化しても変わらず、大域の関数とコンストラクタはこれで多相になる。`RApp`の位置は引数の位置で、演算では演算子の位置である。
-- 引数が複数のラムダは、1引数の`RLam`を入れ子にする。`RLam`の型は引数の型で、`RLet`の型は束縛する局所の型である
-- 推論は型を葉から求めるので、`RLam`と`RLet`は位置を持たない。束縛する局所の変数は束縛の前に何にも決まっていないので、
-- そこで型が食い違うことはない
pub data RExpr =
  | RVal Ty Pos
  | RApp RExpr RExpr Pos
  | RLam Ty RExpr
  | RIf RExpr RExpr RExpr Pos
  | RMatch RExpr (List (RPat, RExpr)) Pos
  | RLet Ty RExpr RExpr

-- 関数の名前、シグネチャ、引数の型、本体、局所の数、位置。局所は0から番号を振るので、推論の新しい変数は局所の数から始める
pub data RDecl =
  | RDecl String Ty (List Ty) RExpr Int Pos

pub arrow : Ty -> Ty -> Ty
arrow a b = TCon "->" [a, b]

pub con0 : String -> Ty
con0 n = TCon n Nil
