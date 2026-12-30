-- 引数をまだ待つ関数を`par`の子にすると、子は部分適用を作るだけで、操作は組から取り出して呼ぶ所のhandlerに届く。
import std.Par (par)

effect Ask where
  once ask : Unit -> Int

late : Unit -> Int -> <Ask, Panic> Int
late u n = ask () + n

scaled : Int -> Unit -> Int -> <Ask, Panic> Int
scaled m u n = ask () * m + n

keep : a -> Unit -> b -> <Ask, Panic> (a, b, Int)
keep x u y = (x, y, ask ())

inner : Int -> Unit -> <Panic> (Int -> <Ask, Panic> Int)
inner m u = fn n -> ask () + n + m

one : Unit -> <Panic> Int
one u = 1

both : Int -> <Ask, Panic> Int
both m =
  let (f, x) = par late one
  let (g, h) = par (scaled m) (inner m)
  let (k, (y, l)) = par (keep "a") (fn () -> (x, late ()))
  let (_, b, c) = k y
  f x + g x + h x + b + c + l y

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle both 2 with
    | ctl ask () k -> k 41
  println (show r)
