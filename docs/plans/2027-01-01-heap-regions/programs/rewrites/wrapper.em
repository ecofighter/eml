import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

data Buf h = Buf (Ref h (List Int))

newBuf : Region h -> <Heap h> Buf h
newBuf rg = Buf (ref rg [])

push : Buf h -> Int -> <Heap h> Unit
push (Buf r) x = set r (x :: get r)

collect : Int -> <Panic> List Int
collect n =
  let New a = Arena.new ()
  use rg <- finish a
  let b = newBuf rg
  push b n
  push b (n + 1)
  let Buf r = b
  get r

main : Unit -> <IO, Panic> Unit
main () = println (show (collect 1))
