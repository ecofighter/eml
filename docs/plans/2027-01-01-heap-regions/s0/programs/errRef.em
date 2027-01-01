import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

data Box = Box (Option Bogus)

mk : Unit -> Box
mk () = Box None

f : Bogus -> Int
f x = 1

g : Option Bogus -> Int
g o = match o with
  | None -> 2
  | Some b -> f b

main : Unit -> <IO, Panic> Unit
main () = match mk () with
  | Box o -> println (show (g o))
