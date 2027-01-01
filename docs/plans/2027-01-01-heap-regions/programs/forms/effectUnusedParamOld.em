import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

effect Ping h where
  ping : Unit -> Int

serve : Ref h Int -> (Unit -> <Ping h, Heap h, Panic> Int) -> <Heap h, Panic> Int
serve r f = handle f () with
  | fn ping () -> get r

top : Ref h Int -> <Heap h, Panic> Int
top r = serve r (fn () -> ping () + get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
