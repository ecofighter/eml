-- `k r` captures `r`, whose type is open there and is `Box Int` at the end of the body, so `resumed` may be called twice.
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

effect Choose a where
  multi choose : Unit -> a

twice : Unit -> <Panic> Int
twice () =
  let r = Box { v = None }
  let answer = handle choose () from 100 with
    | ctl choose () k s ->
        let resumed = k r
        resumed (s + 1) + resumed (s + 2)
    | return x s -> s + total (pick 0 x)
  answer + total r

main : Unit -> <IO, Panic> Unit
main () = println (show (twice ()))
