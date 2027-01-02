-- E2002: 呼び出し先の領域が今のrowになければ、足りない領域を名指して断る。`par`、`Async`、instanceの関数のrowは領域を
-- 持てない (docs/spec/types.mdの「推論」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.Array
import std.Par

readOther : Region h1 -> Ref h2 Int -> <Heap h1> Int
readOther r x = get x

go : Int -> Option (Ref h Int) -> <Panic> Int
go n prev = let New own = Arena.new () in finish own (fn a ->
  let r = ref a n
  match prev with
    | Some p -> get p
    | None -> go (n - 1) (Some r))

siteInALoop : Unit -> <IO, Panic> Unit
siteInALoop () = println (show (go 3 None))

call : Ref h Int -> (Unit -> <Heap h | e> Int) -> <e> Int
call _ f = f ()

class Peek t where
  peek : t -> Int

instance Peek (Ref h a) where
  peek r = let _ = get r in 1

data Bx = | Bx (Unit -> <Panic> Int)

hiddenInData : Unit -> <IO, Panic> Unit
hiddenInData () =
  let New own = Arena.new ()
  let b = finish own (fn a ->
    let r = ref a 1
    Bx (fn () -> get r))
  match b with
    | Bx f -> println (show (f ()))

inPar : Unit -> <IO, Panic> Unit
inPar () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 1
    let (p, q) = Par.par (fn () -> get x) (fn () -> get (ref a 1))
    p + q)))

tabulatedInPar : Unit -> <IO, Panic> Unit
tabulatedInPar () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let x = ref a 1
    let arr = Array.tabulate 4 (fn i -> get x + i)
    let (p, q) = Par.par (fn () -> Array.tabulate 4 (fn i -> get x)) (fn () -> 0)
    get x)))

main : Unit -> <IO, Panic> Unit
main () =
  println "unreachable"
