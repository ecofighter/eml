-- `Aa`の型引数の`<IO | e>`と`<IO>`は`e`を決めないので、`Zz`の型引数を先に見ても後に見ても通る
-- (docs/spec/types.mdの「許しのラベルを決める」)
effect Aa a where
  aa : a -> Unit

effect Zz a where
  zz : a -> Unit

names_order : (Unit -> <Aa (Unit -> <IO | e> Unit), Zz (Unit -> <e> Unit)> Unit) -> Unit
names_order f = ()

names_reversed : (Unit -> <Zz (Unit -> <e> Unit), Aa (Unit -> <IO | e> Unit)> Unit) -> Unit
names_reversed f = ()

go : (Unit -> <Aa (Unit -> <IO> Unit), Zz (Unit -> <IO> Unit)> Unit) -> Unit
go h =
  names_order h
  names_reversed h

go_reversed : (Unit -> <Zz (Unit -> <IO> Unit), Aa (Unit -> <IO> Unit)> Unit) -> Unit
go_reversed h =
  names_order h
  names_reversed h

main : Unit -> <IO> Unit
main () =
  go (fn () -> ())
  go_reversed (fn () -> ())
  println "ok"
