-- 取って戻す形の伸びる列: セルが Array を持ち、push は swap で取り出して一意な配列を set して戻す
import Array

grow : Array Int -> <Panic> Array Int
grow a =
  let n = Array.length a
  Array.tabulate (2 * n) (fn i -> if i < n then a[i] else 0)

run : Int -> <IO, Panic> Int
run total =
  let dcell = Array.make 1 (Array.make 16 0)
  let lcell = Array.make 1 0
  let hole = Array.make 0 0
  let push x =
    let len = lcell[0]
    let a = Array.swap dcell 0 hole
    let a2 = if len == Array.length a then grow a else a
    Array.poke dcell 0 (Array.set a2 len x)
    Array.poke lcell 0 (len + 1)
  for 0 total (fn i -> push i)
  let d = dcell[0]
  var s = 0
  for 0 lcell[0] (fn i -> s <- (s + d[i]) % 1000000007)
  s

main : Unit -> <IO, Panic> Unit
main () = println (show (run 20000000))
