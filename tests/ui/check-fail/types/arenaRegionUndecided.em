-- 引数の領域は、呼び出しが渡す値の型だけが決める。どの領域も許されていない所で呼ぶローカル関数と、2つの領域で使うローカル関数は
-- 通らない (docs/spec/types.mdの「推論」)
import std.Arena (NewArena (..), Ref, new, finish, ref, get, set, within)

-- 通る。`f`は呼ばれないので、領域は空である
uncalled : Unit -> Int
uncalled () =
  let New a = new ()
  let New b = new ()
  finish a (fn _ -> finish b (fn _ ->
    let f x = get x
    1))

closed : Unit -> Int
closed () =
  let New a = new ()
  let New b = new ()
  let (c, a) = within a (fn r -> ref r 1)
  let read x = get x
  finish b (fn _ -> read c) + finish a (fn _ -> 1)

twice : Unit -> <Panic> Int
twice () =
  let New a = new ()
  let New b = new ()
  finish a (fn ra -> finish b (fn rb ->
    let read x = get x
    read (ref ra 1) + read (ref rb 2)))

main : Unit -> Unit
main () = ()
