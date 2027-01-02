-- E3006: `Lin`の箱も、開いた中身も、`multi`の操作を越えて持てない (docs/spec/types.mdの「隠した領域」)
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

boxFirst : Unit -> <Flip, Panic> Int
boxFirst () =
  let b = fresh 1
  let _ = flip ()
  let Made a = b
  close a

openedFirst : Unit -> <Flip, Panic> Int
openedFirst () =
  let Made a = fresh 1
  let _ = flip ()
  close a

main : Unit -> <IO, Panic> Unit
main () = println "no"
