-- 修飾子でだけimportしたエフェクトは、helpにもfixにもその場所で書ける綴りで書く (docs/implementation/diagnostics.mdのE2002)
import std.Arena as Arena
import std.Fail as F

bump : Arena.Ref h Int -> <Panic> Unit
bump r = Arena.set r (Arena.get r + 1)

data Gone = Gone

effect Stop where
  never stop : Gone -> a

parse : String -> <Panic> Int
parse s = if s == "" then F.fail "empty" else 1

halt : Unit -> Int
halt () = stop Gone

main : Unit -> <IO> Unit
main () = println "x"
