-- 書いた型の領域は型変数でなければならない (docs/spec/types.mdの「領域の型引数」)

import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get)

read : Ref Int a -> <Heap Int> a
read r = get r

make : Region (List a) -> <Heap (List a)> Ref (List a) Int
make r = ref r 1

data Cells =
  | Cells (Ref (Int, Int) Int)

effect Peek where
  peek : Ref (Unit -> Unit) Int -> Int

class Holder t where
  held : t -> Ref (Option t) Int

-- 括弧は型変数を変えず、中の誤りは1つだけ報告する
fine : Ref (h) Int -> <Heap (h)> Int
fine r = get r

unknown : Ref Nope Int -> Unit
unknown r = ()

main : Unit -> <IO> Unit
main () =
  let n =
    let New own = Arena.new ()
    finish own (fn r ->
      let x : Ref Unit Int = ref r 1
      let go : Unit -> <Heap String> Int = fn () -> 1
      get x)
  println (show n)
