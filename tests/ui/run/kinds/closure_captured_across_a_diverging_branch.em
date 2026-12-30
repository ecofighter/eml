-- `once`の関数を捕まえた閉包を渡す再帰の、片方の枝が戻らない。
f : Int -> (once Int -> Int -> Int) -> a -> <Panic> a
f n g x =
  if n <= 0 then
    let v = g 0
    x
  else
    let v = f 0 (if n > 5 then panic "" else fn a b -> 1) [x]
    panic "stuck"

main : Unit -> <IO, Panic> Unit
main () = println (show (f 0 (fn a b -> 9) True))
