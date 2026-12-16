-- 基準: var の MutArray (今の言語で書けるいちばん速い形)
import Array
import MutArray

uf : Int -> Int -> <Panic> (Int, Array Int, Array Int)
uf n m =
  var parent = MutArray.tabulate n (fn i -> i)
  var size = MutArray.make n 1
  var seed = 42
  var comps = n
  let find x =
    let p = parent[x]
    if p == x then x
    else
      let g = parent[p]
      parent[x] <- g
      find g
  for 0 m (fn _ ->
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let a = find (seed % n)
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let b = find (seed % n)
    if a != b then
      comps <- comps - 1
      if size[a] < size[b] then
        parent[a] <- b
        size[b] <- size[a] + size[b]
      else
        parent[b] <- a
        size[a] <- size[a] + size[b])
  let c = comps
  (c, MutArray.freeze parent, MutArray.freeze size)

main : Unit -> <IO, Panic> Unit
main () =
  let (c, _, _) = uf 3000000 6000000
  println (show c)
