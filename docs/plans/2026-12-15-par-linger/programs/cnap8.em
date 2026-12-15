-- 0.2秒眠るCの`usleep`を8つの葉に持つ、深さ7の`par`の列。何も盗まない待ちの行である。
import Std.Par

link on linux "libc.so.6"

extern "C" pure symbol "usleep" nap : Int as int -> <Panic> Int as int

go : Int -> <Panic> Int
go n =
  if n == 0 then nap 200000
  else
    let (a, b) = Par.par (fn () -> go (n - 1)) (fn () -> nap 200000)
    a + b

main : Unit -> <IO, Panic> Unit
main () = println (show (go 7))
