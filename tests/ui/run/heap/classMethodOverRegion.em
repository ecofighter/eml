-- 領域は値を持たないので、クラスのメソッドの型変数が領域なら、本体はそのセルに何度でも触れる
-- (docs/spec/types.mdの「領域の型引数」)。メソッドを取る関数は、隠した領域のどれにも使える
import std.Arena as Arena (Arena, Heap, NewArena (..), Ref, Region)

data Counter h = Counter (Ref h Int) (Ref h (List Int))

data Hidden = forall h. Hidden (Arena h) (Counter h)

class Pass p where
  apply : p -> Region g -> Counter g -> <Heap g, Panic> Int
  same : p -> Ref g Int -> Ref g Int -> <Heap g> Bool
  same _ x y = x == y && Arena.get x == Arena.get y

data Bump = Bump Int
data Total = Total

instance Pass Bump where
  apply (Bump k) _ (Counter n log) =
    Arena.set n (Arena.get n + k)
    Arena.set log (Arena.get n :: Arena.get log)
    Arena.get n

instance Pass Total where
  apply p r (Counter n log) =
    let sum = Arena.ref r 0
    let go xs =
      match xs with
        | [] -> ()
        | x :: rest ->
          Arena.set sum (Arena.get sum + x)
          go rest
    go (Arena.get log)
    if same p n n && not (same p n sum) then Arena.get sum else 0
  same _ x y = x == y

on : Pass p => p -> Hidden -> <Panic> (Int, Hidden)
on pass (Hidden a c) =
  let (v, a) = Arena.within a (fn r -> apply pass r c)
  (v, Hidden a c)

fresh : Int -> Hidden
fresh n =
  let New a = Arena.new ()
  let (c, a) = Arena.within a (fn r -> Counter (Arena.ref r n) (Arena.ref r []))
  Hidden a c

-- 操作の型変数が領域のときも同じである
effect Same where
  equal : Ref g Int -> Ref g Int -> Bool

compareRefs : Ref h Int -> Ref h Int -> Bool
compareRefs x y =
  handle equal x y with
    | return b -> b
    | fn equal a b -> a == b

main : Unit -> <IO, Panic> Unit
main () =
  let h = fresh 10
  let (x, h) = on (Bump 5) h
  let (y, h) = on (Bump 7) h
  let (z, Hidden a (Counter n _)) = on Total h
  println (show (x, y, z, compareRefs n n))
  Arena.close a
