import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

effect Tick where
  tick : Unit -> Int
effect Tock where
  tock : Unit -> Int

effect Put a where
  put : a -> Int

effect Put2 a where
  put2 : a -> Int

top : Ref h Int -> Ref g Int -> (Unit -> <Tick> Int) -> (Unit -> <Tock> Int) -> <Put2 (Unit -> <Tick> Int), Panic> Int
top r s p q =
  let w () = p ()
  let w2 () = q ()
  let later k =
    let z () = k ()
    z ()
  let later2 k =
    let z () = k ()
    z ()
  let later3 k =
    let z () = k ()
    z ()
  handle later (fn () -> put w) + later2 (fn () -> put w2) with
    | fn put f -> later3 (fn () -> put2 f)
