-- As in value_used_before_its_type_is_solved.em, but a lambda captures `r`. Its type is `Box Int` at the end of the body,
-- so the lambda may be called twice.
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
  let h = fn n -> n + total (pick 0 r)
  h 1 + h 2

main : Unit -> <IO, Panic> Unit
main () = println (show (g ()))
