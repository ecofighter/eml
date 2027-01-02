-- E2001: 2つの領域は別の型である
-- (docs/spec/types.mdの「推論」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)

newInOther : Region h1 -> <Heap h1, Heap h2> Ref h2 Int
newInOther r = ref r 1

compared : Unit -> <IO, Panic> Unit
compared () =
  println (show (let New own = Arena.new () in finish own (fn a -> (let New own = Arena.new () in finish own (fn b -> if ref a 1 == ref b 1 then 1 else 0)))))

effect Pause where
  pause : Unit -> Unit

data Step a = | Done a | Paused (once Unit -> <Panic> Step a)

continuationOfARegion : Unit -> <IO, Panic> Unit
continuationOfARegion () =
  let New own = Arena.new ()
  let s = finish own (fn a ->
    let x = ref a 1
    handle (let _ = pause () in Done (get x)) with
      | ctl pause () k -> Paused k)
  match s with
    | Done n -> println (show n)
    | Paused k -> match k () with
      | Done n -> println (show n)
      | Paused k -> drop k

narrow : Ref h1 Int -> Ref h2 Int -> (Unit -> <Heap h1, Heap h2> Int) -> (Unit -> <Heap h1> Int)
narrow _ _ f = f

same : Ref h Int -> (Unit -> <Heap h | e> Int) -> (Unit -> <Heap h | e> Int) -> Int
same _ f g = 0

leak : Ref h1 Int -> Ref h2 Int -> (Unit -> <Heap h1, Heap h2> Int) -> (Unit -> <Heap h1> Int) -> Int
leak r _ f g = same r f g

goTwice : Int -> Option (Ref h Int) -> <Heap h, Panic> Int
goTwice n prev = let New own = Arena.new () in finish own (fn a ->
  let r = ref a n
  match prev with
    | Some p -> if p == r then 1 else 0
    | None -> goTwice (n - 1) (Some r))

ofTwoActivations : Unit -> <IO, Panic> Unit
ofTwoActivations () = println (show (let New own = Arena.new () in finish own (fn z -> goTwice 5 None)))

main : Unit -> <IO, Panic> Unit
main () =
  println "unreachable"
