import std.Arena (NewArena (..), Arena, Region, Ref, Heap, within, finish, close, ref, get, set)
import std.List

-- the body is not known where `within` is called, and the owner is dropped right after it
scoped : Arena h -> (Region h -> <Heap h, Panic | e> Int) -> <Panic | e> Int
scoped a f =
  let (v, a) = within a f
  drop a
  v

each : List (Arena.NewArena) -> (Int -> <Panic> Int) -> Int -> <Panic> Int
each boxes g acc = match boxes with
  | [] -> acc
  | New a :: rest ->
    let v = scoped a (fn rg ->
      let r = ref rg [acc, g acc]
      set r (List.map g (get r))
      List.fold (fn s x -> s + x) 0 (get r))
    each rest g v

main : Unit -> <IO, Panic> Unit
main () =
  let pick = if 1 + 1 == 2 then (fn x -> x + 1) else (fn x -> x + 2)
  println (show (each [Arena.new (), Arena.new (), Arena.new ()] pick 1))
