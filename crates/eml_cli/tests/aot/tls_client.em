-- aot::link: `Std.Tls`を使うので、`tls`の変種と組む。テストは組むだけで、動かさない
import Async (Async)
import Tls

main : Unit -> <IO, Async> Unit
main () =
  let s = Tls.connect "localhost" 443
  let s = Tls.write_line "hello" s
  drop s
