-- 誤りの領域は、本体に誤りのない関数にも、呼び出し先のシグネチャから届く
import std.Arena (Ref, Heap, get)

bad : Ref h Int -> <Heap Wrong> Int
bad r = 1

other : Ref h Int -> <Heap h> Int
other r =
  let n = bad r
  get r

main : Unit -> Unit
main () = ()
