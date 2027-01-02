-- E2024: 開く`let`の右辺で`multi`の操作を起こす
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.List

effect Flip where
  multi flip : Unit -> Bool

all : (Unit -> <Flip, Panic> Int) -> <Panic> List Int
all f = handle f () with
  | ctl flip () k -> List.append (k True) (k False)
  | return x -> [x]

body : (Unit -> <e> List (Ref h Int)) -> (List (Ref h Int) -> <e> Unit) -> Region h -> <Heap h | e> Int
body rd wr r = match rd () with
  | [] ->
    let c = ref r 1111
    let _ = wr [c]
    get c
  | c :: _ ->
    let other = ref r 9999
    let _ = set other 9999
    get c

inner : Region g -> <Flip, Heap g, Panic> Int
inner g =
  let c = ref g []
  let New a = (let _ = flip () in Arena.new ())
  finish a (body (fn () -> get c) (fn v -> set c v))

outer : Region g -> <Heap g, Panic> List Int
outer g = handle inner g with
  | ctl flip () k -> List.append (k True) (k False)
  | return x -> [x]

main : Unit -> <IO, Panic> Unit
main () =
  let New o = Arena.new ()
  println (show (finish o outer))
