-- `data`に入れたコールバック。領域が1つ、2つ、3つのとき (docs/spec/types.mdの「推論」)
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

readN1 : Ref h1 Int -> Unit -> <Heap h1, Panic> Int
readN1 r1 () = get r1

data Job1 <e> = Job1 (Unit -> <Panic | e> Int)

fire1 : Job1 <e> -> <Panic | e> Int
fire1 (Job1 f) = f ()

top1 : Ref h1 Int -> <Heap h1, Panic> Int
top1 r1 =
  fire1 (Job1 (readN1 r1))

readN2 : Ref h1 Int -> Ref h2 Int -> Unit -> <Heap h1, Heap h2, Panic> Int
readN2 r1 r2 () = get r1 + get r2

data Job2 <e> = Job2 (Unit -> <Panic | e> Int)

fire2 : Job2 <e> -> <Panic | e> Int
fire2 (Job2 f) = f ()

top2 : Ref h1 Int -> Ref h2 Int -> <Heap h1, Heap h2, Panic> Int
top2 r1 r2 =
  fire2 (Job2 (readN2 r1 r2))

readN3 : Ref h1 Int -> Ref h2 Int -> Ref h3 Int -> Unit -> <Heap h1, Heap h2, Heap h3, Panic> Int
readN3 r1 r2 r3 () = get r1 + get r2 + get r3

data Job3 <e> = Job3 (Unit -> <Panic | e> Int)

fire3 : Job3 <e> -> <Panic | e> Int
fire3 (Job3 f) = f ()

top3 : Ref h1 Int -> Ref h2 Int -> Ref h3 Int -> <Heap h1, Heap h2, Heap h3, Panic> Int
top3 r1 r2 r3 =
  fire3 (Job3 (readN3 r1 r2 r3))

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
