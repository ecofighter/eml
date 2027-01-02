-- E2001: `go`は1つの領域の名札とセルを取るので、外の領域のセルと中の領域の名札を渡せない
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get)

go : Ref h Int -> Region h -> <Heap h | e> Int
go r rg = get r

main : Unit -> <IO, Panic> Unit
main () =
  let New own = Arena.new ()
  let n = finish own (fn rg ->
    let r1 = ref rg 1
    let New own = Arena.new ()
    finish own (fn rg -> go r1 rg))
  println (show n)
