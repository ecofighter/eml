-- 再帰する`data`のコールバックをrow変数で受ける。handlerの結果の型のrowに、待たせたラベルが入る
-- (docs/spec/types.mdの「推論」)
import std.Arena as Arena
import std.Arena (NewArena (..), Heap, Ref, ref, get, finish, within)
effect Flip where
  multi flip : Unit -> Int
data O <e> = O (Option (Int -> <e> O <e>)) Int
askAndRead : Ref h Int -> <Flip, Heap h, Panic> Int
askAndRead c = flip () + get c
resume : O <Panic | e> -> <Panic | e> Int
resume o = match o with
  | O (Some k) _ -> value (k 20)
  | O None n -> n
value : O <e> -> Int
value (O _ n) = n
main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let (c, a) = within a (fn r -> ref r 3)
  let (o, a) = within a (fn _ -> handle askAndRead c with
    | ctl flip () k -> O (Some k) 0
    | return x -> O None x)
  println (show (finish a (fn _ -> resume o)))
