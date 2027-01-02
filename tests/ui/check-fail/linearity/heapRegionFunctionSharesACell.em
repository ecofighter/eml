-- `types/heap_argument_shares_a_cell.em`の引数を領域の中で計算する形。領域は`multi`の操作をまたいで生きるのでE3006になる
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.List (append)

effect Flip where
  multi flip : Unit -> Bool

body : (Unit -> <e> List (Ref h Int)) -> (List (Ref h Int) -> <e> Unit) -> Region h -> <Heap h | e> Int
body rd wr rg =
  match rd () with
    | [] ->
      let r = ref rg 1111
      let _ = wr [r]
      get r
    | r :: _ -> get r

mk : Region g -> <Flip, Heap g> (Region h -> <Heap h, Heap g> Int)
mk g =
  let c = ref g []
  let _ = flip ()
  body (fn () -> get c) (fn v -> set c v)

inner : Region g -> <Flip, Heap g> Int
inner g = let New own = Arena.new () in finish own (fn r -> mk g r)

outer : Region g -> <Heap g> List Int
outer g =
  handle inner g with
    | ctl flip () k -> append (k True) (k False)
    | return x -> [x]

main : Unit -> <IO, Panic> Unit
main () = println (show (let New own = Arena.new () in finish own (fn r -> outer r)))
