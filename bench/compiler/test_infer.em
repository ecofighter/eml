-- 推論と解く側のテスト。どの場合もコンパイラ全体に通し、受けたら`ok`、断ったら診断の文を比べる。2つの解く側は同じ算法なので、
-- effの組み立ても同じ結果を返さなければならない
import Std.Test
import Std.List
import Syntax (Diag)
import Driver (Out(..), compile, compile_with, show_diag)
import SolveEff

result : String -> <Test.Check, Panic> List String
result src =
  let base = outcome (compile src)
  outcome (compile_with SolveEff.solve src) |> Test.check_eq "eff" base
  base

outcome : Result (List Diag) Out -> <Panic> List String
outcome r =
  match r with
    | Ok (Out _ items _) -> ["ok " ++ show items]
    | Err ds -> List.map show_diag ds

main : Unit -> <IO, Panic> Unit
main () =
  Test.run
    [ Test.test "instantiation at two types" (fn () ->
        result r#"idf : a -> <Panic> a
idf x =
  x

both : Unit -> <Panic> String
both () =
  let n = idf 1
  idf "s" ++ show n
"# |> Test.check_eq "result" ["ok 2"])
    , Test.test "constructors with type arguments" (fn () ->
        result r#"data L a =
  | N
  | C a (L a)

len : L a -> <Panic> Int
len xs =
  match xs with
    | N -> 0
    | C _ rest -> 1 + len rest

two : Unit -> <Panic> Int
two () =
  len (C "a" N) + len (C True (C False N))
"# |> Test.check_eq "result" ["ok 3"])
    , Test.test "functions that take functions" (fn () ->
        result r#"twice : (a -> <Panic> a) -> a -> <Panic> a
twice f x =
  f (f x)

four : Unit -> <Panic> Int
four () =
  twice (fn x -> x * 2) 1 + twice (twice (fn y -> y)) 0
"# |> Test.check_eq "result" ["ok 2"])
    , Test.test "matches on integers, booleans and variables" (fn () ->
        result r#"f : Int -> Bool -> <Panic> String
f n b =
  match n with
    | 0 ->
      match b with
        | True -> "t"
        | False -> "f"
    | k -> show k
"# |> Test.check_eq "result" ["ok 1"])
    , Test.test "mismatches, one per function in source order" (fn () ->
        result r#"data L a =
  | N
  | C a (L a)

f : Int -> <Panic> Int
f x =
  if x then 1 else 2

g : Int -> <Panic> String
g x =
  let y = show "s"
  show x ++ show "t"

h : L Int -> <Panic> Int
h xs =
  match xs with
    | True -> 1
    | _ -> 2

k : Int -> <Panic> Int
k x =
  if x == 1 then "a" else x

m : Int -> <Panic> L String
m x =
  C x N

n : Int -> <Panic> Int
n x =
  show
"# |> Test.check_eq "diagnostics"
          [ "7:3: error: type mismatch: expected `Bool`, found `Int`"
          , "11:16: error: type mismatch: expected `Int`, found `String`"
          , "17:7: error: type mismatch: expected `L Int`, found `Bool`"
          , "22:3: error: type mismatch: expected `String`, found `Int`"
          , "24:1: error: type mismatch: expected `L String`, found `L Int`"
          , "28:1: error: type mismatch: expected `Int`, found `Int -> String`"
          ])
    , Test.test "applying a value that is not a function" (fn () ->
        result r#"f : a -> <Panic> a
f x =
  x x
"# |> Test.check_eq "diagnostics" ["3:5: error: type mismatch: expected `_ -> _`, found `a`"])
    , Test.test "infinite type" (fn () ->
        result r#"f : Int -> <Panic> Int
f n =
  let g = fn x -> x x
  n
"# |> Test.check_eq "diagnostics" ["3:21: error: infinite type"])
    , Test.test "rigid type variables" (fn () ->
        result r#"f : a -> <Panic> a
f x =
  x + 1

g : a -> b -> <Panic> a
g x y =
  y
"# |> Test.check_eq "diagnostics"
          [ "3:5: error: type mismatch: expected `Int`, found `a`"
          , "5:1: error: type mismatch: expected `a`, found `b`"
          ])
    , Test.test "a local used at two types" (fn () ->
        result r#"f : Unit -> <Panic> Int
f () =
  let k = fn y -> y
  let a = k 1
  k "s"
"# |> Test.check_eq "diagnostics" ["5:5: error: type mismatch: expected `Int`, found `String`"])
    ]
