-- E2001: 1つのhandlerが、2つの領域のラベルを運ぶ`put`を1つの型引数で受ける
-- (docs/spec/types.mdの「許しのラベルを決める」)
import std.Arena (Ref, Heap)

effect Put a where
  put : a -> Int

effect Put2 a where
  put2 : a -> Int

top : Ref h Int -> Ref g Int -> (Unit -> <Heap h> Int) -> (Unit -> <Heap g> Int) -> <Put2 (Unit -> <Heap h> Int), Panic> Int
top r s p q =
  let w () = p ()
  let w2 () = q ()
  let later k =
    let z () = k ()
    z ()
  let later2 k =
    let z () = k ()
    z ()
  let later3 k =
    let z () = k ()
    z ()
  handle later (fn () -> put w) + later2 (fn () -> put w2) with
    | fn put f -> later3 (fn () -> put2 f)

main : Unit -> Unit
main () = ()
