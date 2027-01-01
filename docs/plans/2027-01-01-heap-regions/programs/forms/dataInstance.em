import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

class Monoid t where
  empty : t
  join : t -> t -> t

data Job h = Job (Unit -> <Heap h, Panic> Int)

instance Monoid (Job h) where
  empty = Job (fn () -> 0)
  join (Job f) (Job g) = Job (fn () -> f () + g ())

concatAll : Monoid t => List t -> <Panic> t
concatAll xs = match xs with
  | [] -> empty
  | x :: rest -> join x (concatAll rest)

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  let first : Job h = Job (fn () -> get r)
  match concatAll [first, Job (fn () -> get r + 1)] with
    | Job f -> f ()

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra -> top (ref ra 5))))
