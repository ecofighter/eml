-- E2002: the row argument of the record's type reaches the type of the projected and the updated field.
effect Tick where
  tick : Unit -> Unit

data H <e> = | H { run : Unit -> <e> Int }

f : H <Tick> -> Int
f h = h.run ()

g : H <> -> H <>
g h = { h | run = fn () ->
  tick ()
  1 }

main : Unit -> <IO> Unit
main () = println "ok"
