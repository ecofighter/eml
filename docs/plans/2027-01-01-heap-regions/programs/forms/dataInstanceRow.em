import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

class Monoid t where
  empty : t
  join : t -> t -> t

data Job <e> = Job (Unit -> <e> Int)

instance Monoid (Job <e>) where
  empty = Job (fn () -> 0)
  join (Job f) (Job g) = Job (fn () -> f () + g ())

concatAll : Monoid t => List t -> <Panic> t
concatAll xs = match xs with
  | [] -> empty
  | x :: rest -> join x (concatAll rest)

top : Ref h Int -> <Heap h, Panic> Int
top r = match concatAll [Job (fn () -> get r)] with
  | Job f -> f ()

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra -> top (ref ra 5))))
