-- `once`の閉包の部分適用の結果を、channelで2回送り、2つのタスクと送り手が呼ぶ。結果の矢印は`Unr`なので、参照はいくつに
-- なってもよい。閉包やPAPに`lin`ビットを立てると、`share`はそれらに印を付けずに移し、複数のworkerが原子的でない数を書く
-- (docs/spec/object-model.mdの「`lin`ビット」)
import std.Async (Async)
import std.Chan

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

take : Chan.Chan (Int -> <Panic> Int) -> <IO, Panic, Async> Int
take c = match Chan.recv c with
  | None -> 0
  | Some h -> loop 2000 0 h

main : Unit -> <IO, Panic, Async> Unit
main () =
  let h = ap 2 (lam (hide 2 [5]))
  let c = Chan.new 2
  let _ = Chan.send h c
  let _ = Chan.send h c
  let t = Async.start (fn () -> take c)
  let u = Async.start (fn () -> take c)
  let x = loop 2000 0 h
  let a = Async.await t
  let b = Async.await u
  Chan.close c
  println (show (a, b, x))
