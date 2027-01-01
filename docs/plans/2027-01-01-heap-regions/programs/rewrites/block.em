import std.Arena (NewArena (..), Ref, Heap, finish, ref, get, set)

bump : Ref h Int -> <Heap h, Panic> Unit
bump r = set r (get r + 1)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let n = finish a (fn rg ->
    let r = ref rg 0
    bump r
    bump r
    get r)
  println (show n)
