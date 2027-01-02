-- docs/spec/stdlib.mdの「`std.Arena`」とdocs/spec/types.mdの「隠した領域」の例。文書の例を変えるときは、ここも変える
import std.Arena (Arena, Region, Ref, Heap, NewArena (..), within, finish, ref, get, set)
import std.Par

-- 本体の中でセルを作って使う
bump : Ref h Int -> <Heap h, Panic> Unit
bump r = set r (get r + 1)

counted : Unit -> <Panic> Int
counted () =
  let New a = Arena.new ()
  finish a (fn rg ->
    let r = ref rg 0
    bump r
    bump r
    get r)

-- 持ち主とセルを1つの値で返す
data Stack = forall h. Stack (Arena h) (Ref h (List Int))

empty : Unit -> Stack
empty () =
  let New a = Arena.new ()
  let (top, a) = within a (fn rg -> ref rg [])
  Stack a top

push : Stack -> Int -> Stack
push (Stack a top) x =
  let ((), a) = within a (fn _ -> set top (x :: get top))
  Stack a top

items : Stack -> List Int
items (Stack a top) = finish a (fn _ -> get top)

-- 領域と表を隠す型。使う側は、開いて自分の`within`を書く
data Tab h = Tab (Ref h Int) (Ref h Int)

data NewTab = forall h. NewTab (Arena h) (Tab h)

newTab : Unit -> NewTab
newTab () =
  let New a = Arena.new ()
  let (tab, a) = within a (fn rg -> Tab (ref rg 1) (ref rg 2))
  NewTab a tab

total : Tab h -> <Heap h, Panic> Int
total (Tab left right) = get left + get right

-- `par`の前に読んで、値を渡す
parallel : Unit -> <Panic> (Int, Int)
parallel () =
  let New a = Arena.new ()
  finish a (fn rg ->
    let r = ref rg 1
    let v = get r
    Par.par (fn () -> v) (fn () -> v + 1))

-- 失敗を`within`の本体の中で捕まえれば、後でも領域を使える
check : Ref h Int -> <Heap h, Panic> Unit
check r =
  set r (get r + 1)
  if get r > 1 then panic "too large" else ()

guarded : Unit -> <Panic> (Bool, Int)
guarded () =
  let New a = Arena.new ()
  let ((r, failed), a) = within a (fn rg ->
    let r = ref rg 1
    (r, match try_panic (fn () -> check r) with | Ok _ -> False | Err _ -> True))
  (failed, finish a (fn _ -> get r))

main : Unit -> <IO, Panic> Unit
main () =
  println (show (counted ()))
  println (show (items (push (push (empty ()) 1) 2)))
  let NewTab a tab = newTab ()
  println (show (finish a (fn _ -> total tab)))
  println (show (parallel ()))
  println (show (guarded ()))
