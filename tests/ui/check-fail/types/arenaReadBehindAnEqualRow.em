-- E2001: 2つの領域の`put`が同じrowに入り、閉じた領域を読む関数が外の領域の名前で`put2`に届く。領域の違いは、rowが等しいと
-- 分かった後の確かめで見つかる (docs/spec/types.mdの「許しのラベルを決める」)
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

effect Put a where
  put : a -> Int

effect Put2 a where
  put2 : a -> Int

top : Ref h Int -> Ref g Int -> (Unit -> <Heap h> Int) -> (Unit -> <Heap g> Int) -> <Put2 (Unit -> <Heap h> Int), Panic> Int
top r s p q =
  let w () = p ()
  let w2 () = q ()
  let later k =
    let z () = k ()
    z ()
  let later2 k =
    let z () = k ()
    z ()
  let later3 k =
    let z () = k ()
    z ()
  handle later (fn () -> put w) + later2 (fn () -> put w2) with
    | fn put f -> later3 (fn () -> put2 f)

inner : Ref h Int -> <Put2 (Unit -> <Heap h> Int), Heap h, Panic> Int
inner r =
  let New b = Arena.new ()
  finish b (fn rb ->
    let s = ref rb 1111
    top r s (fn () -> get r) (fn () -> get s))

collect : Ref h Int -> <Heap h, Panic> List (Unit -> <Heap h> Int)
collect r =
  handle inner r with
    | return _ -> []
    | ctl put2 f k -> f :: k 1

callAll : Ref h Int -> List (Unit -> <Heap h> Int) -> <Heap h> List Int
callAll r fs = match fs with
  | [] -> []
  | f :: rest -> f () :: callAll r rest

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra ->
    let r = ref ra 7
    let fs = collect r
    let New c = Arena.new ()
    finish c (fn rc ->
      let t = ref rc 9999
      callAll r fs))))
