-- E3010: a variable bound inside an `as` pattern must be `Unr`, since the `as` name holds the same value.
import std.FileIn

data Box = | Box FileIn.FileIn

main : Unit -> <IO> Unit
main () =
  let b = Box (FileIn.open "a.txt")
  match b with
    | Box h as o ->
        FileIn.close h
        drop o
