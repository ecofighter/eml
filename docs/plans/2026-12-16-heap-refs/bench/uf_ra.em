-- 領域の配列の形の試作: 配列をその場で書く (poke)。読みは Array.get
import Array

uf : Int -> Int -> <IO, Panic> Int
uf n m =
  let parent = Array.tabulate n (fn i -> i)
  let size = Array.make n 1
  var seed = 42
  var comps = n
  let find x =
    let p = parent[x]
    if p == x then x
    else
      let g = parent[p]
      Array.poke parent x g
      find g
  for 0 m (fn _ ->
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let a = find (seed % n)
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let b = find (seed % n)
    if a != b then
      comps <- comps - 1
      if size[a] < size[b] then
        Array.poke parent a b
        Array.poke size b (size[a] + size[b])
      else
        Array.poke parent b a
        Array.poke size a (size[a] + size[b]))
  comps

main : Unit -> <IO, Panic> Unit
main () = println (show (uf 3000000 6000000))
