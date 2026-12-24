-- As `free_row_wrap_then_call.em`, with `h` called before it is passed to `wrap`.
effect St s where
  put : s -> Unit

wrap : (Unit -> <e> Int) -> <St (Unit -> <e> Int) | e> Int
wrap h =
  put h
  h ()

first : Int -> Int -> Int
first a b = a

main : Unit -> <IO> Unit
main () =
  let k = fn h -> first (h ()) (wrap h)
  let n =
    handle k (fn () -> 2) with
      | ctl put _ resume -> resume ()
  println (show n)
