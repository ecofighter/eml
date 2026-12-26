-- A type argument that an instance solves must be unrestricted. The type of `r.v` is open at `size r.v` and is `Option Int`
-- at the end of the body.
-- `pick` also runs at a `once` type, so its type argument has the lower bound `Lin`, which says nothing about `r`.
data Box a = | Box { v : Option a }

pick : Int -> Box a -> Box a
pick n x =
  if n == 0 then x
  else
    let Box { v } = pick 0 (Box { v = Some (fn () -> 1 : once Unit -> Int) })
    let m = match v with
      | Some k -> k ()
      | None -> 0
    x

total : Box Int -> Int
total b = match b.v with
  | Some n -> n
  | None -> 7

class Size a where
  size : a -> Int

instance Size (Option a) where
  size o = 1

g : Unit -> <Panic> Int
g () =
  let r = Box { v = None }
  let n = size r.v
  n + total (pick 0 r)

main : Unit -> <IO, Panic> Unit
main () = println (show (g ()))
