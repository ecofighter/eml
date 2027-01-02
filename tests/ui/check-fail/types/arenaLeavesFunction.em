-- 開いた領域の値がシグネチャのある関数から出るときは、E2001にもE2024と同じ直し方を示す
-- (docs/implementation/diagnostics.mdのE2001)
import std.Arena as Arena (Arena, NewArena (..), Ref)

data Tree = forall h. Tree (Arena h) (Ref h Int)

root : Tree -> Ref h Int
root (Tree a n) =
  Arena.close a
  n

mk : Unit -> (Arena h, Ref h Int)
mk () =
  let New a = Arena.new ()
  let (c, a) = Arena.within a (fn r -> Arena.ref r 0)
  (a, c)

-- 領域のほかも違うときは、包んでも直らない
other : Tree -> Ref h String
other (Tree a n) =
  Arena.close a
  n

main : Unit -> <IO> Unit
main () = println "x"
