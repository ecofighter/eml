-- 入れ子の領域のセルを、内側と外側のどちらの`finish`の中からでも読み書きできる。rowは領域の集合で、同じ領域は1つに数える
-- (docs/spec/types.mdの「推論」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.List

nested : Unit -> <IO, Panic> Unit
nested () =
  let New own = Arena.new ()
  let n = finish own (fn a ->
    let x = ref a 1
    let New own = Arena.new ()
    let y = finish own (fn b ->
      let z = ref b 10
      let w = ref a 100
      set x (get x + get z)
      get w + get x)
    y + get x)
  println (show n)

-- ラベルの順が違うrowを持つ関数も呼べる
copy : Ref h1 Int -> Ref h2 Int -> <Heap h1, Heap h2> Unit
copy a b = set b (get a)

swp : Ref h1 Int -> Ref h2 Int -> <Heap h2, Heap h1> Unit
swp a b = copy a b

twoRegions : Unit -> <IO, Panic> Unit
twoRegions () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 7
    let y = ref a 1
    copy x y
    let New own = Arena.new ()
    let q = finish own (fn b ->
      let z = ref b 0
      copy x z
      swp z y
      get z + 1)
    q + get y)))

twice : (Unit -> <e> Int) -> <e> Int
twice f = let _ = f () in f ()

inferred : Unit -> <IO, Panic> Unit
inferred () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 0
    let New own = Arena.new ()
    finish own (fn b ->
      let y = ref b 0
      let f = fn () ->
        set x (get x + 1)
        set y (get y + 10)
        get x + get y
      let g n = if n == 0 then f () else g (n - 1)
      twice f + g 3))))

-- 引数の`Heap h1`は`e`に入る
skip : (Unit -> <e> a) -> <e> a
skip cb = cb ()

throughACallback : Unit -> <IO, Panic> Unit
throughACallback () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 5
    let New own = Arena.new ()
    finish own (fn b ->
      let y = ref b 1
      skip (fn () -> get x) + get y))))

-- 引数の2つの領域のうち、先の引数が`h`を決める
withRef : Ref h Int -> (Int -> <Heap h | e> Unit) -> <Heap h | e> Unit
withRef r f = f (get r)

throughAGeneric : Unit -> <IO, Panic> Unit
throughAGeneric () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 5
    let New own = Arena.new ()
    finish own (fn b ->
      let y = ref b 1
      withRef x (fn n -> set y n)
      withRef y (fn n -> set x (n + 1))
      get x + get y))))

-- 1つの領域を2つの変数に渡す
copyNext : Ref h1 Int -> Ref h2 Int -> <Heap h1, Heap h2, Panic> Unit
copyNext a b = set b (get a + 1)

both : (Ref h1 Int -> Ref h2 Int -> <Heap h1, Heap h2, Panic> Unit) -> Ref h1 Int -> Ref h2 Int -> <Heap h1, Heap h2, Panic> Unit
both f a b = f a b

one : (Unit -> <e> Unit) -> <e> Unit
one f = f ()

oneRegionForTwo : Unit -> <IO, Panic> Unit
oneRegionForTwo () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 0
    copyNext x x
    both copyNext x x
    let c = copyNext x
    one (fn () -> c x)
    one (fn () -> both copyNext x x)
    get x)))

readAfter : Ref h Int -> (Unit -> <Heap h | e> Int) -> <Heap h, Panic | e> Int
readAfter r g = g () + get r

chosen : Ref a Int -> (Unit -> <Heap a, Heap b> Int) -> Ref b Int -> <Heap a, Heap b, Panic> Int
chosen _ g r = readAfter r g

each : Int -> (Int -> <e> Unit) -> <Panic | e> Unit
each n f = if n == 0 then () else let _ = f n in each (n - 1) f

manyRegions : Unit -> <IO, Panic> Unit
manyRegions () =
  let New own = Arena.new ()
  let n = finish own (fn a ->
    let sum = ref a 0
    each 50 (fn i ->
      let New own = Arena.new ()
      let v = finish own (fn b ->
        let t = ref b i
        each i (fn _ ->
          set t (get t + 1)
          set sum (get sum + 1))
        get t)
      set sum (get sum + v))
    get sum)
  println (show n)

outer : Int -> <Panic> Int
outer n = let New own = Arena.new () in finish own (fn a ->
  let r = ref a n
  let v = if n == 0 then 0 else outer (n - 1)
  get r + v)

aLinearResult : Unit -> <IO, Panic> Unit
aLinearResult () =
  println (show (outer 100))
  println (show (List.fold (fn s i -> s + (let New own = Arena.new () in finish own (fn a -> let r = ref a i in get r))) 0 [1, 2, 3]))

twiceInARegion : (Unit -> <Panic | e> Int) -> <Panic | e> Int
twiceInARegion f = let New own = Arena.new () in finish own (fn r ->
  let c = ref r 0
  set c (f ())
  set c (get c + f ())
  get c)

theSameSiteTwice : Unit -> <IO, Panic> Unit
theSameSiteTwice () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 3
    twiceInARegion (fn () ->
      set x (get x + 1)
      get x))))

go : Int -> Option (Ref h Int) -> <Heap h, Panic> Int
go n prev = let New own = Arena.new () in finish own (fn a ->
  let r = ref a n
  match prev with
    | Some p -> if n == 0 then get p else go (n - 1) (Some r) + get p
    | None -> go (n - 1) (Some r))

recursionThroughARegion : Unit -> <IO, Panic> Unit
recursionThroughARegion () = println (show (let New own = Arena.new () in finish own (fn z -> go 5 None)))

add : Ref h1 Int -> Ref h2 Int -> <Heap h1, Heap h2, Panic> Int
add p q = get p + get q

-- `get x`が決めるのは`p`の領域だけで、`q`の領域は`f`を呼ぶ所で決まる
undecidedBesideAUse : Unit -> <IO, Panic> Unit
undecidedBesideAUse () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 1
    let New own = Arena.new ()
    finish own (fn b ->
      let y = ref b 20
      let f = fn p q ->
        let n = add p q
        n + get x
      f x y))))

main : Unit -> <IO, Panic> Unit
main () =
  nested ()
  twoRegions ()
  inferred ()
  throughACallback ()
  throughAGeneric ()
  oneRegionForTwo ()
  manyRegions ()
  aLinearResult ()
  theSameSiteTwice ()
  recursionThroughARegion ()
  undecidedBesideAUse ()
