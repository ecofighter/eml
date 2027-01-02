-- 通るテストだけの列。`Test.run`は戻るので、検査モードの終わりの確かめがこのファイルにかかる
import std.Test
import std.Arena (NewArena (..), finish, ref, get, set)

render : List Int -> String
render xs = match xs with
  | Nil -> ""
  | x :: rest -> "let x" ++ show x ++ " = " ++ show x ++ "\n" ++ render rest

-- 閉じたrowのトップレベルの本体はそのまま渡せる
closed_body : Unit -> <Test.Check, Panic> Unit
closed_body () = Test.check "two" (1 + 1 == 2)

open_body : Unit -> <Test.Check | e> Unit
open_body () = [1, 2, 3] |> Test.check_eq "pipe" [1, 2, 3]

main : Unit -> <IO, Panic> Unit
main () =
  Test.run
    [ Test.test "check" (fn () -> Test.check "true" True)
    , Test.test "check_eq" (fn () ->
        Test.check_eq "ints" 3 (1 + 2)
        Test.check_eq "strings" "ab" ("a" ++ "b"))
    , Test.test "check_text" (fn () ->
        Test.check_text "render" """
          let x1 = 1
          let x2 = 2

          """ (render [1, 2]))
    , Test.test "finish" (fn () ->
        let New own = Arena.new ()
        let n = finish own (fn rg ->
          let r = ref rg 1
          set r (get r + 41)
          Test.check "inside" (get r == 42)
          get r)
        Test.check_eq "after" 42 n)
    , Test.test "closed" closed_body
    , Test.test "open" open_body
    , Test.test "prints" (fn () -> println "a line from a body")
    ]
