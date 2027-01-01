import std.Par (par)
import std.Arena (NewArena (..), finish, ref, get)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn rg ->
    let c = ref rg 4
    let v = get c
    let (x, y) = par (fn () -> v + 1) (fn () -> v + 2)
    x + y)))
