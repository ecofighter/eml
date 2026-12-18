-- gui: stub (no script, so each shown window gets one close request)
import std.Async (Async)
import std.Async
import std.Gui (Gui(..), Track(..))
import std.Gui

data Msg =
  | Quit

app : String -> Unit -> <Gui Msg, IO, Panic, Async> Unit
app name () =
  use _ <- Gui.window name Quit
  use Gui.grid [Fr 1] []
  let _ = Gui.label name
  match Gui.wait () with
    | Quit -> println "closed \{name}"

main : Unit -> <IO, Panic, Async> Unit
main () =
  Gui.run (app "first")
  Gui.run (app "second")
