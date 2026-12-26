-- `mask`の付いた呼び出しを含む`multi`の継続を取り出し、ほかのhandlerの下で再開する。操作は、再開した所のhandlerのうち、
-- `mask`が飛ばした次のhandlerに届く。

effect S where
  put : Int -> Unit

effect M where
  never quit : Int -> a
  ask : Unit -> Int

effect Y where
  multi pause : Unit -> Unit

data Saved =
  | Saved (Unit -> <S, S, M, M, IO, Panic> Saved)
  | Done

g : (Unit -> <e> Unit) -> <S, M | e> Unit
g p = p ()

work : Int -> <Y, S, S, M, M, IO, Panic> Saved
work n =
  pause ()
  g (fn () -> ())
  g (fn () -> put (ask () + n))
  pause ()
  g (fn () -> ())
  if n > 0 then g (fn () -> quit n) else ()
  put 100
  Done

gen : Int -> <S, S, M, M, IO, Panic> Saved
gen n =
  handle work n with
    | ctl pause () k -> Saved k

under : String -> Int -> (Unit -> <S, S, M, M, IO, Panic> Saved) -> <IO, Panic> Saved
under name v f =
  handle (handle (handle (handle f () with
    | fn put x -> println (name ++ " s-in " ++ show x)) with
    | ctl quit x ->
        println (name ++ " q-in " ++ show x)
        Done
    | fn ask () -> v) with
    | fn put x -> println (name ++ " s-out " ++ show x)) with
    | ctl quit x ->
        println (name ++ " q-out " ++ show x)
        Done
    | fn ask () -> v + 1

step : String -> Int -> Saved -> <IO, Panic> Saved
step name v s =
  match s with
    | Saved k -> under name v (fn () -> k ())
    | Done ->
        println "done"
        Done

main : Unit -> <IO, Panic> Unit
main () =
  let a = under "a" 10 (fn () -> gen 0)
  let b = step "b" 20 a
  let c = step "c" 30 b
  let _ = step "d" 40 c
  let a = under "a" 10 (fn () -> gen 5)
  let b = step "b" 20 a
  let c = step "c" 30 b
  let _ = step "d" 40 c
  println "ok"
