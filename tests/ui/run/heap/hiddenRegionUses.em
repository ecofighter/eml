-- 開いた領域の値を、instance、再帰、`var`、`once`の継続、`par`で使う (docs/spec/types.mdの「隠した領域」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.Par (par)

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

effect Ask where
  once ask : Unit -> Int

instance Show Two where
  show (Two s t) = "Two ${s2 s} ${s2 t}"

s2 : Tok h -> <Panic> String
s2 (Tok n _) = show n

-- each activation has its own region; a rank-1 parameter carries tokens of any region
top : List (Tok h) -> Int -> <Panic> Int
top acc n =
  let Made a = fresh n
  let (t, a) = token a
  let m = close a
  if m > 5 then peek t else top [t] m

inVar : Unit -> <Panic> Int
inVar () =
  var total = 0
  let Two s t = Two (Tok 5 None) (Tok 6 None)
  var last = s
  last <- t
  total <- total + peek last
  total

acrossOnce : Unit -> <Ask, Panic> Int
acrossOnce () =
  let Made a = fresh 3
  let (t, a) = token a
  let n = ask ()
  let (x, a) = redeem t a
  let _ = close a
  x

inPar : Unit -> <Panic> (Int, Int)
inPar () =
  let Made a = fresh 1
  let Made b = fresh 2
  let (s, a) = token a
  let (t, b) = token b
  par (fn () -> let (x, a) = redeem s a in x + close a) (fn () -> let (x, b) = redeem t b in x + close b)


main : Unit -> <IO, Panic> Unit
main () =
  println (show (Two (Tok 1 None) (Tok 2 None)))
  println (show (top [] 0))
  println (show (inVar ()))
  println (show (handle acrossOnce () with
    | fn ask () -> 9
    | return x -> x))
  println (show (inPar ()))
