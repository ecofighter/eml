-- 2つの領域は型もrowのラベルもどちらも`Unit`に消えるが、入れ子の`within`はそれぞれ自分のセルを読み書きする
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Heap, Ref, Region, NewArena (..), within, finish, ref, get, set)

bump : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
bump x y =
  set x (get x + 1)
  set y (get y + 10)
  get x * 100 + get y

chunk : Region h -> Int -> <Heap h, Panic> Ref h Int
chunk r n = if n == 0 then ref r 0 else
  let c = ref r n
  let rest = chunk r (n - 1)
  set rest (get rest + get c)
  rest

nest : Int -> <Panic> Int
nest n =
  let New a = Arena.new ()
  let New b = Arena.new ()
  let ((x, t), a) = within a (fn ra ->
    let x = ref ra n
    let ((y, s), b) = within b (fn rb ->
      let y = ref rb (n * 2)
      let s = bump x y
      let z = chunk ra 40
      let w = chunk rb 20
      (y, s + get z * 1000000 + get w * 10000000000))
    let (u, b) = within b (fn rb -> bump x y + bump y x)
    let v = finish b (fn _ -> get y)
    (x, s + u + v))
  let last = finish a (fn _ -> get x)
  t + last

main : Unit -> <IO, Panic> Unit
main () =
  println (show (nest 3))
  println (show (nest 4))
