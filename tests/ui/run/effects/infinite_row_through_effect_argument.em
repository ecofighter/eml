-- `g` performs `Store` with `g` itself as the type argument, but `g` performs nothing, so the row of `g` is closed to
-- `<>` and the type argument is finite.
effect Store s where
  put : s -> Unit

seq : Unit -> Int -> Int
seq _ n = n

main : Unit -> <IO> Unit
main () =
  let h = fn g -> seq (put g) (g ())
  let n =
    handle h (fn () -> 42) with
      | ctl put _ k -> k ()
  println (show n)
