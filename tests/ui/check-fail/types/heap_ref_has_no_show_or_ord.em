-- E2006: `Ref`は`Eq`だけを持ち、`Show`も`Ord`も持たない
import std.Arena

shown : Arena.Ref h Int -> String
shown r = show r

less : Arena.Ref h Int -> Arena.Ref h Int -> Bool
less a b = a < b

main : Unit -> <IO> Unit
main () = println "x"
