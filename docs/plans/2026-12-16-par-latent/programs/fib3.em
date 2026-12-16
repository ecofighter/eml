-- 3つの関数に分けた`fib`。関数ごとにコードの置き場所が違う。
fa : Int -> <Panic> Int
fa n = if n < 2 then n else fb (n - 1) + fc (n - 2)

fb : Int -> <Panic> Int
fb n = if n < 2 then n else fc (n - 1) + fa (n - 2)

fc : Int -> <Panic> Int
fc n = if n < 2 then n else fa (n - 1) + fb (n - 2)

main : Unit -> <IO, Panic> Unit
main () = println (show (fa 39))
