-- `s` stays alive across the call of the `multi` operation, and its type is `Box Int` at the end of the body, so the
-- continuation may be resumed twice.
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

effect Choose where
  multi choose : Unit -> Bool

kept : Unit -> <Choose, Panic> Int
kept () =
  let r = Box { v = None }
  let s = same r
  let n = if choose () then 10 else 20
  n + total (pick 0 s)

main : Unit -> <IO, Panic> Unit
main () =
  let n = handle kept () with
    | ctl choose () k -> k True + k False
    | return x -> x
  println (show n)
