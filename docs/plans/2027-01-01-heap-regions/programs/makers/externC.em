import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap, close)

extern "C" fake_arena : Unit -> Arena h

main : Unit -> <IO, Panic> Unit
main () =
  let a = fake_arena ()
  println "x"
