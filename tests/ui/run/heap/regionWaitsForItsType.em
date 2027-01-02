-- 領域を名指す値が`Ask`の型引数の中にあり、その型が後で決まる。rowの組は、型が決まるまで待つ
-- (docs/spec/types.mdの「許しのラベルを決める」)
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

effect Ask a where
  ask : Unit -> a

split : Ref x Int -> (Unit -> <Ask (Unit -> <Heap x | e> Int)> Int) -> (Unit -> <Heap x | e> Int)
split r f = fn () -> get r

asks : Ref x Int -> (Unit -> <Heap x | e> Int) -> Unit -> <Ask (Unit -> <Heap x | e> Int)> Int
asks r q () = 3

top : Ref h Int -> Ref g Int -> <Heap h, Heap g, Panic> Int
top r s =
  let apply f =
    let g = split r (fn () -> f ())
    let k = fn () -> g ()
    let k2 = fn () -> k ()
    k2 ()
  apply (asks r (fn () -> get s))

topDirect : Ref h Int -> Ref g Int -> <Heap h, Heap g, Panic> Int
topDirect r s =
  let apply f =
    let g = split r (fn () -> f ())
    let k = fn () -> g ()
    let k2 = k
    k2 ()
  apply (asks r (fn () -> get s))

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ra -> finish b (fn rb ->
    let r = ref ra 5
    let s = ref rb 6
    (top r s, topDirect r s)))))
