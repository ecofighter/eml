-- E2002: 1つのコンストラクタが隠す2つの領域は別なので、片方の持ち主でもう片方のセルは読めない
-- (docs/spec/types.mdの「隠した領域」)
import std.Arena (NewArena (..), Ref, Arena, finish, within, ref, get)

data Pair = forall g h. Pair (Arena g) (Ref g Int) (Arena h) (Ref h Int)

make : Int -> Int -> Pair
make x y =
  let New a = Arena.new ()
  let (r, a) = within a (fn rg -> ref rg x)
  let New b = Arena.new ()
  let (s, b) = within b (fn rg -> ref rg y)
  Pair a r b s

main : Unit -> <IO, Panic> Unit
main () =
  let Pair a r b s = make 7 9
  println (show (finish a (fn _ -> get r)))
  println (show (finish b (fn _ -> get r + get s)))
