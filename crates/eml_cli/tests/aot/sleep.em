-- `aot::app::p6`: `ready`を書いて標準出力を書き出してから、本物の時計で30秒眠る。テストは`ready`を読んだ後でシグナルを送る。
-- Hostは眠る前に標準出力を書き出さないので、自分で書き出す
import std.Async
import std.Stdout

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Stdout.close (Stdout.flush (Stdout.write_line "ready" (Stdout.open ())))
  Async.sleep_ms 30000
