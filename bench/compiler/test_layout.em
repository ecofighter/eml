-- `Layout`のテスト。tokenを空白でつなぎ、`Open`を`{`、`Sep`を`;`、`Close`を`}`、`End`を`$`と短く書いて比べる
import Std.Test
import Std.Array
import Std.List
import Std.String
import Syntax (Kind(..), Tok(..), Diag(..))
import Lex (lex)
import Layout (layout)

short : Tok -> String
short t =
  match t with
    | Tok Open _ _ _ -> "{"
    | Tok Sep _ _ _ -> ";"
    | Tok Close _ _ _ -> "}"
    | Tok End _ _ _ -> "$"
    | Tok _ s _ _ -> s

show_diag : Diag -> <Panic> String
show_diag d =
  match d with
    | Diag l c m -> show l ++ ":" ++ show (c + 1) ++ ": error: " ++ m

laid : String -> <Panic> String
laid src =
  match lex src with
    | Err d -> "lex " ++ show_diag d
    | Ok toks ->
      match layout toks with
        | Ok out -> String.join " " (List.map short (Array.to_list out))
        | Err d -> show_diag d

main : Unit -> <IO, Panic> Unit
main () =
  Test.run
    [ Test.test "data" (fn () ->
        laid r#"data T a =
  | A a
  | B
"# |> Test.check_eq "constructors" "; data T a = { | A a ; | B } $")
    , Test.test "let and if" (fn () ->
        laid r#"f : Int -> Int
f x =
  let y = x
  if y then
    1
  else
    2
"# |> Test.check_eq "blocks" "; f : Int -> Int ; f x = { let y = x ; if y then { 1 } ; else { 2 } } $")
    , Test.test "match" (fn () ->
        laid r#"g x =
  match x with
    | A -> 1
    | B ->
      2
h = 0
"# |> Test.check_eq "arms" "; g x = { match x with { | A -> 1 ; | B -> { 2 } } } ; h = 0 $")
    , Test.test "continued line" (fn () ->
        laid r#"h x =
  x
    + 1
"# |> Test.check_eq "no separator" "; h x = { x + 1 } $")
    , Test.test "newline in parentheses" (fn () ->
        laid r#"k = f (a
  b) c
"# |> Test.check_eq "no separator" "; k = f ( a b ) c $")
    , Test.test "closing parenthesis and comma" (fn () ->
        laid r#"m = (fn x ->
    x, fn y ->
    y)
n = 1
"# |> Test.check_eq "inner blocks close" "; m = ( fn x -> { x } , fn y -> { y } ) ; n = 1 $")
    , Test.test "comma in a row" (fn () ->
        laid r#"p = (fn x ->
    x : a -> <IO, Panic> b)
"# |> Test.check_eq "the row keeps the block" "; p = ( fn x -> { x : a -> < IO , Panic > b } ) $")
    , Test.test "parenthesis ends a row" (fn () ->
        laid r#"q = (a -> <IO)
z = 1
"# |> Test.check_eq "row and parenthesis" "; q = ( a -> < IO ) ; z = 1 $")
    , Test.test "errors" (fn () ->
        Test.check_eq "indented block" "2:1: error: expected an indented block" (laid r#"f x =
y
"#)
        Test.check_eq "unclosed parenthesis" "2:1: error: unclosed parenthesis" (laid r#"f x = (a
g y = 1
"#))
    ]
