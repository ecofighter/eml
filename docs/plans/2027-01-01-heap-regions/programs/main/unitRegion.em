import std.Heap (Ref, Heap, run_heap, new, get, set)

g : Ref Unit Int -> <Heap Unit> Int
g r = get r

main : Unit -> <IO, Panic> Unit
main () = println "runs"
