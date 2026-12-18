-- 相手が close_notify を送って閉じ、server のタスクが終わった後でも、`Tls.close` は正常に戻る。テストの driver の
-- 終端器は暗号文の端を閉じずに送る側だけを閉じるので、ここでは close_notify の書きは失敗しない (docs/spec/io.md の
-- 「時計と driver」)
import std.Async (Async)
import std.Async
import std.Bytes
import std.Fs
import std.Net
import std.String
import std.Tls

main : Unit -> <IO, Panic, Async> Unit
main () =
  let ca = Fs.read_text "ca.pem"
  let l = Net.listen "127.0.0.1" 0
  let (port, l) = Net.local_port l
  let server = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    Net.close (Net.write "bye" s))
  let c = Tls.connect_with_ca ca "tls.localhost" port
  let (b, c) = Tls.read_chunk (Bytes.empty ()) c
  println (String.decode b)
  let (b, c) = Tls.read_chunk (Bytes.empty ()) c
  if Bytes.length b == 0 then println "eof" else println "more"
  -- server が閉じきってから閉じる
  Async.await server
  Tls.close c
  println "closed"
