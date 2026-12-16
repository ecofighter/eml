import FileIn

effect Choose where
  multi choose : Unit -> Bool

effect Ask where
  ask : Unit -> Int

k : (Unit -> <e> Unit) -> Int -> <e> Int -> <e> b -> <e> b
k act a c x =
  act ()
  x

-- row-variable tail: x crosses arrows 1 and 2, both <e>
tail_var : (Unit -> <e> Unit) -> b -> <e> b
tail_var act x = k act 1 2 x

-- a local kept after the call, and the tail together with Choose
kept : (Unit -> <Choose | e> Unit) -> b -> b -> <Choose | e> (b, b)
kept act x y =
  let z = k act 1 2 x
  (z, y)

-- a handler inside an argument
in_handler : (Unit -> <Choose, Panic | e> Unit) -> b -> <Choose, Panic | e> b
in_handler act x = k act (handle ask () + 1 with
    | ctl ask () r -> r 3) 2 x

-- a linear value across row-variable arrows: an error under Choose
lin_tail : (Unit -> <Choose | e> Unit) -> <Choose, IO, Panic | e> Unit
lin_tail act =
  let f = k act 1 2 (FileIn.open "a")
  FileIn.close f

main : Unit -> <IO> Unit
main () = println "ok"
