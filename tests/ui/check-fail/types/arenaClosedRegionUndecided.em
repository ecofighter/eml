-- 閉じた領域のセルを、コールバックをrow変数で受ける関数を通して読む。`e`に入ったラベルも今のrowに要る
import std.Arena (NewArena (..), Arena, Heap, Ref, new, finish, ref, get, set, within)
both : (Unit -> <e> Int) -> <e> Int
both f = f ()
bad : Unit -> <Panic> Int
bad () =
  let New a = new ()
  let New b = new ()
  let (d, b) = within b (fn r -> ref r 2)
  let read x = get x
  let one = finish b (fn _ -> 0)
  finish a (fn _ -> both (fn () -> read d))
bad2 : Unit -> <Panic> Int
bad2 () =
  let New a = new ()
  let New b = new ()
  let (d, b) = within b (fn r -> ref r 2)
  let one = finish b (fn _ -> 0)
  let go n x = if n == 0 then get x else go (n - 1) x
  finish a (fn _ -> go 1 d)
main : Unit -> <IO, Panic> Unit
main () = println (show (bad (), bad2 ()))
