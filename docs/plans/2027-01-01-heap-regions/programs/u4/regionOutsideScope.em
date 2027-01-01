-- 領域かrow変数が、`Arena`を開く前の値の型にあっても、中の領域を名指す引数があれば、コールバックは中のセルを読める
-- (docs/spec/types.mdの「推論」)
import std.Arena (NewArena (..), Arena, Ref, Heap, finish, ref, get)

pick : List (Ref x Int) -> Ref y Int -> (Unit -> <Heap x, Heap y, Panic> Int) -> <Heap x, Heap y, Panic> Int
pick cells _ f = f ()

pickTurned : List (Ref x Int) -> Ref y Int -> (Unit -> <Heap y, Heap x, Panic> Int) -> <Heap y, Heap x, Panic> Int
pickTurned cells _ f = f ()

data Box <e> = Box (Unit -> <e> Int)

beside : Box <e> -> Ref y Int -> (Unit -> <Heap y | e> Int) -> <Heap y | e> Int
beside box _ f = f ()

boxed : Ref x Int -> (Unit -> <Heap x, Panic | e> Int) -> Box <Panic | e>
boxed _ f = Box (fn () -> 1)

scoped : Ref h Int -> <Heap h, Panic> Int
scoped r =
  let cells = []
  let box = boxed r (fn () -> get r)
  let New own = Arena.new ()
  finish own (fn rg ->
    let s = ref rg 2
    let a = pick cells s (fn () -> get s)
    let b = pickTurned [r] s (fn () -> get s + get r)
    let c = beside box s (fn () -> get s + 1)
    a + b + c)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn rg -> scoped (ref rg 5))))
