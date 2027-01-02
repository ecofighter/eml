-- 構文解析。レイアウトの後のtokenの上の再帰下降で、文法はdocs/implementation/benchmarks.mdの「小さなコンパイラ」にある。
-- カーソルを`Ref`に持ち、誤りは`std.Fail`で返す。回復はせず、最初の誤りで止まる
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.Fail (Fail, fail, to_result)
import std.Array
import std.List
import Syntax (Kind(..), Tok(..), Diag(..), Pos(..), Type(..), Pat(..), Expr(..), Arm(..), Stmt(..), Ctor(..), Item(..), tok_text, tok_line, tok_col, tok_pos, is_sym, is_kind, fixity)
import Buf (Buf, buf, push, freeze)

data P h =
  | P (Array Tok) (Ref h Int)

pub parse : Array Tok -> <Panic> Result Diag (Array Item)
parse toks =
  let New a = Arena.new ()
  finish a (fn r -> parse_in toks r)

parse_in : Array Tok -> Region h -> <Heap h, Panic> Result Diag (Array Item)
parse_in toks rg =
  let p = P toks (ref rg 0)
  let out = buf rg
  to_result (fn () ->
    skip_sep p
    items p out
    freeze out)

peek : P h -> <Heap h, Panic> Tok
peek p =
  match p with
    | P toks cur -> Array.get toks (get cur)

bump : P h -> <Heap h, Panic> Tok
bump p =
  match p with
    | P toks cur ->
      let i = get cur
      set cur (i + 1)
      Array.get toks i

fail_at : Tok -> String -> <Fail Diag> a
fail_at t msg = fail (Diag (tok_line t) (tok_col t) msg)

err : P h -> String -> <Heap h, Fail Diag, Panic> a
err p what = fail_at (peek p) ("expected " ++ what)

expect : P h -> String -> <Heap h, Fail Diag, Panic> Tok
expect p s = if is_sym s (peek p) then bump p else err p ("`" ++ s ++ "`")

expect_kind : P h -> Kind -> String -> <Heap h, Fail Diag, Panic> String
expect_kind p k what = if is_kind k (peek p) then tok_text (bump p) else err p what

skip_sep : P h -> <Heap h, Panic> Unit
skip_sep p =
  if is_kind Sep (peek p) then
    let _ = bump p
    ()
  else ()

items : P h -> Buf h Item -> <Heap h, Fail Diag, Panic> Unit
items p out = if is_kind End (peek p) then () else more_items p out

-- レイアウトは`End`の直前に`Sep`を置かないので、`Sep`の後にはいつも項目を求める
more_items : P h -> Buf h Item -> <Heap h, Fail Diag, Panic> Unit
more_items p out =
  push out (item p)
  if is_kind Sep (peek p) then
    let _ = bump p
    more_items p out
  else if is_kind End (peek p) then ()
  else err p "a new line"

item : P h -> <Heap h, Fail Diag, Panic> Item
item p =
  let t = peek p
  if is_sym "data" t then data_decl p else fun_decl p

data_decl : P h -> <Heap h, Fail Diag, Panic> Item
data_decl p =
  let t = bump p
  let name = expect_kind p Upper "a type name"
  let params = lowers p Nil
  let _ = expect p "="
  let _ = expect_kind p Open "constructors on the next lines"
  Data name params (ctor_list p Nil) (tok_pos t)

-- 列を集めるループはどれも末尾呼び出しにし、使うスタックを入れ子の深さだけで決める (docs/implementation/benchmarks.md の
-- 「小さなコンパイラ」)
lowers : P h -> List String -> <Heap h, Panic> List String
lowers p acc = if is_kind Lower (peek p) then lowers p (tok_text (bump p) :: acc) else List.reverse acc

