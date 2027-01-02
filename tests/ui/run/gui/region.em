-- gui: stub (scripted events in region.gui)
-- 窓の本体と`Gui.wait`をまたいで、画面の状態を領域のセルに持つ
import std.Async (Async)
import std.Async
import std.Gui (Gui(..), Track(..))
import std.Gui
import std.Arena (NewArena (..), finish, ref, get, set)

data Msg =
  | Inc
  | Quit

counter : Unit -> <Gui Msg, IO, Panic, Async> Unit
counter () = let New own = Arena.new () in finish own (fn r ->
  let count = ref r 0
  use _ <- Gui.window "Counter" Quit
  use Gui.grid [Fr 1] []
  let shown = Gui.label "0"
  let _ = Gui.button "+" Inc
  let loop () =
    match Gui.wait () with
      | Inc ->
        set count (get count + 1)
        Gui.text shown (show (get count))
        loop ()
      | Quit -> println "final \{show (get count)}"
  loop ())

main : Unit -> <IO, Panic, Async> Unit
main () =
  Gui.run counter
