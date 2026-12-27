-- E2001: `a`のrowの末尾は、`IO`を足さない解の`<>`に`e`を決める。末尾はラベルの型引数より先に合わせるので、`Run`の
-- 型引数の`<IO>`は、その`e`と合わない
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
