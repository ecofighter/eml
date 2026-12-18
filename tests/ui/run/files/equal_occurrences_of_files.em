-- 同じ形の `Some []` が2つあっても、`Option (List FileIn)` の値は `lin` なので、それぞれ別の `con` で作る
-- (docs/spec/core-ir.md の「translate が決める印」)。
import std.FileIn

close_opt : Option (List FileIn.FileIn) -> <IO> Unit
close_opt o =
  match o with
    | None -> println "none"
    | Some [] -> println "empty"
    | Some (f :: rest) ->
        FileIn.close f
        close_opt (Some rest)

main : Unit -> <IO> Unit
main () =
  let (a, b) = (Some [], Some [])
  close_opt a
  close_opt b
