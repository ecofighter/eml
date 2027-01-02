-- E2005とE2001: 自分を呼ぶ関数のrowが領域のラベルの横で育つ。コンパイラは止まらずに断る
-- (docs/spec/types.mdの「許しのラベルを決める」)
import std.Arena (Ref, Heap, get)

effect Ask a where
  ask : a -> Int

effect Put a where
  put : a -> Int

pre : (Unit -> <e> Int) -> <Ask Int | e> Int
pre f = ask 1

wrapA : Ref h Int -> (Unit -> <e> Int) -> Unit -> <Heap h | e> List (Int -> <> Int)
wrapA r f () = []

wrapB : Ref h Int -> (Unit -> <e> Int) -> Unit -> <Heap h | e> List (Int -> <Ask Int> Int)
wrapB r f () = []

g : Ref h Int -> <Panic> Int
g r =
  let loop () = pre (fn () -> loop ())
  let other () = ask 1
  let more () = other ()
  let again () = loop ()
  let later k =
    let z () = k ()
    z ()
  let later2 k =
    let z () = k ()
    z ()
  handle later (fn () -> put (wrapA r loop)) + later2 (fn () -> put (wrapB r other)) with
    | fn put x -> 1

main : Unit -> Unit
main () = ()
