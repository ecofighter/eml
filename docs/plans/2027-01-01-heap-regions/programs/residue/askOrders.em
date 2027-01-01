import std.Arena as Arena
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

effect Ask a where
  ask : Unit -> a

one : Option (Ref x Int) -> (Unit -> <Heap x> Int) -> <Ask (Ref x Int), Heap x> Int
one _ f = f () 

same : Ref h Int -> Ref h Int -> Int
same a b = 0

kFirst : Ref h Int -> <Heap h> Int
kFirst r =
  let k () =
    let v = one None (fn () -> get r)
    j ()
  and j () = same (ask ()) r
  get r

jFirst : Ref h Int -> <Heap h> Int
jFirst r =
  let j () = same (ask ()) r
  and k () =
    let v = one None (fn () -> get r)
    j ()
  get r

take : ((Unit -> <e> Int) -> <e> Int) -> (Unit -> <e> Int) -> Int
take f g = 0

viaTake : Ref h Int -> <Heap h> Int
viaTake r =
  let w = take (fn g ->
    let n = g ()
    one None (fn () -> get r)) (fn () -> same (ask ()) r)
  get r

viaPick : Ref h Int -> <Heap h> Int
viaPick r =
  let k g =
    let n = g ()
    one None (fn () -> get r)
  let w = [k]
  let q = fn () -> k (fn () -> same (ask ()) r)
  get r

top : Ref h Int -> (Ref h Int -> <Ask (Ref h Int), Heap h> Int) -> <Heap h> Int
top r f = handle f r with
  | fn ask () -> r

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g ->
    let r = ref g 3
    (kFirst r, jFirst r, viaTake r, viaPick r))))
