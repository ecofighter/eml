-- E3001: the instance is solved for a type that is decided to be `Option (Box (once Unit -> Int))` after `size o`.
data Box a = | Box { v : a }

consume : Box (once Unit -> Int) -> Int
consume b = b.v ()

fresh : Unit -> Box a
fresh () = fresh ()

class Size a where
  size : a -> Int

instance Size (Option a) where
  size o = 1

f : Unit -> <Panic> Int
f () =
  let o = Some (fresh ())
  let n = size o
  match o with
    | Some b -> n + consume b
    | None -> n

main : Unit -> <IO> Unit
main () = println "ok"
