-- `Lex`のテスト。tokenを`<種類> <文字> <行>:<列>`の1行にして比べる。列は`Tok`のとおり0から数える
import Std.Test
import Std.Array
import Std.List
import Syntax (Tok(..), Diag(..), kind_name)
import Lex (lex)

show_tok : Tok -> String
show_tok t =
  match t with
    | Tok k s l c -> kind_name k ++ " " ++ s ++ " " ++ show l ++ ":" ++ show c

-- 診断は、コンパイラが書く形 (列に1を足す) にする
show_diag : Diag -> <Panic> String
show_diag d =
  match d with
    | Diag l c m -> show l ++ ":" ++ show (c + 1) ++ ": error: " ++ m

tokens : String -> <Panic> List String
tokens src =
  match lex src with
    | Ok toks -> List.map show_tok (Array.to_list toks)
    | Err d -> ["error " ++ show_diag d]

show_text : Tok -> String
show_text t =
  match t with
    | Tok k s _ _ -> kind_name k ++ " " ++ s

-- 位置を除いて、種類と文字だけを比べる
texts : String -> <Panic> List String
texts src =
  match lex src with
    | Ok toks -> List.map show_text (Array.to_list toks)
    | Err d -> ["error " ++ show_diag d]

main : Unit -> <IO, Panic> Unit
main () =
  Test.run
    [ Test.test "kinds and positions" (fn () ->
        tokens r#"f : Int -> Int
f x = x + 12
"# |> Test.check_eq "two lines"
          [ "lower f 1:0", "sym : 1:2", "upper Int 1:4", "sym -> 1:8", "upper Int 1:11"
          , "lower f 2:0", "lower x 2:2", "sym = 2:4", "lower x 2:6", "sym + 2:8", "int 12 2:10"
          , "EOF  3:0"
          ])
    , Test.test "end without a newline" (fn () ->
        tokens "  x" |> Test.check_eq "end" ["lower x 1:2", "EOF  1:3"])
    , Test.test "empty" (fn () -> tokens "" |> Test.check_eq "end" ["EOF  1:0"])
    , Test.test "keywords and identifiers" (fn () ->
        texts "data let if then else match with fn datum x' _y _ Foo' True"
          |> Test.check_eq "words"
            [ "kw data", "kw let", "kw if", "kw then", "kw else", "kw match", "kw with", "kw fn"
            , "lower datum", "lower x'", "lower _y", "lower _", "upper Foo'", "upper True", "EOF "
            ])
    , Test.test "integers stop at a letter" (fn () ->
        texts "12ab 007" |> Test.check_eq "ints" ["int 12", "lower ab", "int 007", "EOF "])
    , Test.test "longest operator" (fn () ->
        texts "-> == <> <= >> a-b x||y <A>> -><"
          |> Test.check_eq "operators"
            [ "sym ->", "sym ==", "sym <>", "sym <=", "sym >>", "lower a", "sym -", "lower b"
            , "lower x", "sym ||", "lower y", "sym <", "upper A", "sym >>", "sym -><", "EOF "
            ])
    , Test.test "brackets and commas" (fn () ->
        texts "(a,b)()" |> Test.check_eq "brackets"
          ["sym (", "lower a", "sym ,", "lower b", "sym )", "sym (", "sym )", "EOF "])
    , Test.test "comments" (fn () ->
        tokens r#"x -- a note
-- a whole line
  y--z
"# |> Test.check_eq "comments" ["lower x 1:0", "lower y 3:2", "EOF  4:0"])
    , Test.test "escapes" (fn () ->
        tokens r#"s = "a\nb\t\\\"" t"#
          |> Test.check_eq "string" ["lower s 1:0", "sym = 1:2", r#"str "a\nb\t\\\"" 1:4"#, "lower t 1:17", "EOF  1:18"])
    , Test.test "errors" (fn () ->
        Test.check_eq "newline in a string" ["error 2:7: error: unterminated string"] (tokens r#"x
  y = "ab
""#)
        Test.check_eq "end in a string" ["error 1:1: error: unterminated string"] (tokens r#""ab\""#)
        Test.check_eq "brace escape" ["error 1:3: error: unsupported escape"] (tokens r#"x "\{y}""#)
        Test.check_eq "other escape" ["error 1:1: error: unsupported escape"] (tokens r#""\r""#)
        Test.check_eq "unknown character" ["error 1:3: error: unexpected character"] (tokens "a {b}")
        Test.check_eq "tab" ["error 2:1: error: unexpected character"] (tokens "a\n\tb"))
    ]
