import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

effect Ask a where
  ask : Unit -> a

serve : (Unit -> <Ask (Option (Ref x Int)), Heap x, Panic> Int) -> <Heap x, Panic> Int
serve f = handle f () with
  | fn ask () -> None

top : Ref h Int -> <Heap h, Panic> Int
top r =
  let x : Unit -> <Ask (Option (Ref h Int)), Heap h, Panic> Int = fn () -> match ask () with
    | None -> get r
    | Some _ -> 0
  serve x

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
