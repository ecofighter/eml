-- E3009: a guard uses a linear value bound outside the `match`.
import std.FileIn

ready : FileIn.FileIn -> <IO> Bool
ready f =
  FileIn.close f
  True

main : Unit -> <IO, Panic> Unit
main () =
  let f = FileIn.open "a.txt"
  match 1 with
    | 0 when ready f -> FileIn.close f
    | _ -> FileIn.close f
