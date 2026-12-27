-- 内側と外側のhandlerは特殊化で消える。渡した関数が何もしない呼び出しの`mask`は、消えたhandlerのevidenceを探さない。

effect S where
  put : Int -> Unit

inner : (Unit -> <S | e> Unit) -> <S, S | e> Unit
inner p = p ()

twice : (Unit -> <e> Unit) -> <S, S | e> Unit
twice p = p ()

main : Unit -> <IO> Unit
main () =
  handle (handle inner (fn () -> ()) with
    | fn put x -> println "in") with
    | fn put x -> println "out"
  handle (handle inner (fn () -> put 1) with
    | fn put x -> println "in") with
    | fn put x -> println "out"
  handle (handle twice (fn () -> ()) with
    | fn put x -> println "in") with
    | fn put x -> println "out"
  handle (handle (handle twice (fn () -> put 1) with
    | fn put x -> println "in") with
    | fn put x -> println "mid") with
    | fn put x -> println "out"
  println "ok"
