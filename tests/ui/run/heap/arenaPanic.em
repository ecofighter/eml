-- `within`と`finish`の中のpanicは、その領域だけを手放す
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, finish, close, ref, get)
import std.List

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let (p, a) = within a (fn r -> ref r [1, 2, 3])
  match try_panic (fn () -> finish a (fn r -> (let _ = ref r [4] in List.length (get p) + panic "x"))) with
    | Ok v -> println (show v)
    | Err _ -> println "failed"
  let New a = Arena.new ()
  let New b = Arena.new ()
  let (q, b) = within b (fn r -> ref r [2])
  let (v, b) = within b (fn _ ->
    match try_panic (fn () -> finish a (fn r -> List.length (get (ref r [1])) + panic "y")) with
      | Ok v -> v
      | Err _ -> List.length (get q) + 1)
  close b
  println "failed \{show v}"
