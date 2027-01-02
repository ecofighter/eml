-- 誤った領域は、誤りのない本体にも呼び出し先のシグネチャから届く。その本体の呼び出しもE2002にしない
-- (docs/spec/types.mdの「エラーの扱い」)
import std.Arena (Ref, Heap, get)

bad : Ref h Int -> <Heap Wrong> Int
bad r = 1

other : Ref h Int -> <Heap h> Int
other r =
  let n = bad r
  get r

main : Unit -> Unit
main () = ()
