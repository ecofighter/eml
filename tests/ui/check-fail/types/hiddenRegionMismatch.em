-- E2001: 開くたびに別の領域になり、シグネチャの型変数とも合わない (docs/spec/types.mdの「隠した領域」)
import std.Arena (Ref, Region)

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

param : Two -> <Panic> Tok h
param (Two s _) = s

twice : Two -> Two -> <Panic> Two
twice (Two s _) (Two t _) = Two s t

swapped : Unit -> <Panic> Int
swapped () =
  let Parsed a s = parse 1
  let Parsed b t = parse 2
  let (x, a) = redeem t a
  let (y, b) = redeem s b
  x + y + close a + close b

reopened : Parsed -> <Panic> Int
reopened (Parsed a t) =
  let Parsed a u = Parsed a t
  let (x, a) = redeem t a
  x + close a

fields : List Two -> <Panic> Bool
fields bs = match bs with
  | Two s _ :: Two t _ :: _ -> same s t
  | _ -> False

same : Tok h -> Tok h -> <Panic> Bool
same (Tok a _) (Tok b _) = a == b

main : Unit -> <IO, Panic> Unit
main () = println (show (swapped ()))
