-- 伸びるrow`<Heap x | e>`は、値の型が名指す領域を`x`にし、残りを`e`にする。引数を今呼んで結果だけを残す関数も、引数を
-- 呼ばない関数も、領域のない所で使える (docs/spec/types.mdの「推論」)
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

quiet : Ref x Int -> (Unit -> <Heap x | e> Int) -> <e> Int
quiet _ f = 7

quietRow : (Unit -> <e> Int) -> <e> Int
quietRow f = 7

quietClosed : Ref x Int -> (Unit -> <Heap x> Int) -> Int
quietClosed _ f = 7

quietOne : Ref h Int -> Int
quietOne r = quiet r (fn () -> get r)

rowOne : Ref h Int -> <Heap h> Int
rowOne r = quietRow (fn () -> get r)

closedOne : Ref h Int -> Int
closedOne r = quietClosed r (fn () -> get r)

pureCall : (Unit -> Int) -> Int
pureCall g = g ()

runAndKeep : Ref x Int -> (Unit -> <Heap x | e> Int) -> <Heap x | e> (Unit -> <e> Int)
runAndKeep _ f =
  let n = f ()
  fn () -> n

keepOne : Ref h Int -> <Heap h> Int
keepOne r =
  let k = runAndKeep r (fn () -> get r)
  pureCall (fn () -> k ())

data Memo <e> = Memo Int (Unit -> <e> Int)

memo : Ref x Int -> (Unit -> <Heap x | e> Int) -> <Heap x | e> Memo <e>
memo _ f =
  let n = f ()
  Memo n (fn () -> n)

force : Memo <e> -> <e> Int
force (Memo n g) = g ()

outside : Ref h Int -> <Heap h> (Unit -> Int)
outside r =
  let m = memo r (fn () -> get r)
  fn () -> force m

-- 2つの呼び出しは、それぞれの`x`を持つ
both : Ref h Int -> Ref k Int -> <Heap h, Heap k> (Unit -> <Panic> Int)
both r s =
  let a = memo r (fn () -> get r)
  let b = memo s (fn () -> get s)
  fn () -> force a * 100 + force b

saved : Ref x Int -> (Unit -> <Heap x, IO | e> Int) -> <Heap x, IO | e> (Unit -> <IO | e> Unit)
saved _ f =
  let n = f ()
  fn () -> println (show n)

twice : (Unit -> <IO> Unit) -> <IO> Unit
twice g =
  g ()
  g ()

saveOne : Ref h Int -> <Heap h, IO> Unit
saveOne r =
  let k = saved r (fn () -> get r)
  twice (fn () -> k ())

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ra ->
    let r = ref ra 5
    saveOne r
    let k = outside r
    (quietOne r + rowOne r + closedOne r, keepOne r, k ()))))
  let New c = Arena.new ()
  println (show (finish b (fn rb -> finish c (fn rc ->
    let k = both (ref rb 5) (ref rc 6)
    k ()))))
