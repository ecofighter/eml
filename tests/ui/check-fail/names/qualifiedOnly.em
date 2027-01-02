-- 修飾子でだけ引ける名前を、修飾子なしで書く。書ける綴りをhelpで示す
import std.Arena as Arena
import std.List

opened : Unit -> Int
opened () =
  let New a = Arena.new ()
  Arena.finish a (fn _ -> 1)

total : Ref h Int -> <Heap h> Int
total r = Arena.get r

sizes : List Int -> List Int
sizes xs = sort xs

main : Unit -> Unit
main () = ()
