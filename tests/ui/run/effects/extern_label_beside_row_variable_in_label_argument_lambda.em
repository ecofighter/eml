-- `a`をラムダで包むと、ラムダのrowの末尾は決まらずに残り、`e`は`Run`の型引数から`<IO>`に決まる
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
go a = with_run (fn () -> a ())

main : Unit -> <IO> Unit
main () = go act
