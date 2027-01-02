-- 値の型が領域を名指せば、文の順によらず決まる。互いに参照する`data`は、組のどれか1つのフィールドが名指せばよい
-- (docs/spec/types.mdの「推論」、docs/spec/types.mdの「領域の型引数」)
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

one : Option (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
one r f = f ()

noneArgFix : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
noneArgFix r s =
  let none : Option (Ref k Int) = None
  one (Some r) (fn () -> get r + 0) * 10 + one none (fn () -> get s)

data Held h <e> = Held (Option (Ref h Int)) (Unit -> <Heap h | e> Int)

lift : (Unit -> <Heap x | e> Int) -> Held x <e>
lift f = Held None f

go : Held x <e> -> <Heap x | e> Int
go (Held r f) = f ()

pin : Ref h Int -> Held h <> -> Held h <>
pin r held = held

pinned : Ref h Int -> Held h <> -> Int
pinned r held = 0

liftPinned : Ref h Int -> <Heap h> Int
liftPinned r = go (pin r (lift (fn () -> get r)))

laterPin : Ref h Int -> <Heap h, Panic> Int
laterPin r =
  let held = lift (fn () -> get r)
  let n = go held
  n + pinned r held

laterPinTurned : Ref h Int -> <Heap h, Panic> Int
laterPinTurned r =
  let held = lift (fn () -> get r)
  let zero = pinned r held
  zero + go held

data Left h = Left (Option (Right h)) (Unit -> <Heap h> Int)
data Right h = Right (Option (Left h)) (Ref h Int)

leftRight : Ref h Int -> <Heap h, Panic> Int
leftRight r = match Left (Some (Right None r)) (fn () -> get r) with
  | Left (Some (Right _ own)) f -> f () * 10 + get own
  | Left None f -> 0

data First h = First (Option (Second h)) (Unit -> <Heap h> Int)
data Second h = Second (Option (Third h))
data Third h = Third (Option (First h)) (Ref h Int)

ofThree : Ref h Int -> <Heap h> Int
ofThree r = match First (Some (Second (Some (Third None r)))) (fn () -> get r) with
  | First _ f -> f ()

-- 入れ替えた型引数を通して、`Ref h Int`が`k`も名指す
data Turn h k = Turn (Option (Turn k h)) (Ref h Int) (Unit -> <Heap k> Int)

turned : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
turned r s = match Turn (Some (Turn None s (fn () -> get r))) r (fn () -> get s) with
  | Turn (Some (Turn _ _ g)) _ f -> f () * 10 + g ()
  | Turn None _ f -> 0

effect Ask a where
  ask : Unit -> a

asked : Option (Ref x Int) -> (Unit -> <Heap x> Int) -> <Ask (Ref x Int), Heap x> Int
asked r f = f ()

same : Ref h Int -> Ref h Int -> Int
same r s = 0

-- `Ask (Ref h Int)`の型引数はふつうの型なので、`Heap h`と違って領域を名指す。2つのローカル関数のどちらを先に書いてもよい
askLater : Ref h Int -> <Heap h> Int
askLater r =
  let k () =
    let n = asked None (fn () -> get r)
    j ()
  and j () = same (ask ()) r
  get r

askFirst : Ref h Int -> <Heap h> Int
askFirst r =
  let j () = same (ask ()) r
  and k () =
    let n = asked None (fn () -> get r)
    j ()
  get r

-- シグネチャも`data`も、`Ask (Ref x Int)`だけで領域を名指せる
viaAsk : (Unit -> <Ask (Ref x Int), Heap x> Int) -> <Ask (Ref x Int), Heap x> Int
viaAsk f = f ()

askOnly : Ref h Int -> <Ask (Ref h Int), Heap h> Int
askOnly r = viaAsk (fn () -> get r)

askOnlyUsed : Ref h Int -> <Ask (Ref h Int), Heap h> Int
askOnlyUsed r = viaAsk (fn () -> get (ask ()))

data Asking h = Asking (Unit -> <Ask (Ref h Int), Heap h> Int)

askInData : Ref h Int -> <Ask (Ref h Int), Heap h> Int
askInData r = match Asking (fn () -> get (ask ())) with
  | Asking f -> f ()

answer : Ref h Int -> (Unit -> <Ask (Ref h Int), Heap h, Panic> Int) -> <Heap h, Panic> Int
answer r f = handle f () with
  | fn ask () -> r

-- 値の型の後に、`Ask`の型引数がrow変数を通って領域を決める
split : (Unit -> <Heap x, Ask (Option (Ref x Int)) | e> Int) -> (Unit -> <e> Int)
split _ = fn () -> 0

pass : (Unit -> <e> Int) -> (Unit -> <e> Int)
pass f = f

askOnce : Ref h Int -> Unit -> <Heap h, Ask (Option (Ref h Int)), Panic> Int
askOnce r () = match ask () with
  | Some s -> get s + get r
  | None -> get r

settledLate : Ref h Int -> <Panic> Int
settledLate r =
  let apply f =
    let g = split (fn () -> f ())
    g ()
  apply (askOnce r)

-- 値が領域を名指さなければ`x`は空の領域で、`Heap h`は`e`が受け取る
oneOf : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
oneOf r s =
  let held = lift (fn () -> get r)
  go held

oneOpen : Option (Ref x Int) -> (Unit -> <Heap x | e> Int) -> <Heap x | e> Int
oneOpen _ f = f ()

oneTail : Ref h Int -> <Heap h, Panic> Int
oneTail r = oneOpen None (fn () -> get r + 0)

-- エフェクトの型引数が、操作に渡す関数の領域を名指す
effect Steps h where
  step : (Unit -> <Heap h, Panic> Int) -> Int

runSteps : Ref h Int -> (Unit -> <Steps h, Heap h, Panic | e> Int) -> <Heap h, Panic | e> Int
runSteps r f = handle f () with
  | fn step g -> g () + get r

steps : Ref h Int -> <Heap h, Panic> Int
steps r = runSteps r (fn () -> step (fn () -> get r) + step (fn () -> 1))

data Hook h <e> = Hook (Unit -> <Heap h | e> Int)

fire : Hook h <e> -> <Heap h | e> Int
fire (Hook f) = f ()

hooks : Ref h Int -> <Heap h, Panic> Int
hooks r =
  let hook = Hook (fn () -> get r)
  fire hook + (match [hook, Hook (fn () -> 4)] with
    | [] -> 0
    | h :: _ -> fire h)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ra -> finish b (fn rb ->
    let r = ref ra 1
    let s = ref rb 2
    (noneArgFix r s, (liftPinned r, laterPin r, laterPinTurned r), (leftRight r, ofThree r, turned r s), (askLater s, askFirst s), (answer s (fn () -> askOnly s), answer s (fn () -> askOnlyUsed s), answer s (fn () -> askInData s)))))))
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ra -> finish b (fn rb ->
    let r = ref ra 5
    let s = ref rb 7
    (settledLate r, oneOf r s, oneTail r, steps r, hooks r)))))
