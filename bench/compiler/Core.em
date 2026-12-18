-- 名前を解決した中間表現。`Resolve`が作り、推論と解く側が読む (docs/implementation/benchmarks.mdの「小さなコンパイラ」)。
-- 名前はどれも型に置き換えてあるので、推論は大域の表を引かずに関数を1つずつ検査できる
import Syntax (Pos(..), Diag(..))
import std.List
import std.String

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

-- 解く側が制約を1つ解いた結果の印は、0が解けた、1が型の違い、2が無限の型である。どの解く側も同じ印をここで同じ文の診断に
-- するので、解く側を替えても診断は変わらない。型は、失敗した時点までに解いた分を当てたものを受ける
pub failure : Int -> Pos -> Ty -> Ty -> <Panic> Diag
failure code pos expected found =
  match pos with
    | Pos l c ->
      if code == 2 then Diag l c "infinite type"
      else Diag l c "type mismatch: expected `\{show_ty 0 expected}`, found `\{show_ty 0 found}`"

-- 解いていない変数は`_`と書く。`lv`は置かれた所で、0がいちばん外と矢印の右、1が矢印の左、2が適用の引数である。
-- そこで括弧なしに書けない形を括弧に入れる
show_ty : Int -> Ty -> String
show_ty lv t =
  match t with
    | TVar _ -> "_"
    | TCon n Nil -> n
    | TCon "->" [a, b] -> paren (lv > 0) (show_ty 1 a ++ " -> " ++ show_ty 0 b)
    | TCon n args -> paren (lv > 1) (String.join " " (n :: List.map (show_ty 2) args))

paren : Bool -> String -> String
paren b s = if b then "(" ++ s ++ ")" else s
