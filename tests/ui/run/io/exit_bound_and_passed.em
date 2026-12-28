-- `exit`が戻らない値を束縛し、それを未知の関数値の一様な引数に渡す。束縛の使いには制御が届かないが、箱に入れる変換は要る。
app : (Float -> <Panic> Float) -> Int -> <IO, Panic> Float
app f n =
  if n > 100 then 0.5 else
    let v : Float = exit 3
    f v + app f (n + 1)

sel : Int -> (Float -> <Panic> Float)
sel n = if n > 5 then (fn x -> x + 1.0) else (fn x -> x * 2.0)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (app (sel 3) 0))
  println (show (app (sel 7) 0))
