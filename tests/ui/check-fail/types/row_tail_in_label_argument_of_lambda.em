-- E2002: 引数がラムダでも、`run`に渡した関数の`Log`は`with_run`のrowの末尾`e`に入り、`top`の空のrowに合わない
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

top : Unit -> Unit
top () = with_run (fn () -> run noisy)

main : Unit -> <IO> Unit
main () =
  top ()
  println "done"
