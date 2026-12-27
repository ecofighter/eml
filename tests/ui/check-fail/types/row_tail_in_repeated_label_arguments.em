-- E2002: 末尾`e`が、同じエフェクトの2つのラベルの型引数の両方にある。どちらの型引数も`e`を`<Log>`に決めるが、
-- `act`の閉じたrowは`e`を空にするので合わない
effect Log where
  log : String -> Unit

effect Tick where
  tick : Unit -> Unit

effect Run a where
  run : a -> Unit

with_two : (Unit -> <Run (Unit -> <e> Unit), Run (Unit -> <Tick | e> Unit) | e> Unit) -> <e> Unit
with_two act = with_two act

noisy : Unit -> <Log> Unit
noisy () = log "boom"

act : Unit -> <Run (Unit -> <Log> Unit), Run (Unit -> <Tick, Log> Unit)> Unit
act () = run noisy

top : Unit -> Unit
top () = with_two act

main : Unit -> <IO> Unit
main () = top ()
