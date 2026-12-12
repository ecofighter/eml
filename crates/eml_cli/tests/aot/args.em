-- `aot::app::p1`: 引数を1行に1つずつ、`show`で書く。空の文字列も見えるようにするためである
import Env
import List

main : Unit -> <IO, Panic> Unit
main () = List.each (fn arg -> println (show arg)) (Env.args ())
