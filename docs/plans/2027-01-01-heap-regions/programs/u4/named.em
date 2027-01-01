import std.Arena (NewArena (..), Region, Heap, finish, ref, get)

count : Region h -> <Heap h, Panic> Int
count rg = get (ref rg 1) + 1

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a count + (finish) b count))
