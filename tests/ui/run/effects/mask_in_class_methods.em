-- `mask`がクラスのメソッド、rowの変数を持つメソッドの既定の実装、辞書を受ける関数の中にある。渡した関数が何もしなければ、
-- handlerは特殊化で消える。操作を行えば、`mask`が飛ばした次のhandlerに届く。

effect S where
  put : Int -> Unit

effect M where
  never quit : Int -> a
  ask : Unit -> Int

class Runner a where
  go : a -> (Unit -> <e> Unit) -> <S | e> Unit
  gom : a -> (Unit -> <e> Unit) -> <M | e> Unit
  gom x p = p ()

data A =
  | A

data B =
  | B

instance Runner A where
  go _ p = p ()

instance Runner B where
  go _ p =
    p ()
    p ()
  gom _ p =
    p ()
    p ()

both : Runner a => a -> (Unit -> <e> Unit) -> <S, M | e> Unit
both x p =
  go x p
  gom x p

main : Unit -> <IO> Unit
main () =
  handle go A (fn () -> ()) with
    | fn put x -> println "p1"
  handle (handle go B (fn () -> put 1) with
    | fn put x -> println "in") with
    | fn put x -> println ("out " ++ show x)
  handle gom A (fn () -> ()) with
    | ctl quit x -> println "q"
    | fn ask () -> 1
  handle (handle gom B (fn () -> println (show (ask ()))) with
    | ctl quit x -> println "qin"
    | fn ask () -> 1) with
    | ctl quit x -> println "qout"
    | fn ask () -> 2
  handle (handle gom B (fn () -> quit 3) with
    | ctl quit x -> println "qin"
    | fn ask () -> 1) with
    | ctl quit x -> println ("qout " ++ show x)
    | fn ask () -> 2
  handle (handle (handle (handle both B (fn () -> put (ask ())) with
    | fn put x -> println ("in " ++ show x)) with
    | ctl quit x -> println "qin"
    | fn ask () -> 1) with
    | fn put x -> println ("out " ++ show x)) with
    | ctl quit x -> println ("qout " ++ show x)
    | fn ask () -> 2
  handle (handle (handle (handle both A (fn () -> quit 4) with
    | fn put x -> println ("in " ++ show x)) with
    | ctl quit x -> println "qin"
    | fn ask () -> 1) with
    | fn put x -> println ("out " ++ show x)) with
    | ctl quit x -> println ("qout " ++ show x)
    | fn ask () -> 2
  println "ok"
