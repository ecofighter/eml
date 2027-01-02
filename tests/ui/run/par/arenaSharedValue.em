-- 移した領域のセルと親が、同じ値を共有する
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, Heap, Ref, Region, NewArena (..), within, finish, ref, get, set)
import std.List
import std.Par (par)

fill : Region h -> Int -> List (Ref h Int) -> <Heap h, Panic> List (Ref h Int)
fill r i acc = if i == 0 then acc else fill r (i - 1) (ref r i :: acc)

total : List (Ref h Int) -> Int -> <Heap h, Panic> Int
total cs acc = match cs with
  | [] -> acc
  | c :: rest -> total rest (acc + get c)

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

main : Unit -> <IO, Panic> Unit
main () =
  let shared = [1, 2, 3, 4]
  let New a = Arena.new ()
  let (c, a) = within a (fn r -> ref r shared)
  let (n, (m, a)) = par (fn () -> spin 20000 + List.length shared) (fn () ->
    within a (fn r ->
      let xs = get c
      set c (5 :: xs)
      let d = ref r xs
      List.fold (fn a b -> a + b) 0 (get d) + List.length (get c)))
  let k = finish a (fn _ -> List.length (get c) + List.length (get c) - 3)
  println (show (n + m + k))
  println (show shared)
