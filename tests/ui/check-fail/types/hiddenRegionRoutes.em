-- E2024: 開いた領域は、row、エフェクトの型引数、閉包、外のセル、`finish`の値、兄弟の腕を通っても範囲を出られない (docs/spec/types.mdの「隠した領域」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.State

data Kept = | forall h. Kept (Region h) (Ref h Int)

byRow : Kept -> <Panic> Unit
byRow k =
  let go x =
    let Kept _ c = x
    let n = get c
    ()
  ()

byClosure : Kept -> <Panic> Unit
byClosure k =
  let f =
    let Kept _ c = k
    fn () -> get c
  ()

byState : Kept -> <Panic> Unit
byState k =
  let go () =
    let Kept _ c = k
    State.put (Some c)
  ()

byNewCell : Region g -> Kept -> <Heap g, Panic> Unit
byNewCell g k =
  let cell = ref g None
  let go () =
    let Kept _ c = k
    set cell (Some (fn () -> get c))
  ()

throughFinish : Kept -> <Panic> Unit
throughFinish k =
  let New own = Arena.new ()
  let r = finish own (fn g ->
    let Kept _ c = k
    c)
  ()

ownRegion : Kept -> <Panic> Int
ownRegion k = let New own = Arena.new () in finish own (fn g ->
  let Kept r c = k
  let d = ref g c
  let e = ref r d
  1)

siblingArms : Kept -> <Panic> Unit
siblingArms k =
  let xs = match k with
    | Kept _ c when False -> []
    | Kept _ d -> [d]
  ()

main : Unit -> <IO, Panic> Unit
main () = println "no"
