-- `Heap h`のラベルしか名指さない領域は、宣言で断る。`Heap h`は領域を決めないので、どの呼び出しも決められない。宣言を使う所に誤りを重ねない
-- (docs/spec/types.mdの「領域の型引数」)
import std.Arena (Region, Ref, Heap, get)

both : (Unit -> <Heap x, Heap y> Int) -> <Heap x, Heap y> Int
both f = f ()

skip : (Unit -> <e> a) -> <Heap h | e> a
skip f = f ()

quiet : (Unit -> <Heap x | e> Int) -> <e> Int
quiet f = 7

runAndKeep : (Unit -> <Heap x | e> Int) -> <Heap x | e> (Unit -> <e> Int)
runAndKeep f =
  let n = f ()
  fn () -> n

-- 名指すのは`x`だけである
half : Ref x Int -> (Unit -> <Heap x, Heap y> Int) -> <Heap x, Heap y> Int
half r f = f ()

runAll : List (Unit -> <Heap x> Int) -> <Heap x> Unit
runAll fs = match fs with
  | [] -> ()
  | f :: rest ->
    let n = f ()
    runAll rest

-- 関数自身のrowだけにある領域は、触るセルがなければ書かない
size : Int -> <Heap x> Int
size n = n

-- `data`の型引数は、コンストラクタの結果の型が名指す。名指されないのは、隠した領域だけである
data Job h = Job (Unit -> <Heap h> Int)

data Hidden = forall h. Hidden (Unit -> <Heap h> Int)

data HiddenRow <e> = forall h. HiddenRow (Unit -> <Heap h | e> Int)

class Tag t where
  tagged : t -> (Unit -> <Heap x> Int) -> <Heap x> Int

instance Tag Bool where
  tagged b f = if b then f () else 0

effect Ask a where
  ask : Unit -> a

-- エフェクトの型引数でも、その中の`Heap x`は名指さない
nested : (Unit -> <Ask (Unit -> <Heap x> Int)> Int) -> Int
nested f = 0

effect Keep where
  keep : (Unit -> <Heap x> Int) -> Unit

-- エフェクトの型引数は、操作が起こすラベルが名指す。操作の型変数`x`と`y`は、何も名指さない
effect Steps h where
  step : (Unit -> <Heap h> Int) -> Int
  steps : (Unit -> <Heap h, Heap x, Heap y> Int) -> Int

useAll : Ref h Int -> Ref k Int -> <Keep, Heap h, Heap k> Int
useAll r s =
  let a = both (fn () -> get r)
  let b = skip (fn () -> get s)
  let c = quiet (fn () -> get r)
  let d = runAndKeep (fn () -> get r) ()
  let e = half r (fn () -> get s)
  let () = runAll [fn () -> get r, fn () -> get s]
  let i = tagged True (fn () -> get r)
  let j = Hidden (fn () -> get s)
  let k = size 1
  let () = keep (fn () -> get s)
  a

-- `Heap`を許さない関数でも、誤った宣言の`Heap x`は足りないエフェクトにならない
useInPure : Unit -> <Panic> Int
useInPure () = both (fn () -> 1) + skip (fn () -> 2) + size 3

main : Unit -> Unit
main () = ()
