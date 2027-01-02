-- 領域を`par`の子へ移し、そこでセルを作って戻す。親は前と後のセルを読む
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

round : Int -> <Panic> Int
round n =
  let New a = Arena.new ()
  let New b = Arena.new ()
  let (xs, a) = within a (fn r -> fill r 10 [])
  let ((u, a), (ys, b)) = par (fn () -> (spin 20000, a)) (fn () ->
    let (ys, b) = within b (fn r -> fill r 100 [])
    (ys, b))
  let (u2, (zs, a)) = par (fn () -> spin 20000) (fn () ->
    within a (fn r ->
      let zs = fill r 50 []
      set (match zs with | c :: _ -> c | [] -> ref r 0) (1 + total xs 0)
      zs))
  let (v, a) = within a (fn r -> total zs 0 + total (fill r 10 []) 0)
  let w = finish b (fn _ -> total ys 0)
  let last = finish a (fn _ -> total xs 0)
  u + u2 + v + w + last + n

total2 : Int -> <Panic> Int
total2 n = 0 - n

rounds : Int -> Int -> <Panic> Int
rounds i best = if i == 0 then best else
  let x = round 4
  if x == best then rounds (i - 1) best else rounds (i - 1) (0 - x)

main : Unit -> <IO, Panic> Unit
main () =
  let x = round 0
  println (show (x + 0))
  println (show (rounds 60 (x + 4)))
