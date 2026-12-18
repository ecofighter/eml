-- E2002: `std.Par`の集まりの関数のコールバックは`IO`を起こせない
import std.Array
import std.Par

main : Unit -> <IO, Panic> Unit
main () =
  let xs = Par.tabulate 10 (fn i -> i)
  let ys = Par.map (fn x ->
    println (show x)
    x) xs
  println (show (Array.length ys))
