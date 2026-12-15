-- カットオフ2の`pfib 30`の葉をCの`cos`に替えたもの。
import Std.Par
import Std.Float

link on linux "libm.so.6"

extern "C" pure symbol "cos" ccos : Float -> Float

pfib : Int -> <Panic> Float
pfib n =
  if n < 2 then ccos (Float.of_int n)
  else
    let (a, b) = Par.par (fn () -> pfib (n - 1)) (fn () -> pfib (n - 2))
    a + b

main : Unit -> <IO, Panic> Unit
main () = println (Float.to_fixed 3 (pfib 30))
