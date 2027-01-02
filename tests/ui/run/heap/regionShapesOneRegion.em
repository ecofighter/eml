-- 1つの領域を、すべての引数に渡す形。領域が1つ、2つ、3つのとき (docs/spec/types.mdの「推論」)
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

readN1 : Ref h1 Int -> Unit -> <Heap h1, Panic> Int
readN1 r1 () = get r1

both1 : (Unit -> <Panic | e> Int) -> <Panic | e> Int
both1 f = f ()

top1 : Ref h1 Int -> <Heap h1, Panic> Int
top1 r1 =
  both1 (readN1 r1)

readN2 : Ref h1 Int -> Ref h2 Int -> Unit -> <Heap h1, Heap h2, Panic> Int
readN2 r1 r2 () = get r1 + get r2

both2 : (Unit -> <Panic | e> Int) -> <Panic | e> Int
both2 f = f ()

top2 : Ref h1 Int -> <Heap h1, Panic> Int
top2 r1 =
  both2 (readN2 r1 r1)

readN3 : Ref h1 Int -> Ref h2 Int -> Ref h3 Int -> Unit -> <Heap h1, Heap h2, Heap h3, Panic> Int
readN3 r1 r2 r3 () = get r1 + get r2 + get r3

both3 : (Unit -> <Panic | e> Int) -> <Panic | e> Int
both3 f = f ()

top3 : Ref h1 Int -> <Heap h1, Panic> Int
top3 r1 =
  both3 (readN3 r1 r1 r1)

main : Unit -> <IO, Panic> Unit
main () =
  let New a11 = Arena.new ()
  println (show (finish a11 (fn g1 -> top1 (ref g1 1))))
  let New a21 = Arena.new ()
  println (show (finish a21 (fn g1 -> top2 (ref g1 1))))
  let New a31 = Arena.new ()
  println (show (finish a31 (fn g1 -> top3 (ref g1 1))))
