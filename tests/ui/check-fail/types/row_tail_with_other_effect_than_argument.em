-- E2002とE2001: `act`のrowの残りは末尾`e`を`<Tick>`に決め、ラベル`Run`の型引数は`<Log>`に決める。末尾を先に
-- 合わせるので、`top`のrowにない`Tick`と、型引数の不一致の両方を報告する
effect Log where
  log : String -> Unit

effect Tick where
  tick : Unit -> Unit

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

act : Unit -> <Run (Unit -> <Log> Unit), Tick> Unit
act () =
  tick ()
  run noisy

top : Unit -> <Log> Unit
top () = with_run act

main : Unit -> <IO> Unit
main () =
  handle top () with
    | ctl log s k ->
        println s
        k ()
  println "done"
