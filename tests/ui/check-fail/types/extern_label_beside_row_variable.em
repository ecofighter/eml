-- E2001: `IO`はrowに1回しか数えないので、1つ目の`h`の`<IO>`は`e`が`<>`でも`<IO>`でも合う。単一化は`<>`を選び、2つ目の
-- `h`の`<IO>`を見ても選び直さない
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
