-- handlerの中で呼ぶコールバック。領域が1つ、2つ、3つのとき (docs/spec/types.mdの「推論」)
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

readN1 : Ref h1 Int -> Unit -> <Heap h1, Panic> Int
readN1 r1 () = get r1

effect Ask1 where
  ask1 : Unit -> Int

withAsk1 : (Unit -> <Ask1, Panic | e> Int) -> <Panic | e> Int
withAsk1 f = handle f () with
  | fn ask1 () -> 1

asks1 : Ref h1 Int -> Unit -> <Ask1, Heap h1, Panic> Int
asks1 r1 () = ask1 () + readN1 r1 ()

top1 : Ref h1 Int -> <Heap h1, Panic> Int
top1 r1 =
  withAsk1 (asks1 r1)

readN2 : Ref h1 Int -> Ref h2 Int -> Unit -> <Heap h1, Heap h2, Panic> Int
readN2 r1 r2 () = get r1 + get r2

effect Ask2 where
  ask2 : Unit -> Int

withAsk2 : (Unit -> <Ask2, Panic | e> Int) -> <Panic | e> Int
withAsk2 f = handle f () with
  | fn ask2 () -> 1

asks2 : Ref h1 Int -> Ref h2 Int -> Unit -> <Ask2, Heap h1, Heap h2, Panic> Int
asks2 r1 r2 () = ask2 () + readN2 r1 r2 ()

top2 : Ref h1 Int -> Ref h2 Int -> <Heap h1, Heap h2, Panic> Int
top2 r1 r2 =
  withAsk2 (asks2 r1 r2)

readN3 : Ref h1 Int -> Ref h2 Int -> Ref h3 Int -> Unit -> <Heap h1, Heap h2, Heap h3, Panic> Int
readN3 r1 r2 r3 () = get r1 + get r2 + get r3

effect Ask3 where
  ask3 : Unit -> Int

withAsk3 : (Unit -> <Ask3, Panic | e> Int) -> <Panic | e> Int
withAsk3 f = handle f () with
  | fn ask3 () -> 1

asks3 : Ref h1 Int -> Ref h2 Int -> Ref h3 Int -> Unit -> <Ask3, Heap h1, Heap h2, Heap h3, Panic> Int
asks3 r1 r2 r3 () = ask3 () + readN3 r1 r2 r3 ()

top3 : Ref h1 Int -> Ref h2 Int -> Ref h3 Int -> <Heap h1, Heap h2, Heap h3, Panic> Int
top3 r1 r2 r3 =
  withAsk3 (asks3 r1 r2 r3)

main : Unit -> <IO, Panic> Unit
main () =
  let New a11 = Arena.new ()
  println (show (finish a11 (fn g1 -> top1 (ref g1 1))))
  let New a21 = Arena.new ()
  let New a22 = Arena.new ()
  println (show (finish a22 (fn g2 -> finish a21 (fn g1 -> top2 (ref g1 1) (ref g2 2)))))
  let New a31 = Arena.new ()
  let New a32 = Arena.new ()
  let New a33 = Arena.new ()
  println (show (finish a33 (fn g3 -> finish a32 (fn g2 -> finish a31 (fn g1 -> top3 (ref g1 1) (ref g2 2) (ref g3 3))))))
