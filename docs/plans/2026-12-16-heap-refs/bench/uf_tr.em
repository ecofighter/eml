-- 取って戻す形の試作: セル (長さ1の配列) が Array を持ち、書きは swap で取り出して一意な配列を set し、戻す
import Array

uf : Int -> Int -> <IO, Panic> Int
uf n m =
  let pcell = Array.make 1 (Array.tabulate n (fn i -> i))
  let scell = Array.make 1 (Array.make n 1)
  let hole = Array.make 0 0
  let rd c i = (Array.get c 0)[i]
  let wr c i v =
    let a = Array.swap c 0 hole
    Array.poke c 0 (Array.set a i v)
  var seed = 42
  var comps = n
  let find x =
    let p = rd pcell x
    if p == x then x
    else
      let g = rd pcell p
      wr pcell x g
      find g
  for 0 m (fn _ ->
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let a = find (seed % n)
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let b = find (seed % n)
    if a != b then
      comps <- comps - 1
      if rd scell a < rd scell b then
        wr pcell a b
        wr scell b (rd scell a + rd scell b)
      else
        wr pcell b a
        wr scell a (rd scell a + rd scell b))
  comps

main : Unit -> <IO, Panic> Unit
main () = println (show (uf 3000000 6000000))
