import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get)

data Id h = Id (Region h) Int

f : Ref h Int -> Id h -> <Heap h, Panic> Int
f r (Id _ n) = get r + n

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn rg -> f (ref rg 2) (Id rg 3))))
