-- `f{H}`の本体は、`return`の節を通して、ほかのエフェクトのevidenceを読む (docs/spec/core-ir.mdの「handler の複製」)
effect Pick where
  multi pick : Unit -> Int

effect Ask where
  multi ask : Unit -> Int

inner : Unit -> <Ask, IO, Panic> Int
inner () =
  handle 5 with
    | ctl pick () k -> k 1 + k 2
    | return x -> x + ask ()

deep : Unit -> <Ask, IO, Panic> Int
deep () =
  let r = inner ()
  println "after \{r}"
  r + 1

main : Unit -> <IO, Panic> Unit
main () =
  let v = handle deep () with
    | ctl ask () k -> k 10 + k 20
  println "\{v}"
