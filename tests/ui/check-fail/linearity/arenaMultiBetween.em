-- E3006: `within`を待つ持ち主も、`multi`の操作をまたげない
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, close, ref)

effect Flip where
  multi flip : Unit -> Bool
go : Arena h -> <Flip, Panic> Int
go a =
  let b = flip ()
  let (p, a) = within a (fn r -> ref r 1)
  close a
  if b then 1 else 0

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (handle go a with
    | ctl flip () k -> k True
    | return x -> x))
