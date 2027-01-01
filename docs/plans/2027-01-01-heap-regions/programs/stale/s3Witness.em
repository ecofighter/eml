import std.Arena (NewArena (..), Arena, Region, Ref, Heap, within, finish, close, ref, get, set)

keep : Ref x Int -> (Unit -> <Heap x, Panic | e> Int) -> (Unit -> <Heap x, Panic | e> Int)
keep _ f = f

main : Unit -> <IO, Panic> Unit
main () =
  let go prev n =
    let New a = Arena.new ()
    let (old, next) = finish a (fn rg ->
      let r = ref rg (n * 1111)
      let old = prev ()
      (old, keep r (fn () -> get r)))
    if n == 0 then old else go next (n - 1) + old
  println (show (go (fn () -> 0) 3))
