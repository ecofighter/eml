-- `aot::app::p4`: 改行のない`abc`を書いてから、実行時エラーで終わる。実行時エラーを出す前に、Hostが標準出力のbufferを
-- 書き出す
import std.Stdout

main : Unit -> <IO, Panic> Unit
main () =
  Stdout.close (Stdout.write "abc" (Stdout.open ()))
  panic "after abc"
