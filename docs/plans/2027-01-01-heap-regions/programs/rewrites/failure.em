import std.Fail as Fail
import std.Arena (NewArena (..), within, finish, ref, get, set)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let ((c, r), a) = within a (fn rg ->
    let c = ref rg 1
    let r = Fail.to_result (fn () ->
      set c 2
      let _ : Int = Fail.fail "stop"
      0)
    (c, r))
  match r with
    | Ok _ -> println "ok"
    | Err e -> println (e : String)
  println (show (finish a (fn _ -> get c)))
