-- 領域を閉じた後か、ほかの領域の`finish`の中で、その領域のセルを読む関数を呼ぶ形を断る (E2002)。パターンの範囲の中なので、
-- 領域は外へ出ない。呼び出しのrowだけが止める (docs/spec/types.mdの「許しのラベルを決める」)
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get)

data Box = forall h. Box (Arena h) (Ref h Int)

-- 引数を呼ばないが、結果のrowは引数と同じである
peek : (Unit -> <e> Int) -> (Unit -> <e> Int)
peek f = fn () -> 1

holdRow : (Unit -> <e> Int) -> (Unit -> <e> Int)
holdRow f = f

hold : Ref x Int -> (Unit -> <Heap x | e> Int) -> (Unit -> <Heap x | e> Int)
hold _ f = f

runRow : (Unit -> <e> Int) -> <e> Int
runRow f = f ()

run : Region x -> (Unit -> <Heap x | e> Int) -> <Heap x | e> Int
run _ f = f ()

open_ : (Unit -> <e> Int) -> <e> (Unit -> <e> Int)
open_ f = fn () -> 3

afterClose : Unit -> Int
afterClose () =
  let New a = Arena.new ()
  let (g, a) = within a (fn ra -> let r = ref ra 5 in peek (fn () -> get r))
  Arena.close a
  g ()

rowInOther : Unit -> Int
rowInOther () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  let (g, a) = within a (fn ra -> let r = ref ra 5 in holdRow (fn () -> get r))
  Arena.close a
  finish b (fn _ -> runRow g)

valueInOther : Unit -> Int
valueInOther () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  let (g, a) = within a (fn ra -> let r = ref ra 5 in hold r (fn () -> get r))
  Arena.close a
  finish b (fn rb -> run rb g)

besideOther : Box -> Box -> <Panic> Int
besideOther (Box a r) (Box b s) =
  let g = open_ (fn () -> get r)
  let n = finish b (fn _ -> get s)
  let m = g ()
  Arena.close a
  n + m

main : Unit -> <IO, Panic> Unit
main () = println (show (afterClose () + rowInOther () + valueInOther ()))
