import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

after : Option (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
after o f = match o with
  | None -> f ()
  | Some c -> get c + f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  let x : Option (Ref h Int) = None
  use after x
  get r

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
