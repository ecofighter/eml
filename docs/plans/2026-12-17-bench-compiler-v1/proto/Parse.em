-- Parser: recursive descent over the laid-out tokens; a Ref cursor, errors through Std.Fail; first error stops
import Heap (Heap, Ref, run_heap, new, get, set)
import Fail (Fail, fail, to_result)
import Array
import List
import Syntax (Kind(..), Tok(..), Diag(..), Pos(..), Type(..), Pat(..), Expr(..), Arm(..), Stmt(..), Ctor(..), Item(..), tok_text, tok_line, tok_col, tok_pos, is_sym, is_kind)
import Buf (Buf, buf, push, freeze)

data P h =
  | P (Array Tok) (Ref h Int)

pub parse : Array Tok -> <Panic> Result Diag (Array Item)
parse toks = run_heap (parse_in toks)

parse_in : Array Tok -> Unit -> <Heap h, Panic> Result Diag (Array Item)
parse_in toks () =
  let p = P toks (new 0)
  let out = buf ()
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

err : P h -> String -> <Heap h, Fail Diag, Panic> a
err p what =
  let t = peek p
  fail (Diag (tok_line t) (tok_col t) ("expected " ++ what))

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
items p out =
  if is_kind End (peek p) then ()
  else
    push out (item p)
    if is_kind Sep (peek p) then
      let _ = bump p
      items p out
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
  let params = many_lower p
  let _ = expect p "="
  let _ = expect_kind p Open "constructors on the next lines"
  let ctors = ctor_list p Nil
  Data name params ctors (tok_pos t)

many_lower : P h -> <Heap h, Panic> List String
many_lower p =
  if is_kind Lower (peek p) then
    let x = tok_text (bump p)
    x :: many_lower p
  else Nil

ctor_list : P h -> List Ctor -> <Heap h, Fail Diag, Panic> List Ctor
ctor_list p acc =
  let _ = expect p "|"
  let t = peek p
  let name = expect_kind p Upper "a constructor"
  let c = Ctor name (atypes p) (tok_pos t)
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
  let again = expect_kind p Lower "the equation of `\{name}`"
  if again != name then err p "the equation of `\{name}`"
  else
    let params = param_list p
    let _ = expect p "="
    Fun name ty params (body p) (tok_pos t)

param_list : P h -> <Heap h, Fail Diag, Panic> List String
param_list p =
  if is_kind Lower (peek p) then
    let x = tok_text (bump p)
    x :: param_list p
  else if is_sym "(" (peek p) then
    let _ = bump p
    let _ = expect p ")"
    "()" :: param_list p
  else Nil

-- Types
type_ : P h -> <Heap h, Fail Diag, Panic> Type
type_ p =
  let a = btype p
  if is_sym "->" (peek p) then
    let _ = bump p
    let row = row_ p
    TArrow a row (type_ p)
  else a

row_ : P h -> <Heap h, Fail Diag, Panic> Option (List String)
row_ p =
  if is_sym "<>" (peek p) then
    let _ = bump p
    Some Nil
  else if is_sym "<" (peek p) then
    let _ = bump p
    Some (labels p)
  else None

labels : P h -> <Heap h, Fail Diag, Panic> List String
labels p =
  let l = expect_kind p Upper "an effect label"
  if is_sym "," (peek p) then
    let _ = bump p
    l :: labels p
  else
    let _ = expect p ">"
    [l]

btype : P h -> <Heap h, Fail Diag, Panic> Type
btype p =
  let t = peek p
  if is_kind Upper t then
    let _ = bump p
    TName (tok_text t) (atypes p) (tok_pos t)
  else atype p

atypes : P h -> <Heap h, Fail Diag, Panic> List Type
atypes p =
  let t = peek p
  if is_kind Upper t || is_kind Lower t || is_sym "(" t then
    let a = atype p
    a :: atypes p
  else Nil

atype : P h -> <Heap h, Fail Diag, Panic> Type
atype p =
  let t = bump p
  if is_kind Upper t then TName (tok_text t) Nil (tok_pos t)
  else if is_kind Lower t then TVarT (tok_text t) (tok_pos t)
  else if is_sym "(" t then
    let a = type_ p
    let _ = expect p ")"
    a
  else fail (Diag (tok_line t) (tok_col t) "expected a type")

-- Bodies and statements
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
  if is_kind Upper t then PCon (tok_text t) (many_lower p) pos
  else if is_kind IntLit t then PInt (tok_text t) pos
  else if tok_text t == "_" then PWild pos
  else if is_kind Lower t then PVar (tok_text t) pos
  else fail (Diag (tok_line t) (tok_col t) "expected a pattern")

-- Expressions: inline forms and precedence climbing
expr : P h -> <Heap h, Fail Diag, Panic> Expr
expr p =
  let t = peek p
  if is_sym "fn" t then
    let _ = bump p
    let xs = param_list p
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

-- (precedence, right-associative, non-associative); 0 for a token that is not a binary operator
fixity : Tok -> (Int, Bool, Bool)
fixity t =
  match t with
    | Tok Sym s _ _ ->
      if s == "||" then (2, True, False)
      else if s == "&&" then (3, True, False)
      else if s == "==" || s == "!=" || s == "<" || s == "<=" || s == ">" || s == ">=" then (4, False, True)
      else if s == "++" then (5, True, False)
      else if s == "+" || s == "-" then (6, False, False)
      else if s == "*" || s == "/" || s == "%" then (7, False, False)
      else (0, False, False)
    | _ -> (0, False, False)

binary : P h -> Int -> <Heap h, Fail Diag, Panic> Expr
binary p min = climb p (app p) min

climb : P h -> Expr -> Int -> <Heap h, Fail Diag, Panic> Expr
climb p lhs min =
  let t = peek p
  let (prec, right, nonassoc) = fixity t
  if prec < min || prec == 0 then lhs
  else
    let _ = bump p
    let rhs = binary p (if right then prec else prec + 1)
    let e = EOp (tok_text t) lhs rhs (tok_pos t)
    if nonassoc && (fixity (peek p)).0 == prec then err p "parentheses around a comparison"
    else climb p e min

app : P h -> <Heap h, Fail Diag, Panic> Expr
app p = args p (atom p)

args : P h -> Expr -> <Heap h, Fail Diag, Panic> Expr
args p f =
  if starts_atom (peek p) then
    let x = atom p
    args p (EApp f x)
  else f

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
  else fail (Diag (tok_line t) (tok_col t) "expected an expression")
