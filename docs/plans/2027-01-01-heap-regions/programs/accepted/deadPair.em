import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

getP : (Ref h Int, Int) -> <Heap h, Panic> Int
getP p = match p with | (r, k) -> get r + k

top : Int -> <Panic> Int
top n =
  let none = None
  match none with
    | Some r -> getP (r, n)
    | None -> n
main : Unit -> <IO, Panic> Unit
main () = println (show (top 3))
