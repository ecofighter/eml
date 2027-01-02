-- `Heap h`のラベルしか名指さない領域の代わりに、row変数か、領域を名指す引数で受ける関数 (docs/spec/types.mdの「推論」)
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

bothRow : (Unit -> <e> Int) -> <e> Int
bothRow f = f ()

oneRow : Ref x Int -> (Unit -> <Heap x> Int) -> <Heap x> Int
oneRow _ f = bothRow f

bothNamed : Ref x Int -> Ref y Int -> (Unit -> <Heap x, Heap y> Int) -> <Heap x, Heap y> Int
bothNamed _ _ f = f ()

-- `Heap x`を外のrowから除く
oddRow : Ref x Int -> (Unit -> <Heap x | e> Int) -> <e> Int
oddRow _ f = 1

oddPure : Ref x Int -> (Unit -> <Heap x | e> Int) -> Int
oddPure _ f = 1

useOdd : Ref h Int -> (Int, Int)
useOdd r = (oddRow r (fn () -> get r), oddPure r (fn () -> get r))

oddResult : Ref x Int -> (Unit -> <Heap x | e> Int) -> (Unit -> <e> Int)
oddResult _ f = fn () -> 1

pureCall : (Unit -> Int) -> Int
pureCall g = g ()

useResult : Ref h Int -> Int
useResult r = pureCall (oddResult r (fn () -> get r))

-- 領域を名指す引数を取る
runAndKeep : Ref x a -> (Unit -> <Heap x, Panic | e> Int) -> <Heap x, Panic | e> (Unit -> <e> Int)
runAndKeep w f =
  let n = f ()
  fn () -> n

only : Ref k Int -> (Unit -> <Heap k> Int) -> <Heap k> Int
only s g = g ()

useTwo : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
useTwo r s =
  let f = runAndKeep r (fn () -> get r + get s)
  only s (fn () -> f ())

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ra -> finish b (fn rb ->
    let r = ref ra 5
    let s = ref rb 6
    let first = (bothRow (fn () -> get r), oneRow r (fn () -> get r), bothNamed r s (fn () -> get r))
    (first, useOdd r, useResult r, useTwo r s)))))
