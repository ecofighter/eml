import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

sumL : List (Ref h Int) -> <Heap h, Panic> Int
sumL l = match l with | [] -> 0 | r :: t -> get r + sumL t

top : Int -> <Panic> Int
top n =
  let none = None
  match none with
    | Some r -> sumL [r]
    | None -> n
main : Unit -> <IO, Panic> Unit
main () = println (show (top 3))
