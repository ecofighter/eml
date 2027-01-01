import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

skip : (Unit -> <e> a) -> <Heap h | e> a
skip f = f ()

readBoth : Ref h Int -> Ref k Int -> Unit -> <Heap h, Heap k, Panic> Int
readBoth r s () = get r + skip (fn () -> get s)

top : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
top r s = readBoth r s ()

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ra -> finish b (fn rb -> top (ref ra 5) (ref rb 20)))))
