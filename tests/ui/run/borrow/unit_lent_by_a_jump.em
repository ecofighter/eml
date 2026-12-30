-- `Unit`の変数を、合流するブロックの貸された引数へ渡す。
effect E where
  multi op : Int -> Int

f : Int -> (Int -> a) -> a -> a -> Int
f n g x y =
  if n <= 0 then
    let v = g 7
    n
  else
    f 0 (fn i -> (y, i)) (x, n) (y, n)

main : Unit -> <IO, Panic> Unit
main () =
  let r = f 3 (fn i ->
      handle (fn () ->
          if "" == "" then ()
          else ()) () with
        | ctl op x k -> ()
        | return z -> z) () ()
  println (show r)
