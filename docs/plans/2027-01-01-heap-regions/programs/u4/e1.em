import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

total : List (Ref h Int) -> Int -> <Heap h, Panic> Int
total cells acc = match cells with
  | [] -> acc
  | r :: rest -> total rest (acc + get r)

class Peek t where
  peek : t -> Int

instance Peek (List a) where
  peek xs = 7

same : Ref h Int -> Ref h Int -> Bool
same p q = p == q

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra ->
    let p = ref ra 1
    let e = []
    let n = total e 0 + total [p] 0
    (n, same p p, peek e, peek [p]))))
