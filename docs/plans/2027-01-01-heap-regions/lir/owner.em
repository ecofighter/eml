import std.Arena (NewArena (..), within, ref, get, set)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let (v, a) = within a (fn rg ->
    let r = ref rg [1, 2, 3]
    set r (4 :: get r)
    match get r with
      | x :: _ -> x
      | [] -> 0)
  drop a
  println (show v)
