import std.Arena (NewArena (..), finish, ref, get, set)

effect Choose where
  multi choose : Unit -> Bool

pick : Unit -> <Choose> Int
pick () = if choose () then 10 else 100

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn rg ->
    let r = ref rg 1
    let x = handle pick () with
      | ctl choose () k -> k True + k False
      | return v -> v
    set r (get r + x)
    get r)))
