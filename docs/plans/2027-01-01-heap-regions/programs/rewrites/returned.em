import std.Arena (NewArena (..), Arena, Ref, within, finish, ref, get)

data Counter = forall h. Counter (Arena h) (Ref h Int)

mk : Unit -> Counter
mk () =
  let New a = Arena.new ()
  let (r, a) = within a (fn rg -> ref rg 5)
  Counter a r

main : Unit -> <IO, Panic> Unit
main () =
  let Counter a r = mk ()
  println (show (finish a (fn _ -> get r)))
