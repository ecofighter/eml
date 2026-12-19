-- コンパイラ全体のテスト。正規の形の見本は印刷しても同じ文に戻り、出力の数が決めた値になる。誤りは診断の文で比べる。
-- effの組み立ては解く側だけが違い、parの組み立ては塊ごとに子で走らせるだけなので、どの場合も基と同じ出力を返さなければならない。
-- parの塊は1つか5つの項目と小さくし、見本の大きさでもforkが起きるようにする
import std.Test
import std.List
import Syntax (Diag)
import Driver (Out(..), compile, compile_with, show_diag, summary)
import SolveEff
import DriverPar (compile_par_chunked)

-- どの構文とエスケープも含む正規の形の見本。raw文字列は最後の改行も持つ
sample : String
sample = r#"data Tree a =
  | Leaf
  | Node (Tree a) a (Tree a)

data Op =
  | Op String (Int -> <Panic> Int)

data Color =
  | Red
  | Green
  | Blue

insert : Int -> Tree Int -> <Panic> Tree Int
insert x t =
  match t with
    | Leaf -> Node Leaf x Leaf
    | Node l v r ->
      if x < v then
        let l2 = insert x l
        Node l2 v r
      else
        if x > v then Node l v (insert x r) else t

total : Tree Int -> <Panic> Int
total t =
  match t with
    | Leaf -> 0
    | Node l v r -> total l + v * 2 - total r / 3 % 5

name : Color -> <Panic> String
name c =
  match c with
    | Red -> "red\n"
    | Green -> "gr\teen"
    | _ -> "\"blue\\"

digit : Int -> <Panic> String
digit n =
  match n with
    | 0 -> "zero"
    | k -> show k

twice : (a -> <Panic> a) -> a -> <Panic> a
twice f x =
  f (f x)

first : Int -> Int -> <> Int
first x _ =
  x

run : Op -> Int -> <Panic> Int
run o n =
  match o with
    | Op _ f -> f (first n 0)

pick : Bool -> Int -> Int -> <Panic> Bool
pick b x y =
  b && x <= y || x >= y && x != y || x == 0

build : Unit -> <Panic> Tree Int
build () =
  let add = fn x t -> insert x t
  let t = add 5 (add 3 Leaf)
  twice (insert 7) t

describe : Int -> Color -> <Panic> String
describe _ c =
  let s =
    match c with
      | Red -> if pick True 1 2 then name c else digit 0
      | _ -> name c
  s ++ (fn x -> x) "!" ++ digit (total (build ()) + run (Op "inc" (fn x -> x + 1)) 2)

main : Unit -> <IO, Panic> Unit
main () =
  println (describe 0 Blue ++ name Red)
"#

diagnostics : String -> <Test.Check, Panic> List String
diagnostics src =
  let base = shown (compile src)
  shown (compile_with SolveEff.solve src) |> Test.check_eq "eff" base
  shown (compile_par_chunked 1 src) |> Test.check_eq "par" base
  base

-- 塊の大きさ`size`のparの組み立てが、基の印刷した文と要約の行を返すこと
agrees : Int -> String -> String -> <Test.Check, Panic> Unit
agrees size text line =
  match compile_par_chunked size sample with
    | Err ds -> Test.failed "par \{show size} compile" (List.map show_diag ds)
    | Ok out ->
      match out with
        | Out ptext _ _ ->
          Test.check_text "par \{show size} printed" text ptext
          Test.check_eq "par \{show size} summary" line (summary out)

shown : Result (List Diag) Out -> <Panic> List String
shown r =
  match r with
    | Ok _ -> ["ok"]
    | Err ds -> List.map show_diag ds

main : Unit -> <IO, Panic> Unit
main () =
  Test.run
    [ Test.test "the sample round trips" (fn () ->
        match compile sample with
          | Err ds -> Test.failed "compile" (List.map show_diag ds)
          | Ok (Out text items tvars) ->
            Test.check_text "printed" sample text
            Test.check_eq "summary" "ok items=14 lines=76 bytes=1496 tvars=239" (summary (Out text items tvars))
            match compile_with SolveEff.solve sample with
              | Err ds -> Test.failed "eff compile" (List.map show_diag ds)
              | Ok (Out etext eitems etvars) ->
                Test.check_text "eff printed" text etext
                Test.check_eq "eff summary" (summary (Out text items tvars)) (summary (Out etext eitems etvars))
            List.each (fn size -> agrees size text (summary (Out text items tvars))) [1, 5])
    , Test.test "an empty program" (fn () ->
        match (compile "", compile_par_chunked 1 "") with
          | (Ok base, Ok out) -> Test.check_eq "par summary" (summary base) (summary out)
          | _ -> Test.failed "compile" [])
    , Test.test "diagnostics" (fn () ->
        -- 字句、レイアウトと構文解析 (2つ)、名前の解決、推論で断るプログラム
        List.map diagnostics
          [ r#"f : Int -> <Panic> String
f x =
  "a\q"
"#
          , r#"f : Int -> <Panic> Int
f x =
  (x
"#
          , r#"f : Int -> <Panic> Int
f x =
  x +
"#
          , r#"f : Int -> <Panic> Int
f x =
  y

g : T -> <Panic> Int
g x =
  1
"#
          , r#"f : Int -> <Panic> Int
f x =
  "a"

g : Int -> <Panic> Int
g x =
  x

h : Int -> <Panic> Bool
h x =
  x
"#
          ]
          |> Test.check_eq "per program"
            [ ["3:3: error: unsupported escape"]
            , ["4:1: error: expected `)`"]
            , ["4:1: error: expected an expression"]
            , ["3:3: error: unbound variable `y`", "5:5: error: unknown type `T`"]
            , ["1:1: error: type mismatch: expected `Int`, found `String`", "9:1: error: type mismatch: expected `Bool`, found `Int`"]
            ])
    ]
