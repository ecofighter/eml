-- E2026: `once`の操作の`ctl`の節も、操作の型変数`a`の値をhandle式の値にできない。`k ()`の値は後の`put`の節が
-- 返した`x`で、前の節はそれを自分の`a`として`f`に渡す
effect P where
  put : a -> (a -> String) -> Unit

body : Unit -> <P> Unit
body () =
  put 1 (fn n -> show n)
  put "s" (fn s -> s)

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle body () with
    | ctl put x f k -> match k () with
      | Some y ->
        println (f y)
        Some x
      | None -> Some x
    | return v -> None
  println "done"
