-- E2001: `run_heap`を包むトップレベルの関数は書けない。シグネチャの`h`は呼び手が選ぶので、地点の`h1`と合わない
import std.Heap (Heap, run_heap, new, get)

my_run : (Unit -> <Heap h | e> a) -> <e> a
my_run body = run_heap body

main : Unit -> <IO, Panic> Unit
main () = println (show (my_run (fn () -> get (new 1))))
