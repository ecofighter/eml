-- 領域を隠す値を開かずに使う。開き方をhelpで示す
import std.Arena as Arena

unopened : Unit -> Int
unopened () =
  let a = Arena.new ()
  Arena.finish a (fn _ -> 1)

main : Unit -> Unit
main () = ()
