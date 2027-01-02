-- `IO`は許しなので、`<IO | e>`と`<IO>`を等しくしても`e`は決まらない。2つの`h`の求めがそろってから決まるので、引数を見る
-- 順によらず通る (docs/spec/types.mdの「許しのラベルを決める」)
two : (Unit -> <IO | e> Unit) -> (Unit -> <e> Unit) -> <IO | e> Unit
two f g =
  f ()
  g ()

hello : Unit -> <IO> Unit
hello () = println "hello"

go : (Unit -> <IO> Unit) -> <IO> Unit
go h = two h h

main : Unit -> <IO> Unit
main () = go hello
