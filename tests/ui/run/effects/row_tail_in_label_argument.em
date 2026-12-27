-- `with_run`のrowの末尾`e`は、そのrowのラベル`Run`の型引数の中にもある。`act`を渡すと、`e`は型引数から`<Log>`に
-- 決まる。`top`が`Log`を持つので型が合い、`run`に渡した関数の`log`は`main`のhandlerに届く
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

top : Unit -> <Log> Unit
top () = with_run act

main : Unit -> <IO> Unit
main () =
  handle top () with
    | ctl log s k ->
        println s
        k ()
  println "done"
