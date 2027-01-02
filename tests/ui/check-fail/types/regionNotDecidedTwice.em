-- 2つ目のラムダは、1つ目と同じ領域`x`と、ほかの領域`y`を待つ。`x`を報告しても、`y`の誤りは失わない
-- (docs/implementation/diagnostics.mdのE2027)
import std.Arena (Ref, Heap, get)

two : Option (Ref x Int) -> Option (Ref y Int) -> (Unit -> <Heap x, Panic> Int) -> (Unit -> <Heap x, Heap y, Panic> Int) -> <Heap x, Heap y, Panic> Int
two _ _ f g = f () + g ()

top : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
top r s = two None None (fn () -> get r) (fn () -> get r + get s)

main : Unit -> <IO> Unit
main () = println "x"
