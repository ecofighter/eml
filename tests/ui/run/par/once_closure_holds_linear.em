-- `MutArray`を捕まえた`once`の閉包と、その部分適用の結果を、右の子が捕まえて使い切る。閉包とPAPは`lin`ビットを
-- 持たないので、forkで共有の印が付く。その中の`MutArray`は自分のビットで右の子へ移り、右の子がその場で書く
-- (docs/spec/object-model.mdの「`lin`ビット」)。左の子は`BEAT`回より多い入口を数えるので、右の子は左が戻る前に昇格する
-- (docs/spec/native.mdの「時計」)
import std.Par
import std.MutArray

hide : Int -> a -> <Panic> a
hide n x = if n == 0 then x else hide (n - 1) x

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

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

main : Unit -> <IO, Panic> Unit
main () =
  let g = make (hide 2 (MutArray.make 4 3)) (hide 2 [1, 2])
  let (x, y) = Par.par (fn () -> spin 8192 + 1) (fn () -> g 4 5)
  println (show (x, y))
  let h = ap 2 (make (hide 2 (MutArray.make 4 6)) (hide 2 [1, 2, 3]))
  let (x, y) = Par.par (fn () -> spin 8192 + 2) (fn () -> h 5)
  println (show (x, y))
