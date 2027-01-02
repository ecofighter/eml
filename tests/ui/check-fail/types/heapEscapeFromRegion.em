-- E2024: 領域の名札、セル、セルを読む閉包と継続は、`finish`の外へ出られない (docs/spec/types.mdの「範囲の外へ出る閉包」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.State

theRegion : Unit -> <IO, Panic> Unit
theRegion () =
  let r = (let New own = Arena.new () in finish own (fn a -> a))
  println "x"

throughUse : Unit -> <IO, Panic> Unit
throughUse () =
  let r =
    let New own = Arena.new ()
    use a <- finish own
    let x = ref a 1
    x
  println "x"

effect Out s where
  never out : s -> a

throughAnAbort : Unit -> <IO, Panic> Unit
throughAnAbort () =
  let n = handle (let New own = Arena.new () in finish own (fn a -> let x = ref a 1 in if get x == 1 then out (Some x) else None)) with
    | ctl out r -> r
    | return v -> v
  match n with
    | Some r -> println "got"
    | None -> println "none"

effect KeepThunk h where
  keepThunk : Region h -> (Unit -> <Heap h> Int) -> Unit

throughAHandlerState : Unit -> <IO, Panic> Unit
throughAHandlerState () =
  let n = handle (let New own = Arena.new () in finish own (fn a -> let r = ref a 1 in keepThunk a (fn () -> get r))) from None with
    | fn keepThunk _ f st -> ((), Some f)
    | return v st -> st
  println "x"

inAThunk : Unit -> <IO, Panic> Unit
inAThunk () =
  let t = (let New own = Arena.new () in finish own (fn a ->
    let r = ref a 1
    fn () -> (let New own = Arena.new () in finish own (fn b -> get r))))
  println (show (t ()))

throughState : Unit -> <IO, Panic> Unit
throughState () =
  let (u, f) = State.run (fn () -> 0) (fn () -> (let New own = Arena.new () in finish own (fn b -> let x = ref b 5 in State.put (fn () -> get x))))
  println (show (f ()))

throughAVar : Unit -> <IO, Panic> Unit
throughAVar () =
  var f = fn () -> 0
  let New own = Arena.new ()
  finish own (fn b -> let y = ref b 2 in f <- (fn () -> get y))
  println (show (f ()))

effect Pause where
  pause : Unit -> Unit

data Step <e> = | Done Int | Paused (once Unit -> <e> Step <e>)

throughAContinuation : Unit -> <IO, Panic> Unit
throughAContinuation () =
  let s = (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 1
    handle Done (let New own = Arena.new () in finish own (fn b ->
      let y = ref b 5
      pause ()
      set x (get x + get y)
      get x)) with
      | ctl pause () k -> Paused k))
  match s with
    | Done n -> println (show n)
    | Paused k -> drop k

main : Unit -> <IO, Panic> Unit
main () =
  println "unreachable"
