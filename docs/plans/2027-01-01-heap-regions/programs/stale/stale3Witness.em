import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

first : Ref x Int -> (Unit -> <Heap x | e> Int) -> (Unit -> <Heap x | e> Int) -> (Unit -> <e> Int)
first _ f g = fn () -> 1

toss : Ref x Int -> (Unit -> <Heap x> Int) -> List (Unit -> <Heap x> Int) -> List (Unit -> <Heap x> Int)
toss _ f xs = f :: xs

main : Unit -> <IO, Panic> Unit
main () =
  let New b = Arena.new ()
  println (show (finish b (fn rb ->
    let New a = Arena.new ()
    let fs = finish a (fn ra -> let r = ref ra 5 in toss r (fn () -> get r) [])
    match fs with
      | f :: _ -> f ()
      | [] -> 0)))
