-- E2024: ローカル関数は単相なので、引数にすると型に地点の`h1`を持ち、外で呼べる
import std.Heap (run_heap, new, get)

main : Unit -> <IO, Panic> Unit
main () =
  let body () = get (new 1)
  println (show (run_heap body))
