-- 多相の`Box a`を、`FileIn`と`Int`で使う。欄の型が型の引数でも、`None`の葉は受け取らない欄を`drop`で手放す
-- (docs/spec/core-ir.mdの「決定木の葉の`drop`」)。
import std.FileIn

data Box a =
  | Full Int a (Option a)
  | Empty

consume : Box a -> (a -> <IO> Unit) -> <IO, Panic> Int
consume b fin = match b with
  | Full n x o when n > 10 ->
      fin x
      (match o with
        | Some y -> fin y
        | None -> ())
      n
  | other -> match other with
      | Full n x None ->
          fin x
          n + 1
      | Full n x (Some y) ->
          fin x
          fin y
          n + 2
      | Empty -> 0

main : Unit -> <IO, Panic> Unit
main () =
  println (show (consume (Full 20 (FileIn.open "input.txt") None) FileIn.close))
  println (show (consume (Full 2 (FileIn.open "input.txt") None) FileIn.close))
  println (show (consume (Full 2 (FileIn.open "input.txt") (Some (FileIn.open "input.txt"))) FileIn.close))
  println (show (consume (Full 2 1 None) (fn _ -> ())))
