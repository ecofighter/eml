-- コールバックだけが領域`h`を述べるシグネチャでは、`h`を選ぶのは呼び出し側なので、本体の開いた領域は`h`にならない。
-- rowに足すhelpは出さない (docs/implementation/diagnostics.mdのE2002)
import std.Arena as Arena (Arena, Heap, NewArena (..), Ref)

data Hidden = forall h. Hidden (Arena h) (Ref h Int)

withCell : Int -> (Ref h Int -> <Heap h | e> b) -> <e> b
withCell n f =
  let New a = Arena.new ()
  Arena.finish a (fn r -> f (Arena.ref r n))

on : (Ref h Int -> <Heap h> Int) -> Hidden -> Int
on f (Hidden a c) = Arena.finish a (fn _ -> f c)

-- `h`のセルを引数で受け取る関数には、rowに足すhelpが正しい
through : (Ref h Int -> <Heap h> Int) -> Ref h Int -> Int
through f c = f c

main : Unit -> <IO> Unit
main () = println "x"
