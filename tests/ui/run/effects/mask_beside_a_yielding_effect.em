-- 渡した関数が、`mask`の飛ばすSとは別のエフェクトTの操作を行う。呼び出しはyieldするので、Sの項目は残る。その項目が数える
-- handlerも残り、Sの操作は飛ばした次のhandlerに届く。

effect S where
  put : Int -> Unit

effect T where
  tick : Unit -> Unit

g : (Unit -> <T | e> Unit) -> <S, T | e> Unit
g p = p ()

g2 : (Unit -> <T | e> Unit) -> <S, T | e> Unit
g2 p =
  p ()
  put 5

wrap : (Unit -> <T | e> Unit) -> <S, T | e> Unit
wrap p =
  g p
  put 6

data Box =
  | Box (Unit -> <T, S, IO> Unit)

viabox : Box -> <S, T, S, IO> Unit
viabox b =
  match b with
    | Box p -> p ()

tp : Int -> <T, S | e> Unit
tp n =
  tick ()
  put n

main : Unit -> <IO> Unit
main () =
  handle (handle g (fn () -> tick ()) with
    | fn put x -> println "p") with
    | fn tick () -> println "t1"
  handle (handle g (fn () -> tick ()) with
    | fn put x -> println "p") with
    | ctl tick () k ->
        println "t2"
        k ()
        println "t2 after"
  handle (handle (handle g2 (fn () -> put 7) with
    | fn put x -> println ("in " ++ show x)) with
    | fn tick () -> println "t3") with
    | fn put x -> println ("out " ++ show x)
  handle (handle (handle wrap (fn () -> tp 7) with
    | fn put x -> println ("in " ++ show x)) with
    | fn put x -> println ("out " ++ show x)) with
    | fn tick () -> println "t4"
  handle (handle (handle viabox (Box (fn () -> tp 8)) with
    | fn put x -> println ("in " ++ show x)) with
    | fn put x -> println ("out " ++ show x)) with
    | fn tick () -> println "t5"
  handle (handle (handle viabox (Box (fn () -> tick ())) with
    | fn put x -> println ("in " ++ show x)) with
    | fn put x -> println ("out " ++ show x)) with
    | fn tick () -> println "t6"
  println "ok"
