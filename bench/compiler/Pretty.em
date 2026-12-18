-- 正規の形の印刷。形はdocs/implementation/benchmarks.mdの「小さなコンパイラ」にある。印刷する関数はどれも、書いた文字列`acc`の
-- 後に足して返す。左を一意な文字列として伸ばすので、出力の長さに比例する時間で済む (docs/spec/object-model.mdの「文字列の操作」)
import std.Array
import Syntax (Type(..), Pat(..), Expr(..), Arm(..), Stmt(..), Ctor(..), Item(..), fixity)

-- 項目`lo`から`hi`の前までを空行でつなぐ。最後に改行を足さないので、塊ごとに印刷した文字列を`"\n\n"`でつなげば全体と同じになる
pub items : Array Item -> Int -> Int -> <Panic> String
items xs lo hi = if lo >= hi then "" else items_from (item "" (Array.get xs lo)) xs (lo + 1) hi

items_from : String -> Array Item -> Int -> Int -> <Panic> String
items_from acc xs i hi = if i >= hi then acc else items_from (item (acc ++ "\n\n") (Array.get xs i)) xs (i + 1) hi

pub program : Array Item -> <Panic> String
program xs =
  let n = Array.length xs
  if n == 0 then "" else items xs 0 n ++ "\n"

item : String -> Item -> <Panic> String
item acc it =
  match it with
    | Data name params ctors _ -> ctor_lines (words (acc ++ "data " ++ name) params ++ " =") ctors
    | Fun name ty params e _ -> body (words (type_ (acc ++ name ++ " : ") ty 0 ++ "\n" ++ name) params ++ " =") e 2

ctor_lines : String -> List Ctor -> <Panic> String
ctor_lines acc cs =
  match cs with
    | Nil -> acc
    | Ctor name args _ :: rest -> ctor_lines (types (acc ++ "\n  | " ++ name) args) rest

-- 名前の列を、それぞれの前に空白を置いて足す
words : String -> List String -> String
words acc xs =
  match xs with
    | Nil -> acc
    | x :: rest -> words (acc ++ " " ++ x) rest

types : String -> List Type -> <Panic> String
types acc ts =
  match ts with
    | Nil -> acc
    | t :: rest -> types (type_ (acc ++ " ") t 2) rest

-- `ctx`は型を置く所で、0は何でも置ける所、1は矢印の左、2は型の引数である
type_ : String -> Type -> Int -> <Panic> String
type_ acc t ctx =
  match t with
    | TVarT x _ -> acc ++ x
    | TName n args _ ->
      match args with
        | Nil -> acc ++ n
        | _ -> if ctx == 2 then type_ (acc ++ "(") t 0 ++ ")" else types (acc ++ n) args
    | TArrow a row b ->
      if ctx > 0 then type_ (acc ++ "(") t 0 ++ ")"
      else type_ (row_ (type_ acc a 1 ++ " -> ") row) b 0

row_ : String -> Option (List String) -> String
row_ acc row =
  match row with
    | None -> acc
    | Some Nil -> acc ++ "<> "
    | Some (l :: rest) -> labels (acc ++ "<" ++ l) rest ++ "> "

labels : String -> List String -> String
labels acc ls =
  match ls with
    | Nil -> acc
    | l :: rest -> labels (acc ++ ", " ++ l) rest

pat : String -> Pat -> String
pat acc p =
  match p with
    | PCon c xs _ -> words (acc ++ c) xs
    | PVar x _ -> acc ++ x
    | PWild _ -> acc ++ "_"
    | PInt n _ -> acc ++ n

-- 1行に書ける式か。`match`と`let`の塊は書けず、`if`は3つの部分が書けるときだけ書ける。条件、項、引数、ラムダの本体は
-- 構文解析がいつも1行の式として読むので、調べなくてよい
one_line : Expr -> Bool
one_line e =
  match e with
    | EMatch _ _ _ -> False
    | EBlock _ _ -> False
    | EIf _ a b _ -> one_line a && one_line b
    | _ -> True

nl : String -> Int -> <Panic> String
nl acc n = indent (acc ++ "\n") n

indent : String -> Int -> <Panic> String
indent acc n = if n == 0 then acc else indent (acc ++ " ") (n - 1)

-- 本体を次の行から、列`n`に書く
body : String -> Expr -> Int -> <Panic> String
body acc e n =
  match e with
    | EBlock ss r -> last (stmts acc ss n) r n
    | _ -> last acc e n

stmts : String -> List Stmt -> Int -> <Panic> String
stmts acc ss n =
  match ss with
    | Nil -> acc
    | Let x v _ :: rest -> stmts (bind (nl acc n ++ "let " ++ x ++ " =") v n) rest n

-- `=`か`->`の後に、1行の式なら同じ行に、そうでなければ次の行からの本体として書く
bind : String -> Expr -> Int -> <Panic> String
bind acc e n = if one_line e then line (acc ++ " ") e 0 else body acc e (n + 2)

last : String -> Expr -> Int -> <Panic> String
last acc e n =
  match e with
    | EMatch s arms _ -> arm_lines (line (nl acc n ++ "match ") s 0 ++ " with") arms (n + 2)
    | EIf c a b _ ->
      if one_line e then line (nl acc n) e 0
      else body (nl (body (line (nl acc n ++ "if ") c 0 ++ " then") a (n + 2)) n ++ "else") b (n + 2)
    | _ -> line (nl acc n) e 0

arm_lines : String -> List Arm -> Int -> <Panic> String
arm_lines acc arms n =
  match arms with
    | Nil -> acc
    | Arm p e :: rest -> arm_lines (bind (pat (nl acc n ++ "| ") p ++ " ->") e n) rest n

-- `ctx`は、その場所に括弧なしで置ける式の最も低い優先順位である。0は何でも置け、演算は優先順位が`ctx`以上なら置ける。
-- 適用の関数の位置は8、引数の位置は9で、適用は8に置けるが9には置けない。構文解析は演算の項と適用にラムダと`if`を
-- 受けないので、`ctx`が0でなければ括弧に入れる
line : String -> Expr -> Int -> <Panic> String
line acc e ctx =
  if needs_parens e ctx then line (acc ++ "(") e 0 ++ ")"
  else
    match e with
      | EVar x _ -> acc ++ x
      | ECon c _ -> acc ++ c
      | EInt n _ -> acc ++ n
      | EStr s _ -> acc ++ s
      | EUnit _ -> acc ++ "()"
      | EApp f x -> line (line acc f 8 ++ " ") x 9
      | EOp op l r _ ->
        let (prec, right, nonassoc) = fixity op
        let lc = if right || nonassoc then prec + 1 else prec
        let rc = if right then prec else prec + 1
        line (line acc l lc ++ " " ++ op ++ " ") r rc
      | ELam xs b _ -> line (words (acc ++ "fn") xs ++ " -> ") b 0
      | EIf c a b _ -> line (line (line (acc ++ "if ") c 0 ++ " then ") a 0 ++ " else ") b 0
      | _ -> acc

needs_parens : Expr -> Int -> Bool
needs_parens e ctx =
  match e with
    | EOp op _ _ _ -> (fixity op).0 < ctx
    | ELam _ _ _ -> ctx > 0
    | EIf _ _ _ _ -> ctx > 0
    | EApp _ _ -> ctx == 9
    | _ -> False
