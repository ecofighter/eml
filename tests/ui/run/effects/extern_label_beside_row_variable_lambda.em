-- 1つ目の引数をラムダで包むと、ラムダは`e`を決めないので、`e`は2つ目の`h`から`<IO>`に決まる
two : (Unit -> <IO | e> Unit) -> (Unit -> <e> Unit) -> <IO | e> Unit
two f g =
  f ()
  g ()

hello : Unit -> <IO> Unit
hello () = println "hello"

go : (Unit -> <IO> Unit) -> <IO> Unit
go h = two (fn () -> h ()) h

main : Unit -> <IO> Unit
main () = go hello
