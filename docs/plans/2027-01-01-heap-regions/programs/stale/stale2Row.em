import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

same : List (Unit -> <e> Int) -> (Unit -> <e> Int) -> List (Unit -> <e> Int)
same xs f = f :: xs

hold : (Unit -> <e> Int) -> (Unit -> <e> Int)
hold f = f

run : (Unit -> <e> Int) -> <e> Int
run f = f ()

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  let (g, a) = within a (fn ra -> let r = ref ra 5 in hold (fn () -> get r))
  Arena.close a
  println (show (finish b (fn rb -> let s = ref rb 9 in run g)))
