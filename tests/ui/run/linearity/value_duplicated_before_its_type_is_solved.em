-- `dup` wants an unrestricted value, and the type of `r` is decided to be `Box Int` only after `dup r`.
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

dup : a -> (a, a)
dup x = (x, x)

total : Box Int -> Int
total b = match b.v with
  | Some n -> n
  | None -> 7

g : Unit -> <Panic> Int
g () =
  let r = Box { v = None }
  let (x, y) = dup r
  let w = pick 0 x
  total w + total y

main : Unit -> <IO, Panic> Unit
main () = println (show (g ()))
