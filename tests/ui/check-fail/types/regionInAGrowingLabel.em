-- E2005とE2002: ラベルの型引数が育つ本体に、決まっていない領域がある。領域を決めても、誤りのない本体として通さない
-- (docs/spec/types.mdの「許しのラベルを決める」)
import std.Arena (Ref)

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
  let z = none None
  i ()

main : Unit -> <IO, Panic> Unit
main () = println (show (top ()))

none : Option (Ref x Int) -> Int
none o = 3
