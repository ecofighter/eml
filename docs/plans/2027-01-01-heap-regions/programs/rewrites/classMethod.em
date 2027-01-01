import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

class Peek t where
  peek : t -> Ref h Int -> <Heap h> Int

instance Peek Int where
  peek _ r = get r

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn rg -> peek 0 (ref rg 7))))
