-- `MutArray`を捕まえた`once`の閉包の部分適用の結果を、タスクが使い切る。`MutArray`を捕まえた閉包は、`compute`の仕事も
-- 使い切る。閉包とPAPは`lin`ビットを持たないので共有の印が付き、その中の`MutArray`は自分のビットで受け手へ移る
-- (docs/spec/object-model.mdの「`lin`ビット」)
import std.Async (Async)
import std.MutArray

hide : Int -> a -> <Panic> a
hide n x = if n == 0 then x else hide (n - 1) x

eat : MutArray Int -> <Panic> Int
eat a =
  let (x, a) = MutArray.read a 0
  let a = MutArray.write a 1 (x + 1)
  let (y, a) = MutArray.read a 1
  drop a
  y

size : List Int -> Int -> <Panic> Int
size xs n = match xs with
  | [] -> n
  | _ :: rest -> size rest (n + 1)

make : MutArray Int -> List Int -> <Panic> once Int -> <Panic> once Int -> <Panic> Int
make a xs = fn k m -> eat a * 100 + k * 10 + m + size xs 0

ap : Int -> (once Int -> <Panic> once Int -> <Panic> Int) -> <Panic> once Int -> <Panic> Int
ap n g = if n == 0 then g 1 else ap (n - 1) g

main : Unit -> <IO, Panic, Async> Unit
main () =
  let h = ap 2 (make (hide 2 (MutArray.make 4 3)) (hide 2 [1, 2]))
  let t = Async.start (fn () -> h 5)
  let g = make (hide 2 (MutArray.make 4 6)) (hide 2 [1, 2, 3])
  let y = Async.compute (fn () -> g 4 5)
  println (show (Async.await t, y))
