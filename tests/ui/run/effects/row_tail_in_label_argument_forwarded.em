-- `wrap`は、シグネチャのrow変数`e`を末尾とラベルの型引数の両方に持つ引数を、そのまま`with_run`に渡す。`with_run`の
-- `e`は`wrap`の`e`に決まり、`log`は2つの関数を越えて`main`のhandlerに届く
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

wrap : (Unit -> <Run (Unit -> <e> Unit) | e> Unit) -> <e> Unit
wrap a = with_run a

top : Unit -> <Log> Unit
top () = wrap act

main : Unit -> <IO> Unit
main () =
  handle top () with
    | ctl log s k ->
        println s
        k ()
  println "done"
