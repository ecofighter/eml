import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

data Held h <e> = | Held (Option (Ref h Int)) (Unit -> <Heap h | e> Int)

lift : (Unit -> <Heap x | e> Int) -> Held x <e>
lift f = Held None f

force : Held x <e> -> <Heap x | e> Int
force (Held _ f) = f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = force (lift (fn () -> get r))

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra -> top (ref ra 5))))
