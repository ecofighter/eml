-- E2002: `with_run`のrowの末尾`e`は、ラベル`Run`の型引数の中にもある。`act`の閉じたrowから`e`は空になるのに、
-- 型引数の関数は`Log`を起こす。受け入れると、`log`がhandlerのない所で動く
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

act : Unit -> <Run (Unit -> <Log> Unit)> Unit
act () = run noisy

top : Unit -> Unit
top () = with_run act

main : Unit -> <IO> Unit
main () =
  top ()
  println "done"
