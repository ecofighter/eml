import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

readBoth : Ref h Int -> Ref k Int -> Unit -> <Heap h, Heap k, Panic> Int
readBoth r s () = get r + get s

data Job h k = | Job (Unit -> <Heap h, Heap k, Panic> Int)

fire : Job h k -> <Heap h, Heap k, Panic> Int
fire (Job f) = f ()

top : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
top r s = 
  let job : Job h k = Job (readBoth r s)
  fire job

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ra -> finish b (fn rb -> top (ref ra 5) (ref rb 20)))))
