-- 合わない型引数の中で、rowが自分自身を含もうとする。単一化をやり直さずに終わる
-- (docs/spec/types.mdの「呼び出しの包含を解く」)
effect J where
  j : Unit -> Int

effect K a where
  k : Unit -> a

effect W a where
  w : Unit -> a

f : (Unit -> <W (Unit -> <J | y> Int) | z> Int) -> (Unit -> <y> Int) -> <z> Int
f a b = 0

g : (Unit -> <W (Unit -> <K (Unit -> <y> Int) | e> Int) | e> Int) -> (Unit -> <y> Int) -> Unit
g a b = ()

top : Unit -> Int
top () =
  let v = fn () -> 1
  let u = fn () -> 1
  let i () = f (fn () -> v ()) u
  let q = g v u
  i ()

main : Unit -> <IO, Panic> Unit
main () = println (show (top ()))
