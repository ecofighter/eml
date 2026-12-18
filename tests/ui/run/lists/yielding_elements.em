-- A list literal whose 20 elements each perform an operation: every element yields in the middle of the literal, and
-- the resumed literal keeps its length, its values and their order. The literal is handled twice.
import std.List

effect Tick where
  tick : Int -> Int

g : Unit -> <Tick, Panic> List Int
g () =
  [tick 0, tick 1, tick 2, tick 3, tick 4, tick 5, tick 6, tick 7, tick 8, tick 9, tick 10, tick 11, tick 12, tick 13, tick 14, tick 15, tick 16, tick 17, tick 18, tick 19]

runner : List (Unit -> <Tick, Panic> List Int) -> <IO, Panic> Unit
runner acts = match acts with
  | [] -> ()
  | act :: rest ->
    let xs = handle act () with
      | ctl tick x k -> k (x + 1)
    println (show (List.length xs))
    println (show (List.fold (fn a b -> a + b) 0 xs))
    println (show (List.take 3 xs))
    runner rest

main : Unit -> <IO, Panic> Unit
main () = runner [g, g]
