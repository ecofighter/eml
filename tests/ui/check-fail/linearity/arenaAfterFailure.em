-- 失敗を捕まえるラムダに渡した領域は、失敗すると失われる。`within`の中で捕まえる直し方を示す
-- (docs/implementation/diagnostics.mdの「線形性の診断」)
import std.Arena as Arena (Arena, Heap, NewArena (..), Ref)
import std.Fail

data Tree = forall h. Tree (Arena h) (Ref h Int)

check : Tree -> <Fail.Fail String> Tree
check t = if True then Fail.fail "no" else t

free : Tree -> Unit
free (Tree a _) = Arena.close a

caught : Tree -> Unit
caught t =
  match Fail.to_result (fn () -> check t) with
    | Ok t -> free t
    | Err _ -> free t

direct : Arena h -> Ref h Int -> <Panic> Int
direct a c =
  match try_panic (fn () -> Arena.finish a (fn _ -> Arena.get c / 0)) with
    | Ok n -> n
    | Err _ -> Arena.finish a (fn _ -> Arena.get c)

-- 失敗を捕まえないラムダには出さない
twice : Tree -> Unit
twice t =
  let f = fn () -> free t
  f ()
  free t

-- 領域を隠しても、`Arena`を持たない値には出さない
data Token : Lin = Token Int

data Cells = forall h. Cells (Option (Ref h Int)) Token

useCells : Cells -> <Panic> Int
useCells (Cells _ t) =
  drop t
  1 / 0

noArena : Cells -> <Panic> Int
noArena b =
  match try_panic (fn () -> useCells b) with
    | Ok n -> n
    | Err _ -> useCells b

main : Unit -> <IO> Unit
main () = println "x"
