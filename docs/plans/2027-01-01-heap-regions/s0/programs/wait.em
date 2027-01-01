import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

effect Ask a where
  ask : Unit -> a

split : Ref x Int -> (Unit -> <Ask (Unit -> <Heap x | e> Int)> Int) -> (Unit -> <Heap x | e> Int)
split r f = fn () -> get r

asks : Ref x Int -> (Unit -> <Heap x | e> Int) -> Unit -> <Ask (Unit -> <Heap x | e> Int)> Int
asks r q () = 3

top : Ref h Int -> Ref g Int -> <Heap h, Heap g, Panic> Int
top r s =
  let apply f =
    let g = split r (fn () -> f ())
    let k = fn () -> g ()
    let k2 = fn () -> k ()
    k2 ()
  apply (asks r (fn () -> get s))

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ra -> finish b (fn rb -> top (ref ra 5) (ref rb 6)))))
