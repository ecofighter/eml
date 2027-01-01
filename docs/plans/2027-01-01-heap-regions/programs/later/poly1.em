effect E where
  op : Unit -> Int
f : Int -> a -> (Unit -> <e> a) -> <Panic | e> a
f n x g =
  if n == 0 then
    drop x
    g ()
  else if n == 1 then x
  else
    drop (f 0 [x] (fn () -> []))
    panic "p"
main : Unit -> <IO, Panic> Unit
main () =
  let r = handle (fn () -> f 1 7 (fn () -> op ())) () with
    | ctl op () k ->
      drop k
      1
    | return r -> r + 1
  println (show r)
