import std.Heap (Ref, Heap, run_heap, new, get, set)

data Buf h = | Buf (Ref h (List Int))

newBuf : Unit -> <Heap h> Buf h
newBuf () = Buf (new [])

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> let Buf r = newBuf () in let () = set r [3] in get r)))
