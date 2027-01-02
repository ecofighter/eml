-- E3006: `multi`の継続は領域を持てない。E3001: セルは`once`の継続を持てない (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.List

effect Choose where
  multi choose : Unit -> Bool

multiOverARegion : Unit -> <IO, Panic> Unit
multiOverARegion () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let saved = ref a None
    let first = handle (let New own = Arena.new () in finish own (fn b -> let y = ref b 5 in let _ = choose () in get y)) with
      | ctl choose () k ->
        set saved (Some k)
        0
      | return x -> x
    match get saved with
      | Some k -> k True + k False
      | None -> first)))

effect Pause where
  pause : Unit -> Unit

onceInACell : Unit -> <IO, Panic> Unit
onceInACell () =
  println (show (let New own = Arena.new () in finish own (fn a ->
    let saved = ref a None
    let first = handle (let New own = Arena.new () in finish own (fn b -> let y = ref b 5 in let _ = pause () in get y)) with
      | ctl pause () k ->
        set saved (Some k)
        0
      | return x -> x
    match get saved with
      | Some k -> k ()
      | None -> first)))

effect Flip where
  multi flip : Unit -> Bool

freshOne : Region h -> <Heap h> Int
freshOne rg = get (ref rg 1)

freshTwo : Region h -> <Heap h> Int
freshTwo rg =
  let r = ref rg 2
  set r (get r)
  get r

make : Unit -> <Flip> (Region h -> <Heap h> Int)
make () = if flip () then freshOne else freshTwo

both : Unit -> <Flip> Int
both () = let New own = Arena.new () in finish own (fn rg -> make () rg)

multiInTheArgument : Unit -> <IO, Panic> Unit
multiInTheArgument () =
  let all = handle both () with
    | ctl flip () k -> List.append (k True) (k False)
    | return x -> [x]
  println (show all)

main : Unit -> <IO, Panic> Unit
main () =
  println "unreachable"
