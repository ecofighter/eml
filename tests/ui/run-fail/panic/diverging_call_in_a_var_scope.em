-- `var`の範囲の中の戻らない呼び出しが、範囲の外の変数を手放す。
f : a -> Int -> <Panic> Int
f x n =
  var m = 1
  panic "stuck"

main : Unit -> <IO, Panic> Unit
main () = println (show (f 1 2))
