-- 名札は、同じ領域の後の`within`と、移した先の`within`でも使える
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, Heap, Ref, Region, NewArena (..), within, finish, ref, get, set)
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
  let New a = Arena.new ()
  let (r, a) = within a (fn r -> r)
  let (c, a) = within a (fn _ -> fill r 5 [])
  let (d, a) = within a (fn _ -> ref r 8)
  let (u, (e, a)) = par (fn () -> spin 20000) (fn () -> within a (fn _ ->
    let e = ref r 40
    set d (get d - 8 + 8)
    e))
  let (x, a) = within a (fn _ -> total (d :: e :: c) 0)
  println (show (u + x))
  println (show (finish a (fn _ -> total (ref r 0 :: d :: e :: c) 0)))
