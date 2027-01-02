-- 開いた後に作った外の領域のセルは、開いた領域の値を持てる (docs/spec/types.mdの「隠した領域」)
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

f : Region g -> <Panic, Heap g> Int
f g =
  let Made a = fresh 4
  let c = ref g []
  let (t, a) = token a
  let _ = set c [t, t]
  match get c with
    | s :: _ ->
      let (x, a) = redeem s a
      x + close a
    | [] -> close a

main : Unit -> <IO, Panic> Unit
main () = println (show ((let New own = Arena.new () in finish own (fn g -> f g)) + (let New own = Arena.new () in finish own (fn g -> f g))))
