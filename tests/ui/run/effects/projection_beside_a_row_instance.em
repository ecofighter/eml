-- Projecting a record leaves the row of its type as it is. `f` calls itself at a `multi` row, so its row variable has a
-- lower bound. `projected` reads a field of a second instance of `f` whose lambda carries a `once` value across a
-- `handle`, and must be accepted like `unread`, which reads no field.
effect Amb where
  multi flip : Unit -> Bool

effect Ask where
  ask : Unit -> Int

data H <e> = | H { run : Unit -> <e> Int }

f : Int -> (Unit -> <e> Int) -> <Panic> H <e>
f n k =
  if n == 0 then H { run = k }
  else
    let h1 = (f (n - 1) (fn () -> if flip () then 1 else 2) : H <Amb>)
    H { run = k }

projected : Unit -> <Panic> Int
projected () =
  let r = f 1 (fn () ->
    let l = (fn () -> 1 : once Unit -> Int)
    let v = handle ask () with
      | ctl ask () k -> k 1
    l ())
  let u = r.run
  0

unread : Unit -> <Panic> Int
unread () =
  let r = f 1 (fn () ->
    let l = (fn () -> 1 : once Unit -> Int)
    let v = handle ask () with
      | ctl ask () k -> k 1
    l ())
  0

main : Unit -> <IO> Unit
main () = println "ok"
