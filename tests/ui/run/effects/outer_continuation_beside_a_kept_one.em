-- 内側の節が、自分の継続をデータに入れて残し、外側のhandlerの継続を再開する。
effect Y where
  multi yield1 : Int -> Unit
effect A where
  multi a1 : Unit -> Int

data It = | Done Int | More Int (Unit -> <Panic> It)

gen : Int -> <Y, Panic> Int
gen n = if n == 0 then 0 else
  yield1 n
  gen (n - 1)

walk : It -> <Panic> Int
walk t = match t with
  | Done n -> n
  | More n k -> n + walk (k ())

t1 : Unit -> <Panic> Int
t1 () =
  handle a1 () * 2 from 3 with
    | ctl a1 () k s ->
        let t = handle gen 4 with
            | ctl yield1 n j -> More (k n s) j
            | return z -> Done (k z (s + 1))
        walk t
    | return z s -> z * 100 + s

t2 : Unit -> <Panic> Int
t2 () =
  handle a1 () * 2 with
    | ctl a1 () k ->
        let t = handle gen 4 from 1 with
            | ctl yield1 n j u -> More (k n) (fn () -> j () (u + 1))
            | return z u -> Done (k (z + u))
        walk t

main : Unit -> <IO, Panic> Unit
main () =
  println (show (t1 ()))
  println (show (t2 ()))
