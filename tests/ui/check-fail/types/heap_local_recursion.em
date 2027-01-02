-- E2024: 地点を囲むローカルの再帰関数は、前の回の領域のセル`prev`を次の回へ渡す。再帰はどの回も同じ地点の`h1`に入る
import std.Arena (NewArena (..), finish, ref, get)

main : Unit -> <IO, Panic> Unit
main () =
  let go n prev = (let New own = Arena.new () in finish own (fn rg ->
    let r = ref rg n
    if n == 0 then get prev else go (n - 1) r))
  println "x"
