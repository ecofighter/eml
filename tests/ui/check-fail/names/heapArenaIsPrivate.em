-- E1001: 領域を作る行と手放す行は`std.Arena`の外から見えない
import std.Arena

main : Unit -> <IO> Unit
main () =
  let a = Arena.arena_new ()
  Arena.arena_close a
  println "x"
