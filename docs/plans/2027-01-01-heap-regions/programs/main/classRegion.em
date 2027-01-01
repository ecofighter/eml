import std.Heap (Ref, Heap, run_heap, new, get, set)

class Peek t where
  peek : t -> Ref t Int -> <Heap t> Int

instance Peek Int where
  peek n r = n

main : Unit -> <IO, Panic> Unit
main () = println "runs"
