-- E3002、E3003: `within`の本体の中に、その持ち主はない
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, close, ref, get)

go : Arena h -> <Panic> Int
go a =
  let (x, a) = within a (fn r ->
    let p = ref r 1
    let (y, a) = within a (fn _ -> get p)
    close a
    y)
  x

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (go a))
