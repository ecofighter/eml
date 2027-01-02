-- `withCell`の`g ()`は、`withCell`の`get`に答えるhandlerを飛ばす。内側の`get () + 1`は、`strings`でなく`ints 3`に届いて
-- 4になり、`withCell "t"`の`get`は`strings`に届いて`"s"`になる。
effect Cell a where
  get : Unit -> a

withCell : a -> (Unit -> <Panic | e> Int) -> <Cell a, Panic | e> a
withCell x g =
  let n = g ()
  if n > 5 then x else get ()

ints : Int -> (Unit -> <Cell Int, Panic | e> Int) -> <Panic | e> Int
ints n g = handle g () with | ctl get () k -> k n

strings : (Unit -> <Cell String, Panic | e> String) -> <Panic | e> String
strings g = handle g () with | ctl get () k -> k "s"

main : Unit -> <IO, Panic> Unit
main () =
  println (show (ints 1 (fn () -> withCell 7 (fn () -> 2))))
  println (show (ints 3 (fn () ->
    let s = strings (fn () -> withCell "t" (fn () -> get () + 1))
    println s
    get ())))
