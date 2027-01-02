-- `par`の2つの子が、それぞれの領域にセルを作って持ち主を返す
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, Ref, NewArena (..), within, finish, ref, get)
import std.Par (par)

data T h = T (Ref h Int) (Ref h Int)
go : Arena h -> Arena g -> <Panic> Int
go a b =
  let ((p, a), (q, b)) = par (fn () -> within a (fn r -> ref r 1)) (fn () -> within b (fn r -> ref r 2))
  finish a (fn _ -> finish b (fn _ -> get p + get q))

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (go a b))
