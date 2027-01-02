-- E2024: セルの上の部分適用`set r`も、`Heap h1`を持つ関数として領域の外へ出る
import std.Arena (NewArena (..), finish, ref, set)

main : Unit -> <IO, Panic> Unit
main () =
  let put = (let New own = Arena.new () in finish own (fn rg ->
    let r = ref rg 1
    set r))
  println "x"
