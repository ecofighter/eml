-- `a`のrowの`IO`は`e`を決めない。`e`に入る許しは、`Run`の型引数の`<IO>`と`e`を比べた関係が決める
-- (docs/spec/types.mdの「許しのラベルを決める」)
effect Run a where
  run : a -> Unit

with_run : (Unit -> <Run (Unit -> <e> Unit), IO | e> Unit) -> <IO | e> Unit
with_run act =
  handle act () with
    | ctl run f k ->
        f ()
        k ()

hello : Unit -> <IO> Unit
hello () = println "hello"

act : Unit -> <Run (Unit -> <IO> Unit), IO> Unit
act () =
  println "act"
  run hello

go : (Unit -> <Run (Unit -> <IO> Unit), IO> Unit) -> <IO> Unit
go a = with_run a

main : Unit -> <IO> Unit
main () = go act
