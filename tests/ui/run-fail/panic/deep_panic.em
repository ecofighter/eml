-- バックトレースは、末尾呼び出しでないどのフレームも内側から順に挙げ、同じフレームが続けば1行にまとめる
import std.Char
import std.Byte

go : Int -> <Panic> Int
go n = if n == 0 then Byte.to_int (Char.to_byte 'あ') else 1 + go (n - 1)

helper : Int -> <Panic> Int
helper n = go n * 2

main : Unit -> <IO, Panic> Unit
main () =
  println "start"
  println (show (helper 5))
