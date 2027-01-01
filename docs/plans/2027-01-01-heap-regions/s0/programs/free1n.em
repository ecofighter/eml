import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

effect Ask a where
  ask : Unit -> a

effect Tick where
  tick : Unit -> Int

split : (Unit -> <Ask (Unit -> <e> Int)> Int) -> (Unit -> <e> Int)
split f = fn () -> handle f () with | fn ask () -> (fn () -> todo2 ())

todo2 : Unit -> <e> Int
todo2 () = 7

none : Option (Ref x Int) -> Int
none o = 3

asks : Int -> Unit -> <Ask (Unit -> <Tick> Int)> Int
asks n () = 
  let h = ask ()
  n

top : Int -> <Panic> Int
top r =
  let apply f =
    let g = split (fn () -> f ())
    let k = fn () -> g ()
    0
  let z = 0
  apply (asks r) + z

run1 : (Unit -> <Tick | e> Int) -> <e> Int
run1 f = handle f () with | fn tick () -> 1

main : Unit -> <IO, Panic> Unit
main () =
  println (show (top 5))
