-- The Kind of `r` is judged on the type it has at the end of the body. `same r` is checked while the type argument of
-- `Box` is open, and `total` decides it to be `Int` later, so `r` may be used three times.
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

same : a -> a
same x = x

total : Box Int -> Int
total b = match b.v with
  | Some n -> n
  | None -> 7

g : Unit -> <Panic> Int
g () =
  let r = Box { v = None }
  let s = same r
  let w = pick 0 r
  total w + total r + total s

main : Unit -> <IO, Panic> Unit
main () = println (show (g ()))
