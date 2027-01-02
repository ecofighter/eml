-- 長いrowを運ぶラベルの横でも、空の領域を決めて動く (docs/spec/types.mdの「許しのラベルを決める」)
import std.Arena (Ref)

effect Ask a where
  ask : Unit -> a

effect Tick where
  tick : Unit -> Int

split : (Unit -> <Ask (Unit -> <e> Int)> Int) -> (Unit -> <e> Int)
split f = fn () -> handle f () with | fn ask () -> (fn () -> seven ())

seven : Unit -> <e> Int
seven () = 7

none : Option (Ref x Int) -> Int
none o = 3

asks : Int -> Unit -> <Ask (Unit -> <Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick, Tick> Int)> Int
asks n () =
  let h = ask ()
  n

top : Int -> <Panic> Int
top r =
  let apply f =
    let g = split (fn () -> f ())
    let k = fn () -> g ()
    let k2 = fn () -> k ()
    0
  let z = none None
  apply (asks r) + z

main : Unit -> <IO, Panic> Unit
main () =
  println (show (top 5))
