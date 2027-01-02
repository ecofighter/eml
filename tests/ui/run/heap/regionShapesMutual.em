-- 互いを呼ぶ2つの関数が受けるコールバック。領域が1つ、2つ、3つのとき (docs/spec/types.mdの「推論」)
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

readN1 : Ref h1 Int -> Unit -> <Heap h1, Panic> Int
readN1 r1 () = get r1

ping1 : Int -> (Unit -> <Panic | e> Int) -> <Panic | e> Int
ping1 n f = if n == 0 then 0 else f () + pong1 (n - 1) f

pong1 : Int -> (Unit -> <Panic | e> Int) -> <Panic | e> Int
pong1 n f = if n == 0 then 0 else ping1 (n - 1) f

top1 : Ref h1 Int -> <Heap h1, Panic> Int
top1 r1 =
  ping1 3 (readN1 r1)

readN2 : Ref h1 Int -> Ref h2 Int -> Unit -> <Heap h1, Heap h2, Panic> Int
readN2 r1 r2 () = get r1 + get r2

ping2 : Int -> (Unit -> <Panic | e> Int) -> <Panic | e> Int
ping2 n f = if n == 0 then 0 else f () + pong2 (n - 1) f

pong2 : Int -> (Unit -> <Panic | e> Int) -> <Panic | e> Int
pong2 n f = if n == 0 then 0 else ping2 (n - 1) f

top2 : Ref h1 Int -> Ref h2 Int -> <Heap h1, Heap h2, Panic> Int
top2 r1 r2 =
  ping2 3 (readN2 r1 r2)

readN3 : Ref h1 Int -> Ref h2 Int -> Ref h3 Int -> Unit -> <Heap h1, Heap h2, Heap h3, Panic> Int
readN3 r1 r2 r3 () = get r1 + get r2 + get r3

ping3 : Int -> (Unit -> <Panic | e> Int) -> <Panic | e> Int
ping3 n f = if n == 0 then 0 else f () + pong3 (n - 1) f

pong3 : Int -> (Unit -> <Panic | e> Int) -> <Panic | e> Int
pong3 n f = if n == 0 then 0 else ping3 (n - 1) f

top3 : Ref h1 Int -> Ref h2 Int -> Ref h3 Int -> <Heap h1, Heap h2, Heap h3, Panic> Int
top3 r1 r2 r3 =
  ping3 3 (readN3 r1 r2 r3)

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
