-- E2024とE2001: 1回の呼び出しで開いた領域の値は、次の呼び出しに渡せない (docs/spec/types.mdの「隠した領域」)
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

local : Int -> <Panic> Int
local n =
  let go acc n =
    let Made a = fresh n
    let (t, a) = token a
    let m = close a
    if m > 5 then 0 else go (t :: acc) m
  go [] n

top : List (Tok h) -> Int -> <Panic> Int
top acc n =
  let Made a = fresh n
  let (t, a) = token a
  let m = close a
  if m > 5 then 0 else top (t :: acc) m

main : Unit -> <IO, Panic> Unit
main () = println "no"
