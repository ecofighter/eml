-- 1,000,000,000バイトの列を8つの葉が`Bytes.find`で走査する。約1 GBを使う。
import Std.Par
import Std.Bytes
import Std.Byte

leaf : Bytes -> Bytes -> <Panic> Int
leaf needle big =
  match Bytes.find needle big with
    | Some i -> i
    | None -> 0 - 1

go : Int -> Bytes -> Bytes -> <Panic> Int
go n needle big =
  if n == 0 then leaf needle big
  else
    let (a, b) = Par.par (fn () -> go (n - 1) needle big) (fn () -> leaf needle big)
    a + b

main : Unit -> <IO, Panic> Unit
main () =
  let big = Bytes.make 1000000000 (Byte.wrap 0)
  let needle = Bytes.push (Byte.wrap 2) (Bytes.make 3 (Byte.wrap 1))
  println (show (go 7 needle big))
