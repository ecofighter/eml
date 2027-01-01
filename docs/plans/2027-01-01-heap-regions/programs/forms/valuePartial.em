import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

after : Option (Ref x Int) -> Int -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
after first n f = match first with
  | Some c -> get c + n + f ()
  | None -> n + f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  let x : Option (Ref h Int) = None
  let go = after x 3
  go (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
