-- 先に開いた領域のセルに、別の領域のセルを入れる
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, finish, ref, get, set)

main : Unit -> <IO, Panic> Unit
main () =
  let New o = Arena.new ()
  let New a = Arena.new ()
  let (c, o) = within o (fn r -> ref r None)
  let (p, a) = within a (fn r -> ref r 1)
  let ((), o) = within o (fn _ -> set c (Some p))
  println (show (finish o (fn _ -> finish a (fn _ -> match get c with
    | Some p -> get p
    | None -> 0))))
