import std.Arena (NewArena (..), Arena, Region, Ref, Heap, within, finish, close, ref, get, set)

keep : (Unit -> <Panic | e> Int) -> (Unit -> <Panic | e> Int)
keep f = f

main : Unit -> <IO, Panic> Unit
main () =
  let go prev n =
    let New a = Arena.new ()
    let (old, next) = finish a (fn rg ->
      let r = ref rg (n * 1111)
      let old = prev ()
      (old, keep (fn () -> get r)))
    if n == 0 then old else go next (n - 1) + old
  println (show (go (keep (fn () -> 0)) 3))
