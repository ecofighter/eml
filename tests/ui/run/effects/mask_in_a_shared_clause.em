-- どの地点からも1つの関数を呼ぶ大きい節が、`mask`の付いた呼び出しを持つ。外側の2つの`S`のhandlerは特殊化で消える。
-- 渡した関数が何もしない呼び出しの`mask`は、消えたhandlerのevidenceを探さない (docs/spec/core-ir.mdの
-- 「`mask`の項目の除去」)。

effect Ask where
  ask : Int -> Int

effect S where
  put : Int -> Unit

inner : (Unit -> <S | e> Unit) -> <S, S | e> Unit
inner p = p ()

twice : (Unit -> <e> Unit) -> <S, S | e> Unit
twice p = p ()

asks : Int -> <Ask, Panic> Int
asks n = ask n * 100 + ask (n + 1)

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle (handle (handle asks 1 with
      | fn ask x ->
          let y = x + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
          inner (fn () -> ())
          twice (fn () -> ())
          y) with
    | fn put x -> println "in") with
    | fn put x -> println "out"
  println (show r)
  let r = handle (handle (handle (handle asks 1 with
      | fn ask x ->
          let y = x + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
          inner (fn () -> put y)
          twice (fn () -> put y)
          y) with
    | fn put x -> println "in \{x}") with
    | fn put x -> println "mid") with
    | fn put x -> println "out \{x}"
  println (show r)
