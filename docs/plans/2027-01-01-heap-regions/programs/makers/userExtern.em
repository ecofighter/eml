import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap, close)

extern mine : Unit -> Arena h

main : Unit -> <IO, Panic> Unit
main () = println "x"
