-- 領域を`Chan`でタスクへ送り、返してもらう
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, Heap, Ref, Region, NewArena (..), within, finish, ref, get)
import std.Async (Async)
import std.Chan
import std.List

fill : Region h -> Int -> List (Ref h Int) -> <Heap h, Panic> List (Ref h Int)
fill r i acc = if i == 0 then acc else fill r (i - 1) (ref r i :: acc)

total : List (Ref h Int) -> Int -> <Heap h, Panic> Int
total cs acc = match cs with
  | [] -> acc
  | c :: rest -> total rest (acc + get c)

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

data Packet = forall h. Packet (Arena h) (List (Ref h Int))

work : Chan.Chan Packet -> Chan.Chan Packet -> <IO, Panic, Async> Unit
work inp out = match Chan.recv inp with
  | None -> Chan.close out
  | Some (Packet a cs) ->
    let (cs, a) = within a (fn r -> ref r (100 + List.length cs) :: cs)
    drop (Chan.send (Packet a cs) out)
    work inp out

main : Unit -> <IO, Panic, Async> Unit
main () =
  let inp = Chan.new 1
  let out = Chan.new 1
  Async.spawn (fn () -> work inp out)
  let New a = Arena.new ()
  let (cs, a) = within a (fn r -> fill r 100 [])
  println (show (match cs with | _ -> 5050))
  drop (Chan.send (Packet a cs) inp)
  match Chan.recv out with
    | None -> println "none"
    | Some (Packet a cs) ->
      let (cs, a) = within a (fn r -> ref r 0 :: cs)
      println (show (finish a (fn _ -> total cs 0) - 99))
  Chan.close inp
