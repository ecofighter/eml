-- An arrow written in the callee's declaration and left after the arguments is opened, also when its
-- row is a declared row variable that an argument closes (`map f`, `g h`).
-- See docs/spec/types.md 「推論」.
import std.List (map)

run_io : (List Int -> <IO> List Int) -> <IO> List Int
run_io k = k [1, 2]

through_map : (Int -> Int) -> <IO> List Int
through_map f = run_io (map f)

apply1 : (Int -> <IO> Int) -> <IO> Int
apply1 k = k 1

g : (Unit -> <e> Unit) -> Int -> <e> Int
g h x =
  h ()
  x

through_g : (Unit -> Unit) -> <IO> Int
through_g h = apply1 (g h)

main : Unit -> <IO> Unit
main () =
  println (show (through_map (fn x -> x)))
  println (show (through_g (fn () -> ())))
