-- An element of a `var` array must be unrestricted. The type of `r` is open at the assignment and is `Box Int` at the end of
-- the body.
-- `pick` also runs at a `once` type, so its type argument has the lower bound `Lin`, which says nothing about `r`.
import std.Array
import std.MutArray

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

store : Int -> <Panic> Int
store n =
  let r = Box { v = None }
  let size =
    var a = MutArray.empty ()
    if n > 0 then a[0] <- r else ()
    Array.length (MutArray.freeze a)
  size + total (pick 0 r)

g : Unit -> <Panic> Int
g () = store 0

main : Unit -> <IO, Panic> Unit
main () = println (show (g ()))
