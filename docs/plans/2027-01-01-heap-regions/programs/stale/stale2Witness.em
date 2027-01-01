import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

same : List (Unit -> <e> Int) -> (Unit -> <e> Int) -> List (Unit -> <e> Int)
same xs f = f :: xs

hold : Ref x Int -> (Unit -> <Heap x | e> Int) -> (Unit -> <Heap x | e> Int)
hold _ f = f

run : Region x -> (Unit -> <Heap x | e> Int) -> <Heap x | e> Int
run _ f = f ()

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  let (g, a) = within a (fn ra -> let r = ref ra 5 in hold r (fn () -> get r))
  Arena.close a
  println (show (finish b (fn rb -> let s = ref rb 9 in run rb g)))
