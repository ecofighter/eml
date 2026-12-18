import std.String

main : Unit -> <IO, Panic> Unit
main () = println (String.slice 0 2 "日本")
