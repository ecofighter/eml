-- A list literal with a `multi` operation among its calls: the continuation resumed twice copies the elements
-- built so far, and each resumption finishes its own list.
import std.List

effect Pick where
  multi pick : Unit -> Int

f : Int -> <Panic> Int
f x = x + 1

lit : Int -> <Pick, Panic> List Int
lit n = if n < 0 then lit (n + 1) else [f 0, f 1, f 2, f 3, f 4, f 5, f 6, f 7, f 8, f 9, pick (), f 11]

all : Unit -> <Panic> List (List Int)
all () =
  handle lit 0 with
    | return v -> [v]
    | ctl pick () k -> List.append (k 100) (k 200)

main : Unit -> <IO, Panic> Unit
main () = println (show (all ()))
