-- 領域は値を持たないのでメソッドは何も求めないが、セルの値の型変数は型であり、`get`は値を写すので`Unr`を求める
-- (docs/spec/types.mdの「instance と既定のメソッドの検査」)
import std.Arena as Arena (Heap, Ref)

data I = I

class C p where
  m : p -> Ref g a -> <Heap g> a

instance C I where
  m _ x = Arena.get x

class D p where
  put : p -> Ref g a -> a -> <Heap g> Unit

instance D I where
  put _ x v = Arena.set x v

main : Unit -> <IO> Unit
main () = println "x"
