-- 継続を2回再開すると、再開ごとに別の箱を開く。`Unr`の箱は何度でも開ける (docs/spec/types.mdの「隠した領域」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.List (append)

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

work : Unit -> <Flip, Panic> Int
work () =
  let b = flip ()
  let Made a = (let _ = flip () in fresh (if b then 1 else 2))
  let (t, a) = token a
  let (x, a) = redeem t a
  let _ = close a
  x

unr : Two -> <Flip, Panic> Int
unr b =
  let Two s _ = b
  let c = flip ()
  let Two _ t = b
  if c then peek s else peek t

all : (Unit -> <Flip, Panic> Int) -> <Panic> List Int
all f = handle f () with
  | ctl flip () k -> append (k True) (k False)
  | return x -> [x]

main : Unit -> <IO, Panic> Unit
main () =
  println (show (all work))
  println (show (all (fn () -> unr (Two (Tok 7 None) (Tok 8 None)))))
