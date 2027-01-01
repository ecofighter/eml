import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

data Act h <e> = | Act (Unit -> <Heap h | e> Int)

go : Act h <e> -> <Heap h | e> Int
go (Act f) = f ()

lift : (Unit -> <Heap x | e> Int) -> Act x <e>
lift f = Act f

top : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
top r s = let a = lift (fn () -> get r) in go a
main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ga -> finish b (fn gb ->
    let p = ref ga 1
    let q = ref gb 2
    top p q))))
