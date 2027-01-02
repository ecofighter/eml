-- `abstract`に隠れたコンストラクタは書けないので、開くことも、持ち主を取り出すことも勧めない
-- (docs/implementation/diagnostics.mdのE2001とE3002)
import std.Arena (finish)
import Lib (Box, make, half)

opened : Unit -> Int
opened () = finish (make ()) (fn _ -> 1)

caught : Box -> <Panic> Int
caught b =
  match try_panic (fn () -> half b) with
    | Ok n -> n
    | Err _ -> half b

main : Unit -> <IO> Unit
main () = println "x"
