import std.Arena (Ref, Heap, get)

g : Ref h Int -> <Heap h> Int
g r = get r

main : Unit -> <IO, Panic> Unit
main () = println "x"
