import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap, close)

extern "C" fake_ref : Int -> Ref h Int

main : Unit -> <IO, Panic> Unit
main () = println (show (get (fake_ref 0)))
