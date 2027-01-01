import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

first : (Unit -> <e> Int) -> (Unit -> <e> Int) -> (Unit -> <e> Int)
first f g = fn () -> 1

toss : (Unit -> <e> Int) -> List (Unit -> <e> Int) -> List (Unit -> <e> Int)
toss f xs = f :: xs

main : Unit -> <IO, Panic> Unit
main () =
  let New b = Arena.new ()
  println (show (finish b (fn rb ->
    let New a = Arena.new ()
    let fs = finish a (fn ra -> let r = ref ra 5 in toss (fn () -> get r) [])
    match fs with
      | f :: _ -> f ()
      | [] -> 0)))