ctor_list : P h -> List Ctor -> <Heap h, Fail Diag, Panic> List Ctor
ctor_list p acc =
  let _ = expect p "|"
  let t = peek p
  let name = expect_kind p Upper "a constructor"
  let c = Ctor name (atypes p Nil) (tok_pos t)
  if is_kind Sep (peek p) then
    let _ = bump p
    ctor_list p (c :: acc)
  else
    let _ = expect_kind p Close "the end of the constructors"
    List.reverse (c :: acc)

fun_decl : P h -> <Heap h, Fail Diag, Panic> Item
fun_decl p =
  let t = peek p
  let name = expect_kind p Lower "a declaration"
  let _ = expect p ":"
  let ty = type_ p
  let _ = expect_kind p Sep "the equation of `\{name}`"
  if tok_text (peek p) != name then err p "the equation of `\{name}`"
  else
    let _ = bump p
    let params = param_list p Nil
    let _ = expect p "="
    Fun name ty params (body p) (tok_pos t)

-- `()`の引数は名前`()`として持つ。印刷がそのまま書けるためである
param_list : P h -> List String -> <Heap h, Fail Diag, Panic> List String
param_list p acc =
  if is_kind Lower (peek p) then param_list p (tok_text (bump p) :: acc)
  else if is_sym "(" (peek p) then
    let _ = bump p
    let _ = expect p ")"
    param_list p ("()" :: acc)
  else List.reverse acc

type_ : P h -> <Heap h, Fail Diag, Panic> Type
type_ p =
  let a = btype p
  if is_sym "->" (peek p) then
    let _ = bump p
    let row = row_ p
    TArrow a row (type_ p)
  else a

-- `<>`は字句で1つのtokenになる。`<A>>`の`>>`も1つのtokenなので、ここで`>`を求めて断る
row_ : P h -> <Heap h, Fail Diag, Panic> Option (List String)
row_ p =
  if is_sym "<>" (peek p) then
    let _ = bump p
    Some Nil
  else if is_sym "<" (peek p) then
    let _ = bump p
    Some (labels p Nil)
  else None

labels : P h -> List String -> <Heap h, Fail Diag, Panic> List String
labels p acc =
  let l = expect_kind p Upper "an effect label"
  if is_sym "," (peek p) then
    let _ = bump p
    labels p (l :: acc)
  else
    let _ = expect p ">"
    List.reverse (l :: acc)

btype : P h -> <Heap h, Fail Diag, Panic> Type
btype p =
  let t = peek p
  if is_kind Upper t then
    let _ = bump p
    TName (tok_text t) (atypes p Nil) (tok_pos t)
  else atype p

atypes : P h -> List Type -> <Heap h, Fail Diag, Panic> List Type
atypes p acc =
  let t = peek p
  if is_kind Upper t || is_kind Lower t || is_sym "(" t then atypes p (atype p :: acc) else List.reverse acc

atype : P h -> <Heap h, Fail Diag, Panic> Type
atype p =
  let t = bump p
  if is_kind Upper t then TName (tok_text t) Nil (tok_pos t)
  else if is_kind Lower t then TVarT (tok_text t) (tok_pos t)
  else if is_sym "(" t then
    let a = type_ p
    let _ = expect p ")"
    a
  else fail_at t "expected a type"

body : P h -> <Heap h, Fail Diag, Panic> Expr
body p =
  if is_kind Open (peek p) then
    let _ = bump p
    stmts p Nil
  else expr p

stmts : P h -> List Stmt -> <Heap h, Fail Diag, Panic> Expr
stmts p acc =
  let t = peek p
  if is_sym "let" t then
    let _ = bump p
    let x = expect_kind p Lower "a name"
    let _ = expect p "="
    let s = Let x (body p) (tok_pos t)
    let _ = expect_kind p Sep "the rest of the block"
    stmts p (s :: acc)
  else
    let e = block_expr p
    let _ = expect_kind p Close "the end of the block"
    match acc with
      | Nil -> e
      | _ -> EBlock (List.reverse acc) e

