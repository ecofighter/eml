-- A projected function field performs the effects of the row argument of the record's type, beside the labels the
-- declaration writes.
effect Ask where
  ask : Unit -> Int

data H <e> = | H { run : Unit -> <Ask | e> Int, name : String }

twice : H <e> -> <Ask, Panic | e> Int
twice h =
  let first = h.run ()
  first * 10 + h.run ()

main : Unit -> <IO, Panic> Unit
main () =
  let h = H { run = (fn () ->
    println "run"
    ask ()), name = "loud" }
  let n = handle h.run () with
    | ctl ask () k -> k 4
  println "\{h.name} \{n}"
  let quiet = { h | run = fn () -> ask () + 1 }
  let m = handle twice quiet with
    | ctl ask () k -> k 6
  println "\{quiet.name} \{m}"
