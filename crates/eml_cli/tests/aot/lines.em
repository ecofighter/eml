-- `aot::app::p5`: 100,000行を書く。読み手は1行目の後でpipeを閉じる
main : Unit -> <IO, Panic> Unit
main () = for 0 100000 (fn i -> println (show i))
