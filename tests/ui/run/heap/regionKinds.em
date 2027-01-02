-- 領域の型引数は、クラス、エフェクト、導出したinstanceの文脈でも領域のままである (docs/spec/types.mdの「領域の型引数」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get)

data Box h a = | Box (Ref h a) a deriving Eq

effect Load h where
  once load : Ref h Int -> Int

twice : Ref h Int -> <Load h, Panic> Int
twice r = load r + load r

main : Unit -> <IO, Panic> Unit
main () =
  println (show (let New own = Arena.new () in finish own (fn g ->
    let r = ref g 20
    let s = ref g 20
    let same = Box r 1 == Box r 1
    let other = Box r 1 == Box s 1
    let n = handle twice r with
      | fn load c -> get c
      | return x -> x
    (same, other, n))))
