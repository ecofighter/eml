import std.Arena (NewArena (..), finish, ref, get, set)

f : Unit -> <Panic> Int
f () =
  let New p = Arena.new ()
  let New q = Arena.new ()
  finish p (fn rp ->
    let x = ref rp 1
    finish q (fn rq ->
      let cells = [x, ref rq 2]
      0))

main : Unit -> <IO> Unit
main () = ()
