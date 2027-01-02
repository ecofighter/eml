-- E2024: セルを外の`State`の状態に入れると、`finish`の後で状態から取り出せる。適用の場所のrowの`State`が`h1`を
-- 運ぶ
import std.Arena (NewArena (..), finish, ref)
import std.State

main : Unit -> <IO, Panic> Unit
main () =
  let n = State.eval None (fn () ->
    let New own = Arena.new ()
    finish own (fn rg -> State.put (Some (ref rg 1)))
    0)
  println (show n)
