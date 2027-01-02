-- E2024、E3006、E2002: 古い印を外のセルに残し、`multi`の2回目の再開で別の持ち主と使う形も、閉じた領域のセルを別の領域の
-- `finish`の中で読む形も通らない (docs/spec/types.mdの「隠した領域」)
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

body : (Unit -> <e> List (Tok h)) -> (List (Tok h) -> <e> Unit) -> Owner h -> <Panic | e> Int
body rd wr a =
  match rd () with
    | [] ->
      let (t, a) = token a
      let _ = wr [t]
      close a
    | t :: _ ->
      let (x, a) = redeem t a
      x + close a

-- 1. flip after the cell is made, before the opening
cellFlipOpen : Region g -> <Flip, Panic, Heap g> Int
cellFlipOpen g =
  let c = ref g []
  let _ = flip ()
  let Made a = fresh 1
  body (fn () -> get c) (fn v -> set c v) a

-- 2. flip before the cell
flipCellOpen : Region g -> <Flip, Panic, Heap g> Int
flipCellOpen g =
  let _ = flip ()
  let c = ref g []
  let Made a = fresh 1
  body (fn () -> get c) (fn v -> set c v) a

-- 3. flip after the opening
openFlip : Region g -> <Flip, Panic, Heap g> Int
openFlip g =
  let Made a = fresh 1
  let c = ref g []
  let _ = flip ()
  body (fn () -> get c) (fn v -> set c v) a

-- 4. flip in the right side, with the cell made there too
rightSide : Region g -> <Flip, Panic, Heap g> Int
rightSide g =
  let (c, Made a) = (let c = ref g [] in let _ = flip () in (c, fresh 1))
  body (fn () -> get c) (fn v -> set c v) a

-- 5. as 4, with the function that uses the cell made before the opening
partial : Region g -> <Flip, Panic, Heap g> Int
partial g =
  let (f, Made a) = (let c = ref g [] in let _ = flip () in (body (fn () -> get c) (fn v -> set c v), fresh 1))
  f a

-- 6. a pattern with a guard: the cell is made in the guard of an earlier arm
inGuard : Region g -> Made -> <Flip, Panic, Heap g> Int
inGuard g b =
  let c = ref g None
  match b with
    | Made a when (let _ = set c (Some a) in False) -> close a
    | Made a -> close a

-- 7. the cell outlives its region, and the pattern gives it a region that nobody owns
data Cell = forall h. Cell (Ref h Int)

mk : Unit -> Cell
mk () =
  let New a = Arena.new ()
  finish a (fn rg -> Cell (ref rg 7))

readInAnother : Unit -> <Panic> Int
readInAnother () =
  let Cell r = mk ()
  let New a = Arena.new ()
  finish a (fn rg -> get r)

main : Unit -> <IO, Panic> Unit
main () = println "no"
