-- `return_clause_at_a_masked_origin.em`と同じで、`return`の節が大きいので展開されない。
effect Put where
  put : Int -> Unit

effect Ask where
  ask : Int -> Int

data Cell = | Cell (Unit -> <Put, Panic> Int)

asks : (Unit -> <e> Int) -> <Put, Ask, Panic | e> Int
asks p =
  let a = ask 1
  let b = ask (a + 1)
  if b > 1000 then 0 else p ()

mid : Unit -> <Put, Panic> Int
mid () =
  handle asks (fn () -> 5) with
    | ctl ask n k ->
        let r = k (n + 1)
        r * 2
    | return x ->
        let y = x + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
        put y
        y + 1

main : Unit -> <IO, Panic> Unit
main () =
  let cells = [Cell mid, Cell (fn () -> 3)]
  let r = handle (match cells with
      | [] -> 0
      | Cell f :: _ -> f ()) with
    | fn put x -> println "put \{x}"
  println (show r)
