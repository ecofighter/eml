-- 再開のたびに新しい領域を作る
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), finish, ref, get)
import std.List

effect Flip where
  multi flip : Unit -> Bool

all : (Unit -> <Flip, Panic> Int) -> <Panic> List Int
all f = handle f () with
  | ctl flip () k -> List.append (k True) (k False)
  | return x -> [x]

go : Unit -> <Flip, Panic> Int
go () =
  let c = flip ()
  let New a = Arena.new ()
  finish a (fn r -> get (ref r (if c then 1 else 2)))

main : Unit -> <IO, Panic> Unit
main () =
  println (show (all go))
