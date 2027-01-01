import std.Arena (NewArena (..), Arena, Region, Ref, Heap, within, finish, close, ref, get, set)

-- the path after `within` ends in an abort, so nothing uses the owner again
lost : Int -> <IO, Panic> Int
lost n =
  let New a = Arena.new ()
  let (v, a) = within a (fn rg ->
    let r = ref rg [n, n + 1]
    let s = ref rg ("abc" ++ show n)
    set r (n :: get r)
    println (get s)
    match get r with
      | x :: y :: _ -> x + y
      | _ -> 0)
  panic ("gone " ++ show v)

main : Unit -> <IO, Panic> Unit
main () =
  let r = try_panic (fn () -> lost 5)
  println (match r with
    | Ok v -> show v
    | Err m -> m)
