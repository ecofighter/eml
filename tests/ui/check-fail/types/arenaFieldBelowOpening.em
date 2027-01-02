-- 開いた領域を述べる型は書けないことがあるので、開くパターンの下のE2013は、型の明示のほかの直し方も示す
-- (docs/implementation/diagnostics.mdのE2013)
import std.Arena as Arena (Arena, Heap, Ref)
import std.List

data Block h = Block { id : Int, code : Ref h (List Int) }
data Graph = forall h. Graph (Arena h) (List (Block h))

size : Graph -> <Panic> Int
size (Graph a blocks) =
  let count = fn b -> List.length (Arena.get b.code)
  Arena.finish a (fn _ -> List.fold (fn n b -> n + count b) 0 blocks)

outside : Block h -> <Heap h, Panic> Int
outside b =
  let count = fn x -> List.length (Arena.get x.code)
  count b

main : Unit -> <IO> Unit
main () = println "x"
