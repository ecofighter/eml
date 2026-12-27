-- 引数がラムダなら、そのrowは本体の`run noisy`から決まる。`with_run`のrowの末尾は`run`の型引数から`<Log>`に
-- 決まり、`log`は`main`のhandlerに届く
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

top : Unit -> <Log> Unit
top () = with_run (fn () -> run noisy)

main : Unit -> <IO> Unit
main () =
  handle top () with
    | ctl log s k ->
        println s
        k ()
  println "done"
