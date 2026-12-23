-- 局所のクロージャは、使うたびに`Some`に入れて`Option (once ...)`の位置に渡せる。`g`を読む式で、`g`自身の矢印が
-- 広がるためである (docs/spec/types.mdの「値を読む式の矢印の線形性」)。
run_opt : Option (once Unit -> String) -> String
run_opt o =
  match o with
    | Some f -> f ()
    | None -> "none"

main : Unit -> <IO> Unit
main () =
  let s = "a" ++ "b"
  let g = fn () -> s
  println (g ())
  println (run_opt (Some g))
