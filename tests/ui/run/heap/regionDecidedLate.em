-- コールバックをrow変数で受ける呼び出しと、ラムダより後の引数が領域を決める呼び出し (docs/spec/types.mdの「推論」)
import std.Arena (NewArena (..), Heap, Ref, new, finish, ref, get, set, within)

both : (Unit -> <e> Int) -> <e> Int
both f = f ()

with2 : (Unit -> <Heap h | e> Int) -> Ref h Int -> <Heap h | e> Int
with2 f r = f ()

two : Unit -> <Panic> Int
two () =
  let New a = new ()
  let New b = new ()
  finish a (fn ra -> finish b (fn rb ->
    let x = ref ra 1
    let y = ref rb 2
    both (fn () -> get y + get x)))

late : Unit -> <Panic> Int
late () =
  let New a = new ()
  let New b = new ()
  finish a (fn ra -> finish b (fn rb ->
    let x = ref ra 1
    let y = ref rb 2
    with2 (fn () -> get x + get y) y + with2 (fn () -> get y + get x) x))

go : Unit -> <Panic> Int
go () =
  let New a = new ()
  let New b = new ()
  finish a (fn ra -> finish b (fn rb ->
    let x = ref ra 1
    let y = ref rb 2
    let g r = with2 (fn () -> get x) r
    g y))
-- 外の範囲で書いた呼び出しの領域は、後で開いた領域に決まらない

outer : Unit -> <Panic> Int
outer () =
  let New a = new ()
  let (c, a) = within a (fn r -> ref r 5)
  let read () = both (fn () -> get c)
  let New b = new ()
  finish a (fn _ -> finish b (fn rb -> read () + get (ref rb 1)))

main : Unit -> <IO, Panic> Unit
main () = println (show (two (), late (), go (), outer ()))
