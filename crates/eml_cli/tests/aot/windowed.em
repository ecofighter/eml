-- `aot::app::p12`: `gui`のプロファイルで組む。標準出力に書き、標準入力を終わりまで読み、`exit 7`で終わる
import std.Stdin

main : Unit -> <IO, Panic> Unit
main () =
  println "windowed"
  let _ = Stdin.read_text ()
  exit 7
