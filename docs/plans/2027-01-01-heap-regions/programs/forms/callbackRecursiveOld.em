import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

readBoth : Ref h Int -> Ref k Int -> Unit -> <Heap h, Heap k, Panic> Int
readBoth r s () = get r + get s

repeat : Int -> (Unit -> <Heap x, Heap y, Panic> Int) -> <Heap x, Heap y, Panic> Int
repeat n f = if n == 0 then 0 else f () + repeat (n - 1) f

top : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
top r s = repeat 3 (readBoth r s)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ra -> finish b (fn rb -> top (ref ra 5) (ref rb 20)))))
