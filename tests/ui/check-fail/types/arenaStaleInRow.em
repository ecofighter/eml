-- 空の領域の横のrowに入った領域を、閉じた後で使う。どれも断る (docs/spec/types.mdの「推論」)
import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set)

data Act h <e> = Act (Unit -> <Heap h | e> Int)

go : Act h <e> -> <Heap h | e> Int
go (Act f) = f ()

lift : (Unit -> <Heap x | e> Int) -> Act x <e>
lift f = Act f

one : Option (Ref x Int) -> (Unit -> <Heap x | e> Int) -> <Heap x | e> Int
one _ f = f ()

wrap : Option (Ref x Int) -> (Unit -> <Heap x | e> Int) -> (Unit -> <Heap x | e> Int)
wrap _ f = f

actOut : Unit -> <IO, Panic> Unit
actOut () =
  let New a = Arena.new ()
  let act = finish a (fn g ->
    let r = ref g 1
    lift (fn () -> get r))
  println (show (go act))

actOther : Unit -> <IO, Panic> Unit
actOther () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  let act = finish a (fn g ->
    let r = ref g 1
    lift (fn () -> get r))
  println (show (finish b (fn _ -> go act)))

actInOther : Unit -> <IO, Panic> Unit
actInOther () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish b (fn gb ->
    let cell = ref gb None
    let _ = finish a (fn ga ->
      let r = ref ga 1
      set cell (Some (lift (fn () -> get r)))
      1)
    match get cell with
      | Some act -> go act
      | None -> 0)))

wrapAfter : Unit -> <IO, Panic> Unit
wrapAfter () =
  let New a = Arena.new ()
  let (r, own) = within a (fn g -> ref g 1)
  let f = wrap None (fn () -> get r)
  let _ = finish own (fn _ -> 1)
  println (show (f ()))

oneAfter : Unit -> <IO, Panic> Unit
oneAfter () =
  let New a = Arena.new ()
  let (r, own) = within a (fn g -> ref g 1)
  let _ = finish own (fn _ -> 1)
  println (show (one None (fn () -> get r)))

liftAfter : Unit -> <IO, Panic> Unit
liftAfter () =
  let New a = Arena.new ()
  let (r, own) = within a (fn g -> ref g 1)
  let act = lift (fn () -> get r)
  let _ = finish own (fn _ -> 1)
  println (show (go act))

liftOtherOpen : Unit -> <IO, Panic> Unit
liftOtherOpen () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  let (r, own) = within a (fn g -> ref g 1)
  let act = lift (fn () -> get r)
  let _ = finish own (fn _ -> 1)
  println (show (finish b (fn gb -> one (Some (ref gb 1)) (fn () -> go act))))

plainRow : Unit -> <IO, Panic> Unit
plainRow () =
  let New a = Arena.new ()
  let f = finish a (fn g ->
    let r = ref g 1
    let act = lift (fn () -> get r)
    let run : Unit -> <Panic> Int = fn () -> go act
    run)
  println (show (f ()))

main : Unit -> Unit
main () = ()
