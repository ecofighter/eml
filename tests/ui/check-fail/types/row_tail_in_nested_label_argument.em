-- E2002: 末尾`e`は、ラベル`Run`の型引数の中のrowでも末尾で、そのまた`Run`の型引数の中にもある。内側のrowが`e`を
-- `<Log>`に決めても、外側の閉じたrowは`e`を空にするので合わない
effect Log where
  log : String -> Unit

effect Run a where
  run : a -> Unit

with_run : (Unit -> <Run (Unit -> <e> Unit) | e> Unit) -> <e> Unit
with_run act =
  handle act () with
    | ctl run f k ->
        f ()
        k ()

noisy : Unit -> <Log> Unit
noisy () = log "boom"

with_nested : (Unit -> <Run (Unit -> <Run (Unit -> <e> Unit) | e> Unit) | e> Unit) -> <e> Unit
with_nested act =
  handle act () with
    | ctl run f k ->
        with_run f
        k ()

inner : Unit -> <Run (Unit -> <Log> Unit), Log> Unit
inner () = run noisy

outer : Unit -> <Run (Unit -> <Run (Unit -> <Log> Unit), Log> Unit)> Unit
outer () = run inner

top : Unit -> Unit
top () = with_nested outer

main : Unit -> <IO> Unit
main () =
  top ()
  println "done"
