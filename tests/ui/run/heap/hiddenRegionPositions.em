-- 隠した領域はどの位置のパターンでも開け、開いた変数の範囲の中で使える (docs/spec/types.mdの「隠した領域」)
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

effect Give where
  once give : Two -> Int

param : Parsed -> <Panic> Int
param (Parsed a t) =
  let (x, a) = redeem t a
  x + close a

arms : Option Parsed -> Int -> <Panic> Int
arms p k = match p with
  | Some (Parsed a t) when peek t > k ->
    let (x, a) = redeem t a
    x + close a
  | Some (Parsed a _) -> close a
  | None -> 0

withBox : Int -> (Parsed -> <Panic> r) -> <Panic> r
withBox n f = f (parse n)

using : Int -> <Panic> Int
using n =
  use Parsed a t <- withBox n
  let (x, a) = redeem t a
  x + close a

clause : Unit -> <Panic> Int
clause () =
  handle give (Two (Tok 1 None) (Tok 2 None)) + 1 with
    | ctl give (Two s t) k -> k (peek s * 10 + peek t)
    | return x -> x * 2

returned : Unit -> <Panic> Int
returned () =
  handle (let _ = give (Two (Tok 1 None) (Tok 2 None)) in parse 6) with
    | fn give (Two s _) -> peek s
    | return (Parsed a t) -> peek t + close a

pair : Unit -> <Panic> Int
pair () =
  let (Made a, Made b) = (fresh 1, fresh 2)
  let (s, a) = token a
  let (t, b) = token b
  let (x, b) = redeem t b
  let (y, a) = redeem s a
  x + y + close a + close b

loop : List Made -> <Panic> List Int
loop bs = match bs with
  | [] -> []
  | Made a :: rest ->
    let (t, a) = token a
    let others = loop rest
    let (x, a) = redeem t a
    let _ = close a
    x :: others

rebox : Parsed -> <Panic> Parsed
rebox (Parsed a t) = Parsed a t

nested : Unit -> <Panic> Int
nested () =
  let f = fn (Parsed a t) -> peek t + close a
  let local (Two s t) = peek s + peek t
  let Made a = fresh 5
  let (t, a) = token a
  let Two u v = Two t t
  let n = close a
  f (rebox (parse n)) + local (Two t t) + peek u + peek v

inferred : Unit -> <Panic> Int
inferred () =
  let x =
    let Two s t = Two (Tok 3 None) (Tok 4 None)
    let g = fn y -> peek y
    g s + g t
  x

main : Unit -> <IO, Panic> Unit
main () =
  println (show (param (parse 3)))
  println (show (arms (Some (parse 3)) 1))
  println (show (arms (Some (parse 3)) 9))
  println (show (using 4))
  println (show (clause ()))
  println (show (returned ()))
  println (show (pair ()))
  println (show (loop [fresh 1, fresh 2, fresh 3]))
  println (show (nested ()))
  println (show (inferred ()))
