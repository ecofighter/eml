-- `once`の閉包の部分適用の結果を、両方の子が呼ぶ。1つ目は結果をそのまま、2つ目はリストに入れて捕まえる。結果の矢印は
-- `Unr`なので、参照は2つになる。閉包やPAPに`lin`ビットを立てると、`share`はそれらに印を付けずに移し、2つのworkerが
-- 原子的でない数を書く (docs/spec/object-model.mdの「`lin`ビット」)。左の子は`BEAT`回より多い入口を数えるので、右の子は
-- 左が戻る前に昇格する (docs/spec/native.mdの「時計」)
import std.Par

hide : Int -> a -> <Panic> a
hide n x = if n == 0 then x else hide (n - 1) x

add : List Int -> Int -> Int -> <Panic> Int
add xs k m = match xs with
  | [] -> k + m
  | x :: _ -> x * k + m

lam : List Int -> <Panic> once Int -> <Panic> (Int -> <Panic> Int)
lam xs = fn k m -> add xs k m

ap : Int -> (once Int -> <Panic> (Int -> <Panic> Int)) -> <Panic> (Int -> <Panic> Int)
ap n g = if n == 0 then g 1 else ap (n - 1) g

loop : Int -> Int -> (Int -> <Panic> Int) -> <Panic> Int
loop n acc h = if n == 0 then acc else loop (n - 1) ((h n + acc) % 1009) h

call : List (Int -> <Panic> Int) -> Int -> <Panic> Int
call hs n = match hs with
  | [] -> 0
  | h :: _ -> h n

each : Int -> Int -> List (Int -> <Panic> Int) -> <Panic> Int
each n acc hs = if n == 0 then acc else each (n - 1) ((call hs n + acc) % 1009) hs

main : Unit -> <IO, Panic> Unit
main () =
  let h = ap 2 (lam (hide 2 [5]))
  let (a, b) = Par.par (fn () -> loop 8192 0 h) (fn () -> loop 8192 1 h)
  println (show (a, b, h 1))
  let hs = hide 1 [ap 2 (lam (hide 2 [7]))]
  let (a, b) = Par.par (fn () -> each 8192 0 hs) (fn () -> each 8192 1 hs)
  println (show (a, b, call hs 1))
