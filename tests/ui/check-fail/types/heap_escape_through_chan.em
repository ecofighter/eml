-- E2024: セルを外のchannelで送ると、受け手が`finish`の後で受け取れる
import std.Async
import std.Chan
import std.Arena (NewArena (..), finish, ref)

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let c = Chan.new 1
  let New own = Arena.new ()
  finish own (fn rg ->
    let _ = Chan.send (ref rg 1) c
    ())
  println "x"
