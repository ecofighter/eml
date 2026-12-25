-- `Lin`のファイルが入れ子の持ち主の下にあり、ガードの`switch`の前で2つの持ち主を解く。ファイルは`dup`されず、ガードの真の辺でも偽の辺の先でも閉じる。
import std.FileIn
import std.String

data Job =
  | Read FileIn.FileIn Int
  | Idle

data Wrap =
  | Wrap Job String
  | Bare Int

data Box a = | Box a

hide : Int -> a -> <Panic> Box a
hide n x = if n <= 0 then Box x else hide (n - 1) x

big : Int -> Bool
big n = n > 10

finish : Job -> <IO> Int
finish job = match job with
  | Read h n ->
      FileIn.close h
      n
  | Idle -> 0

lens : String -> Int -> <Panic> Int
lens s n = if n == 0 then String.byte_length s else lens s (n - 1)

f : Wrap -> <IO, Panic> Int
f w = match w with
  | Wrap (Read h n) s when big n ->
      FileIn.close h
      n + lens s 1
  | Wrap j s -> finish j + lens s 1
  | Bare k -> k

main : Unit -> <IO, Panic> Unit
main () =
  let Box g = hide 0 f
  println (show (g (Wrap (Read (FileIn.open "input.txt") 1) "ab")))
  println (show (g (Wrap (Read (FileIn.open "input.txt") 20) "ab")))
  println (show (g (Bare 5)))
