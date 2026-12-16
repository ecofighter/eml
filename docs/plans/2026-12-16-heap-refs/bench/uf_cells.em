-- 節ごとのセル (数える物体) の試作: 長さ1の配列を節ごとに持つ
import Array

uf : Int -> Int -> <IO, Panic> Int
uf n m =
  let parent = Array.tabulate n (fn i -> Array.make 1 i)
  let size = Array.tabulate n (fn _ -> Array.make 1 1)
  let rd c i = (c[i])[0]
  let wr c i v = Array.poke (c[i]) 0 v
  var seed = 42
  var comps = n
  let find x =
    let p = rd parent x
    if p == x then x
    else
      let g = rd parent p
      wr parent x g
      find g
  for 0 m (fn _ ->
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let a = find (seed % n)
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let b = find (seed % n)
    if a != b then
      comps <- comps - 1
      if rd size a < rd size b then
        wr parent a b
        wr size b (rd size a + rd size b)
      else
        wr parent b a
        wr size a (rd size a + rd size b))
  comps

main : Unit -> <IO, Panic> Unit
main () = println (show (uf 3000000 6000000))
