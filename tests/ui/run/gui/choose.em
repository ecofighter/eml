-- gui: stub (筋書きのイベントはchoose.guiにある)
import std.Async (Async)
import std.Async
import std.Gui (Gui(..), Track(..))
import std.Gui
import std.List

data Msg =
  | Pick Int
  | Done
  | Quit

colors : List String
colors = ["red", "yellow", "blue"]

-- 作り終えたウィンドウをハンドラから閉じる。`Gui.window`の本体の中で閉じると、開いた入れ物も捨てるので、続く`end`が失敗する。
-- 閉じた後は、ウィンドウもsinkもないので`Gui.wait`を呼ばない (docs/spec/stdlib.mdの「`std.Gui`」)
app : Unit -> <Gui Msg, IO, Panic, Async> Unit
app () =
  let w =
    use w <- Gui.window "Colors" Quit
    use Gui.grid [Fr 1] []
    let _ = Gui.choice colors 0 Pick
    let _ = Gui.button "Done" Done
    w
  let loop i =
    match Gui.wait () with
      | Pick j -> loop j
      | Done ->
        Gui.close_window w
        match List.nth i colors with
          | Some c -> println "chose \{c}"
          | None -> println "chose nothing"
      | Quit -> println "closed"
  loop 0

main : Unit -> <IO, Panic, Async> Unit
main () =
  Gui.run app
