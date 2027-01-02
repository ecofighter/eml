-- 領域と継続。中断した領域は継続が持ち続け、ほかの領域の中やほかのworkerで再開しても、自分のセルを読み書きする
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.List
import std.Par
import std.State

-- 継続のrowは、外の領域のラベルを持つ
effect Pause where
  pause : Unit -> Unit

data StepIn <e> = | DoneIn Int | PausedIn (once Unit -> <e> StepIn <e>)

theOuterCellChanges : Unit -> <IO, Panic> Unit
theOuterCellChanges () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 1
    let s = handle DoneIn (let New own = Arena.new () in finish own (fn b ->
      let y = ref b 5
      pause ()
      set x (get x + get y)
      get x)) with
      | ctl pause () k -> PausedIn k
    set x 10
    match s with
      | DoneIn n -> n
      | PausedIn k -> match k () with
        | DoneIn n -> n
        | PausedIn k -> let _ = drop k in 0)))

resumedInAThirdRegion : Unit -> <IO, Panic> Unit
resumedInAThirdRegion () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 1
    let s = handle DoneIn (let New own = Arena.new () in finish own (fn b ->
      let y = ref b 5
      pause ()
      set x (get x + get y)
      get x + get (ref b 7) + get (ref a 9))) with
      | ctl pause () k -> PausedIn k
    let New own = Arena.new ()
    finish own (fn c ->
      let z = ref c 100
      match s with
        | DoneIn n -> n
        | PausedIn k -> match k () with
          | DoneIn n -> n + get z
          | PausedIn k -> let _ = drop k in 0))))

-- 1つの地点の2つの領域が同時に生きている
data Step = | Done Int | Paused (once Unit -> <Panic> Step)

body : Int -> <Pause, Panic> Int
body n = let New own = Arena.new () in finish own (fn a ->
  let x = ref a n
  pause ()
  set x (get x + 1)
  get x)

start : Int -> <Panic> Step
start n = handle Done (body n) with
  | ctl pause () k -> Paused k

fin : Step -> <Panic> Int
fin s = match s with
  | Done n -> n
  | Paused k -> fin (k ())

twoActivations : Unit -> <IO, Panic> Unit
twoActivations () =
  let s1 = start 10
  let n = match start 20 with
    | Done n -> n + fin s1
    | Paused k -> fin s1 + fin (k ())
  println (show n)

data StepNested =
  | DoneNested Int
  | PausedNested (once Unit -> <Panic> StepNested)

startNested : Unit -> <Panic> StepNested
startNested () =
  handle DoneNested (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 1
    let New own = Arena.new ()
    let y = finish own (fn b ->
      let z = ref b 10
      pause ()
      set x (get x + get z)
      get x)
    y + get (ref a 100))) with
    | ctl pause () k -> PausedNested k

runOut : StepNested -> <Panic> Int
runOut s = match s with
  | DoneNested n -> n
  | PausedNested k -> runOut (k ())

resumedOnAnotherWorker : Unit -> <IO, Panic> Unit
resumedOnAnotherWorker () =
  let s = startNested ()
  let t = startNested ()
  let (a, b) = Par.par (fn () -> runOut s) (fn () -> runOut t)
  println (show (a, b))

go : Ref h Int -> <Heap h, State.State Int, Panic> Unit
go r =
  State.put (State.get () + get r)
  set r (get r + 1)

withState : Unit -> <IO, Panic> Unit
withState () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 5
    State.eval 0 (fn () -> (let New own = Arena.new () in finish own (fn b ->
      go x
      go (ref b 100)
      go x
      State.get () + get x))))))

-- `multi`の操作の節がある`handle`が領域の中にあれば、継続は領域を持たない
effect Choose where
  multi choose : Unit -> Bool

goMulti : Ref h Int -> <Choose, Heap h, Panic> Int
goMulti x =
  let b = choose ()
  let New own = Arena.new ()
  finish own (fn r ->
    let y = ref r 1
    set x (get x + get y))
  if b then get x else 0 - get x

withMulti : Unit -> <IO, Panic> Unit
withMulti () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 0
    handle goMulti x with
      | ctl choose () k -> List.append (k True) (k False)
      | return v -> [v])))

main : Unit -> <IO, Panic> Unit
main () =
  theOuterCellChanges ()
  resumedInAThirdRegion ()
  twoActivations ()
  resumedOnAnotherWorker ()
  withState ()
  withMulti ()
