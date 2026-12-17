-- `Parse`と`Pretty`のテスト。ソースを字句、レイアウト、構文解析に通して正規の形に印刷し、文で比べる
import Std.Test
import Std.Array
import Syntax (Diag(..), Expr(..), Item(..))
import Lex (lex)
import Layout (layout)
import Parse (parse)
import Pretty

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

printed : String -> <Panic> String
printed src =
  match front src with
    | Ok xs -> Pretty.program xs
    | Err d -> show_diag d

-- 正規の文は印刷しても同じ文に戻る
same : String -> <Test.Check, Panic> Unit
same src = printed src |> Test.check_text "round trip" src

-- 式の木を括弧で書き、優先順位と結合を印刷の括弧の規則と別に確かめる
tree : Expr -> <Panic> String
tree e =
  match e with
    | EVar x _ -> x
    | EInt n _ -> n
    | EApp f x -> "(" ++ tree f ++ " " ++ tree x ++ ")"
    | EOp op l r _ -> "(" ++ op ++ " " ++ tree l ++ " " ++ tree r ++ ")"
    | _ -> "?"

-- `f : Int\nf =`の後の1行の本体を木にする
shape : String -> <Panic> String
shape e =
  match front ("f : Int\nf =\n  " ++ e ++ "\n") with
    | Ok xs ->
      match Array.get xs 0 with
        | Fun _ _ _ body _ -> tree body
        | _ -> "?"
    | Err d -> show_diag d

main : Unit -> <IO, Panic> Unit
main () =
  Test.run
    [ Test.test "data" (fn () ->
        same r#"data Tree a =
  | Leaf
  | Node (Tree a) a (Tree a)
  | Wrap (a -> Int) (Pair a b) c

data Unit1 =
  | U
"#)
    , Test.test "signatures and rows" (fn () ->
        same r#"map1 : (a -> <Panic> b) -> List a -> <Panic> List b
map1 f xs =
  xs

main : Unit -> <IO, Panic> Unit
main () =
  println "hi"

pure1 : Int -> <> Int
pure1 _ =
  0

nested : ((a -> b) -> c) -> Pair (List a) b -> d
nested g p =
  g
"#)
    , Test.test "blocks" (fn () ->
        same r#"go : Int -> String -> <Panic> Int
go n s =
  let a = n + 1
  let b =
    let c = a * 2
    c - 1
  let d =
    if a > b then
      let e = a
      e
    else
      b
  match d with
    | 0 -> a
    | Node l _ r ->
      match l with
        | _ -> r
    | x ->
      if x == 1 then
        let y = 2
        y
      else
        if s == "a\n\t\\\"" then 3 else 4
"#)
    , Test.test "expressions" (fn () ->
        same r#"exprs : Unit -> <Panic> Int
exprs () =
  let f = fn x y -> x + y
  let g = fn () -> if a then b else c
  let h = apply (fn x -> x) (if a then b else c) (k 1) () "s" Con
  let i = (fn x -> x) 1 + (if a then 1 else 2) * f (g x) y
  let j = a - (b - c) - d ++ (e ++ f) ++ g
  let k = (a < b) == (c <= d) || a && (b || c)
  let l = f a b (g c) - h (i j k)
  if fn x -> x then if a then b else c else fn y -> if y then 1 else 2
"#)
    , Test.test "canonical form" (fn () ->
        printed r#"f:Int->(Int)->Int
f x () = ((x)) + (1)  -- note
data T a =
    | A (a)
    | B (T a)
g : Int
g =
  if a
    then b
  else c
h : Int
h =
  match x with
    | A -> (fn y -> y)
    | B ->
      ((a - b) - c)
"# |> Test.check_text "printed" r#"f : Int -> Int -> Int
f x () =
  x + 1

data T a =
  | A a
  | B (T a)

g : Int
g =
  if a then b else c

h : Int
h =
  match x with
    | A -> fn y -> y
    | B -> a - b - c
"#)
    , Test.test "empty and part" (fn () ->
        Test.check_eq "empty" "" (printed "")
        match front "a : Int\na =\n  1\nb : Int\nb =\n  2\nc : Int\nc =\n  3\n" with
          | Ok xs ->
            Test.check_eq "middle" "b : Int\nb =\n  2\n\nc : Int\nc =\n  3" (Pretty.items xs 1 3)
            Test.check_eq "none" "" (Pretty.items xs 2 2)
          | Err d -> Test.failed "front" [show_diag d])
    , Test.test "precedence and associativity" (fn () ->
        Test.check_eq "left" "(- (- a b) c)" (shape "a - b - c")
        Test.check_eq "right" "(++ a (++ b c))" (shape "a ++ b ++ c")
        Test.check_eq "levels" "(+ (f x) (* (g y) z))" (shape "f x + g y * z")
        Test.check_eq "logic" "(|| a (&& b (== c d)))" (shape "a || b && c == d")
        Test.check_eq "parentheses" "(- a (- b c))" (shape "a - (b - c)"))
    , Test.test "errors" (fn () ->
        Test.check_eq "comparison chain" "3:9: error: expected parentheses around a comparison" (shape "a < b < c")
        Test.check_eq "row" "1:12: error: expected `>`" (printed "f : a -> <A>> b")
        -- 閉じないrowの後の行は、レイアウトが先に断る
        Test.check_eq "row before a line" "2:1: error: unclosed parenthesis" (printed "f : a -> <A>> b\nf x =\n  x\n")
        Test.check_eq "equation" "2:1: error: expected the equation of `f`" (printed "f : Int\ng =\n  1\n")
        Test.check_eq "missing =" "3:3: error: expected `=`" (printed "f : Int\nf x\n  1\n")
        Test.check_eq "lambda on the next line" "4:5: error: expected an expression on the same line" (printed "f : Int\nf =\n  fn x ->\n    x\n")
        Test.check_eq "lambda without parameters" "3:6: error: expected a parameter" (printed "f : Int\nf =\n  fn -> 1\n")
        Test.check_eq "pattern" "4:7: error: expected a pattern" (printed "f : Int\nf =\n  match x with\n    | (a) -> 1\n")
        Test.check_eq "type" "1:5: error: expected a type" (printed "f : -> Int\n"))
    ]
