-- 特殊化は、`mask`の付いた末尾の呼び出し`p ()`の出どころに、`return`の節の呼び出しを作る。節の`put`は`mask`の外にある。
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
        put x
        x + 1

main : Unit -> <IO, Panic> Unit
main () =
  let cells = [Cell mid, Cell (fn () -> 3)]
  let r = handle (match cells with
      | [] -> 0
      | Cell f :: _ -> f ()) with
    | fn put x -> println "put \{x}"
  println (show r)
