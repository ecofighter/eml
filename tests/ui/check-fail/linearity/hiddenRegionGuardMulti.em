-- E3006: 開いた後のガードは、持ち主を持ったまま`multi`の操作を行えない (docs/spec/types.mdの「隠した領域」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)

data Tok h = | Tok Int (Option (Ref h Int))

data Owner h : Lin = | Owner Int (Option (Region h))

data Made = | forall h. Made (Owner h)

data Parsed = | forall h. Parsed (Owner h) (Tok h)

data Two = | forall h. Two (Tok h) (Tok h)

fresh : Int -> <Panic> Made
fresh n = Made (Owner n None)

token : Owner h -> <Panic> (Tok h, Owner h)
token (Owner n r) = (Tok n None, Owner (n + 1) r)

-- a token is good only with its owner
redeem : Tok h -> Owner h -> <Panic> (Int, Owner h)
redeem (Tok k _) (Owner n r) = (k * 100 + n, Owner n r)

close : Owner h -> <Panic> Int
close (Owner n _) = n

parse : Int -> <Panic> Parsed
parse n =
  let Made a = fresh n
  let (t, a) = token a
  Parsed a t

peek : Tok h -> <Panic> Int
peek (Tok k _) = k

effect Flip where
  multi flip : Unit -> Bool

f : Parsed -> <Flip, Panic> Int
f p = match p with
  | Parsed a t when flip () -> close a
  | Parsed a t -> peek t + close a

g : Two -> <Flip, Panic> Int
g p = match p with
  | Two s t when flip () -> peek s
  | Two s t -> peek t

main : Unit -> <IO, Panic> Unit
main () = println "no"
