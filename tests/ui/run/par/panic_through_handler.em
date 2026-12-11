-- `State`のハンドラの節が、panicする子を持つ`par`を呼ぶ。`par`が節の中で起こし直した`Panic`は、ハンドラの外の
-- `try_panic`に届く (docs/spec/stdlib.mdの「`Std.Par`」)。
import Std.Par
import Std.State (State(..))

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

counter : Unit -> <State Int, Panic> Int
counter () =
  put (get () + 1)
  get ()

main : Unit -> <IO, Panic> Unit
main () =
  let r = try_panic (fn () ->
    handle counter () from 0 with
      | fn get () st ->
        let (a, b) = Par.par (fn () -> spin 40 + st) (fn () -> (panic "in the clause" : Int))
        (a + b, st)
      | fn put st2 _ -> ((), st2)
      | return x st -> x + st)
  println (show r)
