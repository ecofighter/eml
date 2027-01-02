-- `within`の後で所有者を捨てる3つの形。すぐに捨てる形、後の道がどこも使わない形、本体の分からない`within`の後で捨てる形で、
-- どれも本体が終わった後に領域を解放する (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, within, ref, get, set)
import std.List

work : Arena h -> Int -> <Panic> (Int, Arena h)
work a n = within a (fn rg ->
  let r = ref rg [n, n + 1, n + 2]
  let s = ref rg "abc"
  set r (n :: get r)
  set s (get s ++ show n)
  match get r with
    | x :: _ -> x + 1
    | [] -> 0)

dropped : Unit -> <Panic> (Int, Int)
dropped () =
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
  (v, w)

-- 後の道は`panic`で終わり、所有者をもう使わない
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

scoped : Arena h -> (Region h -> <Heap h, Panic | e> Int) -> <Panic | e> Int
scoped a f =
  let (v, a) = within a f
  drop a
  v

each : List NewArena -> (Int -> <Panic> Int) -> Int -> <Panic> Int
each boxes g acc = match boxes with
  | [] -> acc
  | New a :: rest ->
    let v = scoped a (fn rg ->
      let r = ref rg [acc, g acc]
      set r (List.map g (get r))
      List.fold (fn s x -> s + x) 0 (get r))
    each rest g v

main : Unit -> <IO, Panic> Unit
main () =
  println (show (dropped ()))
  println (match try_panic (fn () -> lost 5) with
    | Ok v -> show v
    | Err m -> m)
  let pick = if 1 + 1 == 2 then (fn x -> x + 1) else (fn x -> x + 2)
  println (show (each [Arena.new (), Arena.new (), Arena.new ()] pick 1))
