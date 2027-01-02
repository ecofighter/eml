-- 引数を今呼んで残りを返す関数。rowから除く領域は、`Region x`の引数が名指す。領域が1つ、2つ、3つのとき (docs/spec/types.mdの「推論」)
import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get)

readN1 : Ref h1 Int -> Unit -> <Heap h1, Panic> Int
readN1 r1 () = get r1

runAndKeep1 : Region x -> (Unit -> <Heap x | e> Int) -> <Heap x | e> (Unit -> <e> Int)
runAndKeep1 _ f =
  let n = f ()
  fn () -> n

pureCall1 : (Unit -> <Panic> Int) -> <Panic> Int
pureCall1 g = g ()

top1 : Region h1 -> Ref h1 Int -> <Heap h1, Panic> Int
top1 g1 r1 =
  let k = runAndKeep1 g1 (readN1 r1)
  pureCall1 (fn () -> k ())

readN2 : Ref h1 Int -> Ref h2 Int -> Unit -> <Heap h1, Heap h2, Panic> Int
readN2 r1 r2 () = get r1 + get r2

runAndKeep2 : Region x -> (Unit -> <Heap x | e> Int) -> <Heap x | e> (Unit -> <e> Int)
runAndKeep2 _ f =
  let n = f ()
  fn () -> n

only2 : Ref y2 Int -> (Unit -> <Heap y2, Panic> Int) -> <Heap y2, Panic> Int
only2 _ g = g ()

top2 : Region h1 -> Ref h1 Int -> Ref h2 Int -> <Heap h1, Heap h2, Panic> Int
top2 g1 r1 r2 =
  let k = runAndKeep2 g1 (readN2 r1 r2)
  only2 r2 (fn () -> k ())

readN3 : Ref h1 Int -> Ref h2 Int -> Ref h3 Int -> Unit -> <Heap h1, Heap h2, Heap h3, Panic> Int
readN3 r1 r2 r3 () = get r1 + get r2 + get r3

runAndKeep3 : Region x -> (Unit -> <Heap x | e> Int) -> <Heap x | e> (Unit -> <e> Int)
runAndKeep3 _ f =
  let n = f ()
  fn () -> n

only3 : Ref y2 Int -> Ref y3 Int -> (Unit -> <Heap y2, Heap y3, Panic> Int) -> <Heap y2, Heap y3, Panic> Int
only3 _ _ g = g ()

top3 : Region h1 -> Ref h1 Int -> Ref h2 Int -> Ref h3 Int -> <Heap h1, Heap h2, Heap h3, Panic> Int
top3 g1 r1 r2 r3 =
  let k = runAndKeep3 g1 (readN3 r1 r2 r3)
  only3 r2 r3 (fn () -> k ())

main : Unit -> <IO, Panic> Unit
main () =
  let New a11 = Arena.new ()
  println (show (finish a11 (fn g1 -> top1 g1 (ref g1 1))))
  let New a21 = Arena.new ()
  let New a22 = Arena.new ()
  println (show (finish a22 (fn g2 -> finish a21 (fn g1 -> top2 g1 (ref g1 1) (ref g2 2)))))
  let New a31 = Arena.new ()
  let New a32 = Arena.new ()
  let New a33 = Arena.new ()
  println (show (finish a33 (fn g3 -> finish a32 (fn g2 -> finish a31 (fn g1 -> top3 g1 (ref g1 1) (ref g2 2) (ref g3 3))))))
