-- E2024: 内側の領域の名札、セル、閉包、継続は、外の領域のセルを通しても内側の`finish`の外へ出られない
-- (docs/spec/types.mdの「範囲の外へ出る閉包」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)

theValue : Unit -> <IO, Panic> Unit
theValue () =
  let New own = Arena.new ()
  let n = finish own (fn a ->
    let New own = Arena.new ()
    let r = finish own (fn b -> ref b 1)
    get r)
  println (show n)

aCellInACell : Unit -> <IO, Panic> Unit
aCellInACell () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let c = ref a None
    let New own = Arena.new ()
    finish own (fn b -> set c (Some (ref b 1)))
    match get c with
      | Some r -> get r
      | None -> 0)))

aClosureInACell : Unit -> <IO, Panic> Unit
aClosureInACell () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let c = ref a (fn () -> 0)
    let New own = Arena.new ()
    finish own (fn b -> let r = ref b 1 in set c (fn () -> get r))
    (get c) ())))

aRegionInACell : Unit -> <IO, Panic> Unit
aRegionInACell () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let c = ref a None
    let New own = Arena.new ()
    finish own (fn b -> set c (Some b))
    match get c with
      | Some b -> get (ref b 1)
      | None -> 0)))

effect Choose where
  multi choose : Unit -> Bool

aContinuationInACell : Unit -> <IO, Panic> Unit
aContinuationInACell () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let saved = ref a None
    let New own = Arena.new ()
    let first = finish own (fn b ->
      let y = ref b 5
      handle (let _ = choose () in get y) with
        | ctl choose () k ->
          set saved (Some k)
          0
        | return x -> x)
    match get saved with
      | Some k -> k True
      | None -> first)))

throughALocalFunction : Unit -> <IO, Panic> Unit
throughALocalFunction () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let keep = fn g -> g
    let k1 = keep (fn () -> 0)
    let New own = Arena.new ()
    let k2 = finish own (fn b -> let y = ref b 2 in let _ = keep (fn () -> get y) in 0)
    k1 ())))

pick : a -> a -> a
pick f g = g

throughASharedType : Unit -> <IO, Panic> Unit
throughASharedType () =
  let New own = Arena.new ()
  let n = finish own (fn a ->
    let x = ref a 1
    let g = fn () -> get x
    let New own = Arena.new ()
    let h = finish own (fn b ->
      let y = ref b 2
      let f = fn () -> get x + get y
      pick f g)
    h ())
  println (show n)

main : Unit -> <IO, Panic> Unit
main () =
  println "unreachable"
