import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

orElse : Option (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
orElse first f = match first with
  | Some r -> get r + f ()
  | None -> f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  let first : Option (Ref h Int) = None
  orElse first (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra ->
    let r = ref ra 5
    top r)))
