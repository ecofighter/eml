-- `aot::app::p7`、`aot::app::p8`、`aot::app::p9`: `main`がtail callでない再帰を深さNまで下りる。1つ目の引数が`on_main`なら、同じ再帰を
-- メインのworkerで動かす。Nは2つ目の引数で、テストが1つの定数から渡す
import std.Async (Async)
import std.Env
import std.String

depth : Int -> <Panic> Int
depth n = if n == 0 then 0 else 1 + depth (n - 1)

main : Unit -> <IO, Panic, Async> Unit
main () =
  match Env.args () with
    | [place, count] ->
      match String.to_int count with
        | Some n ->
          if place == "on_main" then
            println (show (Async.scope (fn _ -> Async.run_on_main (fn () -> depth n))))
          else
            println (show (depth n))
        | None -> panic "the depth is not a number"
    | _ -> panic "usage: deep main|on_main N"
