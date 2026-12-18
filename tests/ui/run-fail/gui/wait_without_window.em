-- gui: stub (no window is open when it waits)
import std.Async (Async)
import std.Async
import std.Gui (Gui(..))
import std.Gui

data Msg =
  | Quit

app : Unit -> <Gui Msg, IO, Panic, Async> Unit
app () =
  let w = Gui.window "Once" Quit (fn w -> w)
  Gui.close_window w
  match Gui.wait () with
    | Quit -> println "unreachable"

main : Unit -> <IO, Panic, Async> Unit
main () =
  Gui.run app
