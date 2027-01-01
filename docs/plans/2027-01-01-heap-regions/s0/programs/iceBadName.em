effect Ask where
  ask : Unit -> Int

run : (Unit -> <Ask | e> Int) -> <e> Int
run action =
  handle action () with
    | fn 1 () -> 1

main : Unit -> <IO> Unit
main () = println "a"
