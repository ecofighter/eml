-- 内側のhandlerの経路がすべて末尾の呼び出しで、`never`の節の本体が外側のhandlerの継続の再開だけである。
effect E where
  multi ask : Unit -> Int
  op : Int -> Int
effect F where
  g : Unit -> Int
  never stop : Int -> a

loop : Int -> <F, Panic> Int
loop n = if n == 0 then stop 4 else loop (n - 1)

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle ask () + 1 from 5 with
    | ctl op x k s -> k x s
    | ctl ask () k s ->
        handle loop 3 from 9 with
          | ctl g () j t -> j t (t + 1)
          | ctl stop x t -> k x t
          | return x t -> x
    | return x s -> x * 1000 + s
  println (show r)
