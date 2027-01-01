import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

data Conf h = | Conf { trace : Option (Ref h Int), onDone : Unit -> <Heap h, Panic> Int }

finishUp : Conf h -> <Heap h, Panic> Int
finishUp c = match c.trace with
  | Some t -> get t + (c.onDone) ()
  | None -> (c.onDone) ()

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  let conf : Conf h = Conf { trace = None, onDone = fn () -> get r }
  finishUp conf

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra -> top (ref ra 5))))
