import std.Arena (NewArena (..), Arena, Region, Ref, Heap, within, finish, close, ref, get, set)

work : Arena h -> Int -> <Panic> (Int, Arena h)
work a n = within a (fn rg ->
  let r = ref rg [n, n + 1, n + 2]
  let s = ref rg "abc"
  set r (n :: get r)
  set s (get s ++ show n)
  match get r with
    | x :: _ -> x + 1
    | [] -> 0)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let (v, a) = work a 41
  drop a
  let New b = Arena.new ()
  let (c, b) = within b (fn rg -> ref rg [1, 2, 3])
  let (w, b) = within b (fn _ ->
    set c (4 :: get c)
    match get c with
      | x :: _ -> x
      | [] -> 0)
  drop b
  println (show (v, w))
