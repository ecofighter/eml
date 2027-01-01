import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

data Hook h <e> = | Hook (Unit -> <Heap h | e> Int)

fire : Hook h <e> -> <Heap h | e> Int
fire (Hook f) = f ()

main : Unit -> <IO, Panic> Unit
main () =
  let New own = Arena.new ()
  println (show (finish own (fn rg ->
    let a = ref rg 1
    let hk = Hook (fn () -> get a)
    let hs = [hk, Hook (fn () -> 4)]
    fire hk + (match hs with
      | [] -> 0
      | x :: _ -> fire x))))
