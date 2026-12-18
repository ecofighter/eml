-- `Resolve`のテスト。誤りは診断の文で比べ、解決した関数は局所を`#k`と書いた1行の文で比べる
import std.Test
import std.Array
import std.List
import std.String
import Syntax (Diag(..), Item)
import Core (Ty(..), RPat(..), RExpr(..), RDecl(..))
import Lex (lex)
import Layout (layout)
import Parse (parse)
import Resolve (resolve)

show_diag : Diag -> <Panic> String
show_diag d =
  match d with
    | Diag l c m -> show l ++ ":" ++ show (c + 1) ++ ": error: " ++ m

front : String -> <Panic> Result Diag (Array Item)
front src =
  match lex src with
    | Err d -> Err d
    | Ok toks ->
      match layout toks with
        | Err d -> Err d
        | Ok laid -> parse laid

-- 引数のある`TCon`は、名前を前に置き、引数を後に並べて括弧で囲む。矢印も`(-> a b)`と書く
ty : Ty -> <Panic> String
ty t =
  match t with
    | TVar k -> "#" ++ show k
    | TCon n Nil -> n
    | TCon n args -> "(" ++ String.join " " (n :: List.map ty args) ++ ")"

pat : RPat -> <Panic> String
pat p =
  match p with
    | RPCon t fields _ -> "[" ++ String.join " " (ty t :: List.map ty fields) ++ "]"
    | RPIs t _ -> ty t

rexpr : RExpr -> <Panic> String
rexpr e =
  match e with
    | RVal t _ -> ty t
    | RApp f x _ -> "(" ++ rexpr f ++ " " ++ rexpr x ++ ")"
    | RLam t b -> "(fn " ++ ty t ++ " -> " ++ rexpr b ++ ")"
    | RIf c a b _ -> "(if " ++ rexpr c ++ " " ++ rexpr a ++ " " ++ rexpr b ++ ")"
    | RMatch s arms _ -> "(match " ++ rexpr s ++ String.join "" (List.map (fn (p, b) -> " | " ++ pat p ++ " -> " ++ rexpr b) arms) ++ ")"
    | RLet t v b -> "(let " ++ ty t ++ " = " ++ rexpr v ++ " in " ++ rexpr b ++ ")"

decl : RDecl -> <Panic> String
decl d =
  match d with
    | RDecl name sig tys body n _ -> name ++ " : " ++ ty sig ++ " | " ++ String.join " " (List.map ty tys) ++ " | " ++ show n ++ " | " ++ rexpr body

resolved : String -> <Panic> List String
resolved src =
  match front src with
    | Err d -> ["front " ++ show_diag d]
    | Ok items ->
      match resolve items with
        | Err ds -> List.map show_diag ds
        | Ok decls -> List.map decl (Array.to_list decls)

-- 3つのコンストラクタの型の値に腕を当てる。`match`は8行目の列2にある
cover : String -> <Panic> List String
cover arms =
  match front ("data C =\n  | R\n  | G\n  | B\n\nf : C -> Int\nf x =\n  match x with\n" ++ arms) with
    | Err d -> ["front " ++ show_diag d]
    | Ok items ->
      match resolve items with
        | Err ds -> List.map show_diag ds
        | Ok _ -> Nil

main : Unit -> <IO, Panic> Unit
main () =
  Test.run
    [ Test.test "every message in source order" (fn () ->
        String.join "\n" (resolved r#"data T a =
  | A a a
  | B (T a a) U

data T =
  | A

data Int =
  | True

show : Int -> Int
show x x =
  x

f : Int -> Q
f _ _ =
  match C with
    | B x -> y
    | A x x -> fn a a -> z

g : Int -> Int
g n =
  match n with
    | 1 -> 2

data V a a =
  | V b
"#) |> Test.check_text "diagnostics" r#"3:8: error: type `T` takes 1 arguments
3:15: error: unknown type `U`
5:1: error: duplicate definition of `T`
6:5: error: duplicate definition of `A`
8:1: error: duplicate definition of `Int`
9:5: error: duplicate definition of `True`
11:1: error: duplicate definition of `show`
11:1: error: duplicate parameter `x`
15:12: error: unknown type `Q`
17:9: error: unknown constructor `C`
18:7: error: constructor `B` takes 2 arguments
18:14: error: unbound variable `y`
19:7: error: duplicate parameter `x`
19:16: error: duplicate parameter `a`
19:26: error: unbound variable `z`
23:3: error: match does not cover every value
26:1: error: duplicate parameter `a`
27:7: error: unknown type `b`"#)
    , Test.test "globals and builtins" (fn () ->
        resolved r#"main : Unit -> <IO, Panic> Unit
main () =
  println (later True)

later : Bool -> String
later b =
  if b then "y" else "n"
"# |> Test.check_eq "decls"
          [ "main : (-> Unit Unit) | Unit | 0 | ((-> String Unit) ((-> Bool String) Bool))"
          , "later : (-> Bool String) | #0 | 1 | (if #0 String String)"
          ])
    , Test.test "parameters that bind nothing" (fn () ->
        resolved r#"f : Unit -> a -> b -> Int
f () _ _ =
  let g = fn () () _ _ -> 1
  g () () 1 2
"# |> Test.check_eq "decls"
          ["f : (-> Unit (-> a (-> b Int))) | Unit #0 #1 | 5 | (let #4 = (fn Unit -> (fn Unit -> (fn #2 -> (fn #3 -> Int)))) in ((((#4 Unit) Unit) Int) Int))"])
    , Test.test "locals hide names" (fn () ->
        resolved r#"data Box a =
  | Box a

h : Int -> Box Int -> Int
h x b =
  let x = x + 1
  match b with
    | Box x -> (fn x -> x) x

k : Int -> Int
k show =
  show
"# |> Test.check_eq "decls"
          [ "h : (-> Int (-> (Box Int) Int)) | #0 #1 | 5 | (let #2 = (((-> Int (-> Int Int)) #0) Int) in (match #1 | [(-> a (Box a)) #3] -> ((fn #4 -> #4) #3)))"
          , "k : (-> Int Int) | #0 | 1 | #0"
          ])
    , Test.test "exhaustiveness" (fn () ->
        Test.check_eq "every constructor" Nil (cover "    | R -> 1\n    | B -> 2\n    | G -> 3\n")
        Test.check_eq "missing constructor" ["8:3: error: match does not cover every value"] (cover "    | R -> 1\n    | B -> 2\n")
        Test.check_eq "wildcard" Nil (cover "    | R -> 1\n    | _ -> 2\n")
        Test.check_eq "variable" Nil (cover "    | y -> 1\n")
        Test.check_eq "integers" ["8:3: error: match does not cover every value"] (cover "    | 1 -> 1\n    | 2 -> 2\n")
        Test.check_eq "integers and a variable" Nil (cover "    | 1 -> 1\n    | y -> y\n")
        Test.check_eq "booleans" Nil (cover "    | R -> 1\n    | _ ->\n      match True with\n        | False -> 1\n        | True -> 2\n")
        Test.check_eq "unknown constructor" ["9:7: error: unknown constructor `Z`"] (cover "    | Z -> 1\n"))
    ]