-- 塊の最後の式だけが、`match`か、枝が塊の`if`になれる。行の先頭の`else`の前にレイアウトが入れた`Sep`を1つ読み飛ばす
block_expr : P h -> <Heap h, Fail Diag, Panic> Expr
block_expr p =
  let t = peek p
  if is_sym "match" t then
    let _ = bump p
    let s = expr p
    let _ = expect p "with"
    let _ = expect_kind p Open "arms on the next lines"
    EMatch s (arms p Nil) (tok_pos t)
  else if is_sym "if" t then
    let _ = bump p
    let c = expr p
    let _ = expect p "then"
    let a = body p
    skip_sep p
    let _ = expect p "else"
    EIf c a (body p) (tok_pos t)
  else expr p

arms : P h -> List Arm -> <Heap h, Fail Diag, Panic> List Arm
arms p acc =
  let _ = expect p "|"
  let pat = pattern p
  let _ = expect p "->"
  let a = Arm pat (body p)
  if is_kind Sep (peek p) then
    let _ = bump p
    arms p (a :: acc)
  else
    let _ = expect_kind p Close "the end of the arms"
    List.reverse (a :: acc)

pattern : P h -> <Heap h, Fail Diag, Panic> Pat
pattern p =
  let t = bump p
  let pos = tok_pos t
  if is_kind Upper t then PCon (tok_text t) (lowers p Nil) pos
  else if is_kind IntLit t then PInt (tok_text t) pos
  else if tok_text t == "_" then PWild pos
  else if is_kind Lower t then PVar (tok_text t) pos
  else fail_at t "expected a pattern"

-- 1行の式。`fn`の本体は同じ行に置く (行末の`->`が開いた塊は受けない)
expr : P h -> <Heap h, Fail Diag, Panic> Expr
expr p =
  let t = peek p
  if is_sym "fn" t then
    let _ = bump p
    let xs = param_list p Nil
    if xs == Nil then err p "a parameter"
    else
      let _ = expect p "->"
      if is_kind Open (peek p) then err p "an expression on the same line"
      else ELam xs (expr p) (tok_pos t)
  else if is_sym "if" t then
    let _ = bump p
    let c = expr p
    let _ = expect p "then"
    let a = expr p
    let _ = expect p "else"
    EIf c a (expr p) (tok_pos t)
  else binary p 0

-- 優先順位の上り。左結合の連なりは`climb`の末尾呼び出しで進み、再帰するのは右の項と括弧の入れ子だけである
binary : P h -> Int -> <Heap h, Fail Diag, Panic> Expr
binary p min = climb p (app p) min

climb : P h -> Expr -> Int -> <Heap h, Fail Diag, Panic> Expr
climb p lhs min =
  let t = peek p
  let (prec, right, nonassoc) = fixity (tok_text t)
  if prec < min || prec == 0 then lhs
  else
    let _ = bump p
    let rhs = binary p (if right then prec else prec + 1)
    let e = EOp (tok_text t) lhs rhs (tok_pos t)
    if nonassoc && (fixity (tok_text (peek p))).0 == prec then err p "parentheses around a comparison"
    else climb p e min

app : P h -> <Heap h, Fail Diag, Panic> Expr
app p = args p (atom p)

args : P h -> Expr -> <Heap h, Fail Diag, Panic> Expr
args p f = if starts_atom (peek p) then args p (EApp f (atom p)) else f

starts_atom : Tok -> Bool
starts_atom t = is_kind Lower t || is_kind Upper t || is_kind IntLit t || is_kind StrLit t || is_sym "(" t

atom : P h -> <Heap h, Fail Diag, Panic> Expr
atom p =
  let t = bump p
  let pos = tok_pos t
  if is_kind Lower t then EVar (tok_text t) pos
  else if is_kind Upper t then ECon (tok_text t) pos
  else if is_kind IntLit t then EInt (tok_text t) pos
  else if is_kind StrLit t then EStr (tok_text t) pos
  else if is_sym "(" t then
    if is_sym ")" (peek p) then
      let _ = bump p
      EUnit pos
    else
      let e = expr p
      let _ = expect p ")"
      e
  else fail_at t "expected an expression"
